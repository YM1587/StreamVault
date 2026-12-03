# Development

Debug builds prefer a project-local `.tools/yt-dlp` executable, falling back to
`yt-dlp` on PATH. This ignored directory is for locally installed, checksum-verified
official binaries, not source control. The Linux workstation was verified with
the standalone `yt-dlp_linux` release 2026.11.23, installed as `.tools/yt-dlp`;
the Python zip executable from that release requires Python 3.11 or newer.
Analysis and downloads enable the Node.js runtime (`--js-runtimes node`), so Node
must be available on PATH. FFmpeg and FFprobe still resolve from PATH in debug
builds. Release packaging must provide a supported JavaScript runtime as well as
the media sidecars before YouTube support can be considered verified.

## Linux
Install the official Tauri 2 prerequisites for your distribution, including GTK3, WebKitGTK 4.1, AppIndicator, librsvg, patchelf and build tools. On Ubuntu 22.04, the current workstation lacks the GTK3 and WebKitGTK 4.1 development pkg-config files. Then run `npm ci`, `cargo test --workspace --locked`, and `npm run tauri dev`. Development also expects yt-dlp, FFmpeg and FFprobe on PATH.

## Windows
Install Rust stable with MSVC targets, Node.js and Visual Studio C++ Build Tools. WebView2 is required by Tauri. Run `npm ci`, then `npm run tauri dev` in PowerShell. Development media tools are currently resolved from PATH.

## macOS
Install Xcode Command Line Tools, Rust stable and Node.js. Run `npm ci`, then `npm run tauri dev`. Development media tools are currently resolved from PATH.

Production packaging is blocked until each target has checksum verified bundled tools. Ordinary users must never be asked to install development dependencies.

## Controlled local fixture

Debug builds reject private media addresses by default. For a controlled test server bound to the literal loopback address, set `STREAMVAULT_ALLOW_LOCAL_FIXTURE=1` before `npm run tauri dev`. This exception accepts only plain HTTP on `127.0.0.1` or `::1` and is absent from release builds. `python3 tests/media_fixture.py` generates and verifies the synthetic high-resolution fixture independently of the app; its HTTP path needs a runner that permits loopback sockets.
Run `python3 tests/media_fixture.py --serve` in a separate terminal to keep the generated clip available. Paste the printed URL into the debug desktop app. Stop the fixture server after testing; its temporary media is then removed.
