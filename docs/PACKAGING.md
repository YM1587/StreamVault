# Packaging status and procedure

No installer has been produced or verified. The package workflow is a guarded candidate build, not a release workflow.

Tauri expects `yt-dlp`, `ffmpeg`, and `ffprobe` under `src-tauri/binaries/`, each named with the Rust target triple and `.exe` on Windows. See the [Tauri sidecar specification](https://v2.tauri.app/develop/sidecar/). The source repository does not contain these generated executables. The build must acquire approved target artifacts, verify their version, architecture, checksum and redistribution terms, then place them there before invoking Tauri. That preparation script and dependency manifest are outstanding; the workflow fails early when sidecars are absent.

The native build command is `npm run tauri build -- --target TARGET --config src-tauri/tauri.PLATFORM.conf.json` after `npm ci`, Cargo lockfile resolution and platform prerequisites. Platform overlays request NSIS and MSI on Windows, an app bundle and DMG on macOS, and Debian and AppImage on Linux. Linux packaging uses the Ubuntu 22.04 runner as the proposed compatibility baseline; actual runtime compatibility still needs installation tests.

A complete candidate must be checked for executable architecture, bundled media executables, install and launch behavior, authorized fixture download, FFprobe output, settings and history persistence, upgrades, and uninstall safety. Save artifact hashes and exact runner/tool versions. Do not publish any candidate as a supported release until the platform matrix passes.
