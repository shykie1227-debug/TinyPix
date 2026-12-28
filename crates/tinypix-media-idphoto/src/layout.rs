//! Pure validation, output naming and 6"/5" print grid math for the three
//! `idphoto.*` tools (FEATURE-MATRIX §5 / C# `IdPhotoPrintHandler.cs`).

use std::path::{Path, PathBuf};

use serde_json::Value;
use tinypix_core::{Result, TinyPixError};

use crate::templates::{self, IdPhotoPreset};

const PAPER_DPI: f64 = 300.0;
const GAP_MM: f64 = 2.0;
const CUT_LINE_MM: f64 = 0.25;

pub fn scalar(params: &Value, key: &str) -> Option<String> {
    match params.get(key)? {
        Value::String(value) => Some(value.clone()),
        Value::Number(value) => Some(value.to_string()),
        Value::Bool(value) => Some(value.to_string()),
        _ => None,
    }
}

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn resolve_preset(params: &Value, code: &str) -> Result<&'static IdPhotoPreset> {
    let preset_id = scalar(params, "preset").unwrap_or_else(|| "office-1in".to_string());
    templates::find(&preset_id).ok_or_else(|| invalid(code, format!("未知模板：{preset_id}")))
}

pub fn validate(
    tool_id: &str,
    inputs: &[PathBuf],
    params: &Value,
) -> Result<&'static IdPhotoPreset> {
    if tool_id == "idphoto.create" && inputs.is_empty() {
        return Err(invalid("idphoto.create.input-empty", "至少需要 1 张图片。"));
    }
    let missing_code = match tool_id {
        "idphoto.create" => "idphoto.create.input-missing",
        "idphoto.check" => "idphoto.check.input-missing",
        "idphoto.print" => "idphoto.print.input-missing",
        _ => return Err(TinyPixError::UnsupportedTool(tool_id.to_string())),
    };
    for input in inputs {
        if !input.is_file() {
            return Err(invalid(
                missing_code,
                format!("文件不存在：{}", input.display()),
            ));
        }
    }
    let preset_code = if tool_id == "idphoto.create" {
        "idphoto.create.preset-invalid"
    } else {
        "idphoto.check.preset-invalid"
    };
    let preset = resolve_preset(params, preset_code)?;
    if tool_id == "idphoto.print" {
        let paper = scalar(params, "paper").unwrap_or_else(|| "6inch".to_string());
        if paper != "6inch" && paper != "5inch" {
            return Err(invalid(
                "idphoto.print.paper-invalid",
                "纸张仅支持 6inch 或 5inch。",
            ));
        }
    }
    if tool_id == "idphoto.create" {
        let bg = scalar(params, "background").unwrap_or_else(|| "白".to_string());
        if !is_supported_background(&bg) {
            return Err(invalid(
                "idphoto.create.background-unsupported",
                "背景颜色无法识别。",
            ));
        }
    }
    Ok(preset)
}

fn is_supported_background(value: &str) -> bool {
    matches!(value, "白" | "蓝" | "红" | "white" | "blue" | "red") || value.starts_with('#')
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PrintLayout {
    pub landscape: bool,
    pub cols: u32,
    pub rows: u32,
    pub capacity: u32,
    pub canvas_w: u32,
    pub canvas_h: u32,
    pub photo_w: u32,
    pub photo_h: u32,
    pub gap_px: u32,
    pub cut_px: u32,
}

/// Exact port of `IdPhotoPrintHandler` grid computation.
pub fn print_layout(preset: &IdPhotoPreset, paper: &str) -> PrintLayout {
    let (paper_w, paper_h) = if paper == "5inch" {
        (89.0, 127.0)
    } else {
        (102.0, 152.0)
    };
    let photo_w = preset.width_mm + GAP_MM;
    let photo_h = preset.height_mm + GAP_MM;
    let cols_landscape = (paper_h / photo_w) as u32;
    let rows_landscape = (paper_w / photo_h) as u32;
    let cols_portrait = (paper_w / photo_w) as u32;
    let rows_portrait = (paper_h / photo_h) as u32;
    let landscape = cols_landscape * rows_landscape >= cols_portrait * rows_portrait;
    let cols = if landscape {
        cols_landscape
    } else {
        cols_portrait
    };
    let rows = if landscape {
        rows_landscape
    } else {
        rows_portrait
    };
    let canvas_w = if landscape { paper_h } else { paper_w };
    let canvas_h = if landscape { paper_w } else { paper_h };
    PrintLayout {
        landscape,
        cols,
        rows,
        capacity: cols * rows,
        canvas_w: (canvas_w / 25.4 * PAPER_DPI) as u32,
        canvas_h: (canvas_h / 25.4 * PAPER_DPI) as u32,
        photo_w: (preset.width_mm / 25.4 * PAPER_DPI) as u32,
        photo_h: (preset.height_mm / 25.4 * PAPER_DPI) as u32,
        gap_px: (GAP_MM / 25.4 * PAPER_DPI) as u32,
        cut_px: ((CUT_LINE_MM / 25.4 * PAPER_DPI) as u32).max(1),
    }
}

pub fn build_output_path(
    input: &Path,
    suffix: &str,
    extension: &str,
    output_dir: &Path,
) -> PathBuf {
    let stem = input
        .file_stem()
        .and_then(|value| value.to_str())
        .unwrap_or("photo");
    let candidate = output_dir.join(format!("{stem}{suffix}.{extension}"));
    if !candidate.exists() {
        return candidate;
    }
    for index in 1..=9_999 {
        let conflict = output_dir.join(format!("{stem}{suffix} ({index}).{extension}"));
        if !conflict.exists() {
            return conflict;
        }
    }
    output_dir.join(format!(
        "{stem}{suffix} ({}).{extension}",
        uuid::Uuid::new_v4().simple()
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn print_grid_matches_csharp_formula() {
        let preset = templates::find("office-1in").expect("preset");
        let six = print_layout(preset, "6inch");
        // 25×35 mm + 2 mm gap → 27×37 mm; portrait fits 3×4=12 vs landscape 5×2=10.
        assert!(!six.landscape);
        assert_eq!((six.cols, six.rows), (3, 4));
        assert_eq!(six.capacity, 12);
        assert_eq!((six.canvas_w, six.canvas_h), (1204, 1795));
        assert_eq!((six.photo_w, six.photo_h), (295, 413));
        assert_eq!(six.gap_px, 23);
        assert_eq!(six.cut_px, 2);
        let five = print_layout(preset, "5inch");
        assert_eq!((five.canvas_w, five.canvas_h), (1051, 1500));
    }

    #[test]
    fn validation_preserves_csharp_error_codes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let input = dir.path().join("face.png");
        std::fs::write(&input, b"fake").expect("input");
        let cases = vec![
            (
                "idphoto.create",
                vec![],
                serde_json::json!({}),
                "idphoto.create.input-empty",
            ),
            (
                "idphoto.check",
                vec![input.clone()],
                serde_json::json!({"preset": "nope"}),
                "idphoto.check.preset-invalid",
            ),
            (
                "idphoto.print",
                vec![input.clone()],
                serde_json::json!({"paper": "a4"}),
                "idphoto.print.paper-invalid",
            ),
        ];
        for (tool_id, inputs, params, code) in cases {
            let err = validate(tool_id, &inputs, &params).expect_err(code);
            assert!(err.to_string().contains(code), "{tool_id}: {err}");
        }
    }
}
