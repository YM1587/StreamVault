# Architecture

React sends narrow Tauri commands. `streamvault-core` holds validation, format and job-state types without Tauri dependencies. Tauri owns process execution, SQLite and native paths. The UI is bundled as static Vite output. Future Axum transport can reuse core types.

Current slice: analysis calls yt-dlp JSON extraction; enqueue writes SQLite before launching; yt-dlp writes to an app-owned staging folder; FFprobe checks for a readable stream; rename publishes output. This is an initial implementation, not a complete safe download manager. It lacks bounded scheduling, progress, cancellation of process trees, retry, file collision reservations and verified sidecars. Release builds must remain blocked until those are addressed.
