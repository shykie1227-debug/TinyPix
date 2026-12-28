//! P5a — 8 frozen `pdf.*` tools (FEATURE-MATRIX §6).
//!
//! Mature crates: `lopdf` (PDF object model), `pdfium-render` (staged PDFium
//! rasterization), `image` (JPEG/PNG encoding), `atomicwrites` (atomic outputs).
//! C# WinUI `src/TinyPix.Media/Pdf/*Handler.cs` is the frozen behavior oracle.
//!
//! No network, no crash reporting, no panicking unwraps.

pub mod document;
pub mod naming;
pub mod ranges;
pub mod raster;
pub mod rules;
#[cfg(test)]
pub mod testutil;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use image::DynamicImage;
use serde_json::Value;
use tinypix_core::jobs::BoxFuture;
use tinypix_core::{
    JobExecutor, JobProgress, JobRequest, JobStatus, PortablePaths, Result, TinyPixError,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub const PDF_TOOLS: [&str; 8] = [
    "pdf.merge",
    "pdf.split",
    "pdf.reorder",
    "pdf.rotate",
    "pdf.watermark",
    "pdf.to-image",
    "pdf.from-image",
    "pdf.compress",
];

const FROM_IMAGE_EXTENSIONS: [&str; 7] = ["jpg", "jpeg", "png", "webp", "bmp", "tiff", "tif"];

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

pub fn int_param(params: &Value, key: &str, fallback: i64) -> i64 {
    scalar(params, key)
        .and_then(|raw| raw.trim().parse::<i64>().ok())
        .unwrap_or(fallback)
}

pub fn bool_param(params: &Value, key: &str) -> bool {
    matches!(
        scalar(params, key).as_deref(),
        Some("1" | "true" | "TRUE" | "True" | "yes" | "YES" | "on" | "ON")
    )
}

fn is_pdf(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| ext.eq_ignore_ascii_case("pdf"))
}

fn check_inputs(tool_id: &str, inputs: &[PathBuf], minimum: usize) -> Result<()> {
    if inputs.len() < minimum {
        return Err(invalid(
            &format!("{tool_id}.input-count"),
            format!("至少需要 {minimum} 个输入文件，当前 {} 个。", inputs.len()),
        ));
    }
    for input in inputs {
        if !input.is_file() {
            return Err(invalid(
                &format!("{tool_id}.input-missing"),
                format!("文件不存在：{}", input.display()),
            ));
        }
    }
    Ok(())
}

/// Frozen modify/read-only gate dispatch.
fn gate(tool_id: &str, inputs: &[PathBuf]) -> Result<()> {
    let read_only = matches!(tool_id, "pdf.to-image" | "pdf.from-image");
    for input in inputs {
        if read_only {
            if is_pdf(input) {
                rules::check_read_only_allowed(input)?;
            }
        } else if is_pdf(input) {
            rules::check_modify_allowed(input)?;
        }
    }
    Ok(())
}

fn load_images(inputs: &[PathBuf]) -> Result<Vec<DynamicImage>> {
    let mut images = Vec::with_capacity(inputs.len());
    for input in inputs {
        let ext = input
            .extension()
            .and_then(|value| value.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if !FROM_IMAGE_EXTENSIONS.contains(&ext.as_str()) {
            return Err(invalid(
                "pdf.from-image.input-type",
                format!("不支持的文件类型：{}", input.display()),
            ));
        }
        let image = image::open(input)
            .map_err(|err| invalid("pdf.from-image.decode-failed", format!("{err}")))?;
        images.push(image);
    }
    Ok(images)
}

fn parse_order(raw: Option<String>) -> Result<Vec<usize>> {
    let Some(raw) = raw else {
        return Err(invalid(
            "pdf.reorder.order-missing",
            "缺少页序参数 order（如 3,1,2,1）。",
        ));
    };
    let mut order = Vec::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        let page = part
            .parse::<usize>()
            .map_err(|_| invalid("pdf.reorder.order-invalid", format!("无效页号：{part}")))?;
        if page < 1 {
            return Err(invalid(
                "pdf.reorder.order-invalid",
                format!("无效页号：{part}"),
            ));
        }
        order.push(page);
    }
    if order.is_empty() {
        return Err(invalid("pdf.reorder.order-empty", "页序参数为空。"));
    }
    Ok(order)
}

pub struct PdfExecutor {
    paths: PortablePaths,
}

impl PdfExecutor {
    pub fn new(paths: PortablePaths) -> Self {
        Self { paths }
    }
}

pub fn pdf_executor(paths: PortablePaths) -> Arc<dyn JobExecutor> {
    Arc::new(PdfExecutor::new(paths))
}

impl JobExecutor for PdfExecutor {
    fn execute(
        &self,
        request: &JobRequest,
        _cancel: CancellationToken,
        progress: mpsc::Sender<JobProgress>,
    ) -> BoxFuture<Result<Option<String>>> {
        let request = request.clone();
        let paths = self.paths.clone();
        Box::pin(async move {
            let tool_id = request.tool_id.as_str();
            if !PDF_TOOLS.contains(&tool_id) {
                return Err(TinyPixError::UnsupportedTool(tool_id.into()));
            }
            let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
            PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
            let output_dir = PathBuf::from(&request.output_dir);
            let minimum = if tool_id == "pdf.merge" { 2 } else { 1 };
            check_inputs(tool_id, &inputs, minimum)?;
            gate(tool_id, &inputs)?;

            let outputs = run(
                &paths,
                tool_id,
                &inputs,
                &output_dir,
                &request.params,
                &request.id,
                &progress,
            )?;
            if outputs.is_empty() {
                return Err(TinyPixError::JobFailed(format!("{tool_id}: 没有生成输出")));
            }
            let _ = progress
                .send(JobProgress {
                    job_id: request.id.clone(),
                    status: JobStatus::Running,
                    percent: 100,
                    message: format!("完成 · {} 个文件", outputs.len()),
                })
                .await;
            Ok(outputs.last().map(|p| p.to_string_lossy().to_string()))
        })
    }
}

fn emit(
    progress: &mpsc::Sender<JobProgress>,
    job_id: &str,
    percent: u8,
    message: impl Into<String>,
) {
    let _ = progress.try_send(JobProgress {
        job_id: job_id.into(),
        status: JobStatus::Running,
        percent,
        message: message.into(),
    });
}

#[allow(clippy::too_many_arguments)]
fn run(
    paths: &PortablePaths,
    tool_id: &str,
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    match tool_id {
        "pdf.merge" => {
            let docs = inputs
                .iter()
                .map(|p| document::load(p))
                .collect::<Result<Vec<_>>>()?;
            let picks: Vec<(usize, usize)> = docs
                .iter()
                .enumerate()
                .flat_map(|(index, doc)| {
                    (1..=document::page_count(doc)).map(move |page| (index, page))
                })
                .collect();
            let output = naming::build(&inputs[0], "_合并", output_dir);
            document::write_document(document::compose(&docs, &picks)?, &output)?;
            emit(
                progress,
                job_id,
                100,
                format!("合并完成 · {} 个文件", inputs.len()),
            );
            Ok(vec![output])
        }
        "pdf.split" => {
            let doc = document::load(&inputs[0])?;
            let pages = ranges::parse(
                scalar(params, "pages").as_deref(),
                document::page_count(&doc),
            )?;
            let docs = [doc];
            let mut outputs = Vec::with_capacity(pages.len());
            for (index, page) in pages.iter().enumerate() {
                let output = naming::sequence_path(&inputs[0], "_页", "pdf", index + 1, output_dir);
                document::write_document(document::compose(&docs, &[(0, *page)])?, &output)?;
                outputs.push(output);
                emit(
                    progress,
                    job_id,
                    ((index + 1) * 100 / pages.len()) as u8,
                    "拆分中",
                );
            }
            Ok(outputs)
        }
        "pdf.reorder" => {
            let order = parse_order(scalar(params, "order"))?;
            let doc = document::load(&inputs[0])?;
            let docs = [doc];
            let picks: Vec<(usize, usize)> = order.into_iter().map(|page| (0, page)).collect();
            let output = naming::build(&inputs[0], "_重排", output_dir);
            document::write_document(document::compose(&docs, &picks)?, &output)?;
            Ok(vec![output])
        }
        "pdf.rotate" => {
            let angle = int_param(params, "angle", 90);
            let scope = scalar(params, "scope");
            let current = int_param(params, "currentPage", 1).max(1) as usize;
            let mut doc = document::load(&inputs[0])?;
            let count = document::page_count(&doc);
            let explicit =
                ranges::parse(scalar(params, "pages").as_deref(), count).unwrap_or_default();
            let pages = ranges::select(scope.as_deref(), &explicit, current, count)?;
            document::rotate_document(&mut doc, &pages, angle)?;
            let output = naming::build(&inputs[0], "_旋转", output_dir);
            document::write_document(doc, &output)?;
            Ok(vec![output])
        }
        "pdf.watermark" => {
            let text = scalar(params, "text").unwrap_or_else(|| "TinyPix".into());
            let image_watermark = scalar(params, "image").map(PathBuf::from);
            if let Some(path) = &image_watermark {
                if !path.is_file() {
                    return Err(invalid(
                        "pdf.watermark.image-missing",
                        format!("水印图片不存在：{}", path.display()),
                    ));
                }
            }
            let mut outputs = Vec::new();
            for (index, input) in inputs.iter().enumerate().filter(|(_, p)| is_pdf(p)) {
                let mut doc = document::load(input)?;
                let ids = document::page_ids(&doc);
                for page_id in ids {
                    if let Some(path) = &image_watermark {
                        document::append_image_watermark(&mut doc, page_id, path)?;
                    } else {
                        document::append_text_watermark(&mut doc, page_id, &text)?;
                    }
                }
                let output = naming::build(input, "_水印", output_dir);
                document::write_document(doc, &output)?;
                outputs.push(output);
                emit(
                    progress,
                    job_id,
                    ((index + 1) * 100 / inputs.len()) as u8,
                    "水印中",
                );
            }
            Ok(outputs)
        }
        "pdf.to-image" => {
            let dpi = int_param(params, "dpi", 150).max(1) as u32;
            raster::validate_dpi(dpi)?;
            let mut outputs = Vec::new();
            for input in inputs {
                let doc = document::load(input)?;
                let pages = ranges::parse(
                    scalar(params, "pages").as_deref(),
                    document::page_count(&doc),
                )?;
                for (index, page) in pages.iter().enumerate() {
                    let bitmap = raster::render_page(paths, input, (page - 1) as u16, dpi)?;
                    let output = naming::sequence_path(input, "_页", "png", index + 1, output_dir);
                    raster::save_png(&bitmap, &output)?;
                    outputs.push(output);
                    emit(
                        progress,
                        job_id,
                        ((index + 1) * 100 / pages.len()) as u8,
                        "转换中",
                    );
                }
            }
            Ok(outputs)
        }
        "pdf.from-image" => {
            let images = load_images(inputs)?;
            let output = naming::build(&inputs[0], "_图片合成", output_dir);
            document::write_document(document::document_from_images(&images)?, &output)?;
            Ok(vec![output])
        }
        "pdf.compress" => {
            if !bool_param(params, "confirmLossy") {
                return Err(invalid(
                    "pdf.compress.confirm-required",
                    "栅格压缩将丢失可搜索文字、链接、书签、表单和矢量清晰度，请确认后继续。",
                ));
            }
            let mut outputs = Vec::new();
            for input in inputs {
                let doc = document::load(input)?;
                let count = document::page_count(&doc);
                let mut rasters = Vec::with_capacity(count);
                for page in 0..count {
                    rasters.push(raster::render_page(
                        paths,
                        input,
                        page as u16,
                        raster::COMPRESS_DPI,
                    )?);
                    emit(progress, job_id, ((page + 1) * 100 / count) as u8, "压缩中");
                }
                let output = naming::build(input, "_压缩", output_dir);
                document::write_document(
                    document::document_from_rasters(&rasters, raster::COMPRESS_DPI)?,
                    &output,
                )?;
                outputs.push(output);
            }
            Ok(outputs)
        }
        _ => Err(TinyPixError::UnsupportedTool(tool_id.into())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_pdf(dir: &Path, name: &str, pages: &[&str]) -> PathBuf {
        let mut doc = crate::testutil::sample_document(pages);
        let path = dir.join(name);
        doc.save_to(&mut std::fs::File::create(&path).expect("create"))
            .expect("save");
        path
    }

    async fn execute(
        tool: &str,
        inputs: &[PathBuf],
        out: &Path,
        params: Value,
    ) -> Result<Option<String>> {
        let root = tempfile::tempdir().expect("tempdir");
        std::fs::write(root.path().join("portable.flag"), b"").expect("flag");
        let paths = PortablePaths::from_root(root.path()).expect("paths");
        let (tx, _rx) = mpsc::channel(16);
        let request = JobRequest::new(
            tool,
            inputs
                .iter()
                .map(|p| p.to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            out.to_string_lossy().to_string(),
            params,
        )
        .expect("request");
        PdfExecutor::new(paths)
            .execute(&request, CancellationToken::new(), tx)
            .await
    }

    #[tokio::test]
    async fn structural_tools_run_end_to_end_on_real_pdfs() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = sample_pdf(dir.path(), "a.pdf", &["A1", "A2", "A3"]);
        let b = sample_pdf(dir.path(), "b.pdf", &["B1", "B2"]);
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");

        let merged = execute("pdf.merge", &[a.clone(), b.clone()], &out, Value::Null)
            .await
            .expect("merge");
        assert!(merged.as_deref().unwrap_or("").ends_with("a_合并.pdf"));
        assert_eq!(
            document::page_count(
                &document::load(Path::new(merged.as_deref().unwrap_or(""))).expect("load")
            ),
            5
        );

        let split = execute(
            "pdf.split",
            std::slice::from_ref(&a),
            &out,
            serde_json::json!({"pages": "1-2"}),
        )
        .await
        .expect("split");
        assert!(split.as_deref().unwrap_or("").ends_with("a__页_002.pdf"));
        assert!(out.join("a__页_001.pdf").exists());

        let reorder = execute(
            "pdf.reorder",
            std::slice::from_ref(&a),
            &out,
            serde_json::json!({"order": "3,1,1"}),
        )
        .await
        .expect("reorder");
        assert_eq!(
            document::page_count(
                &document::load(Path::new(reorder.as_deref().unwrap_or(""))).expect("load")
            ),
            3
        );

        let rotated = execute(
            "pdf.rotate",
            std::slice::from_ref(&a),
            &out,
            serde_json::json!({"angle": 90, "scope": "all"}),
        )
        .await
        .expect("rotate");
        let doc = document::load(Path::new(rotated.as_deref().unwrap_or(""))).expect("load");
        let id = document::page_ids(&doc)[0];
        assert_eq!(
            doc.get_dictionary(id)
                .expect("dict")
                .get(b"Rotate")
                .and_then(lopdf::Object::as_i64)
                .unwrap_or(0),
            90
        );
    }

    #[tokio::test]
    async fn watermark_and_from_image_produce_new_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf = sample_pdf(dir.path(), "wm.pdf", &["hello"]);
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let watermarked = execute(
            "pdf.watermark",
            std::slice::from_ref(&pdf),
            &out,
            serde_json::json!({"text": "TinyPix"}),
        )
        .await
        .expect("watermark");
        assert!(
            watermarked
                .as_deref()
                .unwrap_or("")
                .ends_with("wm_水印.pdf")
        );

        let png = dir.path().join("photo.png");
        image::DynamicImage::new_rgb8(400, 200)
            .save_with_format(&png, image::ImageFormat::Png)
            .expect("png");
        let composed = execute(
            "pdf.from-image",
            std::slice::from_ref(&png),
            &out,
            Value::Null,
        )
        .await
        .expect("from-image");
        assert!(
            composed
                .as_deref()
                .unwrap_or("")
                .ends_with("photo_图片合成.pdf")
        );
    }

    #[tokio::test]
    async fn gates_and_validation_fail_before_writing() {
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let signed = dir.path().join("signed.pdf");
        std::fs::write(&signed, b"%PDF-1.7\n/Type/Sig\n").expect("signed");
        assert!(
            execute(
                "pdf.rotate",
                std::slice::from_ref(&signed),
                &out,
                Value::Null
            )
            .await
            .is_err()
        );
        assert!(
            execute("pdf.merge", &[signed], &out, Value::Null)
                .await
                .is_err()
        );
        assert!(
            execute(
                "pdf.compress",
                &[dir.path().join("nope.pdf")],
                &out,
                Value::Null
            )
            .await
            .is_err()
        );
    }

    #[tokio::test]
    async fn compress_requires_lossy_confirmation() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf = sample_pdf(dir.path(), "c.pdf", &["x"]);
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let err = execute(
            "pdf.compress",
            std::slice::from_ref(&pdf),
            &out,
            Value::Null,
        )
        .await
        .expect_err("error");
        assert!(format!("{err}").contains("confirm-required"));
    }

    #[tokio::test]
    async fn raster_tools_report_missing_staged_engine() {
        let dir = tempfile::tempdir().expect("tempdir");
        let pdf = sample_pdf(dir.path(), "r.pdf", &["x"]);
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let err = execute(
            "pdf.to-image",
            std::slice::from_ref(&pdf),
            &out,
            Value::Null,
        )
        .await
        .expect_err("engine error");
        assert!(format!("{err}").contains("PDFium"));
        let err = execute(
            "pdf.compress",
            std::slice::from_ref(&pdf),
            &out,
            serde_json::json!({"confirmLossy": true}),
        )
        .await
        .expect_err("engine error");
        assert!(format!("{err}").contains("PDFium"));
    }

    #[test]
    fn all_frozen_tool_ids_and_params_are_declared() {
        assert_eq!(PDF_TOOLS.len(), 8);
        assert!(bool_param(
            &serde_json::json!({"confirmLossy": "1"}),
            "confirmLossy"
        ));
        assert!(!bool_param(&serde_json::json!({}), "confirmLossy"));
        assert_eq!(int_param(&serde_json::json!({"dpi": 300}), "dpi", 150), 300);
        assert_eq!(parse_order(Some("3,1,1".into())).expect("order"), [3, 1, 1]);
        assert!(parse_order(None).is_err());
    }
}
