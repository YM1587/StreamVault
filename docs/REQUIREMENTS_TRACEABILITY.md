# Requirements traceability

| Requirement | Implementation | Evidence | Status |
|---|---|---|---|
| URL validation | `streamvault-core::validate_url` | Unit test written, execution blocked by uncached crates | Implemented, unverified |
| Metadata and formats | `analyze_media` filters protected formats and unsafe selector identifiers | No desktop runtime test; selector unit test written but unrun | Partial |
| Quality selection | Rust recommendation ranks native resolution, reported HDR, frame rate and bitrate; UI uses its format identifier | Unit tests and frontend contract test written, not run | Partial |
| Authorized download | `enqueue_download`, `run_download` | Standalone synthetic fixture download passed with local-file fallback; desktop path untested | Partial |
| Output verification | FFprobe command checks media streams and selected video dimensions | Standalone synthetic fixture passed; desktop path untested | Partial |
| Queue, progress, retry | Bounded worker, progress event, attempt column and retry command; interrupted attempts reuse staging | SQLite retry and restart tests passed; desktop resume untested | Partial |
| Persistence | SQLx migrations, preferences and queued job restart handling | SQLite restart test passed; Rust runtime untested | Partial |
| Native folder and file actions | Dialog and opener commands, job-specific destination | No native runtime test | Implemented, unverified |
| Diagnostics | Executable versions, SQLite health, source revision | No native runtime test | Partial |
| Sidecars | Planned | None | Not implemented |
| Windows/macOS/Linux installers | Tauri configuration and CI matrix | No native builds | Not verified |
| Secure updater | Planned | None | Not implemented |
| Release automation | Planned | None | Not implemented |
