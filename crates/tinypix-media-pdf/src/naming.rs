//! Frozen PDF output naming, ported 1:1 from `PdfNaming.cs` (FEATURE-MATRIX §6).
//!
//! Single output: `{stem}{suffix}.pdf`, sequence: `{stem}_{suffix}_{index:000}.{ext}`;
//! collisions always use the ` (n)` suffix shared with the video/image tools.

use std::path::{Path, PathBuf};

pub fn build(input: &Path, suffix: &str, output_dir: &Path) -> PathBuf {
    let stem = file_stem(input);
    let candidate = output_dir.join(format!("{stem}{suffix}.pdf"));
    if !candidate.exists() {
        return candidate;
    }
    let mut index = 1_u32;
    loop {
        let conflict = output_dir.join(format!("{stem}{suffix} ({index}).pdf"));
        if !conflict.exists() {
            return conflict;
        }
        index += 1;
    }
}

/// Batch sequences bump the whole batch together so numbering stays contiguous.
pub fn build_sequence(
    input: &Path,
    suffix: &str,
    extension: &str,
    count: usize,
    output_dir: &Path,
) -> Vec<PathBuf> {
    let stem = file_stem(input);
    let mut offset = 1_usize;
    while output_dir
        .join(format(stem, suffix, extension, offset, 0))
        .exists()
    {
        offset += 1;
    }
    (0..count)
        .map(|i| output_dir.join(format(stem, suffix, extension, i + offset, 0)))
        .collect()
}

/// Per-page sequence with the ordinary ` (n)` collision rule.
pub fn sequence_path(
    input: &Path,
    suffix: &str,
    extension: &str,
    index: usize,
    output_dir: &Path,
) -> PathBuf {
    let stem = file_stem(input);
    let path = output_dir.join(format(stem, suffix, extension, index, 0));
    if !path.exists() {
        return path;
    }
    let mut bump = 1_u32;
    loop {
        let conflict = output_dir.join(format(stem, suffix, extension, index, bump));
        if !conflict.exists() {
            return conflict;
        }
        bump += 1;
    }
}

fn format(stem: &str, suffix: &str, extension: &str, index: usize, bump: u32) -> String {
    if bump == 0 {
        format!("{stem}_{suffix}_{index:03}.{extension}")
    } else {
        format!("{stem}_{suffix}_{index:03} ({bump}).{extension}")
    }
}

fn file_stem(input: &Path) -> &str {
    input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("输出")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn single_output_uses_frozen_suffix_and_collision_rule() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = Path::new("/media/report.pdf");
        let first = build(input, "_合并", dir.path());
        assert_eq!(first, dir.path().join("report_合并.pdf"));
        std::fs::write(&first, b"pdf").expect("seed");
        assert_eq!(
            build(input, "_重排", dir.path()),
            dir.path().join("report_重排.pdf")
        );
        assert_eq!(
            build(input, "_合并", dir.path()),
            dir.path().join("report_合并 (1).pdf")
        );
        std::fs::write(dir.path().join("report_合并 (1).pdf"), b"pdf").expect("seed");
        assert_eq!(
            build(input, "_合并", dir.path()),
            dir.path().join("report_合并 (2).pdf")
        );
    }

    #[test]
    fn batch_sequence_bumps_whole_batch() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = Path::new("/media/report.pdf");
        let first = build_sequence(input, "_页", "pdf", 3, dir.path());
        assert_eq!(
            first
                .iter()
                .map(|p| p.file_name().expect("name").to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            // C# oracle: `{stem}_{suffix}_{index:000}` with suffix="_页" yields a
            // double underscore; kept 1:1 (FEATURE-MATRIX prose says single).
            [
                "report__页_001.pdf",
                "report__页_002.pdf",
                "report__页_003.pdf"
            ]
        );
        std::fs::write(&first[0], b"pdf").expect("seed");
        let second = build_sequence(input, "_页", "pdf", 2, dir.path());
        assert_eq!(
            second
                .iter()
                .map(|p| p.file_name().expect("name").to_string_lossy().to_string())
                .collect::<Vec<_>>(),
            ["report__页_002.pdf", "report__页_003.pdf"]
        );
    }

    #[test]
    fn per_page_sequence_uses_zero_padded_index_and_collision_bump() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = Path::new("/media/report.pdf");
        let first = sequence_path(input, "_页", "png", 1, dir.path());
        assert_eq!(first, dir.path().join("report__页_001.png"));
        std::fs::write(&first, b"png").expect("seed");
        assert_eq!(
            sequence_path(input, "_页", "png", 1, dir.path()),
            dir.path().join("report__页_001 (1).png")
        );
        assert_eq!(
            sequence_path(input, "_页", "png", 12, dir.path()),
            dir.path().join("report__页_012.png")
        );
    }

    #[test]
    fn all_frozen_suffixes_are_supported() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = Path::new("doc.pdf");
        for suffix in ["_合并", "_重排", "_旋转", "_水印", "_图片合成", "_压缩"] {
            assert!(
                build(input, suffix, dir.path())
                    .file_name()
                    .expect("name")
                    .to_string_lossy()
                    .contains(suffix)
            );
        }
    }
}
