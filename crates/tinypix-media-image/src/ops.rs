//! Pure parameter validation, layout calculations and pixel operations for the
//! 11 image workbench tools (FEATURE-MATRIX §4 / C# `ImageOperations.cs`).

use std::{collections::VecDeque, path::PathBuf};

use image::{DynamicImage, Rgba, RgbaImage};
use serde_json::Value;
use tinypix_core::{Result, TinyPixError};

use crate::formats::{MAX_TOTAL_PIXELS, is_supported_input};

// ---------------------------------------------------------------------------
// Parameter parsing (invariant culture)
// ---------------------------------------------------------------------------

pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

pub fn parse_i32(params: &Value, key: &str, fallback: i32) -> i32 {
    scalar(params, key)
        .and_then(|raw| raw.trim().parse::<i32>().ok())
        .unwrap_or(fallback)
}

pub fn parse_f64(params: &Value, key: &str, fallback: f64) -> f64 {
    scalar(params, key)
        .and_then(|raw| raw.trim().parse::<f64>().ok())
        .unwrap_or(fallback)
}

pub fn parse_bool(params: &Value, key: &str, fallback: bool) -> bool {
    scalar(params, key)
        .map(|value| matches!(value.as_str(), "1" | "true" | "True" | "TRUE"))
        .unwrap_or(fallback)
}

fn invalid(code: impl AsRef<str>, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{}: {}", code.as_ref(), message.into()))
}

// ---------------------------------------------------------------------------
// Validation — preserves C# JobError codes
// ---------------------------------------------------------------------------

pub fn validate_inputs(inputs: &[PathBuf]) -> Result<()> {
    if inputs.is_empty() {
        return Err(invalid("image.input.empty", "请至少添加一张图片。"));
    }
    for input in inputs {
        if !input.is_file() {
            return Err(invalid(
                "image.input.missing",
                format!("输入文件不存在：{}", input.display()),
            ));
        }
        if !is_supported_input(input) {
            return Err(invalid(
                "image.input.unsupported",
                format!(
                    "不支持的图片格式：{:?}（支持 JPG/PNG/WebP/BMP/TIFF）",
                    input.extension()
                ),
            ));
        }
    }
    Ok(())
}

fn validate_quality(params: &Value, code: &str) -> Result<()> {
    if let Some(raw) = scalar(params, "quality") {
        match raw.trim().parse::<i32>() {
            Ok(quality) if (1..=100).contains(&quality) => {}
            _ => return Err(invalid(code, "质量参数必须在 1–100 之间。")),
        }
    }
    Ok(())
}

fn validate_color(params: &Value) -> Result<()> {
    for key in [
        "brightness",
        "contrast",
        "saturation",
        "temperature",
        "sharpen",
    ] {
        if let Some(raw) = scalar(params, key) {
            match raw.trim().parse::<f64>() {
                Ok(value) if (-100.0..=100.0).contains(&value) => {}
                _ => {
                    return Err(invalid(
                        format!("image.color.{key}-out-of-range"),
                        format!("{key} 必须在 -100–100 之间。"),
                    ));
                }
            }
        }
    }
    Ok(())
}

pub fn validate_crop(params: &Value, width: u32, height: u32) -> Result<()> {
    let x = parse_i32(params, "x", 0);
    let y = parse_i32(params, "y", 0);
    let w = parse_i32(params, "width", 0);
    let h = parse_i32(params, "height", 0);
    if x < 0 || y < 0 {
        return Err(invalid("image.crop.origin-negative", "裁切起点不能为负。"));
    }
    if w < 0 || h < 0 {
        return Err(invalid("image.crop.size-negative", "裁切尺寸不能为负。"));
    }
    if w > 32_768 || h > 32_768 {
        return Err(invalid(
            "image.crop.size-out-of-range",
            "裁切尺寸必须在 1–32768 px 之间。",
        ));
    }
    if w > 0 && h > 0 && (x as u64 + w as u64 > width as u64 || y as u64 + h as u64 > height as u64)
    {
        return Err(invalid(
            "image.crop.out-of-bounds",
            "裁切区域超出图片边界。",
        ));
    }
    Ok(())
}

pub fn validate(tool_id: &str, inputs: &[PathBuf], params: &Value) -> Result<()> {
    validate_inputs(inputs)?;
    match tool_id {
        "image.resize" => {
            let has_w = scalar(params, "width").is_some();
            let has_h = scalar(params, "height").is_some();
            let has_pct = scalar(params, "percentage").is_some();
            if !has_w && !has_h && !has_pct {
                return Err(invalid(
                    "image.resize.missing-size",
                    "请指定目标宽度、高度或缩放百分比。",
                ));
            }
            for key in ["width", "height"] {
                if let Some(raw) = scalar(params, key) {
                    match raw.trim().parse::<i32>() {
                        Ok(v) if (1..=32_768).contains(&v) => {}
                        _ => {
                            return Err(invalid(
                                "image.resize.size-out-of-range",
                                "宽高必须在 1–32768 px 之间。",
                            ));
                        }
                    }
                }
            }
            if let Some(raw) = scalar(params, "percentage") {
                match raw.trim().parse::<f64>() {
                    Ok(v) if (1.0..=1000.0).contains(&v) => {}
                    _ => {
                        return Err(invalid(
                            "image.resize.percentage-out-of-range",
                            "缩放百分比必须在 1–1000 之间。",
                        ));
                    }
                }
            }
        }
        "image.crop" => {
            // Dimensional checks need pixel dimensions; validate signs/upper bounds here.
            validate_crop(params, u32::MAX, u32::MAX)?;
        }
        "image.transform" => {
            if let Some(raw) = scalar(params, "rotate") {
                match raw.trim().parse::<f64>() {
                    Ok(v) if (-180.0..=180.0).contains(&v) => {}
                    _ => {
                        return Err(invalid(
                            "image.transform.angle-out-of-range",
                            "旋转角度必须在 -180°–180° 之间。",
                        ));
                    }
                }
            }
        }
        "image.convert" => {
            if !crate::formats::is_supported_output_format(scalar(params, "format").as_deref()) {
                return Err(invalid(
                    "image.convert.format-unsupported",
                    "请选择受支持的输出格式（JPG/PNG/WebP/BMP/TIFF/GIF）。",
                ));
            }
            validate_quality(params, "image.convert.quality-out-of-range")?;
        }
        "image.compress" => validate_quality(params, "image.compress.quality-out-of-range")?,
        "image.color" => validate_color(params)?,
        "image.watermark" => {
            let has_text = scalar(params, "text").is_some();
            let has_image = scalar(params, "watermark").is_some();
            if !has_text && !has_image {
                // Frozen default text "TinyPix" applies.
            }
            if let Some(path) = scalar(params, "watermark") {
                if !PathBuf::from(&path).is_file() {
                    return Err(invalid(
                        "image.watermark.missing",
                        format!("水印图片不存在：{path}"),
                    ));
                }
            }
            if let Some(raw) = scalar(params, "opacity") {
                match raw.trim().parse::<i32>() {
                    Ok(v) if (0..=100).contains(&v) => {}
                    _ => {
                        return Err(invalid(
                            "image.watermark.opacity-out-of-range",
                            "不透明度必须在 0–100 之间。",
                        ));
                    }
                }
            }
        }
        "image.exif" => {
            let mode = scalar(params, "mode").unwrap_or_else(|| "view".to_string());
            if !mode.eq_ignore_ascii_case("view") && !mode.eq_ignore_ascii_case("clean") {
                return Err(invalid(
                    "image.exif.mode-unsupported",
                    "模式必须是 view 或 clean。",
                ));
            }
        }
        "image.collage" => {
            if inputs.len() < 2 {
                return Err(invalid("image.collage.too-few", "拼图至少需要 2 张图片。"));
            }
            if let Some(raw) = scalar(params, "columns") {
                match raw.trim().parse::<i32>() {
                    Ok(v) if (1..=10).contains(&v) => {}
                    _ => {
                        return Err(invalid(
                            "image.collage.columns-out-of-range",
                            "列数必须在 1–10 之间。",
                        ));
                    }
                }
            }
            if let Some(raw) = scalar(params, "gap") {
                match raw.trim().parse::<i32>() {
                    Ok(v) if v >= 0 => {}
                    _ => return Err(invalid("image.collage.gap-out-of-range", "间距不能为负。")),
                }
            }
        }
        "image.batch" => {
            validate_color(params)?;
            validate_quality(params, "image.convert.quality-out-of-range")?;
            if let Some(raw) = scalar(params, "width") {
                if raw
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .map(|v| !(1..=32_768).contains(&v))
                    .unwrap_or(true)
                {
                    return Err(invalid(
                        "image.resize.size-out-of-range",
                        "宽高必须在 1–32768 px 之间。",
                    ));
                }
            }
            if let Some(raw) = scalar(params, "height") {
                if raw
                    .trim()
                    .parse::<i32>()
                    .ok()
                    .map(|v| !(1..=32_768).contains(&v))
                    .unwrap_or(true)
                {
                    return Err(invalid(
                        "image.resize.size-out-of-range",
                        "宽高必须在 1–32768 px 之间。",
                    ));
                }
            }
        }
        "image.background" => {
            let mode = scalar(params, "mode").unwrap_or_else(|| "remove".to_string());
            if !mode.eq_ignore_ascii_case("remove") && !mode.eq_ignore_ascii_case("replace") {
                return Err(invalid(
                    "image.background.mode-unsupported",
                    "模式必须是 remove 或 replace。",
                ));
            }
            if let Some(raw) = scalar(params, "fuzz") {
                match raw.trim().parse::<i32>() {
                    Ok(v) if (0..=100).contains(&v) => {}
                    _ => {
                        return Err(invalid(
                            "image.background.fuzz-out-of-range",
                            "容差必须在 0–100 之间。",
                        ));
                    }
                }
            }
        }
        _ => return Err(TinyPixError::UnsupportedTool(tool_id.to_string())),
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Layout calculations (pure, unit-testable against frozen matrix defaults)
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ResizePlan {
    pub width: u32,
    pub height: u32,
}

pub fn resize_plan(src_w: u32, src_h: u32, params: &Value) -> Result<ResizePlan> {
    let lock_aspect = parse_bool(params, "lockAspect", true);
    let no_upscale = parse_bool(params, "noUpscale", true);
    let percentage = parse_f64(params, "percentage", 0.0);
    let req_w = parse_i32(params, "width", 0);
    let req_h = parse_i32(params, "height", 0);

    let (mut width, mut height) = if percentage > 0.0 {
        (
            (src_w as f64 * percentage / 100.0).round() as u32,
            (src_h as f64 * percentage / 100.0).round() as u32,
        )
    } else if req_w > 0 && req_h > 0 {
        if lock_aspect {
            let scale = (req_w as f64 / src_w as f64).min(req_h as f64 / src_h as f64);
            (
                (src_w as f64 * scale).round() as u32,
                (src_h as f64 * scale).round() as u32,
            )
        } else {
            (req_w as u32, req_h as u32)
        }
    } else if req_w > 0 {
        let scale = req_w as f64 / src_w as f64;
        (req_w as u32, (src_h as f64 * scale).round().max(1.0) as u32)
    } else if req_h > 0 {
        let scale = req_h as f64 / src_h as f64;
        ((src_w as f64 * scale).round().max(1.0) as u32, req_h as u32)
    } else {
        return Err(invalid(
            "image.resize.missing-size",
            "请指定目标宽度、高度或缩放百分比。",
        ));
    };

    width = width.max(1);
    height = height.max(1);
    if no_upscale {
        width = width.min(src_w);
        height = height.min(src_h);
    }
    if width as u64 * height as u64 > MAX_TOTAL_PIXELS {
        return Err(invalid(
            "image.resize.pixel-cap",
            "输出总像素超过 100 MP 上限。",
        ));
    }
    Ok(ResizePlan { width, height })
}

#[derive(Debug, Clone, Copy, Default)]
pub struct ColorSettings {
    pub brightness: f64,
    pub contrast: f64,
    pub saturation: f64,
    pub temperature: f64,
    pub sharpen: f64,
    pub auto_enhance: bool,
}

pub fn color_settings(params: &Value) -> ColorSettings {
    ColorSettings {
        brightness: parse_f64(params, "brightness", 0.0),
        contrast: parse_f64(params, "contrast", 0.0),
        saturation: parse_f64(params, "saturation", 0.0),
        temperature: parse_f64(params, "temperature", 0.0),
        sharpen: parse_f64(params, "sharpen", 0.0),
        auto_enhance: parse_bool(params, "autoEnhance", false),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct WatermarkPlan {
    pub font_size: u32,
    pub margin: u32,
    pub opacity: u8,
    pub tile: bool,
}

pub fn watermark_plan(width: u32, height: u32, params: &Value) -> WatermarkPlan {
    let short_side = width.min(height);
    let font_size = ((short_side as f64 * 0.04).round() as u32).clamp(16, 192);
    let margin = ((short_side as f64 * 0.03).round() as u32).max(1);
    let opacity = (parse_i32(params, "opacity", 70).clamp(0, 100) * 255 / 100) as u8;
    WatermarkPlan {
        font_size,
        margin,
        opacity,
        tile: parse_bool(params, "tile", false),
    }
}

#[derive(Debug, Clone, Copy)]
pub struct CollageLayout {
    pub page_width: u32,
    pub page_height: u32,
    pub columns: u32,
    pub gap: u32,
    pub margin: u32,
}

/// Frozen contact-sheet default: A4 portrait 2480×3508, 3 columns, gap 24, margin 48.
pub fn collage_layout(params: &Value, contact_sheet: bool) -> CollageLayout {
    if contact_sheet {
        CollageLayout {
            page_width: 2480,
            page_height: 3508,
            columns: parse_i32(params, "columns", 3).clamp(1, 10) as u32,
            gap: parse_i32(params, "gap", 24).max(0) as u32,
            margin: 48,
        }
    } else {
        CollageLayout {
            page_width: 0,
            page_height: 0,
            columns: parse_i32(params, "columns", 2).clamp(1, 10) as u32,
            gap: parse_i32(params, "gap", 24).max(0) as u32,
            margin: 0,
        }
    }
}

pub fn parse_color(text: Option<&str>) -> Option<Rgba<u8>> {
    let raw = text?.trim();
    match raw.to_ascii_lowercase().as_str() {
        "white" | "白" | "白色" => return Some(Rgba([255, 255, 255, 255])),
        "black" | "黑" | "黑色" => return Some(Rgba([0, 0, 0, 255])),
        "blue" | "蓝" | "蓝色" => return Some(Rgba([0, 0, 255, 255])),
        "red" | "红" | "红色" => return Some(Rgba([255, 0, 0, 255])),
        "transparent" | "透明" => return Some(Rgba([0, 0, 0, 0])),
        _ => {}
    }
    let hex = raw.strip_prefix('#')?;
    if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        Some(Rgba([r, g, b, 255]))
    } else if hex.len() == 8 {
        let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
        let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
        Some(Rgba([r, g, b, a]))
    } else {
        None
    }
}

// ---------------------------------------------------------------------------
// Pixel operations (on RgbaImage)
// ---------------------------------------------------------------------------

pub fn flatten_alpha(img: &RgbaImage, background: Rgba<u8>) -> image::RgbImage {
    image::RgbImage::from_fn(img.width(), img.height(), |x, y| {
        let src = img.get_pixel(x, y);
        let a = src[3] as f64 / 255.0;
        image::Rgb([
            ((src[0] as f64 * a) + (background[0] as f64 * (1.0 - a))).round() as u8,
            ((src[1] as f64 * a) + (background[1] as f64 * (1.0 - a))).round() as u8,
            ((src[2] as f64 * a) + (background[2] as f64 * (1.0 - a))).round() as u8,
        ])
    })
}

/// Frozen auto-enhance: 0.5% contrast stretch per channel (AutoLevel equivalent).
fn auto_level(img: &mut RgbaImage) {
    for channel in 0..3 {
        let mut values: Vec<u8> = img.pixels().map(|p| p[channel]).collect();
        if values.is_empty() {
            return;
        }
        values.sort_unstable();
        let low = values[(values.len() as f64 * 0.005) as usize];
        let high = values[((values.len() as f64 * 0.995) as usize).min(values.len() - 1)];
        if high <= low {
            continue;
        }
        for pixel in img.pixels_mut() {
            let value = (pixel[channel] as f64 - low as f64) * 255.0 / (high - low) as f64;
            pixel[channel] = value.clamp(0.0, 255.0).round() as u8;
        }
    }
}

pub fn apply_color(img: &mut RgbaImage, settings: ColorSettings) {
    if settings.auto_enhance {
        auto_level(img);
    }
    if settings.brightness != 0.0
        || settings.contrast != 0.0
        || settings.saturation != 0.0
        || settings.temperature != 0.0
    {
        let brightness = settings.brightness * 1.275;
        let contrast = 1.0 + settings.contrast / 100.0;
        let saturation = 1.0 + settings.saturation / 100.0;
        let temperature = settings.temperature * 0.6;
        for pixel in img.pixels_mut() {
            let mut rgb = [pixel[0] as f64, pixel[1] as f64, pixel[2] as f64];
            for channel in &mut rgb {
                *channel = ((*channel - 128.0) * contrast + 128.0 + brightness).clamp(0.0, 255.0);
            }
            let luma = 0.299 * rgb[0] + 0.587 * rgb[1] + 0.114 * rgb[2];
            for channel in &mut rgb {
                *channel = (luma + (*channel - luma) * saturation).clamp(0.0, 255.0);
            }
            rgb[0] = (rgb[0] + temperature).clamp(0.0, 255.0);
            rgb[2] = (rgb[2] - temperature).clamp(0.0, 255.0);
            pixel[0] = rgb[0].round() as u8;
            pixel[1] = rgb[1].round() as u8;
            pixel[2] = rgb[2].round() as u8;
        }
    }
    if settings.sharpen > 0.0 {
        let radius = 1.0 + (settings.sharpen / 100.0) * 2.0;
        let blurred = imageproc::filter::gaussian_blur_f32(img, radius as f32);
        for (dst, src) in img.pixels_mut().zip(blurred.pixels()) {
            for c in 0..3 {
                let value = dst[c] as f32
                    + (dst[c] as f32 - src[c] as f32) * (settings.sharpen as f32 / 100.0);
                dst[c] = value.clamp(0.0, 255.0).round() as u8;
            }
        }
    }
}

/// Deterministic border-sampling colour-key removal (C# `ImageOperations.RemoveBackground`).
pub fn remove_background(img: &mut RgbaImage, fuzz: u8, replacement: Option<Rgba<u8>>) {
    let (width, height) = img.dimensions();
    if width == 0 || height == 0 {
        return;
    }
    let mut samples: Vec<Rgba<u8>> = Vec::new();
    for x in 0..width {
        samples.push(*img.get_pixel(x, 0));
        samples.push(*img.get_pixel(x, height - 1));
    }
    for y in 0..height {
        samples.push(*img.get_pixel(0, y));
        samples.push(*img.get_pixel(width - 1, y));
    }
    let reference = dominant_color(&samples);
    let tolerance = (fuzz as i32 * 3).max(12);
    let mut visited = vec![false; (width as usize) * (height as usize)];
    let mut queue = VecDeque::new();
    let mut enqueue = |x: u32, y: u32, queue: &mut VecDeque<(u32, u32)>| {
        let idx = (y as usize) * (width as usize) + (x as usize);
        if !visited[idx] {
            visited[idx] = true;
            queue.push_back((x, y));
        }
    };
    for x in 0..width {
        enqueue(x, 0, &mut queue);
        enqueue(x, height - 1, &mut queue);
    }
    for y in 0..height {
        enqueue(0, y, &mut queue);
        enqueue(width - 1, y, &mut queue);
    }
    while let Some((x, y)) = queue.pop_front() {
        let pixel = *img.get_pixel(x, y);
        let distance = (pixel[0] as i32 - reference[0] as i32).abs()
            + (pixel[1] as i32 - reference[1] as i32).abs()
            + (pixel[2] as i32 - reference[2] as i32).abs();
        if distance > tolerance {
            continue;
        }
        let replacement = replacement.unwrap_or(Rgba([0, 0, 0, 0]));
        img.put_pixel(x, y, replacement);
        if x > 0 {
            enqueue(x - 1, y, &mut queue);
        }
        if x + 1 < width {
            enqueue(x + 1, y, &mut queue);
        }
        if y > 0 {
            enqueue(x, y - 1, &mut queue);
        }
        if y + 1 < height {
            enqueue(x, y + 1, &mut queue);
        }
    }
}

fn dominant_color(samples: &[Rgba<u8>]) -> Rgba<u8> {
    let mut buckets: std::collections::HashMap<[u8; 3], usize> = std::collections::HashMap::new();
    for pixel in samples {
        let key = [pixel[0] / 16, pixel[1] / 16, pixel[2] / 16];
        *buckets.entry(key).or_insert(0) += 1;
    }
    let best = buckets
        .into_iter()
        .max_by_key(|(_, count)| *count)
        .map(|(key, _)| key)
        .unwrap_or([15, 15, 15]);
    Rgba([best[0] * 16 + 8, best[1] * 16 + 8, best[2] * 16 + 8, 255])
}

pub fn overlay_logo(base: &mut RgbaImage, logo: &DynamicImage, margin: u32, opacity: u8) {
    let mut logo = logo.to_rgba8();
    if opacity < 255 {
        for pixel in logo.pixels_mut() {
            pixel[3] = ((pixel[3] as u16 * opacity as u16) / 255) as u8;
        }
    }
    let x = base
        .width()
        .saturating_sub(logo.width())
        .saturating_sub(margin);
    let y = base
        .height()
        .saturating_sub(logo.height())
        .saturating_sub(margin);
    image::imageops::overlay(base, &logo, x as i64, y as i64);
}

/// 5x7 ASCII bitmap glyphs for the default "TinyPix" text watermark (offline,
/// license-free; non-ASCII text requires a bundled OFL font in a later pass).
const GLYPHS: &[(&u8, &[u8; 7])] = &[
    (&b'T', &[0x7F, 0x08, 0x08, 0x08, 0x08, 0x08, 0x08]),
    (&b'i', &[0x08, 0x00, 0x18, 0x08, 0x08, 0x08, 0x1C]),
    (&b'n', &[0x00, 0x00, 0x78, 0x48, 0x48, 0x48, 0x48]),
    (&b'y', &[0x00, 0x00, 0x48, 0x48, 0x48, 0x38, 0x08]),
    (&b'P', &[0x78, 0x48, 0x48, 0x78, 0x40, 0x40, 0x40]),
    (&b'x', &[0x00, 0x00, 0x48, 0x30, 0x30, 0x48, 0x48]),
    (&b' ', &[0x00; 7]),
];

pub fn draw_ascii_watermark(img: &mut RgbaImage, text: &str, plan: WatermarkPlan) -> Result<()> {
    if text.is_empty() || !text.is_ascii() {
        return Err(invalid(
            "image.watermark.unsupported-glyphs",
            "当前离线位图字体仅支持 ASCII 文字水印；中文水印需随包开源字体。",
        ));
    }
    let scale = (plan.font_size / 8).max(1);
    let char_w = 6 * scale;
    let char_h = 7 * scale;
    let text_w = text.len() as u32 * char_w;
    let origin_x = img
        .width()
        .saturating_sub(text_w)
        .saturating_sub(plan.margin);
    let origin_y = img
        .height()
        .saturating_sub(char_h)
        .saturating_sub(plan.margin);
    let glyph_for = |ch: &u8| {
        GLYPHS
            .iter()
            .find(|(key, _)| *key == ch)
            .map(|(_, bits)| *bits)
    };

    for (index, byte) in text.as_bytes().iter().enumerate() {
        let Some(bits) = glyph_for(byte) else {
            continue;
        };
        let gx = origin_x + index as u32 * char_w;
        for (row, line) in bits.iter().enumerate().take(7) {
            for col in 0..5 {
                if line & (1 << (4 - col)) == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let px = gx + col as u32 * scale + sx;
                        let py = origin_y + row as u32 * scale + sy;
                        if px < img.width() && py < img.height() {
                            let pixel = img.get_pixel_mut(px, py);
                            *pixel = Rgba([255, 255, 255, plan.opacity]);
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

pub fn apply_transform(img: &mut DynamicImage, params: &Value) {
    let angle = parse_f64(params, "rotate", 0.0);
    if (angle - 90.0).abs() < 1e-6 {
        *img = img.rotate90();
    } else if angle.abs() == 180.0 {
        *img = img.rotate180();
    } else if (angle + 90.0).abs() < 1e-6 {
        *img = img.rotate270();
    } else if angle.abs() > 1e-6 {
        use imageproc::geometric_transformations::{Interpolation, rotate_about_center};
        let rgba = img.to_rgba8();
        let radians = angle.to_radians() as f32;
        let rotated = rotate_about_center(
            &rgba,
            radians,
            Interpolation::Bilinear,
            Rgba([255, 255, 255, 0]),
        );
        let cos = radians.cos().abs();
        let sin = radians.sin().abs();
        let new_w = ((rgba.height() as f32 * sin) + (rgba.width() as f32 * cos)).ceil() as u32;
        let new_h = ((rgba.width() as f32 * sin) + (rgba.height() as f32 * cos)).ceil() as u32;
        let mut canvas = RgbaImage::from_pixel(new_w, new_h, Rgba([255, 255, 255, 0]));
        image::imageops::overlay(
            &mut canvas,
            &rotated,
            (new_w as i64 - rotated.width() as i64) / 2,
            (new_h as i64 - rotated.height() as i64) / 2,
        );
        *img = DynamicImage::ImageRgba8(canvas);
    }
    if parse_bool(params, "flipH", false) {
        *img = img.fliph();
    }
    if parse_bool(params, "flipV", false) {
        *img = img.flipv();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resize_respects_aspect_no_upscale_and_pixel_cap() {
        let p = serde_json::json!({"width": 200, "height": 200});
        assert_eq!(
            resize_plan(100, 50, &p).expect("plan"),
            ResizePlan {
                width: 100,
                height: 50
            }
        );
        let p = serde_json::json!({"width": 400, "noUpscale": false});
        assert_eq!(
            resize_plan(100, 50, &p).expect("plan"),
            ResizePlan {
                width: 400,
                height: 200
            }
        );
        let p = serde_json::json!({"percentage": 50});
        assert_eq!(
            resize_plan(100, 50, &p).expect("plan"),
            ResizePlan {
                width: 50,
                height: 25
            }
        );
        let p = serde_json::json!({"width": 20000, "height": 20000, "lockAspect": false, "noUpscale": false});
        assert!(resize_plan(100, 50, &p).is_err());
    }

    #[test]
    fn frozen_defaults_for_watermark_and_contact_sheet() {
        let plan = watermark_plan(1000, 800, &serde_json::json!({}));
        assert_eq!(plan.font_size, 32);
        assert_eq!(plan.margin, 24);
        assert_eq!(plan.opacity, (70 * 255 / 100) as u8);
        let layout = collage_layout(&serde_json::json!({}), true);
        assert_eq!(
            (
                layout.page_width,
                layout.page_height,
                layout.columns,
                layout.gap,
                layout.margin
            ),
            (2480, 3508, 3, 24, 48)
        );
        let grid = collage_layout(&serde_json::json!({}), false);
        assert_eq!((grid.columns, grid.gap), (2, 24));
    }

    #[test]
    fn color_and_hex_parsing() {
        assert_eq!(parse_color(Some("white")), Some(Rgba([255, 255, 255, 255])));
        assert_eq!(parse_color(Some("蓝")), Some(Rgba([0, 0, 255, 255])));
        assert_eq!(
            parse_color(Some("#112233")),
            Some(Rgba([0x11, 0x22, 0x33, 255]))
        );
        assert_eq!(
            parse_color(Some("#80112233")),
            Some(Rgba([0x11, 0x22, 0x33, 0x80]))
        );
        assert_eq!(parse_color(Some("nope")), None);
        let settings = color_settings(&serde_json::json!({"brightness": 10, "autoEnhance": "1"}));
        assert_eq!(settings.brightness, 10.0);
        assert!(settings.auto_enhance);
    }

    #[test]
    fn background_removal_clears_border_key() {
        let mut img = RgbaImage::from_pixel(16, 16, Rgba([255, 255, 255, 255]));
        for y in 4..12 {
            for x in 4..12 {
                img.put_pixel(x, y, Rgba([20, 40, 60, 255]));
            }
        }
        remove_background(&mut img, 10, None);
        assert_eq!(img.get_pixel(0, 0)[3], 0);
        assert_eq!(img.get_pixel(8, 8), &Rgba([20, 40, 60, 255]));
    }

    #[test]
    fn default_ascii_watermark_draws_pixels() {
        let mut img = RgbaImage::from_pixel(160, 120, Rgba([10, 10, 10, 255]));
        let plan = watermark_plan(160, 120, &serde_json::json!({}));
        draw_ascii_watermark(&mut img, "TinyPix", plan).expect("draw");
        assert!(img.pixels().any(|p| p[3] > 0));
    }
}
