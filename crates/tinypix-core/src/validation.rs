//! Ported from 3.5.1 `src-tauri/src/infrastructure/validation.rs` (13 verified tests).
//! Maps `InvalidParam` to `TinyPixError::Validation` without panic-style unwraps.

use std::path::{Path, PathBuf};

use crate::error::{Result, TinyPixError};

pub fn validate_video_path(path: &str) -> Result<PathBuf> {
    if path.is_empty() {
        return Err(TinyPixError::Validation("路径不能为空".into()));
    }
    let p = PathBuf::from(path);
    if !p.exists() {
        return Err(TinyPixError::Validation(format!("文件不存在: {path}")));
    }
    if !p.is_file() {
        return Err(TinyPixError::Validation(format!("不是文件: {path}")));
    }
    Ok(p)
}

pub fn validate_output_path(path: &str) -> Result<PathBuf> {
    if path.is_empty() {
        return Err(TinyPixError::Validation("输出路径不能为空".into()));
    }
    let p = PathBuf::from(path);
    if let Some(parent) = p.parent() {
        if !parent.exists() {
            return Err(TinyPixError::Validation(format!(
                "输出目录不存在: {}",
                parent.display()
            )));
        }
    }
    Ok(p)
}

/// Keep existing user files intact by choosing the first available sibling ` (n)`.
pub fn unique_output_path(requested: &Path) -> PathBuf {
    if !requested.exists() {
        return requested.to_path_buf();
    }
    let parent = requested.parent().unwrap_or_else(|| Path::new("."));
    let stem = requested
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("output");
    let extension = requested.extension().and_then(|value| value.to_str());
    for index in 1..=9_999 {
        let name = match extension {
            Some(extension) => format!("{stem} ({index}).{extension}"),
            None => format!("{stem} ({index})"),
        };
        let candidate = parent.join(name);
        if !candidate.exists() {
            return candidate;
        }
    }
    let suffix = uuid::Uuid::new_v4().simple().to_string();
    match extension {
        Some(extension) => parent.join(format!("{stem}-{suffix}.{extension}")),
        None => parent.join(format!("{stem}-{suffix}")),
    }
}

pub fn validate_time_range(start_secs: f64, end_secs: f64, total_secs: f64) -> Result<()> {
    if start_secs < 0.0 {
        return Err(TinyPixError::Validation("起始时间不能为负数".into()));
    }
    if start_secs >= end_secs {
        return Err(TinyPixError::Validation("起始时间必须小于结束时间".into()));
    }
    if total_secs > 0.0 && end_secs > total_secs {
        return Err(TinyPixError::Validation(format!(
            "结束时间 ({end_secs:.2}s) 超过视频总时长 ({total_secs:.2}s)"
        )));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_validate_video_path_empty() {
        assert!(matches!(
            validate_video_path(""),
            Err(TinyPixError::Validation(ref s)) if s == "路径不能为空"
        ));
    }

    #[test]
    fn test_validate_video_path_not_exists() {
        assert!(matches!(
            validate_video_path("/nonexistent/path/file.mp4"),
            Err(TinyPixError::Validation(ref s)) if s.contains("文件不存在")
        ));
    }

    #[test]
    fn test_validate_video_path_is_directory() {
        let temp_dir = std::env::temp_dir();
        let path = temp_dir.to_str().expect("temp dir str");
        assert!(matches!(
            validate_video_path(path),
            Err(TinyPixError::Validation(ref s)) if s.contains("不是文件")
        ));
    }

    #[test]
    fn test_validate_video_path_valid() {
        let dir = tempfile::tempdir().expect("tempdir");
        let temp_file = dir.path().join("tinypix_test_validate.mp4");
        std::fs::write(&temp_file, b"test").expect("write");
        let path = temp_file.to_str().expect("file str");
        assert_eq!(
            validate_video_path(path).expect("valid"),
            PathBuf::from(path)
        );
    }

    #[test]
    fn test_validate_output_path_empty() {
        assert!(matches!(
            validate_output_path(""),
            Err(TinyPixError::Validation(ref s)) if s == "输出路径不能为空"
        ));
    }

    #[test]
    fn test_validate_output_path_parent_not_exists() {
        assert!(matches!(
            validate_output_path("/nonexistent_dir/output.mp4"),
            Err(TinyPixError::Validation(ref s)) if s.contains("输出目录不存在")
        ));
    }

    #[test]
    fn test_validate_output_path_valid() {
        let dir = tempfile::tempdir().expect("tempdir");
        let output = dir.path().join("output.mp4");
        let path = output.to_str().expect("output str");
        assert!(validate_output_path(path).is_ok());
    }

    #[test]
    fn test_validate_output_path_root_level() {
        #[cfg(unix)]
        assert!(validate_output_path("/output.mp4").is_ok());
    }

    #[test]
    fn test_validate_time_range_negative_start() {
        assert!(matches!(
            validate_time_range(-1.0, 10.0, 100.0),
            Err(TinyPixError::Validation(ref s)) if s == "起始时间不能为负数"
        ));
    }

    #[test]
    fn test_validate_time_range_start_equals_end() {
        assert!(matches!(
            validate_time_range(5.0, 5.0, 100.0),
            Err(TinyPixError::Validation(ref s)) if s == "起始时间必须小于结束时间"
        ));
    }

    #[test]
    fn test_validate_time_range_start_greater_than_end() {
        assert!(matches!(
            validate_time_range(10.0, 5.0, 100.0),
            Err(TinyPixError::Validation(ref s)) if s == "起始时间必须小于结束时间"
        ));
    }

    #[test]
    fn test_validate_time_range_end_exceeds_total() {
        assert!(matches!(
            validate_time_range(0.0, 15.0, 10.0),
            Err(TinyPixError::Validation(ref s)) if s.contains("超过视频总时长")
        ));
    }

    #[test]
    fn test_validate_time_range_valid() {
        assert!(validate_time_range(0.0, 10.0, 15.0).is_ok());
    }

    #[test]
    fn test_validate_time_range_zero_total_allows_any_end() {
        assert!(validate_time_range(0.0, 999.0, 0.0).is_ok());
    }

    #[test]
    fn unique_output_path_never_overwrites() {
        let dir = tempfile::tempdir().expect("tempdir");
        let requested = dir.path().join("out.mp4");
        std::fs::write(&requested, b"original").expect("write");
        let next = unique_output_path(&requested);
        assert_eq!(next, dir.path().join("out (1).mp4"));
        assert_eq!(std::fs::read(&requested).expect("read"), b"original");
    }
}
