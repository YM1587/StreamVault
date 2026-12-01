# Security status

The current development slice validates URL scheme and rejects embedded credentials. Commands use structured process arguments and the Tauri capability is limited to core permissions. The frontend renders metadata as React text.

Before release: reject private/link-local destinations and unsafe redirects, bundle verified sidecars, control subprocess descendants, redact URL secrets in storage/logs, enforce destination and symlink rules, reserve filenames atomically, verify expected streams and resolution, sign updates, and test hostile metadata. Do not use this build for untrusted URLs or sensitive media.
