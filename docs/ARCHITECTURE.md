# Architecture

React sends narrow Tauri commands. `streamvault-core` holds validation, format and job-state types without Tauri dependencies. Tauri owns process execution, SQLite and native paths. The UI is bundled as static Vite output. Future Axum transport can reuse core types.

`src/services/mediaClient.ts` is the frontend transport boundary. It centralizes command names, validates command responses and progress events with Zod, and exposes typed operations to React. A future web transport can implement the same operations without changing page components. Its contract tests have been written but cannot run until npm dependencies are available.

Current slice: analysis calls yt-dlp JSON extraction; enqueue writes SQLite before launching; a two-slot worker writes to an app-owned staging folder and emits byte progress; FFprobe checks audio and selected video dimensions; a hard link publishes output without replacing an existing file. Guarded state updates prevent late completion after cancellation. This is an initial implementation, not a complete safe download manager. It still lacks atomic database and file reconciliation. Release builds must remain blocked until those are addressed.

`src-tauri/src/process.rs` supervises each tool and its helpers as one process tree. `src-tauri/src/staging.rs` owns partial files, one directory per job: failed and interrupted jobs keep theirs so retry resumes, except when merging or verification failed; cancel, success and record removal delete them, and startup removes leftovers no job can use.

Tauri's `externalBin` configuration now declares yt-dlp, FFmpeg and FFprobe using [its target-suffixed sidecar convention](https://v2.tauri.app/develop/sidecar/). Runtime resolution uses PATH only for debug builds and an executable-adjacent bundled path for release builds. The exact packaged paths still need native verification. The package workflow fails when sidecars are absent.
