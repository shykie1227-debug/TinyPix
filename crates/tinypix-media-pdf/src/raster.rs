//! PDF rasterization via the mature `pdfium-render` crate, dynamically bound to
//! the staged PDFium library inside the Portable `Engines/` directory.
//!
//! Mirrors the P4b `ort` approach: no static linking, no network downloads, no
//! system-library fallback; a missing staged engine is a typed, actionable error.
//!
//! No network, no crash reporting, no panicking unwraps.

use std::path::{Path, PathBuf};

use image::DynamicImage;
use pdfium_render::prelude::*;
use tinypix_core::{PortablePaths, Result, TinyPixError};

/// Frozen per-page cap shared by `pdf.to-image` and `pdf.compress`.
pub const MAX_MEGAPIXELS: u64 = 60;

pub const FROZEN_DPI: [u32; 2] = [150, 300];
pub const DEFAULT_DPI: u32 = 150;
pub const COMPRESS_DPI: u32 = 150;
pub const COMPRESS_JPEG_QUALITY: u8 = 80;

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

pub fn library_path(paths: &PortablePaths) -> PathBuf {
    paths
        .engines_dir()
        .join(Pdfium::pdfium_platform_library_name())
}

/// Verify the 60 MP frozen cap BEFORE encoding.
pub fn check_pixel_cap(width: u32, height: u32) -> Result<()> {
    let megapixels = u64::from(width) * u64::from(height) / 1_000_000;
    if megapixels > MAX_MEGAPIXELS {
        return Err(invalid(
            "pdf.raster.too-large",
            format!("超过 60 MP（当前 {megapixels} MP）。"),
        ));
    }
    Ok(())
}

pub fn validate_dpi(dpi: u32) -> Result<()> {
    if !FROZEN_DPI.contains(&dpi) {
        return Err(invalid(
            "pdf.to-image.dpi-invalid",
            format!("DPI 必须是 150 或 300，当前 {dpi}。"),
        ));
    }
    Ok(())
}

/// Render one 0-based page at the frozen DPI with a white background.
/// The PDFium library is bound once per process (pdfium-render enforces this).
pub fn render_page(
    paths: &PortablePaths,
    pdf_path: &Path,
    page_index: u16,
    dpi: u32,
) -> Result<DynamicImage> {
    validate_dpi(dpi)?;
    let library = library_path(paths);
    if !library.is_file() {
        return Err(invalid(
            "pdf.raster.engine-missing",
            format!("未找到随包的 PDFium 引擎：{}", library.display()),
        ));
    }
    let library_name = library
        .to_str()
        .ok_or_else(|| invalid("pdf.raster.engine-path", "引擎路径无效"))?;
    let bindings = Pdfium::bind_to_library(library_name)
        .map_err(|err| invalid("pdf.raster.bind-failed", format!("PDFium 加载失败：{err}")))?;
    let pdfium = Pdfium::new(bindings);
    let document = pdfium
        .load_pdf_from_file(pdf_path, None)
        .map_err(|err| invalid("pdf.raster.open-failed", format!("{err}")))?;
    let page = document
        .pages()
        .get(page_index as PdfPageIndex)
        .map_err(|err| invalid("pdf.raster.page-failed", format!("{err}")))?;
    let config = PdfRenderConfig::new()
        .scale_page_by_factor(dpi as f32 / 72.0)
        .set_clear_color(PdfColor::WHITE);
    let bitmap = page
        .render_with_config(&config)
        .map_err(|err| invalid("pdf.raster.render-failed", format!("{err}")))?;
    let image = bitmap
        .as_image()
        .map_err(|err| invalid("pdf.raster.image-failed", format!("{err}")))?;
    check_pixel_cap(image.width(), image.height())?;
    Ok(image)
}

/// Save a rendered page as PNG (`pdf.to-image` frozen output format).
pub fn save_png(image: &DynamicImage, output: &Path) -> Result<()> {
    use atomicwrites::{AllowOverwrite, AtomicFile};
    let mut bytes = Vec::new();
    image
        .write_to(
            &mut std::io::Cursor::new(&mut bytes),
            image::ImageFormat::Png,
        )
        .map_err(|err| invalid("pdf.raster.png-failed", format!("{err}")))?;
    AtomicFile::new(output, AllowOverwrite)
        .write(|file| {
            use std::io::Write;
            file.write_all(&bytes)
        })
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn frozen_dpi_values() {
        assert_eq!(DEFAULT_DPI, 150);
        assert_eq!(COMPRESS_DPI, 150);
        assert_eq!(COMPRESS_JPEG_QUALITY, 80);
        assert!(validate_dpi(150).is_ok());
        assert!(validate_dpi(300).is_ok());
        assert!(validate_dpi(200).is_err());
    }

    #[test]
    fn sixty_megapixel_cap_is_enforced() {
        assert!(check_pixel_cap(6000, 10000).is_ok()); // exactly 60 MP
        assert!(check_pixel_cap(9000, 7000).is_err()); // 63 MP
    }

    #[test]
    fn missing_staged_engine_is_a_typed_error() {
        let dir = tempfile::tempdir().expect("tempdir");
        std::fs::write(dir.path().join("portable.flag"), b"").expect("flag");
        let paths = PortablePaths::from_root(dir.path()).expect("paths");
        let result = render_page(&paths, Path::new("missing.pdf"), 0, 150);
        assert!(result.is_err());
        let message = format!("{}", result.expect_err("error"));
        assert!(message.contains("PDFium"));
        assert!(!library_path(&paths).to_string_lossy().is_empty());
    }
}
