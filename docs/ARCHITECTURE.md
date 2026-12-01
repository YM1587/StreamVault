# Architecture

React sends narrow Tauri commands. `streamvault-core` holds validation, format and job-state types without Tauri dependencies. Tauri owns process execution, SQLite and native paths. The UI is bundled as static Vite output. Future Axum transport can reuse core types.

Current slice: analysis calls yt-dlp JSON extraction; enqueue writes SQLite before launching; a two-slot worker writes to an app-owned staging folder and emits byte progress; FFprobe checks audio and selected video dimensions; a hard link publishes output without replacing an existing file. Guarded state updates prevent late completion after cancellation. This is an initial implementation, not a complete safe download manager. It still lacks cancellation of process trees, retry, atomic database and file reconciliation, and verified sidecars. Release builds must remain blocked until those are addressed.

Tauri's `externalBin` configuration now declares yt-dlp, FFmpeg and FFprobe using [its target-suffixed sidecar convention](https://v2.tauri.app/develop/sidecar/). Runtime resolution uses PATH only for debug builds and an executable-adjacent bundled path for release builds. The exact packaged paths still need native verification. The package workflow fails when sidecars are absent.
