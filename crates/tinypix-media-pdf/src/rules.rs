//! Read-only / modify gates ported from `PdfRules.cs` (FEATURE-MATRIX §2.2, §8).
//!
//! Signed PDFs are a hard block for modify-type tools: writing a copy invalidates
//! the original signature. Encrypted PDFs are rejected everywhere (TinyPix never
//! accepts a password). Detection is byte-level on the frozen markers because
//! incremental-update signatures can be missed by object-model parsers.
//!
//! No network, no crash reporting, no panicking unwraps.

use std::{fs::File, io::Read, path::Path};
use tinypix_core::{Result, TinyPixError};

/// Frozen maximum bytes scanned for signature markers.
pub const MAXIMUM_SIGNATURE_SCAN_BYTES: u64 = 64 * 1024 * 1024;

const BYTE_RANGE_MARKER: &[u8] = b"/ByteRange";
const SIG_TYPE_MARKER: &[u8] = b"/Type/Sig";
const SIG_TYPE_SPACED_MARKER: &[u8] = b"/Type /Sig";
const ENCRYPT_MARKER: &[u8] = b"/Encrypt";
const CHUNK_SIZE: usize = 1024 * 1024;
const MAX_MARKER_LEN: usize = 12;

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

/// True when any frozen signature marker appears within the scan cap, including
/// markers spanning a chunk boundary (carry window).
pub fn has_signature(path: &Path) -> Result<bool> {
    let metadata = std::fs::metadata(path)?;
    let mut remaining = metadata.len().min(MAXIMUM_SIGNATURE_SCAN_BYTES);
    if remaining == 0 {
        return Ok(false);
    }
    let mut file = File::open(path)?;
    let mut buffer = vec![0_u8; CHUNK_SIZE];
    let mut carry = Vec::<u8>::new();
    while remaining > 0 {
        let to_read = (CHUNK_SIZE as u64).min(remaining) as usize;
        let read = file.read(&mut buffer[..to_read])?;
        if read == 0 {
            break;
        }
        remaining -= read as u64;
        let mut window = Vec::with_capacity(carry.len() + read);
        window.extend_from_slice(&carry);
        window.extend_from_slice(&buffer[..read]);
        if contains_signature_marker(&window) {
            return Ok(true);
        }
        let keep = read.min(MAX_MARKER_LEN - 1);
        carry.clear();
        carry.extend_from_slice(&buffer[read - keep..read]);
    }
    Ok(false)
}

fn contains_signature_marker(window: &[u8]) -> bool {
    contains(window, BYTE_RANGE_MARKER)
        || contains(window, SIG_TYPE_MARKER)
        || contains(window, SIG_TYPE_SPACED_MARKER)
}

fn contains(window: &[u8], marker: &[u8]) -> bool {
    if marker.len() > window.len() {
        return false;
    }
    window
        .windows(marker.len())
        .any(|candidate| candidate == marker)
}

/// Cheap trailer-level encryption check, equivalent to `PdfDocument.IsEncrypted`
/// for the gate's purpose (TinyPix never takes a password, so no auth is tried).
pub fn is_encrypted(path: &Path) -> Result<bool> {
    let metadata = std::fs::metadata(path)?;
    let mut remaining = metadata.len().min(MAXIMUM_SIGNATURE_SCAN_BYTES);
    let mut file = File::open(path)?;
    let mut buffer = vec![0_u8; CHUNK_SIZE];
    let mut carry = Vec::<u8>::new();
    while remaining > 0 {
        let to_read = (CHUNK_SIZE as u64).min(remaining) as usize;
        let read = file.read(&mut buffer[..to_read])?;
        if read == 0 {
            break;
        }
        remaining -= read as u64;
        let mut window = Vec::with_capacity(carry.len() + read);
        window.extend_from_slice(&carry);
        window.extend_from_slice(&buffer[..read]);
        if contains(&window, ENCRYPT_MARKER) {
            return Ok(true);
        }
        let keep = read.min(MAX_MARKER_LEN - 1);
        carry.clear();
        carry.extend_from_slice(&buffer[read - keep..read]);
    }
    Ok(false)
}

/// Frozen modify gate. Returns a hard-block reason or `Ok(())`.
pub fn check_modify_allowed(path: &Path) -> Result<()> {
    if has_signature(path)? {
        return Err(invalid(
            "pdf.modify.signed",
            "修改副本会使原签名失效，请改用只读导出。",
        ));
    }
    if is_encrypted(path)? {
        return Err(invalid(
            "pdf.modify.encrypted",
            "该 PDF 已加密，TinyPix 不接收密码，无法处理。",
        ));
    }
    Ok(())
}

/// Read-only gate: signed PDFs are allowed (export carries no signature),
/// encrypted/broken ones are not.
pub fn check_read_only_allowed(path: &Path) -> Result<()> {
    if is_encrypted(path)? {
        return Err(invalid(
            "pdf.read.encrypted",
            "该 PDF 已加密，TinyPix 不接收密码，无法处理。",
        ));
    }
    Ok(())
}

/// Clean gate for `file.metadata` (frozen wording).
pub fn check_clean_allowed(path: &Path) -> Result<()> {
    if has_signature(path)? {
        return Err(invalid(
            "pdf.clean.signed",
            "该 PDF 含数字签名，清理会使签名失效，已阻止。请改用只读查看/导出。",
        ));
    }
    if is_encrypted(path)? {
        return Err(invalid(
            "pdf.clean.encrypted",
            "该 PDF 已加密，无法在不知道密码的情况下清理元数据。",
        ));
    }
    Ok(())
}

/// Frozen `file.metadata` read-only rows (PDF group).
pub fn read_rows(
    path: &Path,
    page_count: usize,
    version: &str,
) -> Result<Vec<(String, String, String)>> {
    let signature = has_signature(path)?;
    let encrypted = is_encrypted(path)?;
    Ok(vec![
        ("PDF".into(), "页数".into(), page_count.to_string()),
        ("PDF".into(), "版本".into(), format!("1.{version}")),
        ("PDF".into(), "XMP 元数据".into(), "无".into()),
        ("PDF".into(), "文档信息".into(), "无".into()),
        (
            "PDF".into(),
            "签名状态".into(),
            if signature {
                "含签名（只读；清理被阻止）".into()
            } else {
                "无签名".into()
            },
        ),
        (
            "PDF".into(),
            "加密".into(),
            if encrypted {
                "已加密".into()
            } else {
                "未加密".into()
            },
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = dir.join(name);
        std::fs::write(&path, bytes).expect("write");
        path
    }

    #[test]
    fn signature_markers_are_detected() {
        let dir = tempfile::tempdir().expect("tempdir");
        for (name, marker) in [
            ("byte.pdf", BYTE_RANGE_MARKER),
            ("sig.pdf", SIG_TYPE_MARKER),
            ("spaced.pdf", SIG_TYPE_SPACED_MARKER),
        ] {
            let mut bytes = b"%PDF-1.7\n".to_vec();
            bytes.extend_from_slice(marker);
            let path = write(dir.path(), name, &bytes);
            assert!(has_signature(&path).expect("scan"), "{name}");
            assert!(check_modify_allowed(&path).is_err());
            assert!(check_clean_allowed(&path).is_err());
            assert!(
                check_read_only_allowed(&path).is_ok(),
                "read-only allows signed PDFs"
            );
        }
    }

    #[test]
    fn clean_pdf_passes_all_gates() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(
            dir.path(),
            "clean.pdf",
            b"%PDF-1.7\n1 0 obj\n<< /Type /Catalog >>\nendobj\n",
        );
        assert!(!has_signature(&path).expect("scan"));
        assert!(check_modify_allowed(&path).is_ok());
        assert!(check_read_only_allowed(&path).is_ok());
        assert!(check_clean_allowed(&path).is_ok());
    }

    #[test]
    fn encrypted_pdf_is_blocked_everywhere() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(
            dir.path(),
            "enc.pdf",
            b"%PDF-1.7\ntrailer\n<< /Encrypt 3 0 R >>\n",
        );
        assert!(is_encrypted(&path).expect("scan"));
        assert!(check_modify_allowed(&path).is_err());
        assert!(check_read_only_allowed(&path).is_err());
        assert!(check_clean_allowed(&path).is_err());
    }

    #[test]
    fn marker_spanning_chunk_boundary_is_detected() {
        let dir = tempfile::tempdir().expect("tempdir");
        let mut bytes = vec![b'x'; CHUNK_SIZE - 4];
        bytes.extend_from_slice(BYTE_RANGE_MARKER);
        let path = write(dir.path(), "boundary.pdf", &bytes);
        assert!(has_signature(&path).expect("scan"));
    }

    #[test]
    fn scan_cap_is_64_mib() {
        assert_eq!(MAXIMUM_SIGNATURE_SCAN_BYTES, 67_108_864);
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "empty.pdf", b"");
        assert!(!has_signature(&path).expect("scan"));
    }

    #[test]
    fn read_rows_reflect_signature_status() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = write(dir.path(), "rows.pdf", b"%PDF-1.4\n/Type/Sig\n");
        let rows = read_rows(&path, 3, "4").expect("rows");
        assert_eq!(rows[0].2, "3");
        assert_eq!(rows[1].2, "1.4");
        assert!(rows[4].2.contains("含签名"));
        assert_eq!(rows[5].2, "未加密");
    }
}
