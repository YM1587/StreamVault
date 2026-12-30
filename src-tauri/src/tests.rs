//! Drives the real download, cancel, retry and shutdown code with scripted tools.
use super::*;

pub struct FakeTools(pub PathBuf);

#[cfg(unix)]
mod lifecycle {
    use super::*;
    use std::os::unix::fs::PermissionsExt;
    use tauri::test::{mock_builder, mock_context, noop_assets, MockRuntime};

    const VIDEO: &str = r#"echo '{"streams":[{"codec_type":"video","width":640,"height":360},{"codec_type":"audio"}]}'"#;
    // As in the packaged yt-dlp, a second process does the writing.
    const ENDLESS: &str = r#"(while :; do mkdir -p "$dir"; echo data >> "$dir/media.mp4.part"; sleep 0.05; done) & wait"#;

    struct Harness {
        app: tauri::App<MockRuntime>,
        state: Arc<AppState>,
        folder: tempfile::TempDir,
        id: Uuid,
    }

    fn script(folder: &Path, name: &str, body: &str) {
        let find_output = r#"while [ $# -gt 0 ]; do [ "$1" = -o ] && dir=$(dirname "$2"); [ "$1" = --proxy ] && proxy=$2; shift; done"#;
        let path = folder.join("tools").join(name);
        // Replace rather than rewrite: a script that is still running stays intact.
        let _ = std::fs::remove_file(&path);
        std::fs::write(&path, format!("#!/bin/sh\n{find_output}\n{body}\n")).unwrap();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    }

    fn format() -> MediaFormat {
        serde_json::from_value(serde_json::json!({
            "id": "18", "width": 640, "height": 360, "fps": null, "video_codec": "h264",
            "audio_codec": "aac", "container": "mp4", "estimated_bytes": null
        }))
        .unwrap()
    }

    impl Harness {
        async fn new(downloader: &str) -> Self {
            let folder = tempfile::tempdir().unwrap();
            std::fs::create_dir(folder.path().join("tools")).unwrap();
            std::fs::create_dir(folder.path().join("saved")).unwrap();
            script(folder.path(), "yt-dlp", downloader);
            script(folder.path(), "ffprobe", VIDEO);
            let options = sqlx::sqlite::SqliteConnectOptions::new()
                .filename(folder.path().join("test.db"))
                .create_if_missing(true);
            let db = sqlx::SqlitePool::connect_with(options).await.unwrap();
            sqlx::migrate!("../migrations").run(&db).await.unwrap();
            let id = Uuid::new_v4();
            let saved = folder.path().join("saved").to_string_lossy().into_owned();
            sqlx::query(
                "INSERT INTO preferences(id,destination,concurrency,theme) VALUES(1,?,2,'dark')",
            )
            .bind(&saved)
            .execute(&db)
            .await
            .unwrap();
            sqlx::query("INSERT INTO jobs(id,title,url,format_id,state,created_at,destination,format_json) VALUES(?,'Clip','https://example.com/v.mp4','18','queued',datetime('now'),?,?)")
                .bind(id.to_string()).bind(&saved)
                .bind(serde_json::to_string(&format()).unwrap())
                .execute(&db).await.unwrap();
            let state = Arc::new(AppState::new(db, folder.path().into()));
            let app = mock_builder().build(mock_context(noop_assets())).unwrap();
            app.manage(FakeTools(folder.path().join("tools")));
            Self {
                app,
                state,
                folder,
                id,
            }
        }

        fn saved(&self) -> PathBuf {
            self.folder.path().join("saved")
        }

        fn staging(&self) -> PathBuf {
            staging::directory(&self.saved(), self.id)
        }

        fn start(&self) -> tokio::task::JoinHandle<()> {
            self.start_with(format())
        }

        fn start_with(&self, format: MediaFormat) -> tokio::task::JoinHandle<()> {
            tokio::spawn(run_download(
                self.id,
                "https://example.com/v.mp4".into(),
                format,
                self.saved(),
                self.app.handle().clone(),
                self.state.clone(),
            ))
        }

        async fn cancel(&self) -> Result<(), String> {
            cancel(self.id, self.app.handle(), &self.state).await
        }

        async fn retry(&self) {
            retry(
                self.id.to_string(),
                self.app.handle().clone(),
                self.state.clone(),
            )
            .await
            .unwrap();
        }

        async fn job_state(&self) -> String {
            sqlx::query_scalar("SELECT state FROM jobs WHERE id=?")
                .bind(self.id.to_string())
                .fetch_one(&self.state.db)
                .await
                .unwrap()
        }

        async fn wait_for_state(&self, expected: &str) {
            for _ in 0..200 {
                if self.job_state().await == expected {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("expected {expected}, found {}", self.job_state().await);
        }

        async fn wait_for_partial_file(&self) {
            for _ in 0..200 {
                if self.staging().join("media.mp4.part").exists() {
                    return;
                }
                tokio::time::sleep(Duration::from_millis(50)).await;
            }
            panic!("the download never started");
        }
    }

    #[tokio::test]
    async fn cancel_stops_every_process_and_removes_partial_files() {
        let test = Harness::new(ENDLESS).await;
        let task = test.start();
        test.wait_for_partial_file().await;
        test.cancel().await.unwrap();
        task.await.unwrap();
        assert_eq!(test.job_state().await, "canceled");
        // A surviving helper would recreate the folder.
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert!(!test.staging().exists());
        assert_eq!(test.state.running.load(Ordering::SeqCst), 0);
    }

    #[tokio::test]
    async fn retry_resumes_the_partial_file_and_cleans_up_after_success() {
        let test = Harness::new(r#"echo half > "$dir/media.mp4.part"; exit 1"#).await;
        test.start().await.unwrap();
        assert_eq!(test.job_state().await, "failed");
        assert!(test.staging().join("media.mp4.part").exists());
        script(
            test.folder.path(),
            "yt-dlp",
            r#"mv "$dir/media.mp4.part" "$dir/media.mp4" || exit 1; echo rest >> "$dir/media.mp4""#,
        );
        test.retry().await;
        test.wait_for_state("completed").await;
        let path: String = sqlx::query_scalar("SELECT path FROM jobs")
            .fetch_one(&test.state.db)
            .await
            .unwrap();
        assert_eq!(std::fs::read_to_string(path).unwrap(), "half\nrest\n");
        for _ in 0..100 {
            if !test.staging().exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
        panic!("partial files were left behind");
    }

    #[tokio::test]
    async fn downloads_go_through_the_gateway_and_explain_a_private_redirect() {
        // As yt-dlp does after a redirect, ask the proxy for the next address.
        let test = Harness::new(
            r#"curl -s --noproxy "" --proxy "$proxy" http://192.168.1.1/secret; echo "ERROR: HTTP Error 403: Forbidden" >&2; exit 1"#,
        )
        .await;
        test.start().await.unwrap();
        assert_eq!(test.job_state().await, "failed");
        let error: String = sqlx::query_scalar("SELECT error FROM jobs")
            .fetch_one(&test.state.db)
            .await
            .unwrap();
        assert_eq!(error, failure::PRIVATE_ADDRESS);
    }

    #[tokio::test]
    async fn a_file_that_fails_verification_is_downloaded_again() {
        let test = Harness::new(r#"echo bad > "$dir/media.mp4""#).await;
        script(test.folder.path(), "ffprobe", "exit 1");
        test.start().await.unwrap();
        assert_eq!(test.job_state().await, "failed");
        assert!(!test.staging().exists());
    }

    #[tokio::test]
    async fn shutdown_stops_tools_and_keeps_the_job_resumable() {
        let test = Harness::new(ENDLESS).await;
        let task = test.start();
        test.wait_for_partial_file().await;
        test.state.tools.shut_down();
        task.await.unwrap();
        // Startup turns this into "interrupted", which can be retried.
        assert_eq!(test.job_state().await, "downloading");
        let partial = test.staging().join("media.mp4.part");
        let size = std::fs::metadata(&partial).unwrap().len();
        tokio::time::sleep(Duration::from_millis(400)).await;
        assert_eq!(std::fs::metadata(&partial).unwrap().len(), size);
        sweep_staging(&test.state.db).await.unwrap();
        assert!(partial.exists());
    }

    #[tokio::test]
    async fn canceling_a_queued_retry_or_removing_a_record_deletes_partial_files() {
        let test = Harness::new("exit 1").await;
        let partial = test.staging().join("media.mp4.part");
        staging::create(&test.saved(), test.id).await.unwrap();
        std::fs::write(&partial, "half").unwrap();
        test.cancel().await.unwrap();
        assert!(!test.staging().exists());

        sqlx::query("UPDATE jobs SET state='failed'")
            .execute(&test.state.db)
            .await
            .unwrap();
        staging::create(&test.saved(), test.id).await.unwrap();
        std::fs::write(&partial, "half").unwrap();
        remove_record(test.id, test.app.handle(), &test.state)
            .await
            .unwrap();
        assert!(!test.staging().exists());
        assert!(remove_record(test.id, test.app.handle(), &test.state)
            .await
            .is_err());
    }

    async fn saved_path(test: &Harness) -> PathBuf {
        let path: Option<String> = sqlx::query_scalar("SELECT path FROM jobs")
            .fetch_one(&test.state.db)
            .await
            .unwrap();
        path.expect("the download was not saved").into()
    }

    #[tokio::test]
    async fn every_media_type_a_website_offers_is_kept() {
        for extension in ["avi", "mov", "ogv", "MP4"] {
            let test = Harness::new(&format!(r#"echo data > "$dir/media.{extension}""#)).await;
            test.start().await.unwrap();
            assert_eq!(test.job_state().await, "completed", "{extension}");
            assert!(saved_path(&test).await.is_file());
        }
        let page = Harness::new(r#"echo page > "$dir/media.html""#).await;
        page.start().await.unwrap();
        assert_eq!(page.job_state().await, "failed");
    }
    #[tokio::test]
    async fn a_silent_video_of_unknown_size_is_kept() {
        const PICTURE: &str =
            r#"echo '{"streams":[{"codec_type":"video","width":640,"height":360}]}'"#;
        for (codec, expected) in [(None, "completed"), (Some("none"), "failed")] {
            let test = Harness::new(r#"echo data > "$dir/media.mp4""#).await;
            script(test.folder.path(), "ffprobe", PICTURE);
            let mut unknown = format();
            unknown.width = None;
            unknown.height = None;
            unknown.video_codec = codec.map(str::to_owned);
            test.start_with(unknown).await.unwrap();
            assert_eq!(test.job_state().await, expected);
        }
    }
}
