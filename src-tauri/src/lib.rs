mod media_details;
mod process;
mod staging;
use media_details::{MediaDetails, TransferProgress};
use process::Supervisor;
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    process::Stdio,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::{Duration, Instant},
};
#[cfg(debug_assertions)]
use streamvault_core::validate_fixture_url;
use streamvault_core::{
    describe_selection, safe_filename, safe_format_id, select_best, select_quality, valid_quality,
    validate_url, JobState, MediaFormat, MediaInfo, Selection,
};
use tauri::{Emitter, Manager, Runtime, State};
use tauri_plugin_dialog::{DialogExt, MessageDialogButtons, MessageDialogKind};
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
    "\"channel\": %(channel,uploader)j, \"channel_id\": %(channel_id,uploader_id)j, ",
    "\"formats\": %(formats.:.{format_id,width,height,fps,vcodec,acodec,ext,",
    "filesize,filesize_approx,dynamic_range,tbr,has_drm})j}"
);

struct AppState {
    db: sqlx::SqlitePool,
    data_dir: PathBuf,
    analyses: Mutex<HashMap<Uuid, (String, MediaInfo, Instant)>>,
    processes: Mutex<HashMap<Uuid, tokio::sync::oneshot::Sender<()>>>,
    slots: Semaphore,
    transfers: Mutex<HashMap<String, TransferProgress>>,
    tools: Supervisor,
    running: AtomicUsize,
    close_prompt: AtomicBool,
}

impl AppState {
    fn new(db: sqlx::SqlitePool, data_dir: PathBuf) -> Self {
        Self {
            db,
            data_dir,
            analyses: Mutex::default(),
            processes: Mutex::default(),
            slots: Semaphore::new(2),
            transfers: Mutex::default(),
            tools: Supervisor::default(),
            running: AtomicUsize::new(0),
            close_prompt: AtomicBool::new(false),
        }
    }
}

/// Counts a download as running until its task ends, however it ends.
struct Running<'a>(&'a AtomicUsize);

impl<'a> Running<'a> {
    fn start(count: &'a AtomicUsize) -> Self {
        count.fetch_add(1, Ordering::SeqCst);
        Self(count)
    }
}

impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::SeqCst);
    }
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
    channel: Option<String>,
    channel_id: Option<String>,
    playlist_name: Option<String>,
    playlist_url: Option<String>,
    #[serde(skip)]
    details_json: Option<String>,
    #[sqlx(skip)]
    details: Option<MediaDetails>,
    #[sqlx(skip)]
    transfer: Option<TransferProgress>,
}

fn tool<R: Runtime>(name: &str, app: &tauri::AppHandle<R>) -> PathBuf {
    #[cfg(test)]
    if let Some(folder) = app.try_state::<tests::FakeTools>() {
        return folder.0.join(name);
    }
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

fn tool_command<R: Runtime>(name: &str, app: &tauri::AppHandle<R>) -> Command {
    let command = Command::new(tool(name, app));
    // Bundled command-line tools should not open a console over the desktop UI.
    #[cfg(windows)]
    {
        let mut command = command;
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        command
    }
    #[cfg(not(windows))]
    {
        command
    }
}

fn media_downloader<R: Runtime>(app: &tauri::AppHandle<R>) -> Command {
    let mut command = tool_command("yt-dlp", app);
    let runtime = if cfg!(debug_assertions) {
        "node".to_owned()
    } else {
        format!("node:{}", tool("node", app).to_string_lossy())
    };
    command.arg("--js-runtimes").arg(runtime);
    command
}

async fn bounded_json(
    tools: &Supervisor,
    command: Command,
    seconds: u64,
    limit: u64,
) -> Option<serde_json::Value> {
    let bytes = tools
        .output(command, Duration::from_secs(seconds), limit)
        .await?;
    serde_json::from_slice(&bytes).ok()
}

async fn fill_file_details<R: Runtime>(
    state: &AppState,
    app: &tauri::AppHandle<R>,
    id: &str,
    path: &Path,
    recover_channel: bool,
) {
    let db = &state.db;
    let Ok(metadata) = tokio::fs::symlink_metadata(path).await else {
        return;
    };
    if !metadata.is_file() || metadata.file_type().is_symlink() {
        return;
    }
    let mut probe = tool_command("ffprobe", app);
    probe.args(["-v", "error", "-show_entries", "format=bit_rate:stream=codec_type,height,avg_frame_rate,r_frame_rate,bit_rate:stream_disposition=attached_pic", "-of", "json"]).arg(path);
    let Some(value) = bounded_json(&state.tools, probe, 20, 128_000).await else {
        return;
    };
    let details = media_details::from_probe(
        &value,
        path.extension().and_then(|s| s.to_str()).unwrap_or(""),
        metadata.len(),
    );
    if let Ok(json) = serde_json::to_string(&details) {
        let _ = sqlx::query("UPDATE jobs SET details_json=?,details_checked=? WHERE id=?")
            .bind(json)
            .bind(if recover_channel { 1_i64 } else { 2_i64 })
            .bind(id)
            .execute(db)
            .await;
    }
    let _ = app.emit("job-state-changed", id);
    if recover_channel {
        if let Ok(Some(url)) =
            sqlx::query_scalar::<_, String>("SELECT url FROM jobs WHERE id=? AND channel IS NULL")
                .bind(id)
                .fetch_optional(db)
                .await
        {
            if validate_url(&url).is_ok() {
                let mut extractor = media_downloader(app);
                extractor.args(["--ignore-config", "--no-playlist", "--skip-download", "--print", "{\"channel\": %(channel,uploader)j, \"channel_id\": %(channel_id,uploader_id)j}", "--output-na-placeholder", "null", &url]);
                if let Some(source) = bounded_json(&state.tools, extractor, 30, 16_000).await {
                    let _ = sqlx::query(
                        "UPDATE jobs SET channel=?,channel_id=?,details_checked=2 WHERE id=?",
                    )
                    .bind(source["channel"].as_str())
                    .bind(source["channel_id"].as_str())
                    .bind(id)
                    .execute(db)
                    .await;
                    let _ = app.emit("job-state-changed", id);
                }
            }
        }
    }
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

#[tauri::command]
async fn engine_status(
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<HashMap<String, String>, String> {
    let mut result = HashMap::new();
    for name in ["yt-dlp", "ffmpeg", "ffprobe", "node"] {
        let version_flag = if matches!(name, "yt-dlp" | "node") {
            "--version"
        } else {
            "-version"
        };
        let mut command = tool_command(name, &app);
        command.arg(version_flag);
        let version = state
            .tools
            .output(command, Duration::from_secs(5), 64_000)
            .await;
        let value = match version {
            Some(text) => String::from_utf8_lossy(&text)
                .lines()
                .next()
                .unwrap_or("unknown")
                .to_string(),
            None => "Unavailable".into(),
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
fn supports_in_app_updates() -> bool {
    #[cfg(target_os = "linux")]
    {
        std::env::var_os("APPIMAGE").is_some()
    }
    #[cfg(not(target_os = "linux"))]
    {
        true
    }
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
    let mut command = media_downloader(&app);
    command
        .args([
            "--ignore-config",
            "--no-playlist",
            "--print",
            ANALYSIS_TEMPLATE,
            "--output-na-placeholder",
            "null",
            "--skip-download",
            "--no-warnings",
            parsed.as_str(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = state
        .tools
        .spawn(command)
        .map_err(|_| "yt-dlp is unavailable".to_string())?;
    let stdout = child.take_stdout().ok_or("Could not read media metadata")?;
    let mut limited = stdout.take(8_000_001);
    let mut metadata = Vec::new();
    let read = tokio::time::timeout_at(deadline, limited.read_to_end(&mut metadata)).await;
    if metadata.len() > 8_000_000 {
        child.kill().await;
        return Err("Video details exceed StreamVault's 8 MB analysis limit. This is unrelated to the video's duration or download size.".into());
    }
    if !matches!(read, Ok(Ok(_))) {
        child.kill().await;
        return Err("Media analysis timed out or failed".into());
    }
    let status = tokio::time::timeout_at(deadline, child.wait()).await;
    if !matches!(status, Ok(Ok(exit)) if exit.success()) {
        child.kill().await;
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
        channel: v["channel"].as_str().map(str::to_owned),
        channel_id: v["channel_id"].as_str().map(str::to_owned),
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

/// Describes what the current quality choice would download from an analyzed link.
#[tauri::command]
async fn preview_selection(
    analysis_id: Uuid,
    quality: String,
    state: State<'_, Arc<AppState>>,
) -> Result<Selection, String> {
    let analyses = state.analyses.lock().await;
    let (_, info, _) = analyses
        .get(&analysis_id)
        .ok_or("Analysis expired; analyze the URL again")?;
    describe_selection(&info.formats, &quality)
        .ok_or_else(|| "No format is available for this quality".into())
}

#[tauri::command]
async fn list_jobs(state: State<'_, Arc<AppState>>) -> Result<Vec<Job>, String> {
    let mut jobs = sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt,channel,channel_id,playlist_name,playlist_url,details_json FROM jobs ORDER BY created_at DESC LIMIT 500",
    ).fetch_all(&state.db).await.map_err(|e| e.to_string())?;
    let transfers = state.transfers.lock().await;
    for job in &mut jobs {
        job.details = job
            .details_json
            .as_deref()
            .and_then(|v| serde_json::from_str(v).ok());
        job.transfer = transfers.get(&job.id).cloned();
    }
    Ok(jobs)
}

#[derive(serde::Serialize)]
struct PlaylistItem {
    title: String,
    url: String,
    playlist_name: String,
    playlist_url: String,
    duration_seconds: Option<f64>,
}

#[tauri::command]
async fn analyze_playlist(
    url: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Vec<PlaylistItem>, String> {
    let parsed = validate_url(&url).map_err(|e| e.to_string())?;
    let mut command = media_downloader(&app);
    command
        .args([
            "--ignore-config",
            "--yes-playlist",
            "--flat-playlist",
            "--playlist-end",
            "501",
            "--skip-download",
            "--print",
            "playlist:{\"title\": %(title)j, \"entries\": %(entries.:.{url,title,webpage_url,duration})j}",
            "--output-na-placeholder",
            "null",
            parsed.as_str(),
        ])
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    let mut child = state
        .tools
        .spawn(command)
        .map_err(|_| "yt-dlp is unavailable")?;
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    let mut stdout = child
        .take_stdout()
        .ok_or("Could not read playlist")?
        .take(8_000_001);
    let mut bytes = Vec::new();
    let read = tokio::time::timeout_at(deadline, stdout.read_to_end(&mut bytes)).await;
    if !matches!(read, Ok(Ok(_))) || bytes.len() > 8_000_000 {
        child.kill().await;
        return Err("Playlist is too large or took too long to load".into());
    }
    if !matches!(tokio::time::timeout_at(deadline, child.wait()).await, Ok(Ok(status)) if status.success())
    {
        child.kill().await;
        return Err("Could not load this playlist. It may be unavailable or private.".into());
    }
    let playlist: serde_json::Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid playlist response")?;
    let entries = playlist["entries"]
        .as_array()
        .ok_or("Invalid playlist entries")?;
    let playlist_name = playlist["title"].as_str().unwrap_or("Playlist");
    if entries.len() > 500 {
        return Err("This playlist exceeds the current limit of 500 items".into());
    }
    let items: Vec<_> = entries
        .iter()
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
                playlist_name: playlist_name.to_owned(),
                playlist_url: parsed.as_str().to_owned(),
                duration_seconds: entry["duration"].as_f64(),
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
    playlist_name: Option<String>,
    playlist_url: Option<String>,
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
    let initial_details = MediaDetails {
        media_type: Some(
            if selected.video_codec.as_deref() == Some("none") {
                "audio"
            } else {
                "video"
            }
            .into(),
        ),
        height: selected.height,
        fps: selected.fps,
        ..Default::default()
    };
    let details_json = serde_json::to_string(&initial_details).map_err(|e| e.to_string())?;
    sqlx::query("INSERT INTO jobs(id,title,url,format_id,state,created_at,destination,format_json,channel,channel_id,playlist_name,playlist_url,details_json) VALUES(?,?,?,?,?,datetime('now'),?,?,?,?,?,?,?)")
      .bind(id.to_string()).bind(&info.title).bind(&url).bind(&format_id).bind("queued")
      .bind(&settings.destination).bind(format_json).bind(&info.channel).bind(&info.channel_id).bind(playlist_name).bind(playlist_url).bind(details_json).execute(&state.db).await.map_err(|e| e.to_string())?;
    let job = sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt,channel,channel_id,playlist_name,playlist_url,details_json FROM jobs WHERE id=?",
    )
    .bind(id.to_string())
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    let state = state.inner().clone();
    tokio::spawn(async move {
        run_download(id, url, selected, destination, app, state).await;
    });
    Ok(job)
}

#[tauri::command]
async fn retry_job(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<Job, String> {
    retry(id, app, state.inner().clone()).await
}

async fn retry<R: Runtime>(
    id: String,
    app: tauri::AppHandle<R>,
    state: Arc<AppState>,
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
    // Cancel and remove hold this lock while deleting partial files.
    let cleanup = state.processes.lock().await;
    let updated = sqlx::query("UPDATE jobs SET attempt=attempt+CASE WHEN state='interrupted' THEN 0 ELSE 1 END,state='queued',error=NULL,path=NULL WHERE id=? AND state IN ('failed','canceled','interrupted')")
        .bind(&id).execute(&state.db).await.map_err(|e| e.to_string())?;
    drop(cleanup);
    if updated.rows_affected() != 1 {
        return Err("This job is already being retried".into());
    }
    let job = sqlx::query_as::<_, Job>(
        "SELECT id,title,state,path,error,created_at,attempt,channel,channel_id,playlist_name,playlist_url,details_json FROM jobs WHERE id=?",
    )
    .bind(&id)
    .fetch_one(&state.db)
    .await
    .map_err(|e| e.to_string())?;
    tokio::spawn(async move {
        run_download(job_id, row.0, selected, destination, app, state).await;
    });
    Ok(job)
}

async fn set_state<R: Runtime>(
    id: Uuid,
    next: JobState,
    app: &tauri::AppHandle<R>,
    state: &AppState,
    path: Option<String>,
    error: Option<String>,
) -> bool {
    let name = format!("{next:?}").to_lowercase();
    let query = match next {
        JobState::Downloading => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='queued'",
        JobState::Processing => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='downloading'",
        JobState::Verifying => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state IN ('downloading','processing')",
        JobState::Completed => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state='verifying'",
        JobState::Failed => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state IN ('downloading','processing','verifying')",
        JobState::Canceled => "UPDATE jobs SET state=?,path=COALESCE(?,path),error=? WHERE id=? AND state IN ('queued','downloading','processing')",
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
        if !matches!(next, JobState::Downloading) {
            state.transfers.lock().await.remove(&id.to_string());
        }
        let _ = app.emit("job-state-changed", id.to_string());
        true
    } else {
        false
    }
}

async fn run_download<R: Runtime>(
    id: Uuid,
    url: String,
    selected: MediaFormat,
    destination: PathBuf,
    app: tauri::AppHandle<R>,
    state: Arc<AppState>,
) {
    let _permit = match state.slots.acquire().await {
        Ok(v) => v,
        Err(_) => return,
    };
    // Jobs left queued or active at exit are picked up on the next launch.
    if state.tools.is_closing() {
        return;
    }
    let _running = Running::start(&state.running);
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
    // One folder per job, not per attempt, so a retry resumes the partial files.
    let staging = match staging::create(&destination, id).await {
        Ok(path) => path,
        Err(e) => {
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
    };
    let output = staging.join("media.%(ext)s");
    let selection = if selected.height.is_some() && selected.audio_codec.as_deref() == Some("none")
    {
        format!("{}+bestaudio/{}", selected.id, selected.id)
    } else {
        selected.id.clone()
    };
    let mut downloader = media_downloader(&app);
    downloader.args([
        "--ignore-config",
        "--no-playlist",
        "--no-overwrites",
        "--continue",
        "--newline",
        "--progress-template",
        "download:download:{\"done\": %(progress.downloaded_bytes)j, \"total\": %(progress.total_bytes)j, \"estimate\": %(progress.total_bytes_estimate)j, \"speed\": %(progress.speed)j, \"vcodec\": %(info.vcodec)j}",
        "--output-na-placeholder", "null",
        "-f",
        &selection,
    ]);
    // In development yt-dlp can find FFmpeg and FFprobe on PATH.
    if !cfg!(debug_assertions) {
        downloader
            .arg("--ffmpeg-location")
            .arg(tool("ffmpeg", &app));
    }
    downloader
        .arg("-o")
        .arg(&output)
        .arg(&url)
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    let mut child = match state.tools.spawn(downloader) {
        Ok(child) => child,
        Err(_) if state.tools.is_closing() => return,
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
    let stderr = child.take_stderr().map(|mut stderr| {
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
    let stdout = child.take_stdout();
    if let Some(mut stdout) = stdout {
        let app_progress = app.clone();
        let state_progress = state.clone();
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
                        if !overflow && line.starts_with(b"[Merger]") {
                            set_state(
                                id,
                                JobState::Processing,
                                &app_progress,
                                &state_progress,
                                None,
                                None,
                            )
                            .await;
                        }
                        if !overflow && last_emit.elapsed() >= std::time::Duration::from_millis(250)
                        {
                            if let Ok(text) = std::str::from_utf8(&line) {
                                if let Some(progress) = media_details::parse_progress(text) {
                                    state_progress
                                        .transfers
                                        .lock()
                                        .await
                                        .insert(id.to_string(), progress.clone());
                                    let mut event =
                                        serde_json::to_value(progress).unwrap_or_default();
                                    event["id"] = serde_json::json!(id);
                                    let _ = app_progress.emit("job-progress", event);
                                    last_emit = tokio::time::Instant::now();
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
            child.kill().await;
            staging::remove(&destination, id).await;
            set_state(id, JobState::Canceled, &app, &state, None, None).await;
            return;
        }
    };
    // Tools were stopped by application exit, not by a download problem.
    if state.tools.is_closing() && !matches!(status, Ok(ref exit) if exit.success()) {
        return;
    }
    state.processes.lock().await.remove(&id);
    let current = sqlx::query_scalar::<_, String>("SELECT state FROM jobs WHERE id=?")
        .bind(id.to_string())
        .fetch_optional(&state.db)
        .await;
    if matches!(current, Ok(Some(ref v)) if v == "canceled") {
        return;
    }
    if !status.is_ok_and(|s| s.success()) {
        // Keep partial downloads for a retry, but not inputs that failed to merge:
        // resuming those would repeat the same failure.
        if matches!(current, Ok(Some(ref v)) if v == "processing") {
            staging::remove(&destination, id).await;
        }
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
        staging::remove(&destination, id).await;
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
        tool_command("ffprobe", &app)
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
        if state.tools.is_closing() {
            return;
        }
        // yt-dlp would skip an existing finished file and fail here again.
        staging::remove(&destination, id).await;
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
            set_state(
                id,
                JobState::Completed,
                &app,
                &state,
                Some(final_path.to_string_lossy().into_owned()),
                None,
            )
            .await;
            staging::remove(&destination, id).await;
            fill_file_details(&state, &app, &id.to_string(), &final_path, false).await;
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
    cancel(uid, &app, &state).await
}

async fn cancel<R: Runtime>(
    id: Uuid,
    app: &tauri::AppHandle<R>,
    state: &AppState,
) -> Result<(), String> {
    let mut processes = state.processes.lock().await;
    if let Some(cancel) = processes.remove(&id) {
        // The download task stops its tools, removes partial files, then reports.
        let _ = cancel.send(());
        return Ok(());
    }
    if !set_state(id, JobState::Canceled, app, state, None, None).await {
        return Err("This job cannot be canceled in its current state".into());
    }
    // A queued retry can still own files from its previous attempt.
    remove_staging(id, state).await;
    Ok(())
}

async fn remove_staging(id: Uuid, state: &AppState) {
    if let Ok(Some(Some(destination))) =
        sqlx::query_scalar::<_, Option<String>>("SELECT destination FROM jobs WHERE id=?")
            .bind(id.to_string())
            .fetch_optional(&state.db)
            .await
    {
        staging::remove(Path::new(&destination), id).await;
    }
}

#[tauri::command]
async fn remove_history(
    id: String,
    app: tauri::AppHandle,
    state: State<'_, Arc<AppState>>,
) -> Result<(), String> {
    let uid = Uuid::parse_str(&id).map_err(|_| "Invalid job ID")?;
    remove_record(uid, &app, &state).await
}

async fn remove_record<R: Runtime>(
    id: Uuid,
    app: &tauri::AppHandle<R>,
    state: &AppState,
) -> Result<(), String> {
    let _cleanup = state.processes.lock().await;
    let destination = sqlx::query_scalar::<_, Option<String>>(
        "DELETE FROM jobs WHERE id=? AND state IN ('completed','failed','canceled','interrupted') RETURNING destination",
    )
    .bind(id.to_string())
    .fetch_optional(&state.db)
    .await
    .map_err(|e| e.to_string())?
    .ok_or("Only finished or interrupted jobs can be removed from history")?;
    if let Some(destination) = destination {
        staging::remove(Path::new(&destination), id).await;
    }
    let _ = app.emit("job-state-changed", id.to_string());
    Ok(())
}

/// Removes partial files that no failed, interrupted or queued job can still use.
async fn sweep_staging(db: &sqlx::SqlitePool) -> Result<(), sqlx::Error> {
    let destinations = sqlx::query_scalar::<_, String>(
        "SELECT destination FROM jobs WHERE destination IS NOT NULL UNION SELECT destination FROM preferences",
    )
    .fetch_all(db)
    .await?;
    let resumable = sqlx::query_as::<_, (String, i64)>(
        "SELECT id,attempt FROM jobs WHERE state NOT IN ('completed','canceled')",
    )
    .fetch_all(db)
    .await?;
    let destinations: HashSet<_> = destinations.into_iter().map(PathBuf::from).collect();
    let resumable = resumable
        .into_iter()
        .filter_map(|(id, attempt)| Some((Uuid::parse_str(&id).ok()?, attempt)))
        .collect();
    staging::sweep(&destinations, &resumable).await;
    Ok(())
}

/// Closing the window ends the app, so ask first while downloads are running.
fn confirm_close(window: &tauri::Window, api: &tauri::CloseRequestApi) {
    let state = window.state::<Arc<AppState>>().inner().clone();
    if state.running.load(Ordering::SeqCst) == 0 {
        return;
    }
    api.prevent_close();
    if state.close_prompt.swap(true, Ordering::SeqCst) {
        return;
    }
    let app = window.app_handle().clone();
    window
        .dialog()
        .message("Downloads are still running. If you quit now they will stop, and you can retry them next time.")
        .title("Quit StreamVault?")
        .kind(MessageDialogKind::Warning)
        .buttons(MessageDialogButtons::OkCancelCustom(
            "Quit".into(),
            "Keep downloading".into(),
        ))
        .parent(window)
        .show(move |quit| {
            state.close_prompt.store(false, Ordering::SeqCst);
            if quit {
                app.exit(0);
            }
        });
}

pub fn run() {
    tracing_subscriber::fmt::init();
    tauri::Builder::default()
    .plugin(tauri_plugin_dialog::init())
    .plugin(tauri_plugin_opener::init())
    .plugin(tauri_plugin_updater::Builder::new().build())
    .plugin(tauri_plugin_process::init())
    .plugin(tauri_plugin_clipboard_manager::init())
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
          // Before any download starts, so nothing in use can be removed.
          if sweep_staging(&db).await.is_err() { tracing::warn!("Could not check for leftover partial files"); }
          Ok::<_, Box<dyn std::error::Error>>(db)
        })?;
        let state = Arc::new(AppState::new(db.clone(), data));
        app.manage(state.clone());
        let details_state = state.clone();
        let details_app = app.handle().clone();
        tauri::async_runtime::spawn(async move {
            let old = sqlx::query_as::<_, (String, String)>("SELECT id,path FROM jobs WHERE state='completed' AND path IS NOT NULL AND (details_checked=0 OR (channel IS NULL AND details_checked=1))")
                .fetch_all(&details_state.db).await.unwrap_or_default();
            for (id,path) in old { fill_file_details(&details_state, &details_app, &id, Path::new(&path), true).await; }
        });
        let handle = app.handle().clone();
        tauri::async_runtime::spawn(async move {
            let pending = sqlx::query_as::<_, (String, String, String, String)>(
                "SELECT id,url,format_json,destination FROM jobs WHERE state='queued' AND format_json IS NOT NULL AND destination IS NOT NULL ORDER BY created_at"
            ).fetch_all(&db).await.unwrap_or_default();
            for (id, url, format_json, destination) in pending {
                if let (Ok(id), Ok(format)) = (Uuid::parse_str(&id), serde_json::from_str::<MediaFormat>(&format_json)) {
                    let state = state.clone();
                    let handle = handle.clone();
                    tokio::spawn(async move { run_download(id, url, format, PathBuf::from(destination), handle, state).await; });
                }
            }
        });
        Ok(())
    }).on_window_event(|window, event| {
        if let tauri::WindowEvent::CloseRequested { api, .. } = event { confirm_close(window, api); }
    }).invoke_handler(tauri::generate_handler![supports_in_app_updates, engine_status, analyze_media, preview_selection, list_jobs, get_settings, update_quality, analyze_playlist, pick_destination, open_file, reveal_file, enqueue_download, cancel_job, retry_job, remove_history]).build(tauri::generate_context!()).expect("Tauri startup failed")
    .run(|app, event| {
        if let tauri::RunEvent::Exit = event {
            if let Some(state) = app.try_state::<Arc<AppState>>() { state.tools.shut_down(); }
        }
    });
}

#[cfg(test)]
mod tests;
