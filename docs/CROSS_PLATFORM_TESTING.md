# Cross-platform testing

The CI matrix names were checked against [GitHub's runner list](https://docs.github.com/en/actions/how-tos/write-workflows/choose-where-workflows-run/choose-the-runner-for-a-job) on 2026-12-01. The current workflow only runs Rust core tests on each OS. It does not build installers or launch the desktop app. Those tests remain required before claiming platform support.

For each target, collect: native compilation log, installer hash, architecture inspection, clean install and launch evidence, bundled dependency versions, controlled fixture download with FFprobe stream and resolution report, settings/history restart evidence, upgrade and uninstall checks. Record any skipped step as Not tested.
