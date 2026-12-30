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

## 2026-12-03 session checkpoint

This checkpoint supersedes earlier statements about unavailable dependencies and
unverified Linux development builds where the evidence below applies. Changes
remain in the working tree, including new untracked implementation files; they
have not yet been recorded as Git commits. Supplied design references remain
untouched. A working-tree record is not a committed backup.

Implemented and checked:

- Limited Cargo builds to one job; development builds have been run in a user
  systemd scope with MemoryHigh=3G and MemoryMax=4G after the earlier memory-pressure
  hang. This reduces build pressure, not a guarantee against every freeze.
- Expanded the frontend toward the supplied HTML layout. Unsupported screens have
  visual layouts and disabled actions, as the user requested.
- Fixed development FFmpeg discovery and media-tool version checks.
- Verified a synthetic high-resolution media workflow on Linux, including download,
  library persistence after restart, and Open dispatch. Release packaging remains
  unverified.
- Bounded download stderr capture now reports HTTP rejection codes safely.
- Fixed short-video analysis failing the 8 MB metadata cap: request only consumed
  fields instead of full extractor JSON. The supplied 140-second video previously
  returned 11.27 MB, mostly caption metadata. Compact metadata passed with both the
  previous and updated engines.
- Installed checksum-verified yt-dlp 2026.11.23 standalone Linux binary locally at
  `.tools/yt-dlp` (ignored by Git). Debug builds prefer it over PATH. Enabled Node
  for analysis and downloads. A complete 1920x1080 H.264/Opus download was verified
  with FFprobe; the user subsequently confirmed downloads work well in the app.
- Styled native format selectors explicitly for readable theme colors and arrows.
  Build passed; desktop visual acceptance is still pending.
- Removed the OS/version marker from the top bar. Footer and About information
  remain available.
- Made the light-mode main background transparent, removed glass blur in light
  mode, and retained readable surfaces behind text and controls. User visual review
  remains pending; this reveals in-app artwork, not the desktop behind the window.
- Completed download rows and recent activity no longer show progress bars,
  percentages, or transfer sizes. Completed status and file actions remain.
  Removed empty Quality, Speed, and ETA table columns. Active items retain progress.
- Latest frontend build and both existing client contract tests passed. These tests
  do not constitute visual acceptance of the new styling.

Discussed, not implemented or approved as the next change:

- Simplify quality selection to available resolutions plus Best available, with
  Audio only separate and technical formats under Advanced. The user requested an
  explanation before deciding; the current format picker is unchanged.
- Move full file paths into expandable details.
- Remove duplicate Engine available indicators.
- Keep saved quality and size in file details rather than the completed row.
- Expose Open and Show in folder directly on completed download rows.

Explanation given: ETA means estimated time of arrival, used here for remaining
download time. Many extractor formats represent the same resolution with different
codecs, frame rates, audio tracks, or delivery variants, not distinct quality levels.

### Simplified download flow — user-approved follow-up

The user requested a workflow inspired by 4K Video Downloader's remembered
preferences. This supersedes the pending quality-menu decision and light-mode
experiment above.

Implemented:

- Default quality is Best available. A compact selector offers resolution caps and
  Audio only; changing it writes to SQLite and applies to subsequent videos and
  playlist items. A migration preserves existing destination/concurrency settings.
- Quality selection happens in the backend per source, not by reusing a previous
  video's format ID. It chooses the best native resolution at or below the cap,
  falling back to the lowest offered if none qualifies. Direct streams without
  dimensions remain downloadable, and storyboard images are excluded.
- Paste a link and click Download. Analysis and enqueueing happen automatically.
  Removed the separate Analyze step, technical format picker, preset placeholders,
  authorization checkbox, and backend confirmation boolean.
- Removed light-mode UI, theme switching, and the top search/command palette.
  Simplified Overview to a link field, remembered quality/folder, and recent items.
  Settings now exposes the working quality and destination preferences. Removed
  duplicate engine indicators and footer OS/version labels.
- Playlists now use real flat extraction and sequential analysis/enqueueing with
  the saved quality. Both the Playlists page and playlist links pasted on Overview
  use this flow. Individual failures are listed, and Stop adding prevents further
  enqueueing without canceling already queued jobs.

Validation:

- Frontend build, four frontend tests, seven Rust core tests, and three SQLite
  migration tests passed. Batch tests cover continuing after an unavailable item
  and stopping after analysis without enqueueing the pending item.
- An isolated Linux desktop test completed a one-click synthetic 3840x2160 download
  with audio, compared output bytes to the source, and verified library persistence.
  It changed quality to 1080p through the UI, restarted the app, and verified the
  preference was restored. This caught and fixed the unknown-resolution fallback.
- Verified playlist extraction against the public single-video playlist in yt-dlp's
  test suite. Corrected the print stage to `playlist:` after the first probe returned
  an empty per-video projection. A full real playlist download through the desktop
  has not yet been verified; the user did not have a playlist link available.

Current playlist limits: 500 entries, bounded 8 MB output, 60-second extraction
deadline. Keep the app open while items are being added: only enqueued jobs persist
across shutdown; the unprocessed remainder of a batch is not yet persisted.
Implementation changes are still uncommitted in the working tree.

### Git checkpoint requested

The user requested committing this work. The implementation, tests, lockfiles,
required UI assets, and documentation are included in the checkpoint, following
the existing separate-commit-per-file convention. Generated Tauri schemas and the
local `.tools/` download engine are ignored. Supplied HTML, PDF, and DOCX design
references remain untracked and untouched. Earlier uncommitted notes describe the
state before this checkpoint. No remote push was requested.

### Downloads and library consolidation — subsequent user request

Implemented after the earlier Git checkpoint; the user subsequently requested
staging and committing these follow-up changes using the same per-file convention:

- Removed Queue and History from navigation. Downloads owns transfer states;
  Media Library includes completed and active media. Diagnostics and About now
  live inside Settings.
- Active transfers show downloaded bytes, total or estimated total, bytes/second,
  and percentage. Unknown totals do not produce a fabricated percentage. Video
  and audio transfers are labeled separately; their percentages refer to the
  current stream. Stale speed readings change to Waiting. Merging and verification
  have explicit status labels; completed files have no transfer bar or speed.
- Corrected a real progress integration bug found by the slow-transfer test:
  yt-dlp consumes the first `download:` as the template type. The template now
  includes a second literal prefix that the bounded stdout reader recognizes.
- Added Media Library filters All, Video, Audio, Playlists, and Channels, with
  collection groups that open their saved items. Playlist membership is retained
  when each batch item is enqueued. Channels group by source channel identity.
- Persisted source channel names/IDs, playlist membership, and locally probed file
  details. Rows/cards show final file size/container, video resolution/frame rate,
  or audio bitrate as appropriate. Audio artwork is not classified as video.
- Existing completed files receive local metadata in a background upgrade; their
  saved links are used to recover channel names. Failed channel recovery can retry
  on a later startup. No channel is inferred from the title. Existing records with
  no saved playlist association cannot be retrospectively assigned to a playlist.

Validation: frontend build and 10 frontend tests passed; Rust workspace tests
passed (7 core, 2 metadata/progress); all 4 SQLite migration tests passed. An
isolated Linux desktop run against a deliberately slow local video verified live
size/speed/percentage, byte-identical completed output, persisted 4K file details,
library categories, removal of Queue/History, and saved quality after restart.
Screenshots of that test's active transfer and library were visually reviewed.
The actual existing library recovered Tropical Sounds Radio, Bien, and Manchester
United channel names and measured details for its three saved videos. Full real
playlist downloading remains subject to the previously recorded verification gap.


### 2026-12-04 — Native CI/CD installer pipeline

Replaced placeholder packaging/release steps with reusable CI gates and native
Linux x64, Windows x64, Intel Mac, and Apple Silicon build jobs. Packaging now
fetches checksum-pinned yt-dlp/Node binaries, builds FFmpeg/FFprobe from pinned
source, runs a synthetic download/merge/probe test, includes licenses/source
archives, and uploads installers with SHA-256 checksums. Release tags must match
all package versions; all platforms must pass before a draft prerelease is
created. Published releases cannot be overwritten by the workflow.

Release code explicitly resolves the bundled Node runtime for yt-dlp. Added
native desktop icon formats and kept generated sidecars/resources out of Git.
The README documents each stage, artifacts, tag triggers, permissions, memory
limits, unsigned/ad-hoc-signed candidates, and remaining platform acceptance.

Validation so far: frontend production build and 10 tests passed; 10 Python
migration/packaging tests passed; Rust Clippy passed with warnings rejected.
Checksum-verified Linux tools passed the local HTTP download, byte comparison,
FFmpeg remux, and FFprobe stream/dimension test. That test caught a missing
wrapped_avframe decoder, which was added before the successful rerun.

GitHub publication remains blocked: the connected account is YM1587, but the
app returns repository-not-found for YM1587/StreamVault, and local Git has no
HTTPS credentials. The owner is granting app access. No remote Actions run,
release tag, or public release has been created in this session. Windows and
macOS build/install results are still pending actual runner and device tests.

Final local verification: all 9 Rust tests passed. The memory-limited release
build produced both Linux installers (DEB 96.48 MiB, AppImage 167.10 MiB).
Artifact collection, dependency-source ZIP creation, and SHA-256 generation
succeeded. The collector was corrected to exclude Tauri helper AppImages. Installer installation/launch acceptance remains pending.

### 2026-12-05 — In-app updater

Added manual update checking and user-approved installation in About, with the
Tauri updater/process plugins and public signing key. The private key remains
locally in ignored `.signing/streamvault.key`; the owner must back it up and set
`TAURI_SIGNING_PRIVATE_KEY` in GitHub Actions. Candidate builds now require that
secret and publish signed bundles. Tagged draft releases generate `latest.json`;
only a published release is offered to installed users. First updater-enabled
version is 0.2.0, which existing 0.1.0 users install manually once. Frontend,
Python, Rust tests and Clippy passed locally. A memory-limited Linux release build produced signed 0.2.0 AppImage and DEB
artifacts; the AppImage signature passed artifact collection. Remote signed
builds, publication, and cross-platform in-app update acceptance remain pending.

### 2026-12-05 — Paste and audio controls

The Paste button now uses Tauri's clipboard manager with read-text permission,
so desktop WebViews can read the system clipboard. The composer now places a persistent Video/Audio only selector beside quality
and destination. Its single Download button passes audio quality through the
existing analysis, queue and verification path when Audio only is selected.
Video quality remains a separate saved preference. The URL field wraps above
the controls at narrow window widths.

The link composer now places Paste inside the URL field, with Clear and Download
adjacent to the field in one row. The production frontend build passed.

### 2026-12-07 — Updater signing failure diagnosis

A GitHub Mac package compiled and bundled successfully, then failed to decode
the updater secret (reported invalid input length 205). The local private key is
a single 348-character base64 line and successfully signed the Linux candidate.
The package workflow now validates key length and base64 immediately after
Python setup, before downloading/building tools, and reports only the length.
The owner must replace the GitHub repository secret with the exact private-key
contents; no key material is logged.

### 2026-12-29 — Cancel, shutdown and partial-file cleanup

Cancel and timeouts killed only the parent yt-dlp process; the packaged binary
does its work in a child, which kept downloading. Tools now run as supervised
process trees. Closing the window during downloads asks first, and exit stops all
tools. Partial files use one directory per job, so retry resumes, and are removed
on cancel, success, record removal, and at startup when no job can use them.

Validation on Linux: desktop tests cover cancel, resume, failed verification,
shutdown and cleanup using scripted tools. The packaged yt-dlp stopped completely
when killed through the new code. The Windows job-object module passed Clippy for
the Windows target but has not run on Windows. The close prompt has not been
exercised in a real window.

### 2026-12-29 — Playlist question and download preview

At the user's request, a short preview returns to the simplified flow. It does not
restore the authorization checkbox, format picker, or light mode removed earlier.

- A video link that also carries a playlist now asks "Just this video" or "Whole
  playlist". Previously it added the entire playlist, up to 500 items.
- Single videos show title, channel, length, resolution and size for the current
  quality. Unknown sizes are labeled; combined video and audio sizes are approximate.
- Playlists show their entries with checkboxes; only selected items are added.
- The main action takes focus, so Enter continues at each step. The cover is a
  placeholder: remote thumbnails would need a wider content security policy.

Validation: frontend and Rust tests and Clippy passed. A headless Chrome run against
a fake backend covered the question, preview, partial selection, expired analysis,
canceled reading, and unavailable audio. It caught one Enter press both opening and
answering the question. Real sites and the desktop window have not been exercised.

### 2026-12-29 — Private redirects and clearer errors

- A public link could redirect yt-dlp to a device on the user's own network. All
  yt-dlp traffic now passes through a local gateway that checks every connection.
  See `docs/SECURITY.md` for its rules and limits.
- Failures now say what happened and what to do, for example sign-in required, full
  disk, unsupported link, or blocked website. Failed downloads show the reason in the
  list without expanding the row.
- Database and internal errors are logged instead of shown.

Validation on Linux: Rust and frontend tests and Clippy passed. The packaged yt-dlp ran
through the app's download code against a local server: direct, redirected, segmented
and merged downloads completed; a redirect and a segment list pointing to a second
local address were refused, and that server received no requests. Without the gateway
the same redirect was followed. HTTPS worked against one public page. Not exercised:
real video sites, a real system proxy, the desktop window, Windows and macOS.

### 2026-12-29 — One running copy

Opening StreamVault while it is running now shows the existing window. Previously the
second copy treated the first copy's active downloads as left over from a crash and
marked them interrupted. The check runs before setup reads the database. Development
and installed builds share an identifier, so they also count as the same app.

Validation on Linux: two real copies ran on a hidden display with a temporary profile.
With the old build the active download became interrupted; with the new one the second
copy exited, the download was unchanged, and the app opened again after the first copy
closed. Not exercised: bringing the window to the front, restarting after an update,
Windows and macOS. If Linux has no D-Bus session, the check is skipped.

### 2026-12-30 — Bug fixes from a review of the merged code

- Finished downloads in formats such as AVI and MOV, and silent videos without listed
  dimensions, were deleted after downloading. They are now kept.
- "Remove from list" removed items without asking: Tauri's `window.confirm` answers
  asynchronously and the window had no permission to show it.
- The list refreshes after a refused action, ignores answers that arrive out of order,
  and drops the previous attempt's progress on retry.
- Updates cannot be installed while downloads are running, because installing restarts
  the app. Interrupted downloads appear under Failed. The actions menu closes on an
  outside click or Escape.

Validation on Linux: Rust tests cover the two download fixes. Each interface problem was
reproduced and then checked in headless Chrome against a fake backend. The real confirmation
dialog and a real update have not been exercised.
