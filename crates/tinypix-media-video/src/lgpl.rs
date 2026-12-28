//! Exact port of `src/TinyPix.Media/Ffmpeg/LgplVideoCodec.cs`.
//!
//! `LOCAL_RULES.md` §5 / `design/DEPENDENCY-BASELINE.md` §6 freeze TinyPix to an
//! LGPL FFmpeg build: GPL (`libx264` / `libx265`) and nonfree (`libfdk-aac`)
//! encoders are forbidden in the redistributed package. Every encode path must
//! obtain its codec from this module.

/// Cisco OpenH264 — LGPL-clean, bundled by every LGPL Windows build we ship.
pub const H264: &str = "libopenh264";

/// VP8 for WebM — supports CRF together with `-b:v 0`.
pub const VP8: &str = "libvpx";

/// Native MPEG-4 Part 2 fallback.
pub const MPEG4: &str = "mpeg4";

/// Default quality used when a handler exposes no slider.
pub const DEFAULT_QUALITY: i32 = 80;

pub fn for_container(format: &str) -> &'static str {
    if format.eq_ignore_ascii_case("webm") {
        VP8
    } else {
        H264
    }
}

pub fn supports_crf(codec: &str) -> bool {
    codec == VP8
}

/// Clamped CRF for CRF-capable LGPL encoders: 18 best, 28 leanest.
pub fn crf_for_quality(quality: i32) -> i32 {
    (28 - ((quality.clamp(0, 100) as f64 * 0.10).round() as i32)).clamp(18, 28)
}

/// Target bitrate in kbps: quality 0 -> 300k, 80 -> 8300k, 100 -> 10300k.
pub fn bitrate_kbps_for_quality(quality: i32) -> i32 {
    300 + quality.clamp(0, 100) * 100
}

pub fn encoder_args(codec: &str, quality: i32) -> Vec<String> {
    let mut args = vec!["-c:v".to_string(), codec.to_string()];
    if supports_crf(codec) {
        args.push("-crf".to_string());
        args.push(crf_for_quality(quality).to_string());
        args.push("-b:v".to_string());
        args.push("0".to_string());
    } else {
        args.push("-b:v".to_string());
        args.push(format!("{}k", bitrate_kbps_for_quality(quality)));
    }
    args
}

/// Convenience for edit handlers that always re-encode with H.264 default quality.
pub fn h264_arguments() -> Vec<String> {
    encoder_args(H264, DEFAULT_QUALITY)
}

pub fn audio_codec_args(format: &str) -> Vec<String> {
    match format.to_ascii_lowercase().as_str() {
        "mp3" | "avi" => vec!["-c:a", "libmp3lame", "-b:a", "160k"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        "wav" => vec!["-c:a", "pcm_s16le"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        "flac" => vec!["-c:a", "flac"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        "webm" => vec!["-c:a", "libvorbis", "-b:a", "160k"]
            .into_iter()
            .map(str::to_string)
            .collect(),
        _ => vec!["-c:a", "aac", "-b:a", "160k"]
            .into_iter()
            .map(str::to_string)
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quality_mappings_match_csharp_oracle() {
        assert_eq!(crf_for_quality(0), 28);
        assert_eq!(crf_for_quality(80), 20);
        assert_eq!(crf_for_quality(100), 18);
        assert_eq!(bitrate_kbps_for_quality(0), 300);
        assert_eq!(bitrate_kbps_for_quality(80), 8300);
        assert_eq!(bitrate_kbps_for_quality(100), 10300);
    }

    #[test]
    fn encoder_args_pick_container_appropriate_lgpl_codec() {
        assert_eq!(
            encoder_args(for_container("mp4"), 80),
            ["-c:v", "libopenh264", "-b:v", "8300k"]
        );
        assert_eq!(
            encoder_args(for_container("webm"), 80),
            ["-c:v", "libvpx", "-crf", "20", "-b:v", "0"]
        );
        assert_eq!(h264_arguments(), ["-c:v", "libopenh264", "-b:v", "8300k"]);
    }

    #[test]
    fn forbidden_non_lgpl_encoders_never_appear() {
        let forbidden = ["x264", "x265", "fdk-aac"].map(|name| format!("lib{name}"));
        for codec in forbidden {
            assert_ne!(H264, codec);
            assert_ne!(VP8, codec);
            assert_ne!(MPEG4, codec);
        }
    }
}
