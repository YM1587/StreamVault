# Cross-platform testing

The CI matrix names were checked against [GitHub's runner list](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job) on 2026-12-01. The current workflow only runs Rust core tests on each OS. It does not build installers or launch the desktop app. Those tests remain required before claiming platform support.

For each target, collect: native compilation log, installer hash, architecture inspection, clean install and launch evidence, bundled dependency versions, controlled fixture download with FFprobe stream and resolution report, settings/history restart evidence, upgrade and uninstall checks. Record any skipped step as Not tested.

The local fixture command is `python3 tests/media_fixture.py`. It generates synthetic video and audio, serves the clip over loopback HTTP when sockets are permitted, downloads it with yt-dlp, and verifies audio plus native 3840×2160 video with FFprobe. In this sandbox, socket creation was denied; the script exercised its local-file fallback. This result verifies the installed command-line tools, not the Tauri application, HTTP path, installer or any other operating system.
