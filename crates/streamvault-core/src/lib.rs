use serde::{Deserialize, Serialize};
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
    let cleaned: String = title
        .chars()
        .filter(|c| !c.is_control() && !"<>:\"/\\|?*".contains(*c))
        .take(120)
        .collect();
    let name = cleaned.trim().trim_end_matches(['.', ' ']);
    let stem = name.split('.').next().unwrap_or("").to_ascii_uppercase();
    if name.is_empty() {
        "media".into()
    } else if ["CON", "PRN", "AUX", "NUL", "COM1", "LPT1"].contains(&stem.as_str()) {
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
    }
}
