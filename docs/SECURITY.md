# Security status

The current development slice validates URL scheme, rejects embedded credentials, and rejects literal private or local source addresses. Commands use structured process arguments and the Tauri capability is limited to core permissions. The frontend renders metadata as React text.

Debug builds have an explicit test-only exception: `STREAMVAULT_ALLOW_LOCAL_FIXTURE=1` permits a literal HTTP loopback address so controlled fixtures can be analyzed. The exception is not compiled into release builds. Hostname aliases and non-loopback private addresses remain rejected in debug builds.

Media tools are supervised as whole process trees (process groups on Unix, job objects on Windows), so cancel, timeouts and application exit also stop helper processes. Cleanup of partial files is limited to directories named after a job and does not follow symbolic links.

Before release: validate DNS results and redirects against private/link-local destinations, redact URL secrets in storage/logs, enforce destination and symlink rules, reserve filenames atomically, sign updates, and test hostile metadata. FFprobe now checks audio and selected video dimensions, but this remains untested. Do not use this build for untrusted URLs or sensitive media.
