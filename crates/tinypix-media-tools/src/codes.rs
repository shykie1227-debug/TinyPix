//! Frozen `code.generate` / `code.scan` semantics (FEATURE-MATRIX §7).
//!
//! Uses `rxing`, the mature Rust port of ZXing, as the single encoder/decoder —
//! the direct counterpart of the C# oracle's ZXing.Net. Fully offline.
//!
//! No network, no crash reporting, no panicking unwraps.

use std::{
    io::Cursor,
    path::{Path, PathBuf},
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use image::{DynamicImage, ImageBuffer, Luma, imageops};
use rxing::{
    BarcodeFormat, DecodeHints, EncodeHints, MultiFormatWriter, Writer, common::BitMatrix,
    helpers::detect_multiple_in_luma_with_hints,
};
use tinypix_core::{Result, TinyPixError};

pub const DEFAULT_QR_SIZE: u32 = 512;
pub const MIN_SIZE: u32 = 64;
pub const MAX_SIZE: u32 = 4096;
pub const BARCODE_HEIGHT: u32 = 256;
pub const QR_MARGIN_MODULES: u32 = 4;
pub const BARCODE_MARGIN_MODULES: u32 = 10;
pub const MAX_RESULTS: usize = 50;
pub const MAX_SCAN_LONG_EDGE: u32 = 4096;
pub const MAX_BATCH_ITEMS: usize = 1000;
const CODE39_FORBIDDEN: &str = "$%+/";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CodeFormat {
    Qr,
    Code128,
    Code39,
    Ean13,
    Ean8,
    UpcA,
}

impl CodeFormat {
    pub fn display(self) -> &'static str {
        match self {
            Self::Qr => "QR",
            Self::Code128 => "Code 128",
            Self::Code39 => "Code 39",
            Self::Ean13 => "EAN-13",
            Self::Ean8 => "EAN-8",
            Self::UpcA => "UPC-A",
        }
    }

    pub fn barcode_format(self) -> BarcodeFormat {
        match self {
            Self::Qr => BarcodeFormat::QR_CODE,
            Self::Code128 => BarcodeFormat::CODE_128,
            Self::Code39 => BarcodeFormat::CODE_39,
            Self::Ean13 => BarcodeFormat::EAN_13,
            Self::Ean8 => BarcodeFormat::EAN_8,
            Self::UpcA => BarcodeFormat::UPC_A,
        }
    }

    pub fn from_barcode_format(format: &BarcodeFormat) -> Option<Self> {
        Some(match format {
            BarcodeFormat::QR_CODE => Self::Qr,
            BarcodeFormat::CODE_128 => Self::Code128,
            BarcodeFormat::CODE_39 => Self::Code39,
            BarcodeFormat::EAN_13 => Self::Ean13,
            BarcodeFormat::EAN_8 => Self::Ean8,
            BarcodeFormat::UPC_A => Self::UpcA,
            _ => return None,
        })
    }
}

/// Empty/absent means QR, matching `CodeToolCore.ParseFormat`.
pub fn parse_format(text: Option<&str>) -> Option<CodeFormat> {
    let Some(text) = text else {
        return Some(CodeFormat::Qr);
    };
    if text.trim().is_empty() {
        return Some(CodeFormat::Qr);
    }
    Some(match text.trim().to_ascii_uppercase().as_str() {
        "QR" | "QR_CODE" | "QRCODE" => CodeFormat::Qr,
        "CODE128" | "CODE_128" | "CODE-128" => CodeFormat::Code128,
        "CODE39" | "CODE_39" | "CODE-39" => CodeFormat::Code39,
        "EAN13" | "EAN_13" | "EAN-13" => CodeFormat::Ean13,
        "EAN8" | "EAN_8" | "EAN-8" => CodeFormat::Ean8,
        "UPCA" | "UPC_A" | "UPC-A" | "UPC" => CodeFormat::UpcA,
        _ => return None,
    })
}

pub fn valid_error_correction(text: Option<&str>) -> bool {
    text.is_none_or(|raw| {
        matches!(
            raw.trim().to_ascii_uppercase().as_str(),
            "L" | "M" | "Q" | "H"
        )
    })
}

pub fn error_correction(text: Option<&str>) -> String {
    match text.map(|raw| raw.trim().to_ascii_uppercase()).as_deref() {
        Some("L" | "Q" | "H") => text
            .map(|raw| raw.trim().to_ascii_uppercase())
            .unwrap_or_default(),
        _ => "M".into(),
    }
}

/// GS1 mod-10 check digit (weights 3/1 from the rightmost body digit).
pub fn compute_check_digit(digits_without_check: &str) -> char {
    let mut sum = 0_u32;
    let mut triple = true;
    for byte in digits_without_check.bytes().rev() {
        let digit = (byte - b'0') as u32;
        sum += if triple { digit * 3 } else { digit };
        triple = !triple;
    }
    let check = (10 - (sum % 10)) % 10;
    char::from(b'0' + check as u8)
}

fn validate_digits(
    content: &str,
    without_checksum: usize,
    with_checksum: usize,
    label: &str,
) -> Option<String> {
    if content.len() != without_checksum && content.len() != with_checksum {
        return Some(format!(
            "{label} 需要 {without_checksum} 位数字（自动计算校验位）或 {with_checksum} 位数字（含校验位），当前 {} 位。",
            content.len()
        ));
    }
    if let Some(byte) = content.bytes().find(|byte| !byte.is_ascii_digit()) {
        return Some(format!(
            "{label} 只能包含数字，发现字符 “{}”。",
            byte as char
        ));
    }
    if content.len() == with_checksum {
        let expected = compute_check_digit(&content[..content.len() - 1]);
        if !content.ends_with(expected) {
            return Some(format!(
                "{label} 校验位错误：应为 {expected}，当前为 {}。",
                &content[content.len() - 1..]
            ));
        }
    }
    None
}

/// Per-format content rules checked before the encoder (frozen error wording).
pub fn validate_content(format: CodeFormat, content: &str) -> Result<()> {
    let message =
        if content.trim().is_empty() {
            Some("内容不能为空。".to_string())
        } else {
            match format {
                CodeFormat::Code39 => content.chars().find(|c| CODE39_FORBIDDEN.contains(*c)).map(
                    |c| {
                        format!(
                            "Code 39 不支持字符 “{c}”（该字符会被条码引擎静默丢弃，导致内容失真）。"
                        )
                    },
                ),
                CodeFormat::Ean13 => validate_digits(content, 12, 13, "EAN-13"),
                CodeFormat::Ean8 => validate_digits(content, 7, 8, "EAN-8"),
                CodeFormat::UpcA => validate_digits(content, 11, 12, "UPC-A"),
                _ => None,
            }
        };
    match message {
        Some(message) => Err(invalid("code.generate.content-invalid", message)),
        None => Ok(()),
    }
}

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

/// Render a code to a PNG image with the frozen size and quiet zone.
pub fn render(
    format: CodeFormat,
    content: &str,
    size: u32,
    ec: Option<&str>,
) -> Result<DynamicImage> {
    if !(MIN_SIZE..=MAX_SIZE).contains(&size) {
        return Err(invalid(
            "code.generate.size-invalid",
            format!("二维码边长必须在 {MIN_SIZE}–{MAX_SIZE} px 之间（默认 {DEFAULT_QR_SIZE}）。"),
        ));
    }
    validate_content(format, content)?;
    let hints = EncodeHints {
        ErrorCorrection: Some(error_correction(ec)),
        Margin: Some(
            if format == CodeFormat::Qr {
                QR_MARGIN_MODULES
            } else {
                BARCODE_MARGIN_MODULES
            }
            .to_string(),
        ),
        ..Default::default()
    };
    let height = if format == CodeFormat::Qr {
        size as i32
    } else {
        BARCODE_HEIGHT as i32
    };
    let matrix: BitMatrix = MultiFormatWriter
        .encode_with_hints(
            content,
            &format.barcode_format(),
            size as i32,
            height,
            &hints,
        )
        .map_err(|err| invalid("code.generate.encode-failed", format!("{err}")))?;
    Ok(DynamicImage::from(&matrix))
}

/// Resize a rendered bit matrix to exactly the frozen canvas size, black on white.
pub fn to_png_bytes(image: &DynamicImage, size: u32, height: u32) -> Result<Vec<u8>> {
    let scaled = image.resize_exact(size, height, imageops::FilterType::Nearest);
    let luma = scaled.to_luma8();
    let mut bytes = Vec::new();
    scaled
        .write_to(&mut Cursor::new(&mut bytes), image::ImageFormat::Png)
        .map_err(|err| invalid("code.generate.png-failed", format!("{err}")))?;
    let _ = luma; // luma kept for parity with the scan-side normalization
    Ok(bytes)
}

pub fn to_svg_bytes(image: &DynamicImage) -> Result<Vec<u8>> {
    let luma = image.to_luma8();
    let mut svg = String::from(
        "<svg xmlns=\"http://www.w3.org/2000/svg\" shape-rendering=\"crispEdges\" viewBox=\"0 0 {w} {h}\">",
    );
    svg = svg
        .replace("{w}", &luma.width().to_string())
        .replace("{h}", &luma.height().to_string());
    for y in 0..luma.height() {
        for x in 0..luma.width() {
            if luma.get_pixel(x, y)[0] < 128 {
                svg.push_str(&format!(
                    "<rect x=\"{x}\" y=\"{y}\" width=\"1\" height=\"1\" fill=\"#000000\"/>"
                ));
            }
        }
    }
    svg.push_str("</svg>");
    Ok(svg.into_bytes())
}

/// Frozen generated path: `二维码_YYYYMMDD_HHMMSS.png` / `条码_...`, batch `_001`,
/// then ordinary ` (n)` collision rule.
pub fn build_generated_path(
    output_dir: &Path,
    format: CodeFormat,
    extension: &str,
    stamp: &str,
    sequence: usize,
) -> PathBuf {
    let prefix = if format == CodeFormat::Qr {
        "二维码"
    } else {
        "条码"
    };
    let sequence_suffix = if sequence > 0 {
        format!("_{sequence:03}")
    } else {
        String::new()
    };
    resolve_conflict(output_dir.join(format!("{prefix}_{stamp}{sequence_suffix}.{extension}")))
}

pub fn resolve_conflict(target: PathBuf) -> PathBuf {
    if !target.exists() {
        return target;
    }
    let dir = target.parent().unwrap_or(Path::new(""));
    let extension = target.extension().and_then(|v| v.to_str()).unwrap_or("");
    let stem = target
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("输出");
    for n in 1..u32::MAX {
        let candidate = dir.join(format!("{stem} ({n}).{extension}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    target
}

pub fn stamp() -> String {
    use time::{OffsetDateTime, macros::format_description};
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let fmt = format_description!("[year][month][day]_[hour][minute][second]");
    now.format(&fmt)
        .unwrap_or_else(|_| "19700101_000000".into())
}

pub fn write_atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    AtomicFile::new(path, AllowOverwrite)
        .write(|file| {
            use std::io::Write;
            file.write_all(bytes)
        })
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

#[derive(Debug, Clone)]
pub struct DecodedCode {
    pub format: CodeFormat,
    pub text: String,
    pub center_x: f64,
    pub center_y: f64,
}

/// Decode with the frozen 4096 long-edge cap and 50-result cap.
pub fn decode_image(image: &DynamicImage, filter: Option<CodeFormat>) -> Result<Vec<DecodedCode>> {
    let edge = image.width().max(image.height());
    let luma: ImageBuffer<Luma<u8>, Vec<u8>> = if edge > MAX_SCAN_LONG_EDGE {
        let scale = MAX_SCAN_LONG_EDGE as f32 / edge as f32;
        let resized = image.resize(
            (image.width() as f32 * scale) as u32,
            (image.height() as f32 * scale) as u32,
            imageops::FilterType::Lanczos3,
        );
        resized.to_luma8()
    } else {
        image.to_luma8()
    };
    let mut hints = DecodeHints::default();
    if let Some(format) = filter {
        let mut formats = std::collections::HashSet::new();
        formats.insert(format.barcode_format());
        hints.PossibleFormats = Some(formats);
    }
    let (width, height) = (luma.width(), luma.height());
    let results = detect_multiple_in_luma_with_hints(luma.into_raw(), width, height, &mut hints)
        .map_err(|err| invalid("code.scan.decode-failed", format!("{err}")))?;
    let mut codes = Vec::new();
    for result in results.iter().take(MAX_RESULTS) {
        let Some(format) = CodeFormat::from_barcode_format(result.getBarcodeFormat()) else {
            continue;
        };
        let points = result.getPoints();
        let (cx, cy) = if points.is_empty() {
            (0.0, 0.0)
        } else {
            (
                points.iter().map(|p| p.x).sum::<f32>() as f64 / points.len() as f64,
                points.iter().map(|p| p.y).sum::<f32>() as f64 / points.len() as f64,
            )
        };
        codes.push(DecodedCode {
            format,
            text: result.getText().to_string(),
            center_x: cx,
            center_y: cy,
        });
    }
    Ok(codes)
}

/// Frozen scan report text.
pub fn build_report(codes: &[DecodedCode], truncated: bool) -> String {
    let mut text = format!("识别到 {} 个码", codes.len());
    if truncated {
        text.push_str(&format!("（超过 {MAX_RESULTS} 个，已截断）"));
    }
    text.push('\n');
    for (index, code) in codes.iter().enumerate() {
        text.push_str(&format!(
            "{}. [{}] {}  (中心 {:.0},{:.0})\n",
            index + 1,
            code.format.display(),
            code.text,
            code.center_x,
            code.center_y
        ));
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_parsing_matches_frozen_aliases() {
        assert_eq!(parse_format(None), Some(CodeFormat::Qr));
        assert_eq!(parse_format(Some("qrcode")), Some(CodeFormat::Qr));
        assert_eq!(parse_format(Some("CODE-128")), Some(CodeFormat::Code128));
        assert_eq!(parse_format(Some("UPC")), Some(CodeFormat::UpcA));
        assert_eq!(parse_format(Some("bogus")), None);
    }

    #[test]
    fn frozen_defaults() {
        assert_eq!(DEFAULT_QR_SIZE, 512);
        assert_eq!(BARCODE_HEIGHT, 256);
        assert_eq!((QR_MARGIN_MODULES, BARCODE_MARGIN_MODULES), (4, 10));
        assert_eq!(MAX_RESULTS, 50);
        assert_eq!(MAX_SCAN_LONG_EDGE, 4096);
        assert_eq!(MAX_BATCH_ITEMS, 1000);
        assert!(valid_error_correction(Some("H")));
        assert!(!valid_error_correction(Some("Z")));
        assert_eq!(error_correction(None), "M");
    }

    #[test]
    fn gs1_check_digits_match_zxing_oracle() {
        assert_eq!(compute_check_digit("123456789012"), '8');
        assert_eq!(compute_check_digit("1234567"), '0');
        assert_eq!(compute_check_digit("12345678901"), '2');
    }

    #[test]
    fn content_validation_ports_frozen_rules() {
        assert!(validate_content(CodeFormat::Ean13, "123456789012").is_ok());
        assert!(validate_content(CodeFormat::Ean13, "1234567890128").is_ok());
        assert!(validate_content(CodeFormat::Ean13, "1234567890123").is_err());
        assert!(validate_content(CodeFormat::Ean8, "1234567").is_ok());
        assert!(validate_content(CodeFormat::UpcA, "12345678901").is_ok());
        assert!(validate_content(CodeFormat::Code39, "ABC$").is_err());
        assert!(validate_content(CodeFormat::Qr, "  ").is_err());
        assert!(validate_content(CodeFormat::Qr, "中文测试").is_ok());
    }

    #[test]
    fn generation_and_scan_roundtrip() {
        let image = render(CodeFormat::Qr, "TinyPix 离线测试", 512, None).expect("render");
        let codes = decode_image(&image, Some(CodeFormat::Qr)).expect("decode");
        assert_eq!(codes.len(), 1);
        assert_eq!(codes[0].text, "TinyPix 离线测试");
        assert_eq!(codes[0].format, CodeFormat::Qr);
        let report = build_report(&codes, false);
        assert!(report.contains("识别到 1 个码"));
        assert!(report.contains("[QR]"));
    }

    #[test]
    fn one_dimensional_generation_works() {
        let image = render(CodeFormat::Ean13, "123456789012", 512, None).expect("render");
        assert!(image.width() > 0);
    }

    #[test]
    fn generated_path_and_conflict_rule() {
        let dir = tempfile::tempdir().expect("tempdir");
        let first = build_generated_path(dir.path(), CodeFormat::Qr, "png", "20261228_153000", 0);
        assert_eq!(first, dir.path().join("二维码_20261228_153000.png"));
        write_atomic(&first, b"png").expect("write");
        assert_eq!(
            build_generated_path(dir.path(), CodeFormat::Qr, "png", "20261228_153000", 0),
            dir.path().join("二维码_20261228_153000 (1).png")
        );
        assert_eq!(
            build_generated_path(dir.path(), CodeFormat::Code128, "png", "20261228_153000", 2),
            dir.path().join("条码_20261228_153000_002.png")
        );
    }

    #[test]
    fn svg_and_png_bytes_are_offline_encodings() {
        let image = render(CodeFormat::Qr, "abc", 64, None).expect("render");
        assert!(
            to_png_bytes(&image, 64, 64)
                .expect("png")
                .starts_with(b"\x89PNG")
        );
        let svg = String::from_utf8(to_svg_bytes(&image).expect("svg")).expect("utf8");
        assert!(svg.starts_with("<svg"));
        assert!(svg.contains("fill=\"#000000\""));
    }
}
