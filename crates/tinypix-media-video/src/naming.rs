//! Exact port of `src/TinyPix.Media/Video/VideoOutputNaming.cs`.
//!
//! Preserves the frozen FEATURE-MATRIX suffixes and the ` (n)` collision rule so
//! existing user files are never overwritten.

use std::path::{Path, PathBuf};

const FORMAT_EXTENSION: &[(&str, &str)] = &[
    ("mp4", "mp4"),
    ("mov", "mov"),
    ("mkv", "mkv"),
    ("avi", "avi"),
    ("webm", "webm"),
    ("mp3", "mp3"),
    ("wav", "wav"),
    ("aac", "aac"),
    ("flac", "flac"),
    ("gif", "gif"),
];

pub fn is_supported_format(format: Option<&str>) -> bool {
    format
        .map(|value| container_extension(value).is_some())
        .unwrap_or(false)
}

pub fn container_extension(format: &str) -> Option<&'static str> {
    FORMAT_EXTENSION
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(format))
        .map(|(_, ext)| *ext)
}

fn stem_of(input: &Path) -> String {
    input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("output")
        .to_string()
}

pub fn build_output_path_by_extension(
    input: &Path,
    suffix: &str,
    extension: &str,
    output_directory: &Path,
) -> PathBuf {
    let stem = stem_of(input);
    let candidate = output_directory.join(format!("{stem}{suffix}.{extension}"));
    if !candidate.exists() {
        return candidate;
    }
    for index in 1..=9_999 {
        let conflict = output_directory.join(format!("{stem}{suffix} ({index}).{extension}"));
        if !conflict.exists() {
            return conflict;
        }
    }
    output_directory.join(format!(
        "{stem}{suffix} ({}).{extension}",
        uuid::Uuid::new_v4().simple()
    ))
}

pub fn build_output_path(
    input: &Path,
    suffix: &str,
    format: &str,
    output_directory: &Path,
) -> PathBuf {
    let extension = container_extension(format).unwrap_or("mp4");
    build_output_path_by_extension(input, suffix, extension, output_directory)
}

pub fn original_extension(input: &Path) -> String {
    input
        .extension()
        .and_then(|value| value.to_str())
        .map(|value| value.to_ascii_lowercase())
        .filter(|value| !value.is_empty())
        .unwrap_or_else(|| "mp4".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_map_matches_oracle() {
        assert_eq!(FORMAT_EXTENSION.len(), 10);
        assert!(is_supported_format(Some("MP4")));
        assert!(!is_supported_format(Some("exe")));
        assert!(!is_supported_format(None));
        assert_eq!(container_extension("webm"), Some("webm"));
    }

    #[test]
    fn collision_rule_preserves_existing_files() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("clip.mov");
        let first = build_output_path(&input, "_转换", "mp4", dir.path());
        assert_eq!(first, dir.path().join("clip_转换.mp4"));
        std::fs::write(&first, b"existing").expect("write");
        let second = build_output_path(&input, "_转换", "mp4", dir.path());
        assert_eq!(second, dir.path().join("clip_转换 (1).mp4"));
        std::fs::write(&second, b"existing").expect("write");
        let third = build_output_path(&input, "_转换", "mp4", dir.path());
        assert_eq!(third, dir.path().join("clip_转换 (2).mp4"));
    }

    #[test]
    fn build_by_explicit_extension_and_original_extension() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("clip.MOV");
        assert_eq!(original_extension(&input), "mov");
        let out = build_output_path_by_extension(&input, "_片段_001", "mov", dir.path());
        assert_eq!(out, dir.path().join("clip_片段_001.mov"));
    }
}
