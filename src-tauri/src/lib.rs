use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
    time::{Duration, Instant},
};
#[cfg(debug_assertions)]
use streamvault_core::validate_fixture_url;
use streamvault_core::{
    safe_filename, safe_format_id, select_best, select_quality, valid_quality, validate_url,
    JobState, MediaFormat, MediaInfo,
};
use tauri::{Emitter, Manager, State};
use tauri_plugin_dialog::DialogExt;
use tauri_plugin_opener::OpenerExt;
use tokio::{
    io::AsyncReadExt,
    process::Command,
    sync::{Mutex, Semaphore},
};
use uuid::Uuid;

// Project only the fields used by analysis. Full extractor JSON can contain many
// megabytes of caption URLs and fragment data even for a short video.
const ANALYSIS_TEMPLATE: &str = concat!(
    "{\"title\": %(title)j, \"duration\": %(duration)j, ",
    "\"formats\": %(formats.:.{format_id,width,height,fps,vcodec,acodec,ext,",
    "filesize,filesize_approx,dynamic_range,tbr,has_drm})j}"
);

struct AppState {
    db: sqlx::SqlitePool,
    data_dir: PathBuf,
    analyses: Mutex<HashMap<Uuid, (String, MediaInfo, Instant)>>,
    processes: Mutex<HashMap<Uuid, tokio::sync::oneshot::Sender<()>>>,
    slots: Semaphore,
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct Settings {
    destination: String,
    concurrency: i64,
    theme: String,
    quality: String,
}

#[derive(serde::Serialize, sqlx::FromRow)]
struct Job {
    id: String,
    title: String,
    state: String,
    path: Option<String>,
    error: Option<String>,
    created_at: String,
    attempt: i64,
}

fn tool(name: &str, app: &tauri::AppHandle) -> PathBuf {
    // Development fallback is intentional. Release builds must package verified sidecars.
    if cfg!(debug_assertions) {
        if name == "yt-dlp" {
            let local = Path::new(env!("CARGO_MANIFEST_DIR")).join("../.tools/yt-dlp");
            if local.is_file() {
                return local;
            }
        }
        return name.into();
    }
    app.path().resolve_external_bin(name).unwrap_or_default()
}

async fn publish_verified(source: &Path, destination: &Path) -> std::io::Result<()> {
    match tokio::fs::hard_link(source, destination).await {
        Ok(()) => return Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => return Err(error),
        Err(_) => {}
    }

    let mut input = tokio::fs::File::open(source).await?;
    let expected = input.metadata().await?.len();
    let mut output = tokio::fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(destination)
        .await?;
    let result = async {
        let copied = tokio::io::copy(&mut input, &mut output).await?;
        if copied != expected {
            return Err(std::io::Error::other("Media copy was incomplete"));
        }
        output.sync_all().await
    }
    .await;
    drop(output);
    if result.is_err() {
        let _ = tokio::fs::remove_file(destination).await;
    }
    result
}

async fn ensure_staging_directory(path: &Path) -> std::io::Result<()> {
    for directory in [
        path.parent()
            .ok_or_else(|| std::io::Error::other("Invalid staging path"))?,
        path,
    ] {
        match tokio::fs::create_dir(directory).await {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
        let metadata = tokio::fs::symlink_metadata(directory).await?;
        if !metadata.is_dir() || metadata.file_type().is_symlink() {
            return Err(std::io::Error::other(
                "Staging path is not a safe directory",
            ));
        }
    }
    Ok(())
}

#[tauri::command]
async fn engine_status(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<HashMap<String, String>, String> {
    let mut result = HashMap::new();
    for name in ["yt-dlp", "ffmpeg", "ffprobe"] {
        let version_flag = if name == "yt-dlp" {
            "--version"
        } else {
            "-version"
        };
        let version = tokio::time::timeout(
            Duration::from_secs(5),
            Command::new(tool(name, &app)).arg(version_flag).output(),
        )
        .await;
        let value = match version {
            Ok(Ok(o)) if o.status.success() => {
                let text = if o.stdout.is_empty() {
                    &o.stderr
                } else {
                    &o.stdout
                };
                String::from_utf8_lossy(text)
                    .lines()
                    .next()
                    .unwrap_or("unknown")
                    .to_string()
            }
            _ => "Unavailable".into(),
        };
        result.insert(name.into(), value);
    }
    result.insert("version".into(), env!("CARGO_PKG_VERSION").into());
    result.insert("os".into(), std::env::consts::OS.into());
    result.insert("architecture".into(), std::env::consts::ARCH.into());
    result.insert(
        "data_directory".into(),
        state.data_dir.to_string_lossy().into_owned(),
    );
    result.insert(
        "database".into(),
        if sqlx::query("SELECT 1").execute(&state.db).await.is_ok() {
            "Healthy"
        } else {
            "Unavailable"
        }
        .into(),
    );
    result.insert(
        "git_commit".into(),
        option_env!("STREAMVAULT_GIT_COMMIT")
            .unwrap_or("Unavailable")
            .into(),
    );
    Ok(result)
}

#[tauri::command]
async fn analyze_media(
    url: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<MediaInfo, String> {
    let parsed = match validate_url(&url) {
        Ok(parsed) => parsed,
        Err(error) => {
            #[cfg(debug_assertions)]
            if matches!(std::env::var("STREAMVAULT_ALLOW_LOCAL_FIXTURE"), Ok(value) if value == "1")
            {
                validate_fixture_url(&url).map_err(|e| e.to_string())?
            } else {
                return Err(error.to_string());
            }
            #[cfg(not(debug_assertions))]
            return Err(error.to_string());
        }
    };
    let deadline = tokio::time::Instant::now() + std::time::Duration::from_secs(30);
    let mut child = Command::new(tool("yt-dlp", &app))
        .args([
            "--ignore-config",
            "--js-runtimes",
            "node",
            "--no-playlist",
            "--print",
            ANALYSIS_TEMPLATE,
            "--output-na-placeholder",
            "null",
            "--skip-download",
            "--no-warnings",
            parsed.as_str(),
        ])
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "yt-dlp is unavailable".to_string())?;
    let stdout = child.stdout.take().ok_or("Could not read media metadata")?;
    let mut limited = stdout.take(8_000_001);
    let mut metadata = Vec::new();
    let read = tokio::time::timeout_at(deadline, limited.read_to_end(&mut metadata)).await;
    if metadata.len() > 8_000_000 {
        let _ = child.kill().await;
        return Err("Video details exceed StreamVault's 8 MB analysis limit. This is unrelated to the video's duration or download size.".into());
    }
    if !matches!(read, Ok(Ok(_))) {
        let _ = child.kill().await;
        return Err("Media analysis timed out or failed".into());
    }
    let status = tokio::time::timeout_at(deadline, child.wait()).await;
    if !matches!(status, Ok(Ok(exit)) if exit.success()) {
        let _ = child.kill().await;
        return Err("Media analysis failed. The source may be unsupported or restricted.".into());
    }
    let v: serde_json::Value =
        serde_json::from_slice(&metadata).map_err(|_| "Invalid media metadata".to_string())?;
    let formats: Vec<MediaFormat> = v["formats"]
        .as_array()
        .map(|items| {
            items
                .iter()
                .take(512)
                .filter_map(|f| {
                    let id = f["format_id"].as_str()?.to_string();
                    if !safe_format_id(&id)
                        || f.get("has_drm")
                            .is_some_and(|flag| !flag.is_null() && flag.as_bool() != Some(false))
                    {
                        return None;
                    }
                    Some(MediaFormat {
                        id,
                        width: f["width"].as_u64().and_then(|x| u32::try_from(x).ok()),
                        height: f["height"].as_u64().and_then(|x| u32::try_from(x).ok()),
                        fps: f["fps"].as_f64(),
                        video_codec: f["vcodec"].as_str().map(str::to_owned),
                        audio_codec: f["acodec"].as_str().map(str::to_owned),
                        container: f["ext"].as_str().map(str::to_owned),
                        estimated_bytes: f["filesize"]
                            .as_u64()
                            .or_else(|| f["filesize_approx"].as_u64()),
                        size_basis: if f["filesize"].as_u64().is_some() {
                            Some("source_reported".into())
                        } else if f["filesize_approx"].as_u64().is_some() {
                            Some("estimated".into())
                        } else {
                            None
                        },
                        dynamic_range: f["dynamic_range"].as_str().map(str::to_owned),
                        bitrate_kbps: f["tbr"].as_f64(),
                    })
                })
                .collect()
        })
        .unwrap_or_default();
    let recommended_format_id = select_best(&formats, None).map(|format| format.id.clone());
    let info = MediaInfo {
        analysis_id: Uuid::new_v4(),
        title: v["title"].as_str().unwrap_or("Untitled media").to_string(),
        source: parsed.host_str().unwrap_or("").to_string(),
        duration_seconds: v["duration"].as_f64(),
        formats,
        recommended_format_id,
    };
    let mut analyses = state.analyses.lock().await;
    analyses.retain(|_, entry| entry.2.elapsed() < Duration::from_secs(600));
    if analyses.len() >= 32 {
        if let Some(oldest) = analyses
            .iter()
            .min_by_key(|(_, entry)| entry.2)
            .map(|(id, _)| *id)
        {
            analyses.remove(&oldest);
        }
    }
    analyses.insert(info.analysis_id, (url, info.clone(), Instant::now()));
    Ok(info)
}

#[tauri::command]
async fn list_jobs(state: State<'_, Arc<AppState>>) -> Result<Vec<Job>, String> {
    sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt FROM jobs ORDER BY created_at DESC LIMIT 500",
    )
    .fetch_all(&state.db)
    .await
    .map_err(|e| e.to_string())
}

#[derive(serde::Serialize)]
struct PlaylistItem {
    title: String,
    url: String,
}

#[tauri::command]
async fn analyze_playlist(url: String, app: tauri::AppHandle) -> Result<Vec<PlaylistItem>, String> {
    let parsed = validate_url(&url).map_err(|e| e.to_string())?;
    let mut child = Command::new(tool("yt-dlp", &app))
        .args([
            "--ignore-config",
            "--js-runtimes",
            "node",
            "--yes-playlist",
            "--flat-playlist",
            "--playlist-end",
            "501",
            "--skip-download",
            "--print",
            "playlist:%(entries.:.{url,title,webpage_url})j",
            parsed.as_str(),
        ])
        .kill_on_drop(true)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(|_| "yt-dlp is unavailable")?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut stdout = child
        .stdout
        .take()
        .ok_or("Could not read playlist")?
        .take(8_000_001);
    let mut bytes = Vec::new();
    let read = tokio::time::timeout_at(deadline, stdout.read_to_end(&mut bytes)).await;
    if !matches!(read, Ok(Ok(_))) || bytes.len() > 8_000_000 {
        let _ = child.kill().await;
        return Err("Playlist is too large or took too long to load".into());
    }
    if !matches!(tokio::time::timeout_at(deadline, child.wait()).await, Ok(Ok(status)) if status.success())
    {
        let _ = child.kill().await;
        return Err("Could not load this playlist. It may be unavailable or private.".into());
    }
    let entries: Vec<serde_json::Value> =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid playlist response")?;
    if entries.len() > 500 {
        return Err("This playlist exceeds the current limit of 500 items".into());
    }
    let items: Vec<_> = entries
        .into_iter()
        .filter_map(|entry| {
            let url = entry["webpage_url"]
                .as_str()
                .or_else(|| entry["url"].as_str())?;
            Some(PlaylistItem {
                title: entry["title"]
                    .as_str()
                    .unwrap_or("Unavailable video")
                    .to_owned(),
                url: url.to_owned(),
            })
        })
        .collect();
    if items.is_empty() {
        return Err("No videos found. Enter a playlist link.".into());
    }
    Ok(items)
}

#[tauri::command]
async fn get_settings(state: State<'_, Arc<AppState>>) -> Result<Settings, String> {
    sqlx::query_as::<_, Settings>(
        "SELECT destination,concurrency,theme,quality FROM preferences WHERE id=1",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())
}

#[tauri::command]
async fn update_quality(
    quality: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Settings, String> {
    if !valid_quality(&quality) {
        return Err("Choose a supported quality".into());
    }
    sqlx::query("UPDATE preferences SET quality=? WHERE id=1")
        .bind(quality)
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    get_settings(state).await
}

#[tauri::command]
async fn pick_destination(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Option<String>, String> {
    let selection = tokio::task::spawn_blocking(move || app.dialog().file().blocking_pick_folder())
        .await
        .map_err(|_| "Folder selection failed".to_string())?;
    let Some(selection) = selection else {
        return Ok(None);
    };
    let path = selection
        .into_path()
        .map_err(|_| "Select a local folder".to_string())?;
    let canonical = tokio::fs::canonicalize(&path)
        .await
        .map_err(|_| "Selected folder is unavailable".to_string())?;
    if !tokio::fs::metadata(&canonical)
        .await
        .map_err(|_| "Selected folder is unavailable".to_string())?
        .is_dir()
    {
        return Err("Select a folder, not a file".into());
    }
    let value = canonical.to_string_lossy().into_owned();
    sqlx::query("UPDATE preferences SET destination=? WHERE id=1")
        .bind(&value)
        .execute(&state.db)
        .await
        .map_err(|e| e.to_string())?;
    Ok(Some(value))
}

async fn completed_path(id: &str, state: &AppState) -> Result<PathBuf, String> {
    let row =
        sqlx::query_as::<_, (String, Option<String>)>("SELECT state,path FROM jobs WHERE id=?")
            .bind(id)
            .fetch_optional(&state.db)
            .await
            .map_err(|e| e.to_string())?
            .ok_or("Download record was not found")?;
    if row.0 != "completed" {
        return Err("The download has not completed".into());
    }
    let path = PathBuf::from(row.1.ok_or("Completed file path is missing")?);
    if !tokio::fs::metadata(&path)
        .await
        .map_err(|_| "The downloaded file was moved or deleted".to_string())?
        .is_file()
    {
        return Err("The downloaded file is unavailable".into());
    }
    Ok(path)
}

#[tauri::command]
async fn open_file(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let path = completed_path(&id, &state).await?;
    app.opener()
        .open_path(path.to_string_lossy().into_owned(), None::<&str>)
        .map_err(|_| "Could not open the downloaded file".to_string())
}

#[tauri::command]
async fn reveal_file(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let path = completed_path(&id, &state).await?;
    app.opener()
        .reveal_item_in_dir(path)
        .map_err(|_| "Could not reveal the downloaded file".to_string())
}

#[tauri::command]
async fn enqueue_download(
    analysis_id: Uuid,
    quality: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Job, String> {
    let (url, info, created_at) = state
        .analyses
        .lock()
        .await
        .get(&analysis_id)
        .cloned()
        .ok_or("Analysis expired; analyze the URL again")?;
    if created_at.elapsed() >= Duration::from_secs(600) {
        return Err("Analysis expired; analyze the URL again".into());
    }
    let selected = select_quality(&info.formats, &quality)
        .cloned()
        .ok_or("No format is available for this quality")?;
    let format_id = selected.id.clone();
    let id = Uuid::new_v4();
    let settings = sqlx::query_as::<_, Settings>(
        "SELECT destination,concurrency,theme,quality FROM preferences WHERE id=1",
    )
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    let destination = PathBuf::from(&settings.destination);
    let format_json = serde_json::to_string(&selected).map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO jobs(id,title,url,format_id,state,created_at,destination,format_json) VALUES(?,?,?,?,?,datetime('now'),?,?)")
      .bind(id.to_string()).bind(&info.title).bind(&url).bind(&format_id).bind("queued")
      .bind(&settings.destination).bind(format_json).execute(&state.db).await.map_err(|e| e.to_string())?;
    let job = sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt FROM jobs WHERE id=?",
    )
    .bind(id.to_string())
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    let state = state.inner().clone();
    tokio::spawn(async move {
        run_download(id, 1, url, selected, destination, app, state).await;
    });
    Ok(job)
}

#[tauri::command]
async fn retry_job(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Job, String> {
    let job_id = Uuid::parse_str(&id).map_err(|_| "Invalid job ID")?;
    let row = sqlx::query_as::<_, (String, String, String)>(
        "SELECT url,format_json,destination FROM jobs WHERE id=? AND format_json IS NOT NULL AND destination IS NOT NULL AND state IN ('failed','canceled','interrupted')"
    ).bind(&id).fetch_optional(&state.db).await.map_err(|e| e.to_string())?
        .ok_or("This job cannot be retried")?;
    let selected: MediaFormat = serde_json::from_str(&row.1)
        .map_err(|_| "Stored format is invalid; analyze the source again")?;
    let destination = PathBuf::from(&row.2);
    if !destination.is_dir() {
        return Err(
            "The saved destination is unavailable; select a new folder and analyze again".into(),
        );
    }
    let updated = sqlx::query("UPDATE jobs SET attempt=attempt+CASE WHEN state='interrupted' THEN 0 ELSE 1 END,state='queued',error=NULL,path=NULL WHERE id=? AND state IN ('failed','canceled','interrupted')")
        .bind(&id).execute(&state.db).await.map_err(|e| e.to_string())?;
    if updated.rows_affected() != 1 {
        return Err("This job is already being retried".into());
    }
    let job = sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt FROM jobs WHERE id=?",
    )
    .bind(&id)
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    let attempt = job.attempt;
    let state = state.inner().clone();
    tokio::spawn(async move {
        run_download(job_id, attempt, row.0, selected, destination, app, state).await;
    });
    Ok(job)
}

async fn set_state(
    id: Uuid,
    next: JobState,
    app: &tauri::AppHandle,
    state: &AppState,
    path: Option<String>,
    error: Option<String>,
) -> bool {
    let name = format!("{next:?}").to_lowercase();
    let query = match next {
        JobState::Downloading => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='queued'",
        JobState::Verifying => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='downloading'",
        JobState::Completed => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='verifying'",
        JobState::Failed => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state IN ('downloading','processing','verifying')",
        JobState::Canceled => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state IN ('queued','downloading')",
        _ => return false,
    };
    let updated = sqlx::query(query)
        .bind(&name)
        .bind(path)
        .bind(error)
        .bind(id.to_string())
        .execute(&state.db)
        .await;
    if matches!(updated, Ok(ref result) if result.rows_affected() == 1) {
        let _ = app.emit("job-state-changed", id.to_string());
        true
    } else {
        false
    }
}

async fn run_download(
    id: Uuid,
    attempt: i64,
    url: String,
    selected: MediaFormat,
    destination: PathBuf,
    app: tauri::AppHandle,
    state: Arc<AppState>,
) {
    let _permit = match state.slots.acquire().await {
        Ok(v) => v,
        Err(_) => return,
    };
    let queued = sqlx::query_scalar::<_, String>("SELECT state FROM jobs WHERE id=?")
        .bind(id.to_string())
        .fetch_optional(&state.db)
        .await;
    if !matches!(queued, Ok(Some(ref v)) if v == "queued") {
        return;
    }
    if !set_state(id, JobState::Downloading, &app, &state, None, None).await {
        return;
    }
    #[cfg(debug_assertions)]
    let source_allowed = validate_url(&url).is_ok()
        || (matches!(std::env::var("STREAMVAULT_ALLOW_LOCAL_FIXTURE"), Ok(value) if value == "1")
            && validate_fixture_url(&url).is_ok());
    #[cfg(not(debug_assertions))]
    let source_allowed = validate_url(&url).is_ok();
    if !source_allowed {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("The saved source URL is no longer allowed; analyze it again".into()),
        )
        .await;
        return;
    }
    if !matches!(tokio::fs::metadata(&destination).await, Ok(ref metadata) if metadata.is_dir()) {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("The saved destination is unavailable; restore it or analyze again with a new folder".into()),
        )
        .await;
        return;
    }
    if !safe_format_id(&selected.id) {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Stored media format is invalid; analyze the source again".into()),
        )
        .await;
        return;
    }
    let (cancel_tx, cancel_rx) = tokio::sync::oneshot::channel();
    state.processes.lock().await.insert(id, cancel_tx);
    let still_active = sqlx::query_scalar::<_, String>("SELECT state FROM jobs WHERE id=?")
        .bind(id.to_string())
        .fetch_optional(&state.db)
        .await;
    if !matches!(still_active, Ok(Some(ref value)) if value == "downloading") {
        state.processes.lock().await.remove(&id);
        return;
    }
    let staging = destination
        .join(".streamvault-staging")
        .join(format!("{id}-{attempt}"));
    if let Err(e) = ensure_staging_directory(&staging).await {
        state.processes.lock().await.remove(&id);
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some(format!("Cannot create destination: {e}")),
        )
        .await;
        return;
    }
    let output = staging.join("media.%(ext)s");
    let selection = if selected.height.is_some() && selected.audio_codec.as_deref() == Some("none")
    {
        format!("{}+bestaudio/{}", selected.id, selected.id)
    } else {
        selected.id.clone()
    };
    let mut downloader = Command::new(tool("yt-dlp", &app));
    downloader.args([
        "--ignore-config",
        "--js-runtimes",
        "node",
        "--no-playlist",
        "--no-overwrites",
        "--continue",
        "--newline",
        "--progress-template",
        "download:%(progress.downloaded_bytes)s/%(progress.total_bytes)s",
        "-f",
        &selection,
    ]);
    // In development yt-dlp can find FFmpeg and FFprobe on PATH.
    if !cfg!(debug_assertions) {
        downloader
            .arg("--ffmpeg-location")
            .arg(tool("ffmpeg", &app));
    }
    let child = downloader
        .arg("-o")
        .arg(&output)
        .arg(&url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn();
    let mut child = match child {
        Ok(child) => child,
        Err(_) => {
            state.processes.lock().await.remove(&id);
            set_state(
                id,
                JobState::Failed,
                &app,
                &state,
                None,
                Some("yt-dlp is unavailable".into()),
            )
            .await;
            return;
        }
    };
    // Drain stderr while the process runs. Keep only a short tail so a noisy
    // extractor cannot consume unbounded memory or block on a full pipe.
    let stderr = child.stderr.take().map(|mut stderr| {
        tokio::spawn(async move {
            let mut chunk = [0_u8; 1024];
            let mut tail = Vec::new();
            while let Ok(count) = stderr.read(&mut chunk).await {
                if count == 0 {
                    break;
                }
                tail.extend_from_slice(&chunk[..count]);
                let excess = tail.len().saturating_sub(4096);
                tail.drain(..excess);
            }
            tail
        })
    });
    let stdout = child.stdout.take();
    if let Some(mut stdout) = stdout {
        let app_progress = app.clone();
        tokio::spawn(async move {
            let mut chunk = [0_u8; 1024];
            let mut line = Vec::with_capacity(128);
            let mut overflow = false;
            let mut last_emit = tokio::time::Instant::now() - std::time::Duration::from_secs(1);
            while let Ok(count) = stdout.read(&mut chunk).await {
                if count == 0 {
                    break;
                }
                for byte in &chunk[..count] {
                    if *byte == b'\n' {
                        if !overflow && last_emit.elapsed() >= std::time::Duration::from_millis(250)
                        {
                            if let Ok(text) = std::str::from_utf8(&line) {
                                if let Some(data) = text.strip_prefix("download:") {
                                    let mut parts = data.trim().split('/');
                                    let done =
                                        parts.next().and_then(|value| value.parse::<u64>().ok());
                                    let total =
                                        parts.next().and_then(|value| value.parse::<u64>().ok());
                                    if let Some(done) = done {
                                        let _ = app_progress.emit(
                                            "job-progress",
                                            serde_json::json!({"id":id,"done":done,"total":total}),
                                        );
                                        last_emit = tokio::time::Instant::now();
                                    }
                                }
                            }
                        }
                        line.clear();
                        overflow = false;
                    } else if !overflow {
                        if line.len() < 512 {
                            line.push(*byte);
                        } else {
                            overflow = true;
                        }
                    }
                }
            }
        });
    }
    let status = tokio::select! {
        result = child.wait() => result,
        _ = cancel_rx => {
            let _ = child.kill().await;
            state.processes.lock().await.remove(&id);
            set_state(id, JobState::Canceled, &app, &state, None, None).await;
            return;
        }
    };
    state.processes.lock().await.remove(&id);
    let current = sqlx::query_scalar::<_, String>("SELECT state FROM jobs WHERE id=?")
        .bind(id.to_string())
        .fetch_optional(&state.db)
        .await;
    if matches!(current, Ok(Some(ref v)) if v == "canceled") {
        return;
    }
    if !status.is_ok_and(|s| s.success()) {
        // Persist a readable diagnosis without storing media URLs or tokens
        // that the downloader may include in its raw error output.
        let mut message = "Download process failed".to_owned();
        if let Some(reader) = stderr {
            if let Ok(Ok(tail)) = tokio::time::timeout(Duration::from_secs(1), reader).await {
                let stderr = String::from_utf8_lossy(&tail);
                if let Some((_, response)) = stderr.rsplit_once("HTTP Error ") {
                    if let Some(code) = response
                        .get(..3)
                        .filter(|code| code.bytes().all(|byte| byte.is_ascii_digit()))
                    {
                        message = format!("The media server rejected the download (HTTP {code}).");
                    }
                }
            }
        }
        set_state(id, JobState::Failed, &app, &state, None, Some(message)).await;
        return;
    }
    if !set_state(id, JobState::Verifying, &app, &state, None, None).await {
        return;
    }
    let mut entries = match tokio::fs::read_dir(&staging).await {
        Ok(v) => v,
        Err(_) => {
            set_state(
                id,
                JobState::Failed,
                &app,
                &state,
                None,
                Some("Output is missing".into()),
            )
            .await;
            return;
        }
    };
    let mut media_files = Vec::new();
    while let Ok(Some(entry)) = entries.next_entry().await {
        let path = entry.path();
        let extension = path
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if ["mp4", "mkv", "webm", "m4a", "mp3", "opus", "wav"].contains(&extension.as_str()) {
            media_files.push(path);
        }
    }
    if media_files.len() != 1 {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Expected exactly one finished media file".into()),
        )
        .await;
        return;
    }
    let source = media_files.remove(0);
    let file = tokio::fs::symlink_metadata(&source).await;
    if !matches!(file, Ok(ref metadata) if metadata.is_file() && !metadata.file_type().is_symlink() && metadata.len() > 0)
    {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Output is missing or unsafe".into()),
        )
        .await;
        return;
    }
    let probe = tokio::time::timeout(
        std::time::Duration::from_secs(30),
        Command::new(tool("ffprobe", &app))
            .args([
                "-v",
                "error",
                "-show_entries",
                "stream=codec_type,width,height",
                "-of",
                "json",
            ])
            .arg(&source)
            .kill_on_drop(true)
            .output(),
    )
    .await;
    let verified = probe.is_ok_and(|output| {
        let Ok(output) = output else {
            return false;
        };
        if !output.status.success() {
            return false;
        }
        let Ok(value) = serde_json::from_slice::<serde_json::Value>(&output.stdout) else {
            return false;
        };
        let Some(streams) = value["streams"].as_array() else {
            return false;
        };
        let has_audio = streams.iter().any(|stream| stream["codec_type"] == "audio");
        let has_video = streams.iter().any(|stream| {
            stream["codec_type"] == "video"
                && selected
                    .width
                    .is_none_or(|width| stream["width"].as_u64() == Some(u64::from(width)))
                && selected
                    .height
                    .is_none_or(|height| stream["height"].as_u64() == Some(u64::from(height)))
        });
        if selected.height.is_some() {
            has_video
        } else {
            has_audio
        }
    });
    if !verified {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Output verification failed".into()),
        )
        .await;
        return;
    }
    let extension = source
        .extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase();
    if !["mp4", "mkv", "webm", "m4a", "mp3", "opus", "wav"].contains(&extension.as_str()) {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Output container is unsupported".into()),
        )
        .await;
        return;
    }
    let title = match sqlx::query_scalar::<_, String>("SELECT title FROM jobs WHERE id=?")
        .bind(id.to_string())
        .fetch_one(&state.db)
        .await
    {
        Ok(title) => title,
        Err(_) => {
            set_state(
                id,
                JobState::Failed,
                &app,
                &state,
                None,
                Some("Download record is unavailable".into()),
            )
            .await;
            return;
        }
    };
    let final_name = format!(
        "{}-{}.{}",
        safe_filename(&title),
        &id.to_string()[..8],
        extension
    );
    let final_path = destination.join(final_name);
    if final_path.exists() {
        set_state(
            id,
            JobState::Failed,
            &app,
            &state,
            None,
            Some("Destination file already exists".into()),
        )
        .await;
        return;
    }
    match publish_verified(&source, &final_path).await {
        Ok(()) => {
            let _ = tokio::fs::remove_file(&source).await;
            let _ = tokio::fs::remove_dir_all(&staging).await;
            set_state(
                id,
                JobState::Completed,
                &app,
                &state,
                Some(final_path.to_string_lossy().into_owned()),
                None,
            )
            .await;
        }
        Err(e) => {
            set_state(
                id,
                JobState::Failed,
                &app,
                &state,
                None,
                Some(format!("Cannot save output: {e}")),
            )
            .await;
        }
    }
}

#[tauri::command]
async fn cancel_job(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let uid = Uuid::parse_str(&id).map_err(|_| "Invalid job ID")?;
    if let Some(cancel) = state.processes.lock().await.remove(&uid) {
        let _ = cancel.send(());
    } else {
        if !set_state(uid, JobState::Canceled, &app, &state, None, None).await {
            return Err("This job cannot be canceled in its current state".into());
        }
    }
    Ok(())
}

#[tauri::command]
async fn remove_history(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    Uuid::parse_str(&id).map_err(|_| "Invalid job ID")?;
    let deleted = sqlx::query(
        "DELETE FROM jobs WHERE id=? AND state IN ('completed','failed','canceled','interrupted')",
    )
    .bind(&id)
    .execute(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    if deleted.rows_affected() != 1 {
        return Err("Only finished or interrupted jobs can be removed from history".into());
    }
    let _ = app.emit("job-state-changed", id);
    Ok(())
}

pub fn run() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_opener::init())
    .setup(|app| {
        let data = app.path().app_data_dir()?;
        std::fs::create_dir_all(&data)?;
        let dest = app
            .path()
            .download_dir()
            .unwrap_or_else(|_| data.clone())
            .join("StreamVault");
        std::fs::create_dir_all(&dest)?;
        let db = tauri::async_runtime::block_on(async {
          let options = sqlx::sqlite::SqliteConnectOptions::new().filename(data.join("streamvault.db")).create_if_missing(true);
          let db = sqlx::SqlitePool::connect_with(options).await?;
          sqlx::migrate!("../migrations").run(&db).await?;
          sqlx::query("INSERT OR IGNORE INTO preferences(id,destination,concurrency,theme) VALUES(1,?,2,'dark')")
            .bind(dest.to_string_lossy().into_owned()).execute(&db).await?;
          sqlx::query("UPDATE jobs SET state='interrupted' WHERE state IN ('downloading','processing','verifying')").execute(&db).await?;
          sqlx::query("UPDATE jobs SET state='interrupted' WHERE state='queued' AND (format_json IS NULL OR destination IS NULL)").execute(&db).await?;
          Ok::<_, Box<dyn std::error::Error>>(db)
        })?;
        let state = Arc::new(AppState { db: db.clone(), data_dir: data, analyses: Mutex::new(HashMap::new()), processes: Mutex::new(HashMap::new()), slots: Semaphore::new(2) });
        app.manage(state.clone());
        let handle = app.handle().clone();
        tauri::async_runtime::spawn(async move {
            let pending = sqlx::query_as::<_, (String, String, String, String, i64)>(
                "SELECT id,url,format_json,destination,attempt FROM jobs WHERE state='queued' AND format_json IS NOT NULL AND destination IS NOT NULL ORDER BY created_at"
            ).fetch_all(&db).await.unwrap_or_default();
            for (id, url, format_json, destination, attempt) in pending {
                if let (Ok(id), Ok(format)) = (Uuid::parse_str(&id), serde_json::from_str::<MediaFormat>(&format_json)) {
                    let state = state.clone();
                    let handle = handle.clone();
                    tokio::spawn(async move { run_download(id, attempt, url, format, PathBuf::from(destination), handle, state).await; });
                }
            }
        });
        Ok(())
    }).invoke_handler(tauri::generate_handler![engine_status, analyze_media, list_jobs, get_settings, update_quality, analyze_playlist, pick_destination, open_file, reveal_file, enqueue_download, cancel_job, retry_job, remove_history]).run(tauri::generate_context!()).expect("Tauri startup failed");
}
