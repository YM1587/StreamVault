# Implementation plan — 2026-12-02

Status: **incomplete development build**. No platform or release is verified.

## Evidence and decisions
- Source PRD is `StreamVault_PRD.docx`; the requested Markdown copy was absent. Keep the DOCX authoritative until the owner supplies a Markdown revision.
- UI reference is a nested packed HTML design board. Its interactive page uses simulated data. The React shell follows its dark charcoal, mint accent, compact sidebar, overview and download-card hierarchy.
- Master prompt overrides PRD's Windows-first and deferred macOS/Linux wording. All four mandatory targets are release gates.
- Workstation: Ubuntu 22.04.5 x86_64, Rust 1.97.1, Node 24.18.0, npm 11.16.0, yt-dlp 2026.06.09, FFmpeg/FFprobe present. GTK3 and WebKitGTK 4.1 pkg-config files absent; native Linux Tauri launch/build blocked pending system packages.

## Milestones
- [x] Inspect supplied repository, DOCX and packed HTML.
- [x] Establish Cargo workspace, React shell, Tauri configuration, typed IPC, initial CI.
- [x] Add URL validation, format model, job state model and SQLite schema.
- [~] Replace simulated overview with actual analysis and job creation. Download execution exists but needs runtime verification and hardening.
- [ ] Lock dependencies and pass local checks; package minimal shell on four native runners. npm registry access is unavailable and `@tauri-apps/api` is not cached, so `package-lock.json` could not be generated. The unnecessary `dirs` dependency was removed; Cargo's offline registry still lacks `tauri`, so `Cargo.lock` and Rust tests remain blocked.
- [ ] Add trusted, checksum verified sidecars for every target and license notices.
- [ ] Implement bounded queue, progress parser/events, cancellation trees, retry, settings and folder picker.
- [ ] Add synthetic media fixtures and native resolution verification.
- [ ] Implement comprehensive diagnostics, updater, signing, installer smoke tests and release gates.
- [ ] Complete advanced PRD features and accessibility validation.

2026-12-01 continuation: added a bounded two-slot worker, backend byte-progress events, no-overwrite publication, and CI package/release preflight definitions. These remain uncompiled and untested because DNS resolution for crates.io and npm registry failed. The package workflow deliberately fails until lockfiles and verified sidecars exist. It does not establish release readiness.

Tracking rule: each implementation file is staged and committed separately with a plain past-tense message. The supplied DOCX and HTML references remain untracked and untouched. Download verification now checks audio presence and selected video dimensions with FFprobe; runtime behavior is still untested.

Further implementation: native folder selection now persists the default destination; each job stores its own destination and format snapshot. Completed files can be opened or revealed by job ID. Failed, canceled, and interrupted jobs can be retried with a new attempt; queued jobs are scheduled again at startup. Diagnostics now query SQLite and report the actual source revision when available.

Verification performed: `cargo metadata --no-deps --format-version 1`, `cargo fmt --all -- --check`, JSON parsing of the Tauri configuration, and `python3 -m unittest discover -s tests -v` passed. Cargo and npm package resolution still fail because this environment cannot resolve their registries. Native Tauri compilation remains blocked by missing GTK and WebKitGTK development packages. No platform runtime acceptance or installer exists yet.

Synthetic media check: `python3 tests/media_fixture.py` generated a short 3840×2160 clip with audio, downloaded it with yt-dlp, and verified two streams plus native dimensions with FFprobe. The sandbox denied local socket creation, so this execution used the script's local-file fallback. The controlled HTTP branch remains untested here. The desktop analysis command now limits captured metadata to eight megabytes and thirty seconds; progress parsing caps line length and emits at most four times per second. These Rust paths remain uncompiled in this environment.

The package matrix now selects native installer formats per operating system and installs documented Linux build prerequisites on the Linux runner. Package jobs still fail their missing-lockfile and missing-sidecar preflight. The frontend now uses the reference's charcoal and emerald tokens, local Inter and Instrument Serif font subsets, and a persisted dark/light preference. Font notices are bundled. Visual and webview checks on Windows, macOS and Linux remain outstanding.

Latest source work: staging uses a fixed file template, final filenames use sanitized titles and job identifiers, output validation rejects empty or symlinked media, and FFprobe has a timeout. History removal deletes records only. A package verification script requires expected installer formats and creates SHA-256 checksums; its logic passed against disposable sample files, not actual installers. The frontend now routes commands and events through a Zod-validated client, with contract tests written but unrun due unavailable npm dependencies.

Fixture testing now has an explicit debug-only loopback policy, enabled by `STREAMVAULT_ALLOW_LOCAL_FIXTURE=1`; release builds retain the private-address rejection. The fixture script can keep its local server running for a desktop acceptance test. The analysis cache is capped by age, entry count, and format count. The desktop fixture path, Rust tests and live HTTP branch still await a native build environment that permits dependency resolution and local sockets.

The format model now carries optional source HDR and bitrate information. The Rust selector recommends a format using native resolution, HDR, frame rate and bitrate; React uses the returned format identifier and labels estimated bitrate. Existing saved format JSON remains readable because the new Rust fields default to absent. This path has unit and frontend contract tests written, but neither suite has run because registries are unreachable.

2026-12-02 continuation: default downloads now use Tauri's native path resolver, and release media tools resolve through Tauri's packaged sidecar API. The download selector falls back to genuine video-only media when no companion audio exists. Finalization requires one finished media artifact rather than using the first staging entry; FFprobe accepts video-only output while checking its selected native dimensions. Formatting and the two available Python tests passed. These Rust changes still need compilation and runtime tests once Tauri dependencies and desktop system libraries are available.

CI now requires a native workspace check, Clippy and workspace tests on the Windows, Linux and two macOS runners; the Linux job installs the documented desktop development libraries. The workflow YAML parses, but the workflow has not run. Its gates remain blocked until the missing dependency lockfiles are generated and committed.

Further media hardening: extractor format identifiers now reject selector operators and option-like values, while formats marked as DRM protected are excluded. Persisted format identifiers are checked again before execution. Interrupted retries reuse their prior staging directory and request yt-dlp continuation; failed and canceled retries start a new attempt. Completed staging directories are removed. The SQLite transition test passed, but actual process resumption, sidecar behavior and cross-platform runtime cleanup remain unverified.

Media analysis now carries whether a size came from yt-dlp's reported `filesize` or approximate `filesize_approx` field. The format picker labels those sources separately and does not call either value an independently verified output size. A client contract test covers the new field, but frontend tests remain unrun because npm packages are unavailable.

2026-12-02 continuation: the cancel command now covers the short handoff between the queued state and subprocess registration, and the worker checks the persisted state before starting yt-dlp. The frontend displays cancellation and health-check errors. The synthetic fixture check passed for both video with audio and video-only output at native 3840×2160 resolution using the local-file fallback; the sandbox still blocks its HTTP branch. Desktop cancellation timing and native platform behavior remain untested.

Output publication now tries a no-overwrite hard link, then streams into a newly created destination file when the filesystem does not support hard links. The fallback checks copied length, syncs the file and removes it on a detected copy failure. It has not been compiled or runtime-tested because Cargo cannot resolve Tauri here. A crash during fallback copying may leave an incomplete destination file; recovery and cleanup for that case remain outstanding.

Staging now creates only its immediate directories and rejects symlinked or non-directory staging paths. This avoids recursive recreation of a removed destination during the normal check-to-create window. Cross-platform filesystem behavior and adversarial race handling still need native tests.

Queued and retried jobs now revalidate their saved source URL immediately before process execution, using the same release restriction on private addresses as initial analysis. The debug-only loopback fixture exception still requires its explicit environment flag. DNS changes and network redirects remain a separate unresolved source-access risk.
