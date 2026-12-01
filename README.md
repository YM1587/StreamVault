# StreamVault

StreamVault is a local-first desktop media download manager in active development. This repository currently contains an **incomplete development build**, not a distributable release.

The codebase uses React, TypeScript, Vite, Tauri 2, Rust, SQLx and SQLite. It analyzes authorized media with yt-dlp and stages downloads before FFprobe verification. The core workflow has not yet been runtime verified.

See [implementation plan](docs/IMPLEMENTATION_PLAN.md), [platform status](docs/PLATFORM_SUPPORT.md), [architecture](docs/ARCHITECTURE.md) and [setup](docs/DEVELOPMENT.md).

Commands: `npm ci`; `npm run build`; `cargo fmt --all -- --check`; `cargo test --workspace --locked`; `npm run tauri dev` after native prerequisites are installed. Native bundles: `npm run tauri build`, currently blocked pending verified media sidecars.

The original design and PRD DOCX remain unchanged in the repository.
