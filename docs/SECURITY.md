# Security status

The current development slice validates URL scheme, rejects embedded credentials, and rejects literal private or local source addresses. Commands use structured process arguments and the Tauri capability is limited to core permissions. The frontend renders metadata as React text.

Before release: validate DNS results and redirects against private/link-local destinations, bundle verified sidecars, control subprocess descendants, redact URL secrets in storage/logs, enforce destination and symlink rules, reserve filenames atomically, sign updates, and test hostile metadata. FFprobe now checks audio and selected video dimensions, but this remains untested. Do not use this build for untrusted URLs or sensitive media.
