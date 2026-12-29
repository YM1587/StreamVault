//! Turns tool failures into advice. Tool output comes from untrusted sites and can
//! contain private links, so it is only used to choose one of these fixed messages.
use crate::gateway::Problem;

pub const NO_DOWNLOADER: &str =
    "StreamVault's download tool could not start. Reinstalling StreamVault may fix this.";
pub const PRIVATE_ADDRESS: &str =
    "This link leads to a private network address, which StreamVault does not open.";
const NOT_FOUND: &str = "Nothing was found at this link. It may have been removed.";
const SIGN_IN: &str = "This media needs an account, and StreamVault cannot sign in to websites.";

/// The first match wins, so specific causes come before general ones.
const CAUSES: &[(&[&str], &str)] = &[
    (
        &["no space left on device", "not enough space on the disk", "disk quota exceeded"],
        "There is not enough free disk space. Free some space, then retry.",
    ),
    (
        &["permission denied", "read-only file system", "access is denied"],
        "StreamVault cannot write to the save folder. Choose another folder in Settings, then add the link again.",
    ),
    (
        &["not a bot"],
        "The website wants proof that you are not a robot. Wait a while, then try again.",
    ),
    (
        &["drm prot"],
        "This media is copy-protected (DRM), so StreamVault cannot download it.",
    ),
    (
        &["in your country", "from your location", "geo restriction", "geo-restricted", "in your region"],
        "This media is not available in your country.",
    ),
    (
        &["private video", "video is private", "playlist is private"],
        "This media is private.",
    ),
    (
        &["confirm your age", "age-restricted", "members-only", "members on level", "join this channel", "sign in", "log in", "login", "logged-in", "registered users", "--cookies"],
        SIGN_IN,
    ),
    (
        &["premieres in", "live event will begin", "not currently live", "is offline"],
        "This video has not started yet, or its live stream is offline.",
    ),
    (
        &["unsupported url", "is not a valid url"],
        "StreamVault does not support this link. Check that it opens the page of a single video or playlist.",
    ),
    (
        &["requested format is not available"],
        "This quality is no longer available. Add the link again to choose another.",
    ),
    (
        &["video unavailable", "no longer available", "has been removed", "does not exist"],
        NOT_FOUND,
    ),
    (
        &["certificate verify failed", "certificate_verify_failed"],
        "A secure connection could not be made. Your network may be filtering this website, or your computer's date may be wrong.",
    ),
    (
        &["postprocessing", "conversion failed", "ffmpeg not found", "ffmpeg is not installed"],
        "The video and audio could not be joined. Retry the download.",
    ),
];

const INTERRUPTED: &[&str] = &[
    "timed out",
    "connection reset",
    "connection aborted",
    "remote end closed connection",
    "unexpected_eof",
    "incompleteread",
    "bytes read",
];

pub fn explain(stderr: &str, problem: Option<Problem>, otherwise: &str) -> String {
    // Warnings can describe unrelated trouble, so prefer what yt-dlp calls an error.
    // The words of a link, such as "/login", say nothing about what went wrong.
    let errors = stderr
        .to_ascii_lowercase()
        .lines()
        .filter(|line| line.contains("error"))
        .flat_map(|line| line.split_whitespace().chain(["\n"]))
        .filter(|word| !word.contains("://"))
        .collect::<Vec<_>>()
        .join(" ");
    if problem == Some(Problem::PrivateAddress) {
        return PRIVATE_ADDRESS.into();
    }
    if let Some((_, advice)) = CAUSES
        .iter()
        .find(|(signs, _)| signs.iter().any(|sign| errors.contains(sign)))
    {
        return (*advice).into();
    }
    if let Some(problem) = problem {
        return connection(problem).into();
    }
    if let Some(code) = http_status(&errors) {
        return match code {
            401 => SIGN_IN.into(),
            404 | 410 => NOT_FOUND.into(),
            429 => "The website is limiting downloads (HTTP 429). Wait a while, then try again."
                .into(),
            500..=599 => {
                format!("The website is having problems (HTTP {code}). Try again later.")
            }
            _ => format!("The website refused the request (HTTP {code}). Try again later, or add the link again."),
        };
    }
    if INTERRUPTED.iter().any(|sign| errors.contains(sign)) {
        return "The connection was interrupted. Check your internet connection, then try again."
            .into();
    }
    otherwise.into()
}

fn connection(problem: Problem) -> &'static str {
    match problem {
        Problem::PrivateAddress => PRIVATE_ADDRESS,
        Problem::UnknownHost => {
            "This website could not be found. Check the link and your internet connection."
        }
        Problem::Unreachable => {
            "This website did not respond. It may be down, or your network may be blocking it."
        }
        Problem::Proxy => {
            "Your computer's network proxy did not accept the connection. Check your proxy settings."
        }
    }
}

fn http_status(text: &str) -> Option<u16> {
    let (_, rest) = text.rsplit_once("http error ")?;
    let digits = rest.get(..3)?;
    digits
        .bytes()
        .all(|b| b.is_ascii_digit())
        .then(|| digits.parse().ok())?
}

/// Database errors mean nothing to the user; the log keeps the detail.
pub fn storage(error: sqlx::Error) -> String {
    tracing::error!(%error, "Database request failed");
    "StreamVault could not read or save its data. Restart the app, and check that your disk is not full.".into()
}

pub fn saving(error: &std::io::Error) -> String {
    use std::io::ErrorKind::{PermissionDenied, ReadOnlyFilesystem, StorageFull};
    match error.kind() {
        StorageFull => CAUSES[0].1.into(),
        PermissionDenied | ReadOnlyFilesystem => CAUSES[1].1.into(),
        _ => "StreamVault could not save to the chosen folder. Check that it still exists, then retry.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_common_failures_without_repeating_tool_output() {
        for (stderr, expected) in [
            (
                "ERROR: [youtube] x: Sign in to confirm you’re not a bot. Use --cookies",
                "robot",
            ),
            (
                "ERROR: [youtube] x: Private video. Sign in if you've been granted access",
                "private",
            ),
            ("ERROR: [youtube] x: Sign in to confirm your age", "account"),
            (
                "ERROR: Unsupported URL: https://example.com/login?token=secret",
                "does not support",
            ),
            (
                "ERROR: unable to write data: [Errno 28] No space left on device",
                "disk space",
            ),
            (
                "ERROR: unable to download video data: HTTP Error 403: Forbidden",
                "HTTP 403",
            ),
            ("ERROR: x: HTTP Error 404: Not Found", "Nothing was found"),
            ("ERROR: x: HTTP Error 503: Unavailable", "HTTP 503"),
            ("ERROR: x: Read timed out.", "interrupted"),
            (
                "WARNING: Sign in for more formats\nERROR: something new secret",
                "fallback",
            ),
            ("", "fallback"),
        ] {
            let message = explain(stderr, None, "fallback");
            assert!(message.contains(expected), "{stderr} gave {message}");
            assert!(!message.contains("secret"));
        }
    }

    #[test]
    fn a_connection_problem_explains_the_errors_it_causes() {
        let stderr = "ERROR: Unable to download webpage: HTTP Error 403: Forbidden";
        assert_eq!(
            explain(stderr, Some(Problem::PrivateAddress), ""),
            PRIVATE_ADDRESS
        );
        let message = explain("ERROR: 502 Bad Gateway", Some(Problem::UnknownHost), "");
        assert!(message.contains("could not be found"));
        let message = explain(
            "ERROR: No space left on device",
            Some(Problem::Unreachable),
            "",
        );
        assert!(message.contains("disk space"));
    }
}
