# Platform status

CI is configured for four native targets. Configuration does not establish support; remote build and installer acceptance evidence are recorded separately.

| Target | Development evidence | CI/installers | Signing |
|---|---|---|---|
| Linux x64 (Ubuntu 22.04 workstation) | Native download, metadata, progress and persistence verified | Candidate pipeline prepared; see run evidence | No publisher signing configured |
| Windows x64 | Not tested locally | Candidate pipeline prepared; native run pending | Unsigned |
| macOS Intel | Not tested locally | Candidate pipeline prepared; native run pending | Ad-hoc; not notarized |
| macOS Apple Silicon | Not tested locally | Candidate pipeline prepared; native run pending | Ad-hoc; not notarized |

No Windows ARM64 or Linux ARM64 builds are configured. Minimum supported OS versions and broad installer support remain subject to native testing of Tauri and bundled dependencies. See the [README](../README.md) for the exact runners, outputs, and release procedure.
