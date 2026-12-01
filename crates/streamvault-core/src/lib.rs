use serde::{Deserialize, Serialize};
use std::net::IpAddr;
use thiserror::Error;
use url::Url;
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("Enter a valid HTTP or HTTPS media URL")]
    InvalidUrl,
    #[error("This URL contains credentials, which StreamVault does not accept")]
    Credentials,
    #[error("The selected quality is no longer available")]
    FormatChanged,
    #[error("Local and private network addresses are not supported as media sources")]
    PrivateHost,
}

pub fn validate_url(input: &str) -> Result<Url, CoreError> {
    if input.len() > 2048 {
        return Err(CoreError::InvalidUrl);
    }
    let url = Url::parse(input).map_err(|_| CoreError::InvalidUrl)?;
    if !matches!(url.scheme(), "http" | "https") || url.host_str().is_none() {
        return Err(CoreError::InvalidUrl);
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::Credentials);
    }
    let host = url.host_str().ok_or(CoreError::InvalidUrl)?;
    let hostname = host.trim_matches(['[', ']']).to_ascii_lowercase();
    if hostname == "localhost"
        || hostname.ends_with(".localhost")
        || hostname.ends_with(".local")
        || hostname.ends_with(".internal")
    {
        return Err(CoreError::PrivateHost);
    }
    if let Ok(ip) = hostname.parse::<IpAddr>() {
        let blocked = match ip {
            IpAddr::V4(v) => {
                v.is_private()
                    || v.is_loopback()
                    || v.is_link_local()
                    || v.is_unspecified()
                    || v.is_multicast()
                    || v.is_broadcast()
                    || v.octets()[0] == 0
                    || v.octets()[0] == 100 && (64..=127).contains(&v.octets()[1])
            }
            IpAddr::V6(v) => {
                v.is_loopback()
                    || v.is_unspecified()
                    || v.is_unique_local()
                    || v.is_unicast_link_local()
                    || v.is_multicast()
                    || v.to_ipv4_mapped()
                        .is_some_and(|mapped| mapped.is_private() || mapped.is_loopback())
            }
        };
        if blocked {
            return Err(CoreError::PrivateHost);
        }
    }
    Ok(url)
}

/// Allows only a literal loopback HTTP address for controlled development fixtures.
#[cfg(any(debug_assertions, test))]
pub fn validate_fixture_url(input: &str) -> Result<Url, CoreError> {
    if input.len() > 2048 {
        return Err(CoreError::InvalidUrl);
    }
    let url = Url::parse(input).map_err(|_| CoreError::InvalidUrl)?;
    if url.scheme() != "http" || !url.username().is_empty() || url.password().is_some() {
        return Err(CoreError::InvalidUrl);
    }
    if !matches!(url.host_str(), Some("127.0.0.1" | "[::1]" | "::1")) {
        return Err(CoreError::PrivateHost);
    }
    Ok(url)
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaFormat {
    pub id: String,
    pub width: Option<u32>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub video_codec: Option<String>,
    pub audio_codec: Option<String>,
    pub container: Option<String>,
    pub estimated_bytes: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaInfo {
    pub analysis_id: Uuid,
    pub title: String,
    pub source: String,
    pub duration_seconds: Option<f64>,
    pub formats: Vec<MediaFormat>,
}

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum JobState {
    Queued,
    Downloading,
    Processing,
    Verifying,
    Completed,
    Failed,
    Canceled,
    Interrupted,
}
impl JobState {
    pub fn can_transition(self, next: Self) -> bool {
        use JobState::*;
        matches!(
            (self, next),
            (Queued, Downloading | Canceled)
                | (
                    Downloading,
                    Processing | Verifying | Failed | Canceled | Interrupted
                )
                | (Processing, Verifying | Failed | Canceled | Interrupted)
                | (Verifying, Completed | Failed | Canceled | Interrupted)
                | (Interrupted, Queued | Canceled)
                | (Failed, Queued)
                | (Canceled, Queued)
        )
    }
}

pub fn select_best(formats: &[MediaFormat], cap: Option<u32>) -> Option<&MediaFormat> {
    formats
        .iter()
        .filter(|f| f.height.is_some_and(|h| cap.is_none_or(|c| h <= c)))
        .max_by(|a, b| {
            a.height
                .cmp(&b.height)
                .then_with(|| a.fps.unwrap_or(0.).total_cmp(&b.fps.unwrap_or(0.)))
        })
}

pub fn safe_filename(title: &str) -> String {
    let mut cleaned = String::new();
    for character in title
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c))
    {
        if cleaned.len() + character.len_utf8() > 160 {
            break;
        }
        cleaned.push(character);
    }
    let name = cleaned.trim().trim_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    let reserved = ["CON", "PRN", "AUX", "NUL"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("COM") || stem.starts_with("LPT"))
            && stem.as_bytes()[3].is_ascii_digit()
            && stem.as_bytes()[3] != b'0');
    if name.is_empty() {
        "media".into()
    } else if reserved {
        format!("_{name}")
    } else {
        name.into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rejects_unsafe_urls() {
        assert!(validate_url("file:///etc/passwd").is_err());
        assert!(validate_url("https://u:p@example.com/a").is_err());
        assert!(validate_url("http://127.0.0.1/video.mp4").is_err());
        assert!(validate_url("http://192.168.1.10/video.mp4").is_err());
        assert!(validate_url("http://[::1]/video.mp4").is_err());
        assert!(validate_url("https://media.local/video.mp4").is_err());
        assert!(validate_url("https://example.com/video.mp4").is_ok());
    }
    #[test]
    fn fixture_policy_accepts_only_literal_loopback() {
        assert!(validate_fixture_url("http://127.0.0.1:8000/media.mp4").is_ok());
        assert!(validate_fixture_url("http://[::1]:8000/media.mp4").is_ok());
        assert!(validate_fixture_url("http://localhost:8000/media.mp4").is_err());
        assert!(validate_fixture_url("http://192.168.1.1/media.mp4").is_err());
        assert!(validate_fixture_url("https://127.0.0.1/media.mp4").is_err());
    }
    #[test]
    fn caps_native_quality() {
        let mk = |h| MediaFormat {
            id: h.to_string(),
            width: None,
            height: Some(h),
            fps: Some(30.),
            video_codec: None,
            audio_codec: None,
            container: None,
            estimated_bytes: None,
        };
        let f = [mk(1080), mk(2160)];
        assert_eq!(select_best(&f, Some(1080)).unwrap().height, Some(1080));
        assert_eq!(select_best(&f, None).unwrap().height, Some(2160));
    }
    #[test]
    fn state_machine_rejects_false_completion() {
        assert!(!JobState::Downloading.can_transition(JobState::Completed));
        assert!(JobState::Verifying.can_transition(JobState::Completed));
    }
    #[test]
    fn filename_is_safe() {
        assert_eq!(safe_filename("CON"), "_CON");
        assert_eq!(safe_filename("../LPT9.txt"), "_LPT9.txt");
        assert!(safe_filename(&"界".repeat(100)).len() <= 160);
        assert_eq!(safe_filename("..."), "media");
    }
}
