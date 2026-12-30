use serde::{Deserialize, Serialize};
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr};
use thiserror::Error;
use url::{Host, Url};
use uuid::Uuid;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("This isn't a valid link. Copy the full address, starting with https://.")]
    InvalidUrl,
    #[error("This link contains a username or password, which StreamVault does not accept.")]
    Credentials,
    #[error("The selected quality is no longer available")]
    FormatChanged,
    #[error("This link leads to a private network address, which StreamVault does not open.")]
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
    check_host(&url)?;
    Ok(url)
}

/// Rejects names and literal addresses that point inside the user's own network.
/// A public name can still resolve to a private address; the desktop gateway checks that.
pub fn check_host(url: &Url) -> Result<(), CoreError> {
    let public = match url.host().ok_or(CoreError::InvalidUrl)? {
        Host::Ipv4(ip) => is_public(ip.into()),
        Host::Ipv6(ip) => is_public(ip.into()),
        Host::Domain(name) => {
            let name = name.trim_end_matches('.').to_ascii_lowercase();
            name != "localhost"
                && ![".localhost", ".local", ".internal"]
                    .iter()
                    .any(|suffix| name.ends_with(suffix))
        }
    };
    if public {
        Ok(())
    } else {
        Err(CoreError::PrivateHost)
    }
}

/// 198.18.0.0/15 counts as public: some VPN clients give every site an address there.
pub fn is_public(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => {
            let [first, second, ..] = v.octets();
            !(v.is_private()
                || v.is_loopback()
                || v.is_link_local()
                || v.is_multicast()
                || first == 0
                || first >= 240
                || first == 100 && (64..=127).contains(&second))
        }
        IpAddr::V6(v) => {
            if let Some(v4) = embedded_ipv4(v) {
                return is_public(v4.into());
            }
            !(v.is_loopback()
                || v.is_unspecified()
                || v.is_unique_local()
                || v.is_unicast_link_local()
                || v.is_multicast()
                || v.segments()[0] & 0xffc0 == 0xfec0)
        }
    }
}

/// The IPv4 address that a mapped, NAT64 or 6to4 address leads to.
fn embedded_ipv4(ip: Ipv6Addr) -> Option<Ipv4Addr> {
    let s = ip.segments();
    let join = |high: u16, low: u16| Ipv4Addr::from(u32::from(high) << 16 | u32::from(low));
    match s {
        [0x64, 0xff9b, 0, 0, 0, 0, high, low] => Some(join(high, low)),
        [0x2002, high, low, ..] => Some(join(high, low)),
        _ => ip.to_ipv4_mapped(),
    }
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
    #[serde(default)]
    pub size_basis: Option<String>,
    #[serde(default)]
    pub dynamic_range: Option<String>,
    #[serde(default)]
    pub bitrate_kbps: Option<f64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct MediaInfo {
    pub analysis_id: Uuid,
    pub title: String,
    pub source: String,
    #[serde(default)]
    pub channel: Option<String>,
    #[serde(default)]
    pub channel_id: Option<String>,
    pub duration_seconds: Option<f64>,
    pub formats: Vec<MediaFormat>,
    pub recommended_format_id: Option<String>,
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

pub fn valid_quality(quality: &str) -> bool {
    matches!(
        quality,
        "best"
            | "4320"
            | "2160"
            | "1440"
            | "1080"
            | "720"
            | "480"
            | "360"
            | "240"
            | "144"
            | "audio"
    )
}

pub fn select_quality<'a>(formats: &'a [MediaFormat], quality: &str) -> Option<&'a MediaFormat> {
    if !valid_quality(quality) {
        return None;
    }
    let audio = || {
        formats
            .iter()
            .filter(|f| {
                f.video_codec.as_deref() == Some("none")
                    && f.audio_codec.as_deref().is_some_and(|c| c != "none")
            })
            .max_by(|a, b| {
                a.bitrate_kbps
                    .unwrap_or(0.)
                    .total_cmp(&b.bitrate_kbps.unwrap_or(0.))
            })
    };
    if quality == "audio" {
        return audio();
    }
    let cap = quality.parse::<u32>().ok();
    select_best(formats, cap)
        .or_else(|| {
            // If a source has no version below the saved cap, use its lowest native
            // resolution. Never claim to upscale or transcode a missing resolution.
            let lowest = formats
                .iter()
                .filter(|f| !matches!(f.video_codec.as_deref(), Some("none" | "images")))
                .filter_map(|f| f.height)
                .min();
            lowest.and_then(|height| select_best(formats, Some(height)))
        })
        .or_else(|| {
            // Direct media links may offer a single stream without dimensions.
            // Preserve that native stream; FFprobe verifies the downloaded file.
            formats
                .iter()
                .filter(|f| {
                    f.height.is_none()
                        && !matches!(f.video_codec.as_deref(), Some("none" | "images"))
                })
                .max_by(|a, b| {
                    a.bitrate_kbps
                        .unwrap_or(0.)
                        .total_cmp(&b.bitrate_kbps.unwrap_or(0.))
                })
        })
        .or_else(audio)
}

/// What a quality choice will actually fetch, for display before downloading.
#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct Selection {
    pub media_type: &'static str,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub dynamic_range: Option<String>,
    /// Combined video and audio size. None unless every part reports one.
    pub bytes: Option<u64>,
    pub estimated: bool,
    /// False only when the source is known to offer no sound.
    pub has_audio: bool,
}

pub fn describe_selection(formats: &[MediaFormat], quality: &str) -> Option<Selection> {
    let selected = select_quality(formats, quality)?;
    let audio_only = selected.video_codec.as_deref() == Some("none");
    // The downloader merges the best audio track into a silent video stream.
    let silent = !audio_only && selected.audio_codec.as_deref() == Some("none");
    let audio = silent.then(|| select_quality(formats, "audio")).flatten();
    let parts = [Some(selected), audio];
    let bytes = parts.iter().flatten().try_fold(0_u64, |total, part| {
        total.checked_add(part.estimated_bytes?)
    });
    Some(Selection {
        media_type: if audio_only { "audio" } else { "video" },
        height: selected.height,
        fps: selected.fps,
        dynamic_range: selected.dynamic_range.clone(),
        bytes,
        // yt-dlp makes the final audio choice, so a combined size is approximate.
        estimated: audio.is_some() || selected.size_basis.as_deref() != Some("source_reported"),
        has_audio: !silent || audio.is_some(),
    })
}

pub fn select_best(formats: &[MediaFormat], cap: Option<u32>) -> Option<&MediaFormat> {
    formats
        .iter()
        .filter(|f| {
            f.video_codec.as_deref() != Some("none")
                && f.video_codec.as_deref() != Some("images")
                && f.height.is_some_and(|h| cap.is_none_or(|c| h <= c))
        })
        .max_by(|a, b| {
            a.height
                .cmp(&b.height)
                .then_with(|| is_hdr(a).cmp(&is_hdr(b)))
                .then_with(|| a.fps.unwrap_or(0.).total_cmp(&b.fps.unwrap_or(0.)))
                .then_with(|| {
                    a.bitrate_kbps
                        .unwrap_or(0.)
                        .total_cmp(&b.bitrate_kbps.unwrap_or(0.))
                })
        })
}

/// A format identifier is later passed to yt-dlp's format selector, so reject
/// selector operators and option-like values supplied by untrusted metadata.
pub fn safe_format_id(id: &str) -> bool {
    id.len() <= 128
        && id.as_bytes().first().is_some_and(u8::is_ascii_alphanumeric)
        && id
            .as_bytes()
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(*byte, b'.' | b'_' | b'-'))
}

fn is_hdr(format: &MediaFormat) -> bool {
    format
        .dynamic_range
        .as_deref()
        .is_some_and(|value| !value.eq_ignore_ascii_case("SDR") && !value.is_empty())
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
    fn private_addresses_are_recognised_in_every_form() {
        for ip in [
            "127.0.0.1",
            "10.1.2.3",
            "172.16.0.1",
            "192.168.0.1",
            "169.254.169.254",
            "0.0.0.0",
            "100.64.0.1",
            "224.0.0.1",
            "255.255.255.255",
            "::",
            "::1",
            "fe80::1",
            "fd00::1",
            "fec0::1",
            "ff02::1",
            "::ffff:127.0.0.1",
            "::ffff:169.254.169.254",
            "64:ff9b::c0a8:1",
            "2002:7f00:1::",
        ] {
            assert!(!is_public(ip.parse().unwrap()), "{ip}");
        }
        for ip in [
            "93.184.216.34",
            "100.128.0.1",
            "172.32.0.1",
            "2606:4700::1111",
            "64:ff9b::808:808",
        ] {
            assert!(is_public(ip.parse().unwrap()), "{ip}");
        }
        assert!(validate_url("http://localhost./video.mp4").is_err());
        assert!(validate_url("http://2130706433/video.mp4").is_err());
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
        let mk = |h: u32| MediaFormat {
            id: h.to_string(),
            width: None,
            height: Some(h),
            fps: Some(30.),
            video_codec: None,
            audio_codec: None,
            container: None,
            estimated_bytes: None,
            size_basis: None,
            dynamic_range: None,
            bitrate_kbps: None,
        };
        let f = [mk(1080), mk(2160)];
        assert_eq!(select_best(&f, Some(1080)).unwrap().height, Some(1080));
        assert_eq!(select_best(&f, None).unwrap().height, Some(2160));
        assert_eq!(select_quality(&f, "best").unwrap().height, Some(2160));
        assert_eq!(select_quality(&f, "1440").unwrap().height, Some(1080));
        assert_eq!(select_quality(&f, "720").unwrap().height, Some(1080));
        assert!(select_quality(&f, "invalid").is_none());
        assert!(select_quality(&f, "audio").is_none());
        let mut direct = mk(1080);
        direct.height = None;
        assert_eq!(select_quality(&[direct], "best").unwrap().id, "1080");
        let mut storyboard = mk(144);
        storyboard.video_codec = Some("images".into());
        let mut audio = mk(0);
        audio.height = None;
        audio.video_codec = Some("none".into());
        audio.audio_codec = Some("opus".into());
        let mixed = [storyboard, audio, mk(1080)];
        assert_eq!(select_quality(&mixed, "144").unwrap().height, Some(1080));
        assert_eq!(
            select_quality(&mixed, "audio")
                .unwrap()
                .audio_codec
                .as_deref(),
            Some("opus")
        );
    }
    #[test]
    fn ranks_reported_hdr_and_bitrate_without_upscaling() {
        let mut sdr = MediaFormat {
            id: "sdr".into(),
            width: Some(1920),
            height: Some(1080),
            fps: Some(30.),
            video_codec: Some("h264".into()),
            audio_codec: Some("aac".into()),
            container: Some("mp4".into()),
            estimated_bytes: None,
            size_basis: None,
            dynamic_range: Some("SDR".into()),
            bitrate_kbps: Some(5000.),
        };
        let mut hdr = sdr.clone();
        hdr.id = "hdr".into();
        hdr.dynamic_range = Some("HDR10".into());
        assert_eq!(
            select_best(&[sdr.clone(), hdr], Some(1080))
                .unwrap()
                .id
                .as_str(),
            "hdr"
        );
        sdr.bitrate_kbps = Some(6000.);
        let mut higher_bitrate = sdr.clone();
        higher_bitrate.id = "higher".into();
        higher_bitrate.bitrate_kbps = Some(7000.);
        assert_eq!(
            select_best(&[sdr, higher_bitrate], Some(1080))
                .unwrap()
                .id
                .as_str(),
            "higher"
        );
    }
    #[test]
    fn describes_the_whole_download_without_inventing_sizes() {
        let format = |id: &str, height: Option<u32>, audio: &str, bytes: Option<u64>| MediaFormat {
            id: id.into(),
            width: None,
            height,
            fps: None,
            video_codec: Some(if height.is_some() { "h264" } else { "none" }.into()),
            audio_codec: Some(audio.into()),
            container: None,
            estimated_bytes: bytes,
            size_basis: Some("source_reported".into()),
            dynamic_range: None,
            bitrate_kbps: None,
        };
        let video = format("v", Some(1080), "none", Some(900));
        let audio = format("a", None, "opus", Some(100));
        let both = [video.clone(), audio.clone()];
        let merged = describe_selection(&both, "best").unwrap();
        assert_eq!((merged.bytes, merged.estimated), (Some(1000), true));
        assert!(merged.has_audio);
        let sound = describe_selection(&both, "audio").unwrap();
        assert_eq!((sound.media_type, sound.bytes), ("audio", Some(100)));
        assert!(!sound.estimated);
        let unknown = [video.clone(), format("a", None, "opus", None)];
        assert_eq!(describe_selection(&unknown, "best").unwrap().bytes, None);
        let silent = [video];
        assert!(!describe_selection(&silent, "best").unwrap().has_audio);
        assert!(describe_selection(&silent, "audio").is_none());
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
    #[test]
    fn format_identifiers_cannot_change_the_selector() {
        assert!(safe_format_id("hls-1080p"));
        assert!(safe_format_id("251"));
        assert!(!safe_format_id("-S"));
        assert!(!safe_format_id("18/best"));
        assert!(!safe_format_id("18+bestaudio"));
        assert!(!safe_format_id(""));
        assert!(!safe_format_id(&"a".repeat(129)));
    }
}
