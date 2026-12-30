# StreamVault

A Rust/Tauri desktop media downloader with a React interface. It remembers download quality, reports live transfer statistics, and organizes saved video/audio by playlist and channel. Paste reads the desktop clipboard, and **Download as** selects Video or Audio only for links and playlists without changing the saved video-quality preference. **Continue** shows what a link will download before anything is added; a video link that also names a playlist asks which one you want.

**Current status:** the Linux development app has passed native download and persistence tests. Local Linux DEB and AppImage packaging also passed. This repository now contains a CI/CD pipeline for native installers on four targets. A configured workflow is not proof of a successful remote build: check the Actions run and its artifacts before distributing an installer. The four-platform Package candidates workflow has passed; the owner has installed Windows, while in-app update acceptance on all platforms remains pending.

## What GitHub does

GitHub does **not convert a Linux executable** into Windows or macOS executables. GitHub Actions starts a separate machine for each platform, checks out the same source commit, compiles Rust for that platform, and packages the result with Tauri.

| System | GitHub runner | Rust target | Installers |
|---|---|---|---|
| Linux x64 | Ubuntu 22.04 | `x86_64-unknown-linux-gnu` | `.deb`, `.AppImage` |
| Windows x64 | Windows Server 2022 | `x86_64-pc-windows-msvc` | NSIS `.exe`, MSI `.msi` |
| Intel Mac | macOS 15 Intel | `x86_64-apple-darwin` | `.dmg` containing the app |
| Apple Silicon Mac | macOS 15 ARM | `aarch64-apple-darwin` | `.dmg` containing the app |

Linux ARM, Windows ARM, Android, and iOS are not part of this pipeline.

```mermaid
flowchart TD
    A[Pull request or push to main] --> B[CI: frontend, database, Rust checks]
    C[Run Package candidates manually] --> P[Repeat CI gates for packaging]
    D[Push version tag] --> E[Check matching version numbers]
    E --> P
    P --> F[Native packaging matrix]
    F --> G[Linux x64]
    F --> H[Windows x64]
    F --> I[Intel Mac]
    F --> J[Apple Silicon Mac]
    G & H & I & J --> K[Installers, dependency sources, SHA-256 checksums]
    K --> L[Actions artifacts]
    K --> M[Tagged run: draft release]
    M --> N[Install and test, then publish manually]
```

## The three workflows

1. **[CI](.github/workflows/ci.yml)** runs on pull requests and on pushes to `main`. It runs Python migration/packaging tests, TypeScript checks, frontend tests/build, then Rust formatting, compilation, Clippy with warnings rejected, and Rust tests on all four OS runners. Lockfiles keep dependency resolution consistent. Rust caches speed up subsequent runs.
2. **[Package candidates](.github/workflows/package.yml)** runs manually, or is called by the release workflow. It waits for the same CI gates, prepares verified media tools, tests them, and runs `tauri build` on each native runner. It uploads four separately named artifacts retained for 14 days. A failed target does not cancel the other targets, but the overall packaging run must succeed before a release draft is created.
3. **[Draft release](.github/workflows/release.yml)** runs when a `v*.*.*` tag is pushed. It checks that the tag matches the versions in `Cargo.toml`, `package.json`, `package-lock.json`, and the Tauri configuration, then calls the packaging workflow. After all targets pass, it attaches the installers to a **draft release**. It never automatically publishes a public release or overwrites assets on an already published release.

The release workflow also has a manual form. Select the existing **tag** in “Use workflow from,” and enter the same tag in its input. Running it from a branch intentionally fails the ref check, so a release cannot accidentally attach the wrong commit's builds.

## Why the installers include extra tools

Users should not need Rust, Node.js, Python, FFmpeg, or yt-dlp installed separately. Each package includes:

- **yt-dlp** for reading sources and downloading media.
- **Node.js** for yt-dlp's JavaScript runtime support. Release builds resolve its bundled absolute path, including paths containing spaces.
- **FFmpeg and FFprobe** for merging media and inspecting/verifying saved files.

[`packaging/sidecars.lock.json`](packaging/sidecars.lock.json) pins versions, official download URLs, and SHA-256 hashes. [`prepare_sidecars.py`](scripts/prepare_sidecars.py) checks hashes before extracting files. It rejects archive path traversal and does not extract links or device entries.

[`build_ffmpeg.sh`](scripts/build_ffmpeg.sh) builds FFmpeg from the pinned source on each runner. This avoids shipping Linux binaries on another OS or relying on a developer's system installation. Its deliberately limited configuration supports local media inspection, stream-copy merging, and the synthetic test fixture. It does not enable optional GPL/nonfree features or FFmpeg network access; yt-dlp handles downloads. General-purpose conversion and sources requiring FFmpeg itself to fetch network streams are outside this candidate configuration.

[`smoke_sidecars.py`](scripts/smoke_sidecars.py) executes the exact staged tools, checks Node's CPU architecture, generates a tiny synthetic video/audio file, serves it locally, downloads it through yt-dlp, compares its bytes, merges it with FFmpeg, and verifies the streams with FFprobe. This is a tool integration test, **not an installer or full desktop GUI acceptance test**.

Tauri requires source filenames such as `ffmpeg-x86_64-pc-windows-msvc.exe`. It installs them beside the app as `ffmpeg.exe`; the Rust app resolves that installed location. The same rule applies to the other sidecars.

## Build and download installers on GitHub

1. Give your GitHub app access to **YM1587/StreamVault**, or authenticate local Git with permission to push repository and workflow changes. Never put an access token in a source file or chat message.
2. Push the committed project and `.github/workflows/` to the repository's default branch.
3. Open **Actions → CI** and inspect the run. A red job contains the exact failing step and log.
4. Open **Actions → Package candidates → Run workflow**, select the branch, and start it.
5. When the run completes, download your platform's **StreamVault-TARGET** artifact from the bottom of the run page and unzip it. These artifacts require repository access; they are not yet a public download page.
6. Check the accompanying `TARGET-SHA256SUMS`. It covers installer files and the dependency source/notice ZIP.
7. Install and launch on the intended OS. Test a download with audio, saved preferences after restart, and opening the saved file before promoting that platform's candidate.

On Windows, the file shown as **Application** with a `.exe` extension is the NSIS setup program. The **Windows Installer Package** with a `.msi` extension is an alternative installer. Use either one; do not install both. The ZIP is the GitHub artifact container or dependency source/notice archive, and `SHA256SUMS` is a checksum list, not an installer. Installed StreamVault launches its bundled command-line media tools without opening console windows.

For a versioned draft (after all source changes are committed and pushed):

```bash
# Use a new tag whose version matches the four files described above.
git tag -a v0.2.0 -m "StreamVault 0.2.0 updater release"
git push origin v0.2.0
```

The tag is a release trigger; do not create it until the intended commit is ready. A rerun can update an existing draft, but cannot silently replace a published release. Draft assets are reviewed under the repository's **Releases** page; press Publish only after acceptance testing.

## Signing and publication

### In-app updates

Version 0.2.0 introduces **Check for updates** in About. It checks the latest **published** GitHub release, shows a newer version, and installs it only when the user clicks **Install**. Version 0.1.0 has no updater and needs one manual installation of 0.2.0. Draft releases and Package candidates artifacts are not offered to users.

The static update index uses the Windows NSIS `.exe`, Linux AppImage, and macOS app archive. Use those installer types for in-app updates. MSI and DEB remain available for manual installation; their upgrade behavior through this static update channel has not been verified. Test upgrades on real machines before telling those users to rely on the in-app button.

Tauri verifies each downloaded update with the public key embedded in the app. The matching private key is stored locally at `.signing/streamvault.key` and excluded from Git. Back it up securely; losing it means existing installations cannot verify future updates. Add the entire private key file as the GitHub repository Actions secret **`TAURI_SIGNING_PRIVATE_KEY`**. This generated key has no password. Do not paste it into Git, an issue, or chat. The public key is already in `src-tauri/tauri.conf.json`. See [Tauri's updater signing guide](https://v2.tauri.app/plugin/updater/#signing-updates).

After setting the secret, push the 0.2.0 code, create and push the `v0.2.0` tag on that commit, and wait for **Draft release** to pass. The workflow attaches signed update bundles and `latest.json` to the draft. Review/install the candidates, then **publish** the release in GitHub. Only published releases are visible at the app's `/releases/latest/download/latest.json` endpoint. Future updates require a version bump in all four package files, a new tag, the same signing key, and publication after testing. Users choose when to install; the app does not install silently.

These first builds are **test candidates**. Windows builds are unsigned; macOS uses ad-hoc signing and is not notarized. Operating-system trust checks can therefore warn about or block downloaded installers. Checksums prove file integrity, not publisher identity.

A trusted public macOS release needs Developer ID signing and Apple notarization. Trusted Windows distribution needs a code-signing setup. This pipeline does not pretend that certificates exist, and currently contains no certificate import/notarization steps. Add those steps and store credentials in GitHub Actions secrets before advertising signed releases. See [Tauri macOS signing](https://v2.tauri.app/distribute/sign/macos/) and [Windows signing](https://v2.tauri.app/distribute/sign/windows/).

Build/test jobs only receive read permission. Only the final draft-release job gets `contents: write`, using GitHub's short-lived `GITHUB_TOKEN`; no personal token is needed inside the workflow. Pull requests cannot publish releases. Repository/organization settings still control whether Actions and write permissions are allowed. GitHub-hosted runner usage counts against your account's Actions allowance.

## Dependency notices and reproducibility

The installers include third-party notices and the pinned dependency manifest. Each target's artifact also includes the exact FFmpeg and yt-dlp source archives, FFmpeg configure/build instructions, tool-version smoke-test results, and Node/yt-dlp/FFmpeg notices. The official standalone yt-dlp executables contain GPLv3+ components; yt-dlp's source license alone does not describe those binaries. Review all bundled notices and upstream source obligations before public redistribution.

StreamVault invokes FFmpeg as a separate process; it does not link FFmpeg libraries into the Rust executable. The selected FFmpeg configuration uses LGPL components. See the [FFmpeg license/source-distribution guidance](https://ffmpeg.org/legal.html) and [yt-dlp licensing](https://github.com/yt-dlp/yt-dlp#licensing).

To update a tool, change its version and verified upstream hash in the manifest, then rebuild all four candidates and repeat the tool and installer tests. Do not switch releases to unverified `latest` URLs. Runner images, system packages, and the stable Rust toolchain can evolve, so this is pinned dependency resolution, not a claim of bit-for-bit reproducible installers.

## Local development

Install [Tauri's platform prerequisites](https://v2.tauri.app/start/prerequisites/), Rust, Node.js, and the development media tools. Then:

```bash
npm ci
npm test
npm run build
cargo test --workspace --locked
python3 -m unittest discover -s tests -v
npm run tauri dev
```

On the Linux workstation, keep build memory bounded:

```bash
systemd-run --user --scope -p MemoryHigh=3G -p MemoryMax=4G npm run tauri dev
```

`.cargo/config.toml` limits local Cargo builds to one job. Debug builds prefer a locally installed `.tools/yt-dlp`; packaged builds use their bundled tools. See [development setup](docs/DEVELOPMENT.md).

To reproduce candidate packaging locally on Linux/macOS, use your native target from the matrix:

```bash
python3 scripts/prepare_sidecars.py x86_64-unknown-linux-gnu
bash scripts/build_ffmpeg.sh x86_64-unknown-linux-gnu
python3 scripts/smoke_sidecars.py x86_64-unknown-linux-gnu
npm run tauri build -- --target x86_64-unknown-linux-gnu --config src-tauri/tauri.linux.conf.json
python3 scripts/verify_artifacts.py x86_64-unknown-linux-gnu target/x86_64-unknown-linux-gnu/release/bundle
```

Windows builds use the documented MSYS2 compiler step in the workflow for FFmpeg and MSVC Rust for the app. The resulting FFmpeg executables are ordinary Windows executables; MSYS2 is not required on users' machines.

Installer output is under **`target/TARGET/release/bundle`**, because this is a Cargo workspace. The final upload directory is `artifacts/TARGET/`. Generated binaries, downloads, sources, and artifacts are ignored by Git.

See [packaging details](docs/PACKAGING.md), [platform status](docs/PLATFORM_SUPPORT.md), [implementation log](docs/IMPLEMENTATION_PLAN.md), and [Tauri's GitHub Actions guide](https://v2.tauri.app/distribute/pipelines/github/).
