# Security status

The current development slice validates URL scheme, rejects embedded credentials, and rejects literal private or local source addresses. Commands use structured process arguments and the Tauri capability is limited to core permissions. The frontend renders metadata as React text.

Debug builds have an explicit test-only exception: `STREAMVAULT_ALLOW_LOCAL_FIXTURE=1` permits a literal HTTP loopback address so controlled fixtures can be analyzed. The exception is not compiled into release builds. Hostname aliases and non-loopback private addresses remain rejected in debug builds.

Media tools are supervised as whole process trees (process groups on Unix, job objects on Windows), so cancel, timeouts and application exit also stop helper processes. Cleanup of partial files is limited to directories named after a job and does not follow symbolic links.

All yt-dlp traffic, and FFmpeg traffic started by yt-dlp, goes through a gateway inside the app (`src-tauri/src/gateway.rs`). It listens on loopback only while a tool runs. For every connection, including redirects and media segments, it resolves the host, refuses private, loopback and link-local addresses, and connects to the address it checked, so a second DNS answer cannot change the destination. Formats that use protocols outside HTTP are not offered, because they would bypass the gateway.

If the computer uses an HTTP or SOCKS5 proxy, the gateway connects through it. That proxy then resolves names itself, so a name that this computer cannot resolve is passed on after the literal checks only. HTTPS, SOCKS4 and automatic (PAC) proxies are not supported. `198.18.0.0/15` is allowed because some VPN clients map every site into it.

Tool error output is used only to choose a fixed message, so links and tokens in it are not stored or shown.

Before release: redact URL secrets in storage/logs, enforce destination and symlink rules, reserve filenames atomically, sign updates, and test hostile metadata. FFprobe now checks audio and selected video dimensions, but this remains untested. Do not use this build for untrusted URLs or sensitive media.
