# Packaging

The [README](../README.md) explains the CI/CD pipeline, how to run it, artifact locations, release tags, and signing limitations.

## Implementation map

| File | Responsibility |
|---|---|
| `.github/workflows/ci.yml` | Frontend/database checks and native Rust quality gates |
| `.github/workflows/package.yml` | Four native builds, tool smoke tests, installer uploads |
| `.github/workflows/release.yml` | Version/ref validation and draft prerelease creation |
| `packaging/sidecars.lock.json` | Pinned upstream versions, URLs and SHA-256 hashes |
| `scripts/prepare_sidecars.py` | Verified downloads, safe extraction, sidecar names, licenses |
| `scripts/build_ffmpeg.sh` | Native limited LGPL FFmpeg/FFprobe compilation |
| `scripts/smoke_sidecars.py` | Tool versions, native Node architecture, synthetic download/merge/probe |
| `scripts/verify_artifacts.py` | Installer collection, dependency sources/evidence, checksums |
| `scripts/check_release_version.py` | Tag and package-version consistency |
| `scripts/create_update_manifest.py` | Signed updater index for published releases |
| `src-tauri/build.rs` | Development-only exclusion of generated release resources and sidecars |
| `src-tauri/src/lib.rs` | Installed sidecar resolution, including the bundled JavaScript runtime |

## Release evidence

A green source test is not proof of an installer working. Retain the Actions run URL, source commit, downloaded checksums, and each platform's install/launch/media/persistence results. The generated smoke report records tool versions. Release artifacts include matching FFmpeg/yt-dlp source archives, license notices, and build flags.

A macOS `.app` may legitimately contain symbolic links. The collector checks and publishes the DMG installer, not every internal app resource. Linux expects both DEB and AppImage; Windows expects both NSIS EXE and MSI. An empty or missing installer fails packaging.

The draft job waits for every platform. If any matrix job fails, investigate that runner's logs, fix the source, and build a new candidate. Do not label untested platforms as supported. The release job refuses to overwrite a published release.

## Local validation — 2026-12-04

Linux release compilation completed under a 4 GB memory cap with one Cargo job.
Tauri produced both `StreamVault_0.1.0_amd64.deb` (96.48 MiB) and
`StreamVault_0.1.0_amd64.AppImage` (167.10 MiB). The artifact collector created
the dependency archive and checksums under `artifacts/x86_64-unknown-linux-gnu/`.
The exact staged Linux tools passed their HTTP download/remux/probe test.
Frontend build/10 tests, Python 10 tests, Rust 9 tests, and Clippy passed.
The local installers came from the working tree before its CI/CD commit.
Installation and launch acceptance remains pending, including Linux.

## Remaining acceptance work

The updater first ships in 0.2.0. GitHub Actions requires the `TAURI_SIGNING_PRIVATE_KEY`
secret matching the public key in Tauri configuration. A tagged build creates a
draft release with `latest.json` and signed update bundles. The owner publishes
only after installer checks; the app reads GitHub's latest published release.
Existing 0.1.0 installations require one manual 0.2.0 installation. Future
updates should be tested from an older installed version on every platform.

- Run the workflow with access to the actual GitHub repository and inspect all four jobs.
- Verify install/launch and an authorized media download on Windows and both Mac architectures.
- Test upgrade/uninstall behavior and file associations if added later.
- Add certificate import/signing/notarization steps for trusted public distribution.
- Review third-party source and notice coverage for the exact tools being redistributed.

The candidate workflow uses ad-hoc macOS signing and unsigned Windows installers. It does not configure automatic application updates or host a web application.
