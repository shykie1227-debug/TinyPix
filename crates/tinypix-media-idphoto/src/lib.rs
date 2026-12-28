//! P4b: Rust equivalent of the 3 C# intelligent ID-photo handlers
//! (`src/TinyPix.Media/IdPhoto/`). Uses mature `ort` (ONNX Runtime, dynamic load
//! from portable `Engines/`) with the frozen YuNet/MODNet hash gate, and
//! `image`/`imageproc` for compositing and print layout.

pub mod layout;
pub mod onnx;
pub mod templates;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use image::{DynamicImage, ImageEncoder, Rgba, RgbaImage, codecs::jpeg::JpegEncoder};
use tinypix_core::jobs::BoxFuture;
use tinypix_core::{
    JobExecutor, JobProgress, JobRequest, JobStatus, PortablePaths, Result, TinyPixError,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

#[derive(Clone)]
pub struct IdPhotoExecutor {
    paths: PortablePaths,
}

impl IdPhotoExecutor {
    pub fn new(paths: PortablePaths) -> Self {
        Self { paths }
    }
}

pub fn idphoto_executor(paths: PortablePaths) -> Arc<dyn JobExecutor> {
    Arc::new(IdPhotoExecutor::new(paths))
}

fn load_rgb(path: &Path) -> Result<(RgbaImage, Vec<u8>, usize, usize)> {
    let dynamic = image::open(path).map_err(|err| {
        TinyPixError::Validation(format!("无法读取图片 {}: {err}", path.display()))
    })?;
    let rgba = dynamic.to_rgba8();
    let rgb: Vec<u8> = rgba.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let (width, height) = rgba.dimensions();
    Ok((rgba, rgb, width as usize, height as usize))
}

fn background_color(name: &str) -> Rgba<u8> {
    match name {
        "蓝" | "blue" => Rgba([65, 105, 225, 255]), // RoyalBlue
        "红" | "red" => Rgba([220, 20, 60, 255]),   // Crimson
        _ => Rgba([255, 255, 255, 255]),
    }
}

fn save_jpeg(img: &DynamicImage, output: &Path, quality: u8) -> Result<()> {
    let rgb = img.to_rgb8();
    let parent = output
        .parent()
        .ok_or_else(|| TinyPixError::PortableBoundary("输出路径无效".into()))?;
    std::fs::create_dir_all(parent)?;
    atomicwrites::AtomicFile::new(output, atomicwrites::AllowOverwrite)
        .write(|file| {
            JpegEncoder::new_with_quality(file, quality).write_image(
                rgb.as_raw(),
                rgb.width(),
                rgb.height(),
                image::ExtendedColorType::Rgb8,
            )
        })
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

fn create_one(
    paths: &PortablePaths,
    input: &Path,
    output_dir: &Path,
    params: &serde_json::Value,
    preset: &templates::IdPhotoPreset,
) -> Result<PathBuf> {
    let (rgba, _rgb, width, height) = load_rgb(input)?;
    // Frozen long-side cap 1280 before inference.
    let mut dynamic = DynamicImage::ImageRgba8(rgba);
    if width.max(height) > 1280 {
        dynamic = dynamic.resize(1280, 1280, image::imageops::FilterType::Lanczos3);
    }
    let rgba = dynamic.to_rgba8();
    let rgb: Vec<u8> = rgba.pixels().flat_map(|p| [p[0], p[1], p[2]]).collect();
    let (width, height) = rgba.dimensions();
    let (width, height) = (width as usize, height as usize);

    let faces = onnx::detect_faces(paths, &rgb, width, height)?;
    let face = faces.first().ok_or_else(|| {
        TinyPixError::Validation("idphoto.create.no-face: 未检测到置信度 ≥0.90 的人脸".into())
    })?;
    let alpha = onnx::compute_alpha(paths, &rgb, width, height)?;
    let bg_name = layout::scalar(params, "background").unwrap_or_else(|| "白".to_string());
    let background = background_color(&bg_name);

    let mut composited = RgbaImage::from_pixel(width as u32, height as u32, background);
    for (index, pixel) in composited.pixels_mut().enumerate() {
        let a = alpha[index] as f64 / 255.0;
        let fg = rgba.get_pixel((index % width) as u32, (index / width) as u32);
        for channel in 0..3 {
            pixel[channel] =
                ((fg[channel] as f64 * a) + (background[channel] as f64 * (1.0 - a))).round() as u8;
        }
        pixel[3] = 255;
    }

    let target_aspect = preset.output_width_px as f64 / preset.output_height_px as f64;
    let (crop_w, crop_h) = if width as f64 / height as f64 > target_aspect {
        (
            (height as f64 * target_aspect).round() as u32,
            height as u32,
        )
    } else {
        (width as u32, (width as f64 / target_aspect).round() as u32)
    };
    let cx = (face.x + face.width / 2.0).round() as i64;
    let cy = (face.y + face.height / 2.0).round() as i64;
    let crop_x = (cx - crop_w as i64 / 2).clamp(0, width as i64 - crop_w as i64) as u32;
    let crop_y = (cy - crop_h as i64 / 2).clamp(0, height as i64 - crop_h as i64) as u32;
    let cropped = image::imageops::crop_imm(&composited, crop_x, crop_y, crop_w, crop_h).to_image();
    let resized = image::imageops::resize(
        &cropped,
        preset.output_width_px,
        preset.output_height_px,
        image::imageops::FilterType::Lanczos3,
    );
    let output = layout::build_output_path(
        input,
        &format!("_{}_{}", preset.preset_id, bg_name),
        "jpg",
        output_dir,
    );
    save_jpeg(&DynamicImage::ImageRgba8(resized), &output, 95)?;
    Ok(output)
}

fn check_one(
    paths: &PortablePaths,
    input: &Path,
    output_dir: &Path,
    preset: &templates::IdPhotoPreset,
) -> Result<PathBuf> {
    let (rgba, rgb, width, height) = load_rgb(input)?;
    let mut lines = vec![
        format!("证件照规格检查 — {}", preset.display_name),
        format!("核验日期：{}", preset.verification_date),
        String::new(),
        "【硬错误】".to_string(),
    ];
    let mut hard_errors = Vec::new();
    if (width as u32, height as u32) != (preset.output_width_px, preset.output_height_px) {
        hard_errors.push(format!(
            "产品输出目标错误：当前 {width}×{height} px，模板要求 {}×{} px",
            preset.output_width_px, preset.output_height_px
        ));
    }
    let actual_aspect = width as f64 / height as f64;
    let target_aspect = preset.output_width_px as f64 / preset.output_height_px as f64;
    if (actual_aspect - target_aspect).abs() > 0.01 {
        hard_errors.push(format!(
            "官方规则硬错误：画幅比例非 {}:{}",
            preset.width_mm as u32, preset.height_mm as u32
        ));
    }
    if hard_errors.is_empty() {
        lines.push("无".to_string());
    } else {
        lines.extend(hard_errors.iter().cloned());
    }
    lines.push(String::new());
    lines.push("【风险】".to_string());

    let faces = onnx::detect_faces(paths, &rgb, width, height)?;
    if faces.len() != 1 {
        lines.push(format!("检测到 {} 张人脸（要求恰好 1 张）", faces.len()));
    } else {
        let face = &faces[0];
        let dpi = preset.dpi as f64;
        let head_w_mm = face.width as f64 / dpi * 25.4;
        let chin_to_top_mm = face.y as f64 / dpi * 25.4;
        let top_margin_mm = face.y as f64 / dpi * 25.4;
        let rules = preset.head_rules;
        let mut risks = Vec::new();
        if let (Some(min), Some(max)) = (rules.head_width_min_mm, rules.head_width_max_mm) {
            if !(min..=max).contains(&head_w_mm) {
                risks.push(format!("头宽 {head_w_mm:.1} mm 不在 {min}–{max} mm"));
            }
        }
        if let (Some(min), Some(max)) = (rules.chin_to_top_min_mm, rules.chin_to_top_max_mm) {
            if !(min..=max).contains(&chin_to_top_mm) {
                risks.push(format!(
                    "下巴至顶 {chin_to_top_mm:.1} mm 不在 {min}–{max} mm"
                ));
            }
        }
        if let (Some(min), Some(max)) = (rules.top_margin_min_mm, rules.top_margin_max_mm) {
            if !(min..=max).contains(&top_margin_mm) {
                risks.push(format!("顶边距 {top_margin_mm:.1} mm 不在 {min}–{max} mm"));
            }
        }
        if let (Some(min), Some(max)) = (rules.head_height_ratio_min, rules.head_height_ratio_max) {
            let ratio = face.height as f64 / height as f64;
            if !(min..=max).contains(&ratio) {
                risks.push(format!("头高占比 {ratio:.2} 不在 {min:.2}–{max:.2}"));
            }
        }
        if let (Some(min), Some(max)) = (rules.face_height_ratio_min, rules.face_height_ratio_max) {
            let ratio = face.height as f64 / height as f64;
            if !(min..=max).contains(&ratio) {
                risks.push(format!("面部高度占比 {ratio:.2} 不在 {min:.2}–{max:.2}"));
            }
        }
        if risks.is_empty() {
            lines.push("无".to_string());
        } else {
            lines.extend(risks);
        }
    }
    lines.push(String::new());
    lines.push("【人工确认】".to_string());
    lines.push("请人工确认表情、遮挡、眼镜反光与背景均匀度。".to_string());
    lines.push(format!(
        "像素尺寸：{width}×{height}；背景：{}",
        preset.background_description
    ));

    let output = layout::build_output_path(input, "_检查结果", "txt", output_dir);
    std::fs::write(&output, lines.join("\n") + "\n")?;
    let _ = rgba;
    Ok(output)
}

fn print_one(
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &serde_json::Value,
    preset: &templates::IdPhotoPreset,
) -> Result<PathBuf> {
    let paper = layout::scalar(params, "paper").unwrap_or_else(|| "6inch".to_string());
    let grid = layout::print_layout(preset, &paper);
    let mut canvas =
        RgbaImage::from_pixel(grid.canvas_w, grid.canvas_h, Rgba([255, 255, 255, 255]));
    let photos: Vec<DynamicImage> = inputs
        .iter()
        .take(grid.capacity as usize)
        .map(|path| {
            image::open(path)
                .map_err(|err| TinyPixError::Validation(format!("无法读取照片: {err}")))
        })
        .collect::<Result<Vec<_>>>()?;
    for (index, photo) in photos.iter().enumerate() {
        let col = (index as u32) % grid.cols;
        let row = (index as u32) / grid.cols;
        let x = col * (grid.photo_w + grid.gap_px);
        let y = row * (grid.photo_h + grid.gap_px);
        let resized = photo
            .resize_exact(
                grid.photo_w,
                grid.photo_h,
                image::imageops::FilterType::Lanczos3,
            )
            .to_rgba8();
        image::imageops::overlay(&mut canvas, &resized, x as i64, y as i64);
        // 0.25 mm cut line (frozen).
        for dy in 0..grid.photo_h {
            for dx in 0..grid.cut_px {
                if x + dx < grid.canvas_w && y + dy < grid.canvas_h {
                    canvas.put_pixel(x + dx, y + dy, Rgba([120, 120, 120, 255]));
                }
            }
        }
    }
    let suffix = if paper == "5inch" {
        "_5英寸排版"
    } else {
        "_6英寸排版"
    };
    let output = layout::build_output_path(&inputs[0], suffix, "jpg", output_dir);
    save_jpeg(&DynamicImage::ImageRgba8(canvas), &output, 90)?;
    Ok(output)
}

impl JobExecutor for IdPhotoExecutor {
    fn execute(
        &self,
        request: &JobRequest,
        cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>> {
        let request = request.clone();
        let paths = self.paths.clone();
        Box::pin(async move {
            let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
            PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
            let output_dir = PathBuf::from(&request.output_dir);
            let preset = layout::validate(&request.tool_id, &inputs, &request.params)?;
            let total = inputs.len() as f64;
            let mut outputs = Vec::new();
            for (index, input) in inputs.iter().enumerate() {
                if cancel.is_cancelled() {
                    return Err(TinyPixError::JobCanceled(request.id.clone()));
                }
                let result = match request.tool_id.as_str() {
                    "idphoto.create" => {
                        create_one(&paths, input, &output_dir, &request.params, preset)
                    }
                    "idphoto.check" => check_one(&paths, input, &output_dir, preset),
                    "idphoto.print" => print_one(&inputs, &output_dir, &request.params, preset),
                    _ => Err(TinyPixError::UnsupportedTool(request.tool_id.clone())),
                };
                let percent = (((index + 1) as f64 / total) * 100.0).round() as u8;
                let _ = progress
                    .send(JobProgress {
                        job_id: request.id.clone(),
                        status: JobStatus::Running,
                        percent,
                        message: format!("证件照 {}/{}", index + 1, inputs.len()),
                    })
                    .await;
                match result {
                    Ok(path) => {
                        outputs.push(path);
                        if request.tool_id == "idphoto.print" {
                            break;
                        }
                    }
                    Err(err) => return Err(err),
                }
            }
            Ok(outputs.last().map(|p| p.to_string_lossy().to_string()))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portable_root() -> tempfile::TempDir {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        dir
    }

    #[test]
    fn executor_rejects_missing_onnx_engine_with_structured_error() {
        let root = portable_root();
        let input = root.path().join("face.png");
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(295, 413, Rgba([255, 255, 255, 255])))
            .save_with_format(&input, image::ImageFormat::Png)
            .expect("png");
        let out = root.path().join("out");
        let paths = PortablePaths::from_root(root.path()).expect("paths");
        let executor = IdPhotoExecutor::new(paths);
        let req = JobRequest::new(
            "idphoto.create",
            vec![input.to_string_lossy().to_string()],
            out.to_string_lossy().to_string(),
            serde_json::json!({"preset": "office-1in"}),
        )
        .expect("request");
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("rt");
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let err = rt
            .block_on(executor.execute(&req, CancellationToken::new(), tx))
            .expect_err("engine missing");
        assert!(err.to_string().contains("idphoto.engine.missing"), "{err}");
    }

    #[test]
    fn print_layout_renders_grid_without_onnx() {
        let root = portable_root();
        let input = root.path().join("photo.png");
        DynamicImage::ImageRgba8(RgbaImage::from_pixel(295, 413, Rgba([30, 60, 90, 255])))
            .save_with_format(&input, image::ImageFormat::Png)
            .expect("png");
        let out = root.path().join("out");
        let paths = PortablePaths::from_root(root.path()).expect("paths");
        let executor = IdPhotoExecutor::new(paths);
        let req = JobRequest::new(
            "idphoto.print",
            vec![input.to_string_lossy().to_string()],
            out.to_string_lossy().to_string(),
            serde_json::json!({"preset": "office-1in", "paper": "6inch"}),
        )
        .expect("request");
        let rt = tokio::runtime::Builder::new_current_thread()
            .build()
            .expect("rt");
        let (tx, _rx) = tokio::sync::mpsc::channel(4);
        let output = rt
            .block_on(executor.execute(&req, CancellationToken::new(), tx))
            .expect("print")
            .expect("some");
        assert!(output.ends_with("_6英寸排版.jpg"), "{output}");
        assert!(PathBuf::from(&output).is_file());
    }
}
