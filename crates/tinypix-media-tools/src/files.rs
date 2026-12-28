//! `file.rename` / `file.hash` / `file.metadata` frozen semantics (FEATURE-MATRIX §8).
//!
//! Mature crates: `sha2` / `md-5` for hashing, `atomicwrites` for atomic writes,
//! `lopdf` (through `tinypix-media-pdf`) for PDF metadata cleaning.
//! Source files are never modified: rename creates a renamed COPY in the
//! user-confirmed output directory, clean creates a `_已清理` copy.
//!
//! No network, no crash reporting, no panicking unwraps.

use std::{
    fs::File,
    io::{BufWriter, Read, Write},
    path::{Path, PathBuf},
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use tinypix_core::{Result, TinyPixError};

pub const HASH_BUFFER_SIZE: usize = 1024 * 1024; // frozen 1 MiB streaming buffer
const RESERVED_NAMES: [&str; 7] = ["CON", "PRN", "AUX", "NUL", "COM1", "COM2", "LPT1"];
const IMAGE_EXTENSIONS: [&str; 8] = ["jpg", "jpeg", "png", "webp", "bmp", "tiff", "tif", "gif"];
const MEDIA_EXTENSIONS: [&str; 8] = ["mp4", "mov", "mkv", "avi", "webm", "mp3", "wav", "m4a"];

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn extension(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or("")
        .to_ascii_lowercase()
}

pub fn stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("输出")
        .to_string()
}

/// Frozen conflict rule: append ` (n)` before the extension.
pub fn build_output_by_extension(
    input: &Path,
    suffix: &str,
    ext: &str,
    output_dir: &Path,
) -> PathBuf {
    let base = stem(input);
    let candidate = output_dir.join(format!("{base}{suffix}.{ext}"));
    if !candidate.exists() {
        return candidate;
    }
    let mut index = 1_u32;
    loop {
        let conflict = output_dir.join(format!("{base}{suffix} ({index}).{ext}"));
        if !conflict.exists() {
            return conflict;
        }
        index += 1;
    }
}

pub enum HashAlgorithm {
    Sha256,
    Md5,
}

impl HashAlgorithm {
    pub fn parse(text: Option<&str>) -> Result<Self> {
        match text
            .unwrap_or("SHA256")
            .trim()
            .to_ascii_uppercase()
            .as_str()
        {
            "SHA256" | "SHA-256" => Ok(Self::Sha256),
            "MD5" => Ok(Self::Md5),
            other => Err(invalid(
                "file.hash.algorithm-unsupported",
                format!("不支持的校验算法：{other}（支持 SHA-256 / MD5）"),
            )),
        }
    }

    pub fn label(&self) -> &'static str {
        match self {
            Self::Sha256 => "SHA-256",
            Self::Md5 => "MD5（仅兼容用途，不用于安全校验）",
        }
    }

    pub fn hex_length(&self) -> usize {
        match self {
            Self::Sha256 => 64,
            Self::Md5 => 32,
        }
    }
}

pub struct HashOutcome {
    pub value: String,
    pub status: String,
    pub length: u64,
}

/// Streaming hash with the frozen 1 MiB buffer.
pub fn hash_file(
    path: &Path,
    algorithm: &HashAlgorithm,
    expected: Option<&str>,
) -> Result<HashOutcome> {
    use md5::Md5;
    use sha2::{Digest, Sha256};
    let mut file = File::open(path)?;
    let mut buffer = vec![0_u8; HASH_BUFFER_SIZE];
    let mut length = 0_u64;
    let mut sha = Sha256::new();
    let mut md5 = Md5::new();
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        length += read as u64;
        match algorithm {
            HashAlgorithm::Sha256 => sha.update(&buffer[..read]),
            HashAlgorithm::Md5 => md5.update(&buffer[..read]),
        }
    }
    let value = match algorithm {
        HashAlgorithm::Sha256 => hex::encode(sha.finalize()),
        HashAlgorithm::Md5 => hex::encode(md5.finalize()),
    };
    let status = match expected {
        None => "未校验".to_string(),
        Some(expected)
            if expected.len() == algorithm.hex_length()
                && expected.eq_ignore_ascii_case(&value) =>
        {
            "匹配".to_string()
        }
        Some(expected) if expected.len() != algorithm.hex_length() => {
            return Err(invalid(
                "file.hash.expected-invalid",
                format!(
                    "校验值长度不正确（应为 {} 位十六进制）",
                    algorithm.hex_length()
                ),
            ));
        }
        Some(_) => "不匹配".to_string(),
    };
    Ok(HashOutcome {
        value,
        status,
        length,
    })
}

pub fn hash_line(path: &Path, outcome: &HashOutcome) -> String {
    format!(
        "{}\t{}\t{}\t{}",
        path.file_name().and_then(|v| v.to_str()).unwrap_or(""),
        outcome.length,
        outcome.value,
        outcome.status
    )
}

pub fn hash_report(algorithm: &HashAlgorithm, lines: &[String], stamp: &str) -> String {
    let mut report = String::from("TinyPix 文件校验值\n");
    report.push_str(&format!("生成时间：{stamp}\n"));
    report.push_str(&format!("算法：{}\n\n", algorithm.label()));
    report.push_str("文件名\t大小(字节)\t校验值\t状态\n");
    for line in lines {
        report.push_str(line);
        report.push('\n');
    }
    report
}

pub fn local_stamp() -> String {
    use time::{OffsetDateTime, macros::format_description};
    let now = OffsetDateTime::now_local().unwrap_or_else(|_| OffsetDateTime::now_utc());
    let fmt = format_description!("[year]-[month]-[day] [hour]:[minute]:[second]");
    now.format(&fmt)
        .unwrap_or_else(|_| "1970-01-01 00:00:00".into())
}

/// Frozen rename naming: prefix `已整理_`, optional `_NNN`, find/replace on stem
/// by default, extension locked unless explicitly unlocked.
pub fn compose_rename_name(
    source: &str,
    params: &serde_json::Value,
    number: usize,
) -> Result<String> {
    let get = |key: &str| -> Option<String> {
        match params.get(key)? {
            serde_json::Value::String(v) => Some(v.clone()),
            serde_json::Value::Number(v) => Some(v.to_string()),
            serde_json::Value::Bool(v) => Some(v.to_string()),
            _ => None,
        }
    };
    let truthy = |key: &str| -> bool {
        matches!(
            get(key).as_deref(),
            Some("1" | "true" | "TRUE" | "True" | "yes" | "on")
        )
    };
    let prefix = get("prefix").unwrap_or_else(|| "已整理_".into());
    let numbering = truthy("numbering");
    let lock_extension = !truthy("lockExtension");
    let find = get("find").unwrap_or_default();
    let replace = get("replace").unwrap_or_default();
    let dot = source.rfind('.');
    let (mut stem_part, mut extension) = match dot {
        Some(index) => (source[..index].to_string(), source[index..].to_string()),
        None => (source.to_string(), String::new()),
    };
    if lock_extension {
        if !find.is_empty() {
            stem_part = stem_part.replace(&find, &replace);
        }
    } else if !find.is_empty() {
        let whole = source.replace(&find, &replace);
        match whole.rfind('.') {
            Some(index) => {
                stem_part = whole[..index].to_string();
                extension = whole[index..].to_string();
            }
            None => {
                stem_part = whole;
                extension.clear();
            }
        }
    }
    let mut name = format!("{prefix}{stem_part}");
    if numbering {
        name.push_str(&format!("_{number:03}"));
    }
    name.push_str(&extension);
    validate_file_name(&name)?;
    Ok(name)
}

fn validate_file_name(name: &str) -> Result<()> {
    if name.trim().is_empty() {
        return Err(invalid("file.rename.name-invalid", "生成的文件名为空。"));
    }
    if name
        .chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
    {
        return Err(invalid(
            "file.rename.name-invalid",
            format!("生成的文件名包含非法字符：{name}"),
        ));
    }
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(name).trim();
    if stem.ends_with('.') || stem.ends_with(' ') {
        return Err(invalid(
            "file.rename.name-invalid",
            format!("生成的文件名以点或空格结尾：{name}"),
        ));
    }
    if RESERVED_NAMES.contains(&stem.to_ascii_uppercase().as_str()) {
        return Err(invalid(
            "file.rename.name-invalid",
            format!("生成的文件名是 Windows 保留名：{name}"),
        ));
    }
    Ok(())
}

pub fn resolve_conflict(target: PathBuf) -> PathBuf {
    if !target.exists() {
        return target;
    }
    let dir = target.parent().unwrap_or(Path::new(""));
    let ext = target.extension().and_then(|v| v.to_str()).unwrap_or("");
    let stem = target
        .file_stem()
        .and_then(|v| v.to_str())
        .unwrap_or("输出");
    for n in 1..u32::MAX {
        let candidate = dir.join(format!("{stem} ({n}).{ext}"));
        if !candidate.exists() {
            return candidate;
        }
    }
    target
}

/// Copy a file to a NEW path without touching the source (rename / clean).
pub fn copy_file(source: &Path, target: &Path) -> Result<()> {
    if let Some(parent) = target.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut input = File::open(source)?;
    let mut output = BufWriter::new(File::create(target)?);
    let mut buffer = vec![0_u8; HASH_BUFFER_SIZE];
    loop {
        let read = input.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        output.write_all(&buffer[..read])?;
    }
    output.flush()?;
    Ok(())
}

pub fn metadata_rows(path: &Path) -> Result<Vec<(String, String, String)>> {
    let metadata = std::fs::metadata(path)?;
    let mut rows = vec![
        (
            "文件".into(),
            "名称".into(),
            path.file_name()
                .and_then(|v| v.to_str())
                .unwrap_or("")
                .into(),
        ),
        (
            "文件".into(),
            "大小(字节)".into(),
            metadata.len().to_string(),
        ),
        ("文件".into(), "类型".into(), extension(path)),
    ];
    if extension(path) == "pdf" {
        let count = tinypix_media_pdf::document::load(path)
            .map(|doc| tinypix_media_pdf::document::page_count(&doc))
            .unwrap_or(0);
        rows.extend(tinypix_media_pdf::rules::read_rows(path, count, "7")?);
    }
    Ok(rows)
}

pub fn metadata_report(
    path: &Path,
    rows: &[(String, String, String)],
    notes: &[String],
    stamp: &str,
) -> String {
    let mut report = String::from("TinyPix 文件与媒体信息\n");
    report.push_str(&format!("生成时间：{stamp}\n\n"));
    report.push_str(&format!(
        "文件：{}\n\n",
        path.file_name().and_then(|v| v.to_str()).unwrap_or("")
    ));
    let mut group: Option<&str> = None;
    for (row_group, name, value) in rows {
        if group != Some(row_group.as_str()) {
            group = Some(row_group);
            report.push_str(&format!("[{row_group}]\n"));
        }
        report.push_str(&format!("  {name}：{value}\n"));
    }
    for note in notes {
        report.push_str(&format!("  {note}\n"));
    }
    report.push_str(
        "\n说明：查看为只读；清理仅移除矩阵明确支持的元数据字段，不承诺正文/画面隐私清除。\n",
    );
    report
}

pub fn write_text(path: &Path, text: &str) -> Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    AtomicFile::new(path, AllowOverwrite)
        .write(|file| file.write_all(text.as_bytes()))
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

/// Clean an image by re-encoding pixel data only (EXIF/XMP stripped).
pub fn clean_image(input: &Path, output: &Path) -> Result<()> {
    let image = image::open(input)
        .map_err(|err| invalid("file.metadata.image-failed", format!("{err}")))?;
    image
        .save(output)
        .map_err(|err| invalid("file.metadata.image-failed", format!("{err}")))
}

pub fn clean_pdf(input: &Path, output: &Path) -> Result<()> {
    tinypix_media_pdf::rules::check_clean_allowed(input)?;
    let mut doc = tinypix_media_pdf::document::load(input)?;
    tinypix_media_pdf::document::clean_metadata(&mut doc)?;
    tinypix_media_pdf::document::write_document(doc, output)
}

/// Frozen `-map_metadata -1 -c copy` cleanup through the staged local FFmpeg.
pub fn clean_media(paths: &tinypix_core::PortablePaths, input: &Path, output: &Path) -> Result<()> {
    let name = if cfg!(windows) {
        "ffmpeg.exe"
    } else {
        "ffmpeg"
    };
    let engine = paths.engines_dir().join(name);
    if !engine.is_file() {
        return Err(invalid(
            "file.metadata.engine-missing",
            format!("无法定位本地媒体引擎：{}", engine.display()),
        ));
    }
    let result = std::process::Command::new(&engine)
        .args(["-y", "-i"])
        .arg(input)
        .args(["-map_metadata", "-1", "-c", "copy"])
        .arg(output)
        .output()?;
    if !result.status.success() {
        return Err(invalid(
            "file.metadata.engine-failed",
            format!(
                "媒体引擎返回非零退出码 {}。{}",
                result.status,
                String::from_utf8_lossy(&result.stderr)
            ),
        ));
    }
    Ok(())
}

pub fn clean_one(
    paths: &tinypix_core::PortablePaths,
    input: &Path,
    output_dir: &Path,
) -> Result<PathBuf> {
    let ext = extension(input);
    let output = build_output_by_extension(input, "_已清理", &ext, output_dir);
    if IMAGE_EXTENSIONS.contains(&ext.as_str()) {
        clean_image(input, &output)?;
    } else if MEDIA_EXTENSIONS.contains(&ext.as_str()) {
        clean_media(paths, input, &output)?;
    } else if ext == "pdf" {
        clean_pdf(input, &output)?;
    } else {
        return Err(invalid(
            "file.metadata.clean-unsupported",
            format!(
                "不支持清理该类型的元数据（深度矩阵仅开放 图片/音视频/PDF）：{}",
                input.display()
            ),
        ));
    }
    Ok(output)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sha256_and_md5_streaming_hashes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = dir.path().join("sample.bin");
        std::fs::write(&path, b"abc").expect("write");
        let sha = hash_file(&path, &HashAlgorithm::Sha256, None).expect("sha");
        assert_eq!(
            sha.value,
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(sha.status, "未校验");
        assert_eq!(sha.length, 3);
        let md5 = hash_file(&path, &HashAlgorithm::Md5, None).expect("md5");
        assert_eq!(md5.value, "900150983cd24fb0d6963f7d28e17f72");
        assert!(
            hash_file(&path, &HashAlgorithm::Sha256, Some(&sha.value))
                .expect("ok")
                .status
                == "匹配"
        );
        assert!(hash_file(&path, &HashAlgorithm::Sha256, Some("00")).is_err());
        assert!(HashAlgorithm::parse(Some("bogus")).is_err());
    }

    #[test]
    fn hash_report_uses_frozen_header() {
        let report = hash_report(
            &HashAlgorithm::Md5,
            &["a.bin\t3\t900150983cd24fb0d6963f7d28e17f72\t匹配".into()],
            "2026-12-28 15:00:00",
        );
        assert!(report.contains("算法：MD5（仅兼容用途，不用于安全校验）"));
        assert!(report.contains("文件名\t大小(字节)\t校验值\t状态"));
        assert!(report.contains("生成时间：2026-12-28 15:00:00"));
    }

    #[test]
    fn rename_naming_keeps_extension_and_numbers() {
        let params = serde_json::json!({"numbering": "1", "find": "DSC", "replace": "IMG"});
        assert_eq!(
            compose_rename_name("DSC_0001.JPG", &params, 3).expect("name"),
            "已整理_IMG_0001_003.JPG"
        );
        let unlocked = serde_json::json!({"lockExtension": "1", "find": "jpg", "replace": "png"});
        assert_eq!(
            compose_rename_name("a.jpg", &unlocked, 1).expect("name"),
            "已整理_a.png"
        );
        assert!(compose_rename_name("CON.txt", &serde_json::json!({"prefix": ""}), 1).is_err());
        assert!(compose_rename_name("a/b.txt", &serde_json::json!({"prefix": ""}), 1).is_err());
        assert_eq!(HASH_BUFFER_SIZE, 1024 * 1024);
    }

    #[test]
    fn conflict_rule_and_copy_never_touch_source() {
        let dir = tempfile::tempdir().expect("tempdir");
        let src = dir.path().join("photo.jpg");
        std::fs::write(&src, b"original").expect("src");
        let first = build_output_by_extension(&src, "_已清理", "jpg", dir.path());
        assert_eq!(first, dir.path().join("photo_已清理.jpg"));
        copy_file(&src, &first).expect("copy");
        assert_eq!(
            build_output_by_extension(&src, "_已清理", "jpg", dir.path()),
            dir.path().join("photo_已清理 (1).jpg")
        );
        assert_eq!(std::fs::read(&src).expect("read"), b"original");
        assert_eq!(std::fs::read(&first).expect("read"), b"original");
    }

    #[test]
    fn metadata_report_groups_rows() {
        let rows = vec![
            ("文件".into(), "名称".into(), "a.png".into()),
            ("PDF".into(), "页数".into(), "3".into()),
        ];
        let report = metadata_report(
            Path::new("a.png"),
            &rows,
            &["清理：已写入 b.png".into()],
            "2026-12-28 15:00:00",
        );
        assert!(report.contains("[文件]"));
        assert!(report.contains("[PDF]"));
        assert!(report.contains("清理：已写入 b.png"));
        assert!(report.contains("不承诺正文/画面隐私清除"));
    }
}
