//! P4a: Rust equivalent of the 11 C# image workbench handlers
//! (`src/TinyPix.Media/Images/`), built on mature `image`, `imageproc` and
//! `kamadak-exif` crates. Per-file failure isolation matches the frozen
//! 「单项失败继续」 rule.

pub mod formats;
pub mod naming;
pub mod ops;

use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::Arc,
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use exif::Reader;
use image::{
    DynamicImage, ExtendedColorType, ImageEncoder, ImageFormat, RgbaImage,
    codecs::{
        jpeg::JpegEncoder,
        png::{CompressionType, FilterType, PngEncoder},
        webp::WebPEncoder,
    },
};
use tinypix_core::jobs::BoxFuture;
use tinypix_core::{
    JobExecutor, JobProgress, JobRequest, JobStatus, PortablePaths, Result, TinyPixError,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;
use tracing::warn;

use crate::{formats::source_extension, ops::ColorSettings};

const IMAGE_TOOLS: &[&str] = &[
    "image.resize",
    "image.crop",
    "image.transform",
    "image.convert",
    "image.compress",
    "image.color",
    "image.watermark",
    "image.exif",
    "image.collage",
    "image.batch",
    "image.background",
];

#[derive(Clone, Default)]
pub struct ImageExecutor;

pub fn image_executor() -> Arc<dyn JobExecutor> {
    Arc::new(ImageExecutor)
}

fn output_suffix(tool_id: &str, params: &serde_json::Value) -> &'static str {
    match tool_id {
        "image.resize" => "_缩放",
        "image.crop" => "_裁切",
        "image.transform" => {
            if ops::parse_bool(params, "flipH", false) || ops::parse_bool(params, "flipV", false) {
                "_翻转"
            } else {
                "_旋转"
            }
        }
        "image.convert" => "_转换",
        "image.compress" => "_压缩",
        "image.color" => "_调色",
        "image.watermark" => "_水印",
        "image.exif" => "_已清理",
        "image.collage" => {
            if ops::parse_bool(params, "contactSheet", false) {
                "_联系表_001"
            } else {
                "_拼图"
            }
        }
        "image.batch" => "_批量",
        "image.background" => "_背景",
        _ => "_处理",
    }
}

fn load_auto_orient(path: &Path) -> Result<DynamicImage> {
    let img = image::open(path).map_err(|err| {
        TinyPixError::Validation(format!("无法读取图片 {}: {err}", path.display()))
    })?;
    let orientation = File::open(path)
        .ok()
        .and_then(|mut file| {
            Reader::new()
                .read_from_container(&mut BufReader::new(&mut file))
                .ok()
        })
        .and_then(|exif| {
            exif.get_field(exif::Tag::Orientation, exif::In::PRIMARY)
                .and_then(|field| field.value.get_uint(0))
        })
        .unwrap_or(1) as u16;
    Ok(match orientation {
        2 => img.fliph(),
        3 => img.rotate180(),
        4 => img.flipv(),
        5 => img.rotate90().fliph(),
        6 => img.rotate90(),
        7 => img.rotate270().fliph(),
        8 => img.rotate270(),
        _ => img,
    })
}

fn default_quality(tool_id: &str, params: &serde_json::Value) -> u8 {
    let fallback = if tool_id == "image.compress" { 82 } else { 90 };
    ops::scalar(params, "quality")
        .and_then(|raw| raw.trim().parse::<u8>().ok())
        .map(|value| value.clamp(1, 100))
        .unwrap_or(fallback)
}

fn save_tuned(img: &DynamicImage, output: &Path, format: ImageFormat, quality: u8) -> Result<()> {
    let parent = output
        .parent()
        .ok_or_else(|| TinyPixError::PortableBoundary("输出路径无效".into()))?;
    std::fs::create_dir_all(parent)?;
    let owned_rgb = (format == ImageFormat::Jpeg).then(|| img.to_rgb8());
    let effective = owned_rgb
        .as_ref()
        .map(|rgb| DynamicImage::ImageRgb8(rgb.clone()))
        .unwrap_or_else(|| img.clone());
    let color: ExtendedColorType = effective.color().into();
    AtomicFile::new(output, AllowOverwrite)
        .write(|file| -> std::io::Result<()> {
            let encoded = match format {
                ImageFormat::Jpeg => JpegEncoder::new_with_quality(file, quality).write_image(
                    effective.as_bytes(),
                    effective.width(),
                    effective.height(),
                    color,
                ),
                ImageFormat::Png => {
                    PngEncoder::new_with_quality(file, CompressionType::Best, FilterType::Adaptive)
                        .write_image(
                            effective.as_bytes(),
                            effective.width(),
                            effective.height(),
                            color,
                        )
                }
                // `image 0.25` ships lossless WebP encoding; lossy quality tuning
                // requires the libwebp crate and remains a documented P4 delta.
                ImageFormat::WebP => WebPEncoder::new_lossless(file).write_image(
                    effective.as_bytes(),
                    effective.width(),
                    effective.height(),
                    color,
                ),
                _ => effective.write_to(file, format),
            };
            encoded.map_err(std::io::Error::other)
        })
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

fn format_for_request(
    tool_id: &str,
    params: &serde_json::Value,
    source: &Path,
) -> Result<(ImageFormat, String)> {
    if tool_id == "image.convert" {
        let name = ops::scalar(params, "format").unwrap_or_default();
        let format = formats::resolve_output_format(&name).ok_or_else(|| {
            TinyPixError::Validation("image.convert.format-unsupported: 不支持的输出格式".into())
        })?;
        Ok((format, formats::extension_for(&name)))
    } else {
        let ext = source_extension(source);
        let format = formats::resolve_output_format(&ext).unwrap_or(ImageFormat::Png);
        Ok((format, ext))
    }
}

fn resolve_flatten_background(
    params: &serde_json::Value,
    format: ImageFormat,
) -> Option<image::Rgba<u8>> {
    if formats::supports_alpha(format) {
        return None;
    }
    ops::parse_color(ops::scalar(params, "background").as_deref())
        .or(Some(image::Rgba([255, 255, 255, 255])))
}

fn process_batch(img: &mut DynamicImage, params: &serde_json::Value) -> Result<()> {
    // Frozen order: AutoOrient (done at load) → crop → resize → color → watermark.
    if ops::scalar(params, "x").is_some()
        || ops::scalar(params, "y").is_some()
        || ops::scalar(params, "cropWidth").is_some()
    {
        let x = ops::parse_i32(params, "x", 0);
        let y = ops::parse_i32(params, "y", 0);
        let w = ops::parse_i32(params, "cropWidth", ops::parse_i32(params, "width", 0));
        let h = ops::parse_i32(params, "cropHeight", ops::parse_i32(params, "height", 0));
        if w >= 16
            && h >= 16
            && x >= 0
            && y >= 0
            && (x as u64 + w as u64 <= img.width() as u64)
            && (y as u64 + h as u64 <= img.height() as u64)
        {
            *img = img.crop_imm(x as u32, y as u32, w as u32, h as u32);
        }
    }
    if ops::scalar(params, "width").is_some()
        || ops::scalar(params, "height").is_some()
        || ops::scalar(params, "percentage").is_some()
    {
        let plan = ops::resize_plan(img.width(), img.height(), params)?;
        *img = img.resize_exact(
            plan.width,
            plan.height,
            image::imageops::FilterType::Lanczos3,
        );
    }
    let settings = ops::color_settings(params);
    if settings.brightness != 0.0
        || settings.contrast != 0.0
        || settings.saturation != 0.0
        || settings.temperature != 0.0
        || settings.sharpen != 0.0
        || settings.auto_enhance
    {
        let mut rgba = img.to_rgba8();
        ops::apply_color(&mut rgba, settings);
        *img = DynamicImage::ImageRgba8(rgba);
    }
    if let Some(text) = ops::scalar(params, "text") {
        let plan = ops::watermark_plan(img.width(), img.height(), params);
        let mut rgba = img.to_rgba8();
        ops::draw_ascii_watermark(&mut rgba, &text, plan)?;
        *img = DynamicImage::ImageRgba8(rgba);
    }
    Ok(())
}

fn render_collage(
    inputs: &[PathBuf],
    params: &serde_json::Value,
) -> Result<(DynamicImage, &'static str)> {
    let contact_sheet = ops::parse_bool(params, "contactSheet", false);
    let layout = ops::collage_layout(params, contact_sheet);
    let images: Vec<DynamicImage> = inputs
        .iter()
        .map(|path| load_auto_orient(path))
        .collect::<Result<Vec<_>>>()?;
    let cell_w = images.iter().map(DynamicImage::width).max().unwrap_or(1);
    let cell_h = images.iter().map(DynamicImage::height).max().unwrap_or(1);
    let rows = (images.len() as u32).div_ceil(layout.columns).max(1);
    let page_w = if contact_sheet {
        layout.page_width
    } else {
        layout.columns * cell_w + (layout.columns + 1) * layout.gap
    };
    let page_h = if contact_sheet {
        layout.page_height
    } else {
        rows * cell_h + (rows + 1) * layout.gap
    };
    let mut canvas = RgbaImage::from_pixel(page_w, page_h, image::Rgba([255, 255, 255, 255]));
    let inner_w = (page_w.saturating_sub(2 * layout.margin))
        .min(layout.columns * cell_w + (layout.columns - 1) * layout.gap);
    let thumb_w = (inner_w / layout.columns).max(1);
    let thumb_h = ((thumb_w as f64 * cell_h as f64 / cell_w as f64).round() as u32).max(1);
    for (index, image) in images.iter().enumerate() {
        let col = index as u32 % layout.columns;
        let row = index as u32 / layout.columns;
        let x = layout.margin + col * (thumb_w + layout.gap);
        let y = layout.margin + row * (thumb_h + layout.gap);
        if x + thumb_w > page_w || y + thumb_h > page_h {
            break;
        }
        let thumb = image
            .resize_exact(thumb_w, thumb_h, image::imageops::FilterType::Lanczos3)
            .to_rgba8();
        image::imageops::overlay(&mut canvas, &thumb, x as i64, y as i64);
    }
    Ok((
        DynamicImage::ImageRgba8(canvas),
        if contact_sheet {
            "_联系表_001"
        } else {
            "_拼图"
        },
    ))
}

fn exif_report(input: &Path) -> String {
    let report = File::open(input)
        .ok()
        .and_then(|mut file| {
            Reader::new()
                .read_from_container(&mut BufReader::new(&mut file))
                .ok()
        })
        .and_then(|reader| {
            let exif = reader;
            let mut lines = vec![format!("文件: {}", input.file_name()?.to_string_lossy())];
            for field in exif.fields() {
                lines.push(format!(
                    "{}: {}",
                    field.tag,
                    field.value.display_as(field.tag)
                ));
            }
            Some(lines.join("\n"))
        })
        .unwrap_or_else(|| {
            format!(
                "文件: {}（无 EXIF）",
                input.file_name().unwrap_or_default().to_string_lossy()
            )
        });
    format!("{report}\n")
}

fn process_one(
    tool_id: &str,
    input: &Path,
    output_dir: &Path,
    params: &serde_json::Value,
    common: &mut ColorSettings,
) -> Result<Option<PathBuf>> {
    let mut img = load_auto_orient(input)?;
    let (format, ext) = format_for_request(tool_id, params, input)?;

    if tool_id == "image.exif"
        && ops::scalar(params, "mode")
            .map(|mode| mode.eq_ignore_ascii_case("view"))
            .unwrap_or(true)
    {
        let report = exif_report(input);
        let output = naming::build_output_path(input, "_EXIF", "txt", output_dir);
        std::fs::write(&output, report)?;
        return Ok(Some(output));
    }

    match tool_id {
        "image.resize" => {
            let plan = ops::resize_plan(img.width(), img.height(), params)?;
            img = img.resize_exact(
                plan.width,
                plan.height,
                image::imageops::FilterType::Lanczos3,
            );
        }
        "image.crop" => {
            ops::validate_crop(params, img.width(), img.height())?;
            let x = ops::parse_i32(params, "x", 0);
            let y = ops::parse_i32(params, "y", 0);
            let w = if ops::parse_i32(params, "width", 0) > 0 {
                ops::parse_i32(params, "width", 0) as u32
            } else {
                img.width() - x as u32
            };
            let h = if ops::parse_i32(params, "height", 0) > 0 {
                ops::parse_i32(params, "height", 0) as u32
            } else {
                img.height() - y as u32
            };
            img = img.crop_imm(x as u32, y as u32, w, h);
        }
        "image.transform" => ops::apply_transform(&mut img, params),
        "image.color" | "image.batch" => {
            let settings = ops::color_settings(params);
            *common = settings;
            if tool_id == "image.batch" {
                process_batch(&mut img, params)?;
            } else {
                let mut rgba = img.to_rgba8();
                ops::apply_color(&mut rgba, settings);
                img = DynamicImage::ImageRgba8(rgba);
            }
        }
        "image.watermark" => {
            let mut rgba = img.to_rgba8();
            let plan = ops::watermark_plan(img.width(), img.height(), params);
            if let Some(logo_path) = ops::scalar(params, "watermark") {
                let logo = load_auto_orient(Path::new(&logo_path))?;
                ops::overlay_logo(&mut rgba, &logo, plan.margin, plan.opacity);
            } else {
                let text = ops::scalar(params, "text").unwrap_or_else(|| "TinyPix".to_string());
                ops::draw_ascii_watermark(&mut rgba, &text, plan)?;
            }
            img = DynamicImage::ImageRgba8(rgba);
        }
        "image.background" => {
            let fuzz = ops::parse_i32(params, "fuzz", 15).clamp(0, 100) as u8;
            let mode = ops::scalar(params, "mode").unwrap_or_else(|| "remove".to_string());
            let replacement = if mode.eq_ignore_ascii_case("replace") {
                ops::parse_color(ops::scalar(params, "color").as_deref())
            } else {
                None
            };
            let mut rgba = img.to_rgba8();
            ops::remove_background(&mut rgba, fuzz, replacement);
            img = DynamicImage::ImageRgba8(rgba);
        }
        "image.compress" | "image.convert" | "image.exif" => {}
        _ => return Err(TinyPixError::UnsupportedTool(tool_id.to_string())),
    }

    let rgba = img.to_rgba8();
    if let Some(bg) = resolve_flatten_background(params, format) {
        let flattened = ops::flatten_alpha(&rgba, bg);
        img = DynamicImage::ImageRgb8(flattened);
    } else {
        img = DynamicImage::ImageRgba8(rgba);
    }
    let output = naming::build_output_path(input, output_suffix(tool_id, params), &ext, output_dir);
    // Compress changes encoding only; pixel dimensions stay intact.
    save_tuned(&img, &output, format, default_quality(tool_id, params))?;
    Ok(Some(output))
}

impl JobExecutor for ImageExecutor {
    fn execute(
        &self,
        request: &JobRequest,
        cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>> {
        let request = request.clone();
        Box::pin(async move {
            let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
            PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
            let output_dir = PathBuf::from(&request.output_dir);
            ops::validate(&request.tool_id, &inputs, &request.params)?;
            if !IMAGE_TOOLS.contains(&request.tool_id.as_str()) {
                return Err(TinyPixError::UnsupportedTool(request.tool_id.clone()));
            }

            if request.tool_id == "image.collage" {
                let (canvas, suffix) = render_collage(&inputs, &request.params)?;
                let output = naming::build_output_path(&inputs[0], suffix, "jpg", &output_dir);
                save_tuned(
                    &canvas,
                    &output,
                    ImageFormat::Jpeg,
                    default_quality(&request.tool_id, &request.params),
                )?;
                let _ = progress
                    .send(JobProgress {
                        job_id: request.id.clone(),
                        status: JobStatus::Running,
                        percent: 100,
                        message: "正在处理图片".into(),
                    })
                    .await;
                return Ok(Some(output.to_string_lossy().to_string()));
            }

            let mut outputs = Vec::new();
            let mut failures = Vec::new();
            let mut shared_color = ColorSettings::default();
            let total = inputs.len() as f64;
            for (index, input) in inputs.iter().enumerate() {
                if cancel.is_cancelled() {
                    return Err(TinyPixError::JobCanceled(request.id.clone()));
                }
                match process_one(
                    &request.tool_id,
                    input,
                    &output_dir,
                    &request.params,
                    &mut shared_color,
                ) {
                    Ok(Some(path)) => outputs.push(path),
                    Ok(None) => {}
                    Err(err) => {
                        warn!(%err, ?input, "single image failed; continuing");
                        failures.push(err.to_string());
                    }
                }
                let percent = (((index + 1) as f64 / total) * 100.0).round() as u8;
                let message = if failures.is_empty() {
                    "正在处理图片".to_string()
                } else {
                    format!("正在处理图片（{} 项失败）", failures.len())
                };
                let _ = progress
                    .send(JobProgress {
                        job_id: request.id.clone(),
                        status: JobStatus::Running,
                        percent,
                        message,
                    })
                    .await;
            }
            if outputs.is_empty() {
                return Err(TinyPixError::JobFailed(
                    failures
                        .into_iter()
                        .next()
                        .unwrap_or_else(|| "无图片输出".to_string()),
                ));
            }
            Ok(outputs.last().map(|p| p.to_string_lossy().to_string()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_png(path: &Path) {
        let img = RgbaImage::from_pixel(64, 32, image::Rgba([120, 80, 40, 255]));
        DynamicImage::ImageRgba8(img)
            .save_with_format(path, ImageFormat::Png)
            .expect("sample png");
    }

    #[test]
    fn all_11_tools_validate_and_execute_on_sample() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("sample.png");
        let overlay = dir.path().join("logo.png");
        sample_png(&input);
        sample_png(&overlay);
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out dir");
        let executor = ImageExecutor;

        let cases: Vec<(&str, serde_json::Value)> = vec![
            ("image.resize", serde_json::json!({"width": 32})),
            (
                "image.crop",
                serde_json::json!({"x": 2, "y": 2, "width": 16, "height": 16}),
            ),
            ("image.transform", serde_json::json!({"rotate": 90})),
            (
                "image.convert",
                serde_json::json!({"format": "jpg", "quality": 85}),
            ),
            ("image.compress", serde_json::json!({"quality": 82})),
            (
                "image.color",
                serde_json::json!({"brightness": 10, "contrast": 5}),
            ),
            (
                "image.watermark",
                serde_json::json!({"text": "TinyPix", "opacity": 70}),
            ),
            ("image.exif", serde_json::json!({"mode": "clean"})),
            ("image.collage", serde_json::json!({"mode": "grid"})),
            (
                "image.batch",
                serde_json::json!({"width": 32, "brightness": 5}),
            ),
            (
                "image.background",
                serde_json::json!({"mode": "replace", "color": "#0088ff"}),
            ),
        ];
        assert_eq!(cases.len(), 11);
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("rt");
        for (tool_id, params) in cases {
            let inputs = if tool_id == "image.collage" {
                vec![
                    input.to_string_lossy().to_string(),
                    overlay.to_string_lossy().to_string(),
                ]
            } else {
                vec![input.to_string_lossy().to_string()]
            };
            let req = JobRequest::new(tool_id, inputs, out.to_string_lossy().to_string(), params)
                .expect("request");
            let (tx, _rx) = tokio::sync::mpsc::channel(16);
            let result = rt.block_on(executor.execute(&req, CancellationToken::new(), tx));
            assert!(result.is_ok(), "{tool_id}: {result:?}");
            assert!(result.expect("ok").is_some(), "{tool_id}");
        }
        assert!(std::fs::read_dir(&out).expect("read dir").count() >= 11);
    }

    #[test]
    fn validation_preserves_csharp_error_codes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("sample.png");
        sample_png(&input);
        let cases = vec![
            (
                "image.resize",
                serde_json::json!({}),
                "image.resize.missing-size",
            ),
            (
                "image.crop",
                serde_json::json!({"x": -1}),
                "image.crop.origin-negative",
            ),
            (
                "image.transform",
                serde_json::json!({"rotate": 200}),
                "image.transform.angle-out-of-range",
            ),
            (
                "image.convert",
                serde_json::json!({"format": "heic"}),
                "image.convert.format-unsupported",
            ),
            (
                "image.compress",
                serde_json::json!({"quality": 0}),
                "image.compress.quality-out-of-range",
            ),
            (
                "image.color",
                serde_json::json!({"brightness": 120}),
                "image.color.brightness-out-of-range",
            ),
            (
                "image.exif",
                serde_json::json!({"mode": "nope"}),
                "image.exif.mode-unsupported",
            ),
            (
                "image.collage",
                serde_json::json!({}),
                "image.collage.too-few",
            ),
            (
                "image.background",
                serde_json::json!({"mode": "blur"}),
                "image.background.mode-unsupported",
            ),
        ];
        for (tool_id, params, code) in cases {
            let err =
                ops::validate(tool_id, std::slice::from_ref(&input), &params).expect_err(code);
            assert!(err.to_string().contains(code), "{tool_id}: {err}");
        }
    }
}
