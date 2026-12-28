//! Exact port of `src/TinyPix.Media/Images/ImageOutputNaming.cs`.

use std::path::{Path, PathBuf};

pub fn build_output_path(
    input: &Path,
    suffix: &str,
    extension: &str,
    output_directory: &Path,
) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("output");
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

pub fn build_sequence_output_path(
    input: &Path,
    suffix: &str,
    index: usize,
    extension: &str,
    output_directory: &Path,
) -> PathBuf {
    build_output_path(
        input,
        &format!("{suffix}_{index:03}"),
        extension,
        output_directory,
    )
}

pub fn first_stem(inputs: &[PathBuf]) -> String {
    inputs
        .first()
        .and_then(|path| path.file_stem())
        .and_then(|value| value.to_str())
        .unwrap_or("output")
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn suffixes_and_collision_rule() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("photo.PNG");
        let first = build_output_path(&input, "_缩放", "png", dir.path());
        assert_eq!(first, dir.path().join("photo_缩放.png"));
        std::fs::write(&first, b"old").expect("write");
        let second = build_output_path(&input, "_缩放", "png", dir.path());
        assert_eq!(second, dir.path().join("photo_缩放 (1).png"));
        assert_eq!(
            build_sequence_output_path(&input, "_联系表", 2, "jpg", dir.path()),
            dir.path().join("photo_联系表_002.jpg")
        );
    }
}
