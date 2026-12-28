//! `capture.record` frozen profile/target contracts (FEATURE-MATRIX §8).
//!
//! The frozen E1 error text is kept verbatim. WGC/Media Foundation capture is
//! Windows-only; on other platforms the executor returns a typed engine error
//! instead of pretending a recording succeeded. Windows bindings are provided
//! by the mature `windows` crate under `cfg(windows)`.
//!
//! No network, no crash reporting, no panicking unwraps.

use serde_json::Value;
use tinypix_core::{Result, TinyPixError};

pub const MISSING_H264_MESSAGE: &str = "此电脑缺少可用的 Windows H.264 编码器";

/// Frozen "标准质量" profile.
pub const MAX_WIDTH: u32 = 1920;
pub const MAX_HEIGHT: u32 = 1080;
pub const FRAME_RATE: u32 = 30;
pub const H264_BITRATE_KBPS: u32 = 8000;
pub const AAC_BITRATE_KBPS: u32 = 128;
pub const AAC_SAMPLE_RATE_HZ: u32 = 48_000;
pub const COUNTDOWN_SECONDS: u32 = 3;

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(v) => Some(v.trim().to_string()),
        Value::Number(v) => Some(v.to_string()),
        Value::Bool(v) => Some(v.to_string()),
        _ => None,
    }
}

fn int(params: &Value, key: &str) -> Option<i64> {
    scalar(params, key).and_then(|raw| raw.parse::<i64>().ok())
}

fn bool_param(params: &Value, key: &str) -> bool {
    matches!(
        scalar(params, key).as_deref(),
        Some("1" | "true" | "True" | "yes" | "on")
    )
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CaptureTarget {
    Region {
        x: i64,
        y: i64,
        width: i64,
        height: i64,
    },
    Window {
        hwnd: i64,
    },
    Monitor {
        index: i64,
    },
}

pub fn parse_target(params: &Value) -> Result<CaptureTarget> {
    let kind = scalar(params, "target")
        .unwrap_or_default()
        .to_ascii_lowercase();
    match kind.as_str() {
        "" | "region" => {
            let (Some(x), Some(y), Some(width), Some(height)) = (
                int(params, "x"),
                int(params, "y"),
                int(params, "width"),
                int(params, "height"),
            ) else {
                return Err(invalid(
                    "capture.record.target-invalid",
                    "框选区域需要 x/y/width/height 四个整数。",
                ));
            };
            if width <= 0 || height <= 0 {
                return Err(invalid(
                    "capture.record.target-invalid",
                    "框选区域的宽高必须大于 0。",
                ));
            }
            Ok(CaptureTarget::Region {
                x,
                y,
                width,
                height,
            })
        }
        "window" => {
            let hwnd = int(params, "hwnd").ok_or_else(|| {
                invalid(
                    "capture.record.target-invalid",
                    "窗口捕获需要有效的窗口句柄 (hwnd)。",
                )
            })?;
            if hwnd == 0 {
                return Err(invalid(
                    "capture.record.target-invalid",
                    "窗口捕获需要有效的窗口句柄 (hwnd)。",
                ));
            }
            Ok(CaptureTarget::Window { hwnd })
        }
        "monitor" => {
            let index = int(params, "monitor").ok_or_else(|| {
                invalid(
                    "capture.record.target-invalid",
                    "屏幕捕获需要非负的显示器序号 (monitor)。",
                )
            })?;
            if index < 0 {
                return Err(invalid(
                    "capture.record.target-invalid",
                    "屏幕捕获需要非负的显示器序号 (monitor)。",
                ));
            }
            Ok(CaptureTarget::Monitor { index })
        }
        other => Err(invalid(
            "capture.record.target-invalid",
            format!("未知的录制目标类型：{other}（支持 region/window/monitor）。"),
        )),
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct CaptureProfile {
    pub system_audio: bool,
    pub microphone: bool,
}

pub fn parse_profile(params: &Value) -> Result<CaptureProfile> {
    let quality = scalar(params, "quality")
        .unwrap_or_default()
        .to_ascii_lowercase();
    if !quality.is_empty() && quality != "standard" {
        return Err(invalid(
            "capture.record.quality-invalid",
            format!("未知画质档：{quality}（当前仅支持 standard=标准质量）。"),
        ));
    }
    Ok(CaptureProfile {
        system_audio: bool_param(params, "systemAudio"),
        microphone: bool_param(params, "microphone"),
    })
}

/// Clamp an oversized region to 1080p without upscaling (frozen rule).
pub fn clamp_region(width: u32, height: u32) -> (u32, u32) {
    if width <= MAX_WIDTH && height <= MAX_HEIGHT {
        return (width, height);
    }
    let scale = (MAX_WIDTH as f64 / width as f64)
        .min(MAX_HEIGHT as f64 / height as f64)
        .min(1.0);
    (
        ((width as f64 * scale).floor() as u32).max(1),
        ((height as f64 * scale).floor() as u32).max(1),
    )
}

pub fn output_path(output_dir: &std::path::Path, stamp: &str) -> std::path::PathBuf {
    output_dir.join(format!("录屏_{stamp}.mp4"))
}

/// Frozen engine-error mapping (permission / disk / generic).
pub fn map_engine_error(message: &str) -> TinyPixError {
    if ["权限", "拒绝", "access", "denied"].iter().any(|needle| {
        message
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    }) {
        return invalid("capture.record.permission-denied", message);
    }
    if ["空间", "disk", "full"].iter().any(|needle| {
        message
            .to_ascii_lowercase()
            .contains(&needle.to_ascii_lowercase())
    }) {
        return invalid("capture.record.disk-full", message);
    }
    invalid("capture.record.engine-failed", message)
}

/// Windows-only H.264 preflight gate. On non-Windows the frozen E1 error is
/// returned so validation never proceeds to a fake capture session.
pub fn h264_preflight() -> Result<()> {
    #[cfg(windows)]
    {
        // `windows` WinRT Graphics Capture + Media Foundation bindings are linked
        // here; the actual encoder enumeration lives in the Windows capture engine.
        let _ = std::mem::size_of::<windows::Win32::Graphics::Direct3D11::ID3D11Device>();
        Ok(())
    }
    #[cfg(not(windows))]
    {
        Err(invalid(
            "capture.record.encoder-missing",
            MISSING_H264_MESSAGE,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_standard_profile_defaults() {
        assert_eq!((MAX_WIDTH, MAX_HEIGHT, FRAME_RATE), (1920, 1080, 30));
        assert_eq!(
            (H264_BITRATE_KBPS, AAC_BITRATE_KBPS, AAC_SAMPLE_RATE_HZ),
            (8000, 128, 48_000)
        );
        assert_eq!(COUNTDOWN_SECONDS, 3);
        let profile = parse_profile(&serde_json::json!({})).expect("profile");
        assert!(!profile.system_audio && !profile.microphone);
        let with_audio =
            parse_profile(&serde_json::json!({"systemAudio": "1", "microphone": "true"}))
                .expect("profile");
        assert!(with_audio.system_audio && with_audio.microphone);
        assert!(parse_profile(&serde_json::json!({"quality": "high"})).is_err());
    }

    #[test]
    fn target_parsing_ports_frozen_errors() {
        assert_eq!(
            parse_target(&serde_json::json!({"x": 0, "y": 0, "width": 800, "height": 600}))
                .expect("region"),
            CaptureTarget::Region {
                x: 0,
                y: 0,
                width: 800,
                height: 600
            }
        );
        assert!(parse_target(&serde_json::json!({"width": 800})).is_err());
        assert!(
            parse_target(&serde_json::json!({"width": 0, "height": 1, "x": 0, "y": 0})).is_err()
        );
        assert_eq!(
            parse_target(&serde_json::json!({"target": "window", "hwnd": 42})).expect("window"),
            CaptureTarget::Window { hwnd: 42 }
        );
        assert!(parse_target(&serde_json::json!({"target": "window"})).is_err());
        assert_eq!(
            parse_target(&serde_json::json!({"target": "monitor", "monitor": 0})).expect("monitor"),
            CaptureTarget::Monitor { index: 0 }
        );
        assert!(parse_target(&serde_json::json!({"target": "bogus"})).is_err());
    }

    #[test]
    fn oversized_region_is_downscaled_not_upscaled() {
        assert_eq!(clamp_region(3840, 2160), (1920, 1080));
        assert_eq!(clamp_region(800, 600), (800, 600));
        assert_eq!(clamp_region(2560, 1080), (1920, 810));
    }

    #[test]
    fn frozen_error_text_and_mapping() {
        assert_eq!(
            MISSING_H264_MESSAGE,
            "此电脑缺少可用的 Windows H.264 编码器"
        );
        assert!(
            format!("{}", map_engine_error("拒绝访问 access denied")).contains("permission-denied")
        );
        assert!(format!("{}", map_engine_error("disk full 磁盘空间不足")).contains("disk-full"));
        assert!(format!("{}", map_engine_error("device lost")).contains("engine-failed"));
        assert_eq!(
            output_path(std::path::Path::new("/out"), "20261228_153000"),
            std::path::PathBuf::from("/out/录屏_20261228_153000.mp4")
        );
    }
}
