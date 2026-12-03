use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MediaDetails {
    pub size_bytes: Option<u64>,
    pub format: Option<String>,
    pub media_type: Option<String>,
    pub height: Option<u32>,
    pub fps: Option<f64>,
    pub bitrate_kbps: Option<f64>,
}

fn number(value: &Value) -> Option<f64> {
    value
        .as_f64()
        .or_else(|| value.as_str()?.parse().ok())
        .filter(|n| n.is_finite() && *n >= 0.)
}

pub fn from_probe(value: &Value, extension: &str, size: u64) -> MediaDetails {
    let streams = value["streams"].as_array();
    let video = streams.and_then(|items| {
        items.iter().find(|s| {
            s["codec_type"] == "video" && s["disposition"]["attached_pic"].as_u64() != Some(1)
        })
    });
    let audio = streams.and_then(|items| items.iter().find(|s| s["codec_type"] == "audio"));
    let fps = video
        .and_then(|v| {
            v["avg_frame_rate"]
                .as_str()
                .or_else(|| v["r_frame_rate"].as_str())
        })
        .and_then(|rate| {
            let (a, b) = rate.split_once('/')?;
            let fps = a.parse::<f64>().ok()? / b.parse::<f64>().ok()?;
            (fps.is_finite() && fps > 0.).then_some(fps)
        });
    // For audio-only containers, the overall bitrate is a useful fallback when
    // the stream omits it; never label a video's total bitrate as audio bitrate.
    let bitrate = audio.and_then(|a| number(&a["bit_rate"])).or_else(|| {
        if video.is_none() {
            number(&value["format"]["bit_rate"])
        } else {
            None
        }
    });
    MediaDetails {
        size_bytes: Some(size),
        format: Some(extension.to_uppercase()),
        media_type: if video.is_some() {
            Some("video".into())
        } else if audio.is_some() {
            Some("audio".into())
        } else {
            None
        },
        height: video
            .and_then(|v| v["height"].as_u64())
            .and_then(|h| h.try_into().ok()),
        fps,
        bitrate_kbps: bitrate.map(|b| b / 1000.),
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct TransferProgress {
    pub done: u64,
    pub total: Option<u64>,
    pub speed: Option<f64>,
    pub estimated: bool,
    pub phase: String,
    pub updated_at: u64,
}

pub fn parse_progress(line: &str) -> Option<TransferProgress> {
    let value: Value = serde_json::from_str(line.strip_prefix("download:")?).ok()?;
    let exact = number(&value["total"]).filter(|v| *v > 0.);
    let estimate = number(&value["estimate"]).filter(|v| *v > 0.);
    Some(TransferProgress {
        updated_at: std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64,
        done: number(&value["done"])? as u64,
        total: exact.or(estimate).map(|n| n as u64),
        speed: number(&value["speed"]),
        estimated: exact.is_none() && estimate.is_some(),
        phase: if value["vcodec"] == "none" {
            "Audio"
        } else {
            "Video"
        }
        .into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn parses_estimates_unknown_totals_and_speed() {
        let p = parse_progress(
            r#"download:{"done":500,"total":null,"estimate":1000,"speed":128000,"vcodec":"none"}"#,
        )
        .unwrap();
        assert_eq!(p.total, Some(1000));
        assert!(p.estimated);
        assert_eq!(p.speed, Some(128000.));
        assert_eq!(p.phase, "Audio");
        let p = parse_progress(r#"download:{"done":0,"total":null,"estimate":null,"speed":null}"#)
            .unwrap();
        assert_eq!(p.total, None);
        assert_eq!(p.speed, None);
        assert!(parse_progress("unrelated log line").is_none());
    }
    #[test]
    fn distinguishes_audio_artwork_from_video_and_reads_rates() {
        let audio = from_probe(
            &json!({"streams":[{"codec_type":"video","disposition":{"attached_pic":1}}, {"codec_type":"audio","bit_rate":"128000"}]}),
            "mp3",
            1234,
        );
        assert_eq!(audio.media_type.as_deref(), Some("audio"));
        assert_eq!(audio.bitrate_kbps, Some(128.));
        assert_eq!(audio.fps, None);
        let video = from_probe(
            &json!({"streams":[{"codec_type":"video","height":2160,"avg_frame_rate":"30000/1001"}]}),
            "mkv",
            4567,
        );
        assert_eq!(video.height, Some(2160));
        assert!((video.fps.unwrap() - 29.97).abs() < 0.01);
    }
}
