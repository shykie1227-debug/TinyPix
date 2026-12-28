//! YuNet face detection + MODNet portrait matting via mature `ort` (ONNX Runtime)
//! bindings in `load-dynamic` mode: the native `onnxruntime` library is loaded
//! from the portable `Engines/` directory, never downloaded at runtime.
//!
//! Frozen model hashes come from `docs/rust-rewrite/baseline-manifest.json`.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};

use ort::{environment::Environment, session::Session, value::Tensor};
use sha2::{Digest, Sha256};
use tinypix_core::{PortablePaths, Result, TinyPixError};

pub const YUNET_SHA256: &str = "8f2383e4dd3cfbb4553ea8718107fc0423210dc964f9f4280604804ed2552fa4";
pub const MODNET_SHA256: &str = "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9";

const YUNET_SIZE: usize = 320;
const MODNET_SIZE: usize = 512;
const CONFIDENCE_THRESHOLD: f32 = 0.90;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Face {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
    pub confidence: f32,
    pub landmarks: [f32; 10],
}

impl Face {
    pub fn eye_line_y(&self) -> f32 {
        (self.landmarks[1] + self.landmarks[3]) / 2.0
    }
}

pub fn sha256_hex(path: &Path) -> Result<String> {
    let bytes = fs::read(path)?;
    Ok(hex::encode(Sha256::digest(bytes)))
}

pub fn verify_model(path: &Path, expected: &str) -> Result<()> {
    if !path.is_file() {
        return Err(TinyPixError::Validation(format!(
            "模型文件不存在：{}",
            path.display()
        )));
    }
    let actual = sha256_hex(path)?;
    if !actual.eq_ignore_ascii_case(expected) {
        return Err(TinyPixError::Validation(format!(
            "模型哈希不匹配（已拒绝执行）：{}",
            path.display()
        )));
    }
    Ok(())
}

fn ort_library_name() -> &'static str {
    if cfg!(target_os = "windows") {
        "onnxruntime.dll"
    } else if cfg!(target_os = "macos") {
        "libonnxruntime.dylib"
    } else {
        "libonnxruntime.so"
    }
}

static ENV: OnceLock<Environment> = OnceLock::new();
static YUNET_SESSION: OnceLock<Mutex<Session>> = OnceLock::new();
static MODNET_SESSION: OnceLock<Mutex<Session>> = OnceLock::new();

fn environment(paths: &PortablePaths) -> Result<&'static Environment> {
    if let Some(env) = ENV.get() {
        return Ok(env);
    }
    let library = paths.engines_dir().join(ort_library_name());
    if !library.is_file() {
        return Err(TinyPixError::Validation(format!(
            "idphoto.engine.missing: 便携目录 Engines/ 中未找到 {}",
            ort_library_name()
        )));
    }
    let builder = ort::init_from(&library)
        .map_err(|err| TinyPixError::Validation(format!("idphoto.engine.init: {err}")))?;
    let env = builder
        .with_telemetry(false)
        .build()
        .map_err(|err| TinyPixError::Validation(format!("idphoto.engine.init: {err}")))?;
    let _ = ENV.set(env);
    Ok(ENV.get().expect("initialized"))
}

fn load_session(
    paths: &PortablePaths,
    relative: &str,
    expected_hash: &str,
    slot: &'static OnceLock<Mutex<Session>>,
) -> Result<&'static Mutex<Session>> {
    if let Some(session) = slot.get() {
        return Ok(session);
    }
    let env = environment(paths)?;
    let model = paths.root().join(relative);
    verify_model(&model, expected_hash)?;
    // Frozen rule: CPU-only, single session per model, no concurrent inference.
    let session = Session::builder(env)
        .map_err(|err| TinyPixError::Validation(format!("idphoto.session.builder: {err}")))?
        .commit_from_file(&model)
        .map_err(|err| TinyPixError::Validation(format!("idphoto.session.load: {err}")))?;
    let _ = slot.set(Mutex::new(session));
    Ok(slot.get().expect("initialized"))
}

/// Nearest-neighbour letterbox into `[1, 3, 320, 320]` with `(x/255-0.5)/0.5`
/// normalization and `(pad_x, pad_y, scale)` mapping for output decoding.
pub fn yunet_preprocess(
    rgb: &[u8],
    width: usize,
    height: usize,
) -> Result<(Vec<f32>, f32, i32, i32)> {
    if width == 0 || height == 0 || rgb.len() < width * height * 3 {
        return Err(TinyPixError::Validation("YuNet 输入像素尺寸无效".into()));
    }
    let scale = (YUNET_SIZE as f32 / width as f32).min(YUNET_SIZE as f32 / height as f32);
    let scaled_w = (width as f32 * scale) as i32;
    let scaled_h = (height as f32 * scale) as i32;
    let pad_x = (YUNET_SIZE as i32 - scaled_w) / 2;
    let pad_y = (YUNET_SIZE as i32 - scaled_h) / 2;
    let plane = YUNET_SIZE * YUNET_SIZE;
    let mut data = vec![0.0f32; 3 * plane];
    for y in 0..(scaled_h.max(0) as usize) {
        if y >= YUNET_SIZE {
            break;
        }
        let src_y = ((y as f32 / scale) as usize).min(height - 1);
        for x in 0..(scaled_w.max(0) as usize) {
            if x >= YUNET_SIZE {
                break;
            }
            let src_x = ((x as f32 / scale) as usize).min(width - 1);
            let src = (src_y * width + src_x) * 3;
            let dst = (y + pad_y as usize) * YUNET_SIZE + (x + pad_x as usize);
            for channel in 0..3 {
                data[channel * plane + dst] = rgb[src + channel] as f32 / 127.5 - 1.0;
            }
        }
    }
    Ok((data, scale, pad_x, pad_y))
}

pub fn yunet_parse_output(
    data: &[f32],
    dims: &[usize],
    scale: f32,
    pad_x: i32,
    pad_y: i32,
) -> Vec<Face> {
    if dims.len() < 2 || dims[1] < 15 {
        return Vec::new();
    }
    let count = dims[0].min(data.len() / dims[1]);
    let stride = dims[1];
    let mut faces = Vec::new();
    for i in 0..count {
        let row = &data[i * stride..(i + 1) * stride];
        let confidence = row[4];
        if confidence < CONFIDENCE_THRESHOLD {
            continue;
        }
        let mut landmarks = [0.0f32; 10];
        for j in 0..10 {
            let pad = if j % 2 == 0 { pad_x } else { pad_y };
            landmarks[j] = (row[5 + j] - pad as f32) / scale;
        }
        faces.push(Face {
            x: (row[0] - pad_x as f32) / scale,
            y: (row[1] - pad_y as f32) / scale,
            width: row[2] / scale,
            height: row[3] / scale,
            confidence,
            landmarks,
        });
    }
    faces
}

pub fn detect_faces(
    paths: &PortablePaths,
    rgb: &[u8],
    width: usize,
    height: usize,
) -> Result<Vec<Face>> {
    let (data, scale, pad_x, pad_y) = yunet_preprocess(rgb, width, height)?;
    let session = load_session(
        paths,
        "Models/Face/face_detection_yunet_2023mar.onnx",
        YUNET_SHA256,
        &YUNET_SESSION,
    )?;
    let tensor = Tensor::from_array(([1, 3, YUNET_SIZE, YUNET_SIZE], data))
        .map_err(|err| TinyPixError::Validation(format!("YuNet 张量构建失败: {err}")))?;
    let mut guard = session
        .lock()
        .map_err(|_| TinyPixError::Validation("ONNX 推理锁已污染".into()))?;
    let outputs = guard
        .run(ort::inputs![tensor])
        .map_err(|err| TinyPixError::Validation(format!("YuNet 推理失败: {err}")))?;
    let output = outputs
        .values()
        .next()
        .ok_or_else(|| TinyPixError::Validation("YuNet 未产生输出".into()))?;
    let (shape, values) = output
        .try_extract_tensor::<f32>()
        .map_err(|err| TinyPixError::Validation(format!("YuNet 输出解析失败: {err}")))?;
    let dims: Vec<usize> = shape.iter().map(|d| *d as usize).collect();
    Ok(yunet_parse_output(values, &dims, scale, pad_x, pad_y))
}

pub fn modnet_preprocess(rgb: &[u8], width: usize, height: usize) -> Result<Vec<f32>> {
    if width == 0 || height == 0 || rgb.len() < width * height * 3 {
        return Err(TinyPixError::Validation("MODNet 输入像素尺寸无效".into()));
    }
    let plane = MODNET_SIZE * MODNET_SIZE;
    let mut data = vec![0.0f32; 3 * plane];
    let scale_x = width as f32 / MODNET_SIZE as f32;
    let scale_y = height as f32 / MODNET_SIZE as f32;
    for y in 0..MODNET_SIZE {
        let src_y = ((y as f32 * scale_y) as usize).min(height - 1);
        for x in 0..MODNET_SIZE {
            let src_x = ((x as f32 * scale_x) as usize).min(width - 1);
            let src = (src_y * width + src_x) * 3;
            let dst = y * MODNET_SIZE + x;
            for channel in 0..3 {
                data[channel * plane + dst] = rgb[src + channel] as f32 / 255.0;
            }
        }
    }
    Ok(data)
}

/// Bilinear upsample of the 512×512 alpha matte back to the source resolution.
pub fn upsample_alpha(alpha: &[f32], dst_w: usize, dst_h: usize) -> Vec<u8> {
    let mut output = vec![0u8; dst_w * dst_h];
    let scale_x = MODNET_SIZE as f32 / dst_w as f32;
    let scale_y = MODNET_SIZE as f32 / dst_h as f32;
    for y in 0..dst_h {
        let src_y = y as f32 * scale_y;
        let y0 = (src_y as usize).min(MODNET_SIZE - 1);
        let y1 = (y0 + 1).min(MODNET_SIZE - 1);
        let fy = src_y - y0 as f32;
        for x in 0..dst_w {
            let src_x = x as f32 * scale_x;
            let x0 = (src_x as usize).min(MODNET_SIZE - 1);
            let x1 = (x0 + 1).min(MODNET_SIZE - 1);
            let fx = src_x - x0 as f32;
            let a00 = alpha[y0 * MODNET_SIZE + x0];
            let a01 = alpha[y0 * MODNET_SIZE + x1];
            let a10 = alpha[y1 * MODNET_SIZE + x0];
            let a11 = alpha[y1 * MODNET_SIZE + x1];
            let value = a00 * (1.0 - fx) * (1.0 - fy)
                + a01 * fx * (1.0 - fy)
                + a10 * (1.0 - fx) * fy
                + a11 * fx * fy;
            output[y * dst_w + x] = (value * 255.0).clamp(0.0, 255.0).round() as u8;
        }
    }
    output
}

pub fn compute_alpha(
    paths: &PortablePaths,
    rgb: &[u8],
    width: usize,
    height: usize,
) -> Result<Vec<u8>> {
    let data = modnet_preprocess(rgb, width, height)?;
    let session = load_session(
        paths,
        "Models/Portrait/modnet_photographic_portrait_matting.onnx",
        MODNET_SHA256,
        &MODNET_SESSION,
    )?;
    let tensor = Tensor::from_array(([1, 3, MODNET_SIZE, MODNET_SIZE], data))
        .map_err(|err| TinyPixError::Validation(format!("MODNet 张量构建失败: {err}")))?;
    let mut guard = session
        .lock()
        .map_err(|_| TinyPixError::Validation("ONNX 推理锁已污染".into()))?;
    let outputs = guard
        .run(ort::inputs![tensor])
        .map_err(|err| TinyPixError::Validation(format!("MODNet 推理失败: {err}")))?;
    let output = outputs
        .values()
        .next()
        .ok_or_else(|| TinyPixError::Validation("MODNet 未产生输出".into()))?;
    let (_, values) = output
        .try_extract_tensor::<f32>()
        .map_err(|err| TinyPixError::Validation(format!("MODNet 输出解析失败: {err}")))?;
    Ok(upsample_alpha(values, width, height))
}

pub fn engine_library_path(paths: &PortablePaths) -> PathBuf {
    paths.engines_dir().join(ort_library_name())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn yunet_preprocess_produces_letterboxed_normalized_plane() {
        let rgb = vec![128u8; 64 * 32 * 3];
        let (data, scale, pad_x, pad_y) = yunet_preprocess(&rgb, 64, 32).expect("preprocess");
        assert_eq!(data.len(), 3 * YUNET_SIZE * YUNET_SIZE);
        assert!(scale > 0.0);
        assert!(pad_x >= 0 && pad_y > 0);
        let center = pad_y as usize * YUNET_SIZE + pad_x as usize;
        assert!((data[center] - (128.0 / 127.5 - 1.0)).abs() < 1e-4);
    }

    #[test]
    fn yunet_output_filters_low_confidence_and_maps_coordinates() {
        let mut data = vec![0.0f32; 30];
        data[0..5].copy_from_slice(&[100.0, 100.0, 50.0, 60.0, 0.95]);
        data[5..15].copy_from_slice(&[
            90.0, 90.0, 110.0, 110.0, 100.0, 100.0, 120.0, 120.0, 130.0, 130.0,
        ]);
        data[19] = 0.5; // second detection below threshold
        let faces = yunet_parse_output(&data, &[2, 15], 1.0, 0, 0);
        assert_eq!(faces.len(), 1);
        assert_eq!(faces[0].confidence, 0.95);
        assert_eq!(faces[0].eye_line_y(), 100.0);
    }

    #[test]
    fn modnet_upsample_keeps_opaque_and_transparent_regions() {
        let alpha = vec![1.0f32; MODNET_SIZE * MODNET_SIZE];
        let up = upsample_alpha(&alpha, 8, 8);
        assert_eq!(up, vec![255u8; 64]);
        let zero = upsample_alpha(&vec![0.0f32; MODNET_SIZE * MODNET_SIZE], 8, 8);
        assert_eq!(zero, vec![0u8; 64]);
    }

    #[test]
    fn model_hash_gate_rejects_wrong_bytes() {
        let dir = tempfile::tempdir().expect("tempdir");
        let model = dir.path().join("bad.onnx");
        std::fs::write(&model, b"wrong bytes").expect("write");
        assert!(verify_model(&model, YUNET_SHA256).is_err());
        assert!(verify_model(&dir.path().join("missing.onnx"), YUNET_SHA256).is_err());
    }
}
