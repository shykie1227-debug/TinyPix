//! P5b — 6 frozen toolbox tools (FEATURE-MATRIX §7–§8).
//!
//! `rxing` (ZXing Rust port) replaces ZXing.Net for all six code formats;
//! `sha2`/`md-5` handle hashing; `atomicwrites` guarantees atomic outputs.
//! C# WinUI `src/TinyPix.Media/Tools/*Handler.cs` is the frozen behavior oracle.
//!
//! No network, no crash reporting, no panicking unwraps.

pub mod capture;
pub mod codes;
pub mod files;

use std::{
    path::{Path, PathBuf},
    sync::Arc,
};

use serde_json::Value;
use tinypix_core::{
    JobExecutor, JobProgress, JobRequest, JobStatus, PortablePaths, Result, TinyPixError,
    jobs::BoxFuture,
};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub const TOOLBOX_TOOLS: [&str; 6] = [
    "code.generate",
    "code.scan",
    "file.rename",
    "file.hash",
    "file.metadata",
    "capture.record",
];

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(v) => Some(v.clone()),
        Value::Number(v) => Some(v.to_string()),
        Value::Bool(v) => Some(v.to_string()),
        _ => None,
    }
}

pub fn bool_param(params: &Value, key: &str) -> bool {
    matches!(
        scalar(params, key).as_deref(),
        Some("1" | "true" | "TRUE" | "True" | "yes" | "on")
    )
}

fn check_inputs(tool_id: &str, inputs: &[PathBuf]) -> Result<()> {
    if !inputs.is_empty() || tool_id == "capture.record" || tool_id == "code.generate" {
        for input in inputs {
            if !input.is_file() {
                return Err(invalid(
                    &format!("{tool_id}.input-missing"),
                    format!("文件不存在：{}", input.display()),
                ));
            }
        }
        return Ok(());
    }
    Err(invalid(
        &format!("{tool_id}.input.empty"),
        "请至少添加一个文件。",
    ))
}

pub struct ToolboxExecutor {
    paths: PortablePaths,
}

impl ToolboxExecutor {
    pub fn new(paths: PortablePaths) -> Self {
        Self { paths }
    }
}

pub fn toolbox_executor(paths: PortablePaths) -> Arc<dyn JobExecutor> {
    Arc::new(ToolboxExecutor::new(paths))
}

impl JobExecutor for ToolboxExecutor {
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
            if !TOOLBOX_TOOLS.contains(&tool_id) {
                return Err(TinyPixError::UnsupportedTool(tool_id.into()));
            }
            let inputs: Vec<PathBuf> = request.inputs.iter().map(PathBuf::from).collect();
            PortablePaths::reject_same_as_inputs(&request.output_dir, &inputs)?;
            let output_dir = PathBuf::from(&request.output_dir);
            check_inputs(tool_id, &inputs)?;
            let outputs = run(
                &paths,
                tool_id,
                &inputs,
                &output_dir,
                &request.params,
                &request.id,
                &progress,
            )?;
            let _ = progress
                .send(JobProgress {
                    job_id: request.id.clone(),
                    status: JobStatus::Running,
                    percent: 100,
                    message: format!("完成 · {} 个输出", outputs.len()),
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
        "code.generate" => generate_codes(inputs, output_dir, params, job_id, progress),
        "code.scan" => scan_codes(inputs, output_dir, params, job_id, progress),
        "file.rename" => rename_files(inputs, output_dir, params, job_id, progress),
        "file.hash" => hash_files(inputs, output_dir, params, job_id, progress),
        "file.metadata" => metadata_files(paths, inputs, output_dir, params, job_id, progress),
        "capture.record" => record_screen(inputs, output_dir, params),
        _ => Err(TinyPixError::UnsupportedTool(tool_id.into())),
    }
}

/// Manual `content` (one per line) or UTF-8 TXT with one code per line.
fn generate_items(inputs: &[PathBuf], params: &Value) -> Result<Vec<String>> {
    if let Some(content) = scalar(params, "content") {
        return Ok(content
            .lines()
            .map(str::trim)
            .filter(|line| !line.is_empty())
            .map(str::to_string)
            .collect());
    }
    let mut items = Vec::new();
    for input in inputs {
        if files::extension(input) != "txt" {
            return Err(invalid(
                "code.generate.input.not-txt",
                format!("批量生成只支持 .txt 文件：{}", input.display()),
            ));
        }
        let text = std::fs::read_to_string(input).map_err(|err| {
            invalid(
                "code.generate.txt-unreadable",
                format!("{}：{err}", input.display()),
            )
        })?;
        items.extend(
            text.lines()
                .map(str::trim)
                .filter(|line| !line.is_empty())
                .map(str::to_string),
        );
        if items.len() > codes::MAX_BATCH_ITEMS {
            return Err(invalid(
                "code.generate.batch-too-large",
                format!("批量生成最多 {} 条", codes::MAX_BATCH_ITEMS),
            ));
        }
    }
    if items.is_empty() {
        return Err(invalid(
            "code.generate.txt-empty",
            "TXT 文件没有任何有效内容行。",
        ));
    }
    Ok(items)
}

fn generate_codes(
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    let format = codes::parse_format(scalar(params, "format").as_deref()).ok_or_else(|| {
        invalid(
            "code.generate.format-unsupported",
            "不支持的码制。支持：QR、Code 128、Code 39、EAN-13、EAN-8、UPC-A。",
        )
    })?;
    if !codes::valid_error_correction(scalar(params, "ecLevel").as_deref()) {
        return Err(invalid(
            "code.generate.ec-invalid",
            "纠错等级只支持 L/M/Q/H。",
        ));
    }
    let size = scalar(params, "size")
        .and_then(|raw| raw.parse::<u32>().ok())
        .unwrap_or(codes::DEFAULT_QR_SIZE);
    let svg = scalar(params, "output").as_deref() == Some("svg") || bool_param(params, "svg");
    if svg && format != codes::CodeFormat::Qr {
        return Err(invalid(
            "code.generate.svg-unsupported",
            "SVG 仅支持二维码。",
        ));
    }
    let items = generate_items(inputs, params)?;
    let stamp = codes::stamp();
    let extension = if svg { "svg" } else { "png" };
    let mut outputs = Vec::with_capacity(items.len());
    for (index, content) in items.iter().enumerate() {
        let image = codes::render(format, content, size, scalar(params, "ecLevel").as_deref())?;
        let bytes = if svg {
            codes::to_svg_bytes(&image)?
        } else {
            let height = if format == codes::CodeFormat::Qr {
                size
            } else {
                codes::BARCODE_HEIGHT
            };
            codes::to_png_bytes(&image, size, height)?
        };
        let sequence = if items.len() > 1 { index + 1 } else { 0 };
        let path = codes::build_generated_path(output_dir, format, extension, &stamp, sequence);
        codes::write_atomic(&path, &bytes)?;
        outputs.push(path);
        emit(
            progress,
            job_id,
            ((index + 1) * 100 / items.len()) as u8,
            "生成中",
        );
    }
    Ok(outputs)
}

fn scan_codes(
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    let raw = scalar(params, "format");
    let filter = if raw
        .as_deref()
        .is_some_and(|v| v.eq_ignore_ascii_case("AUTO"))
    {
        None
    } else {
        match codes::parse_format(raw.as_deref()) {
            Some(format) => Some(format),
            None => {
                return Err(invalid(
                    "code.scan.format-unsupported",
                    "不支持的码制。支持：AUTO、QR、Code 128、Code 39、EAN-13、EAN-8、UPC-A。",
                ));
            }
        }
    };
    let mut outputs = Vec::new();
    let mut failures = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        match image::open(input) {
            Ok(image) => match codes::decode_image(&image, filter) {
                Ok(decoded) => {
                    let report = codes::build_report(&decoded, decoded.len() >= codes::MAX_RESULTS);
                    let path =
                        files::build_output_by_extension(input, "_码识别", "txt", output_dir);
                    files::write_text(&path, &report)?;
                    outputs.push(path);
                    emit(
                        progress,
                        job_id,
                        ((index + 1) * 100 / inputs.len()) as u8,
                        "识别中",
                    );
                }
                Err(err) => failures.push(format!("{} 读取失败：{err}", input.display())),
            },
            Err(err) => failures.push(format!("{} 读取失败：{err}", input.display())),
        }
    }
    if outputs.is_empty() && !failures.is_empty() {
        return Err(invalid("code.scan.none-detected", failures[0].clone()));
    }
    Ok(outputs)
}

fn rename_files(
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    let start = scalar(params, "startNumber")
        .and_then(|raw| raw.parse::<usize>().ok())
        .unwrap_or(1);
    let mut outputs = Vec::with_capacity(inputs.len());
    for (index, input) in inputs.iter().enumerate() {
        let name = input.file_name().and_then(|v| v.to_str()).unwrap_or("");
        let composed = files::compose_rename_name(name, params, start + index)?;
        let target = files::resolve_conflict(output_dir.join(composed));
        files::copy_file(input, &target)?;
        outputs.push(target);
        emit(
            progress,
            job_id,
            ((index + 1) * 100 / inputs.len()) as u8,
            "复制中",
        );
    }
    Ok(outputs)
}

fn hash_files(
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    let algorithm = files::HashAlgorithm::parse(scalar(params, "algorithm").as_deref())?;
    let expected = scalar(params, "expected");
    let mut lines = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let outcome = files::hash_file(input, &algorithm, expected.as_deref())?;
        lines.push(files::hash_line(input, &outcome));
        emit(
            progress,
            job_id,
            (index * 100 / inputs.len()) as u8,
            "正在计算",
        );
    }
    if !bool_param(params, "export") {
        return Ok(Vec::new());
    }
    let report = files::hash_report(&algorithm, &lines, &files::local_stamp());
    let path = output_dir.join(format!("文件校验值_{}.txt", codes::stamp()));
    files::write_text(&path, &report)?;
    Ok(vec![path])
}

fn metadata_files(
    paths: &PortablePaths,
    inputs: &[PathBuf],
    output_dir: &Path,
    params: &Value,
    job_id: &str,
    progress: &mpsc::Sender<JobProgress>,
) -> Result<Vec<PathBuf>> {
    let mode = scalar(params, "mode")
        .unwrap_or_else(|| "view".into())
        .to_ascii_lowercase();
    let export = bool_param(params, "export");
    let mut outputs = Vec::new();
    for (index, input) in inputs.iter().enumerate() {
        let mut notes = Vec::new();
        if mode == "clean" {
            let cleaned = files::clean_one(paths, input, output_dir)?;
            outputs.push(cleaned.clone());
            notes.push(format!(
                "清理：已写入 {}",
                cleaned.file_name().and_then(|v| v.to_str()).unwrap_or("")
            ));
        }
        if export || mode == "view" {
            let rows = files::metadata_rows(input)?;
            let report = files::metadata_report(input, &rows, &notes, &files::local_stamp());
            let path = output_dir.join(format!("{}_信息.txt", files::stem(input)));
            files::write_text(&path, &report)?;
            outputs.push(path);
        }
        emit(
            progress,
            job_id,
            ((index + 1) * 100 / inputs.len()) as u8,
            "读取元数据",
        );
    }
    Ok(outputs)
}

/// Recording requires the Windows WGC/Media Foundation engine. Validation,
/// profile and target contracts are enforced here; the engine itself is the
/// documented P5 risk gate (Windows VM acceptance).
fn record_screen(inputs: &[PathBuf], output_dir: &Path, params: &Value) -> Result<Vec<PathBuf>> {
    capture::h264_preflight()?;
    if !inputs.is_empty() {
        return Err(invalid(
            "capture.record.input.unexpected",
            "屏幕录制不接受文件输入，请选择屏幕、窗口或框选区域。",
        ));
    }
    let target = capture::parse_target(params)?;
    let profile = capture::parse_profile(params)?;
    let _ = (
        target,
        profile,
        capture::output_path(output_dir, &codes::stamp()),
    );
    Err(invalid(
        "capture.record.engine-unavailable",
        "屏幕录制引擎尚未在 Rust 侧接线（Windows WGC + Media Foundation 风险门）。",
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn portable() -> (tempfile::TempDir, PortablePaths) {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        (dir, paths)
    }

    async fn execute(
        paths: PortablePaths,
        tool: &str,
        inputs: &[PathBuf],
        out: &Path,
        params: Value,
    ) -> Result<Option<String>> {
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
        ToolboxExecutor::new(paths)
            .execute(&request, CancellationToken::new(), tx)
            .await
    }

    #[tokio::test]
    async fn code_generate_then_scan_roundtrip() {
        let (_root, paths) = portable();
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let generated = execute(
            paths.clone(),
            "code.generate",
            &[],
            &out,
            serde_json::json!({"content": "TinyPix 离线测试", "size": 256}),
        )
        .await
        .expect("generate");
        let path = PathBuf::from(generated.as_deref().unwrap_or(""));
        assert!(path.exists());
        assert!(
            path.file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .starts_with("二维码_")
        );
        let report = execute(
            paths,
            "code.scan",
            std::slice::from_ref(&path),
            &out,
            Value::Null,
        )
        .await
        .expect("scan");
        let text = std::fs::read_to_string(report.as_deref().unwrap_or("")).expect("report");
        assert!(text.contains("TinyPix 离线测试"));
    }

    #[tokio::test]
    async fn batch_generation_uses_utf8_txt_and_sequence_suffix() {
        let (_root, paths) = portable();
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let txt = dir.path().join("codes.txt");
        std::fs::write(&txt, "alpha\nbeta\n").expect("txt");
        let result = execute(
            paths,
            "code.generate",
            std::slice::from_ref(&txt),
            &out,
            serde_json::json!({"format": "QR"}),
        )
        .await
        .expect("batch");
        assert!(result.as_deref().unwrap_or("").contains("_002.png"));
        assert!(Path::new(result.as_deref().unwrap_or("")).exists());
    }

    #[tokio::test]
    async fn file_rename_hash_and_metadata_work_on_real_files() {
        let (_root, paths) = portable();
        let dir = tempfile::tempdir().expect("tempdir");
        let out = dir.path().join("out");
        std::fs::create_dir_all(&out).expect("out");
        let input = dir.path().join("DSC_0001.txt");
        std::fs::write(&input, b"abc").expect("input");

        let renamed = execute(
            paths.clone(),
            "file.rename",
            std::slice::from_ref(&input),
            &out,
            serde_json::json!({"find": "DSC", "replace": "IMG"}),
        )
        .await
        .expect("rename");
        assert!(
            renamed
                .as_deref()
                .unwrap_or("")
                .ends_with("已整理_IMG_0001.txt")
        );
        assert_eq!(
            std::fs::read(&input).expect("source"),
            b"abc",
            "source is read-only"
        );

        let hash = execute(
            paths.clone(),
            "file.hash",
            std::slice::from_ref(&input),
            &out,
            serde_json::json!({"export": "1", "algorithm": "MD5"}),
        )
        .await
        .expect("hash");
        let report = std::fs::read_to_string(hash.as_deref().unwrap_or("")).expect("report");
        assert!(report.contains("900150983cd24fb0d6963f7d28e17f72"));

        let info = execute(
            paths,
            "file.metadata",
            std::slice::from_ref(&input),
            &out,
            Value::Null,
        )
        .await
        .expect("metadata");
        assert!(info.as_deref().unwrap_or("").ends_with("DSC_0001_信息.txt"));
    }

    #[tokio::test]
    async fn capture_preflight_uses_frozen_error() {
        let (_root, paths) = portable();
        let dir = tempfile::tempdir().expect("tempdir");
        let err = execute(
            paths,
            "capture.record",
            &[],
            dir.path(),
            serde_json::json!({"x": 0, "y": 0, "width": 800, "height": 600}),
        )
        .await
        .expect_err("preflight");
        assert!(format!("{err}").contains("此电脑缺少可用的 Windows H.264 编码器"));
    }

    #[test]
    fn all_frozen_tool_ids_are_declared() {
        assert_eq!(TOOLBOX_TOOLS.len(), 6);
        assert!(bool_param(&serde_json::json!({"export": "true"}), "export"));
        assert!(!bool_param(&serde_json::json!({}), "export"));
    }
}
