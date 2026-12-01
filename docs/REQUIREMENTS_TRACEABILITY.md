# Requirements traceability

| Requirement | Implementation | Evidence | Status |
|---|---|---|---|
| URL validation | `streamvault-core::validate_url` | Unit test written, execution blocked by uncached crates | Implemented, unverified |
| Metadata and formats | `analyze_media` Tauri command | No runtime test | Partial |
| Quality selection | Rust recommendation ranks native resolution, reported HDR, frame rate and bitrate; UI uses its format identifier | Unit tests and frontend contract test written, not run | Partial |
| Authorized download | `enqueue_download`, `run_download` | No fixture run | Partial |
| Output verification | FFprobe command | No fixture run; stream/quality checks incomplete | Partial |
| Queue, progress, retry | Bounded worker, progress event, attempt column and retry command | SQLite migration test passed; desktop runtime untested | Partial |
| Persistence | SQLx migrations, preferences and queued job restart handling | SQLite restart test passed; Rust runtime untested | Partial |
| Native folder and file actions | Dialog and opener commands, job-specific destination | No native runtime test | Implemented, unverified |
| Diagnostics | Executable versions, SQLite health, source revision | No native runtime test | Partial |
| Sidecars | Planned | None | Not implemented |
| Windows/macOS/Linux installers | Tauri configuration and CI matrix | No native builds | Not verified |
| Secure updater | Planned | None | Not implemented |
| Release automation | Planned | None | Not implemented |
