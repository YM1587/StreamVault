# Development

## Linux
Install the official Tauri 2 prerequisites for your distribution, including GTK3, WebKitGTK 4.1, AppIndicator, librsvg, patchelf and build tools. On Ubuntu 22.04, the current workstation lacks the GTK3 and WebKitGTK 4.1 development pkg-config files. Then run `npm ci`, `cargo test --workspace --locked`, and `npm run tauri dev`. Development also expects yt-dlp, FFmpeg and FFprobe on PATH.

## Windows
Install Rust stable with MSVC targets, Node.js and Visual Studio C++ Build Tools. WebView2 is required by Tauri. Run `npm ci`, then `npm run tauri dev` in PowerShell. Development media tools are currently resolved from PATH.

## macOS
Install Xcode Command Line Tools, Rust stable and Node.js. Run `npm ci`, then `npm run tauri dev`. Development media tools are currently resolved from PATH.

Production packaging is blocked until each target has checksum verified bundled tools. Ordinary users must never be asked to install development dependencies.
