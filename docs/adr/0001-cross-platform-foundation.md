# ADR 0001: Shared Rust core and native build matrix

The master prompt requires Windows x64, Linux x64, macOS Intel and macOS ARM64 from the first stable release. This supersedes the DOCX's Windows-first staging. Use a Tauri-independent Rust core, thin desktop integration and one React frontend. Build and verify on native GitHub-hosted runners. A compile result alone cannot establish support.
