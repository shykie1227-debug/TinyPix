//! Exact port of `src/TinyPix.Media/Images/ImageFormats.cs` (FEATURE-MATRIX §4).
//! Deliberately small: JPG/JPEG/PNG/WebP/BMP/TIF/TIFF on input, plus GIF on output.

use std::path::Path;

use image::ImageFormat;

/// Frozen matrix cap: 100 megapixels total.
pub const MAX_TOTAL_PIXELS: u64 = 100_000_000;

const INPUT: &[(&str, ImageFormat)] = &[
    ("jpg", ImageFormat::Jpeg),
    ("jpeg", ImageFormat::Jpeg),
    ("png", ImageFormat::Png),
    ("webp", ImageFormat::WebP),
    ("bmp", ImageFormat::Bmp),
    ("tif", ImageFormat::Tiff),
    ("tiff", ImageFormat::Tiff),
];

const OUTPUT: &[(&str, ImageFormat)] = &[
    ("jpg", ImageFormat::Jpeg),
    ("jpeg", ImageFormat::Jpeg),
    ("png", ImageFormat::Png),
    ("webp", ImageFormat::WebP),
    ("bmp", ImageFormat::Bmp),
    ("tif", ImageFormat::Tiff),
    ("tiff", ImageFormat::Tiff),
    ("gif", ImageFormat::Gif),
];

pub fn extension_of(path: &Path) -> String {
    path.extension()
        .and_then(|value| value.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}

pub fn is_supported_input(path: &Path) -> bool {
    INPUT.iter().any(|(ext, _)| *ext == extension_of(path))
}

pub fn is_supported_output_format(format: Option<&str>) -> bool {
    format
        .map(|value| {
            OUTPUT
                .iter()
                .any(|(ext, _)| *ext == value.to_ascii_lowercase())
        })
        .unwrap_or(false)
}

pub fn resolve_output_format(format: &str) -> Option<ImageFormat> {
    OUTPUT
        .iter()
        .find(|(ext, _)| *ext == format.to_ascii_lowercase())
        .map(|(_, fmt)| *fmt)
}

pub fn extension_for(format: &str) -> String {
    match format.to_ascii_lowercase().as_str() {
        "jpeg" => "jpg".to_string(),
        "tiff" => "tif".to_string(),
        other => other.to_string(),
    }
}

pub fn source_extension(path: &Path) -> String {
    let ext = extension_of(path);
    if OUTPUT.iter().any(|(key, _)| *key == ext) {
        ext
    } else {
        "png".to_string()
    }
}

pub fn supports_alpha(format: ImageFormat) -> bool {
    matches!(
        format,
        ImageFormat::Png | ImageFormat::WebP | ImageFormat::Tiff | ImageFormat::Gif
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn format_maps_match_frozen_matrix() {
        assert_eq!(INPUT.len(), 7);
        assert_eq!(OUTPUT.len(), 8);
        assert!(is_supported_input(Path::new("a.JPEG")));
        assert!(!is_supported_input(Path::new("a.avif")));
        assert!(is_supported_output_format(Some("gif")));
        assert!(!is_supported_output_format(Some("heic")));
        assert_eq!(resolve_output_format("JPEG"), Some(ImageFormat::Jpeg));
        assert_eq!(extension_for("tiff"), "tif");
        assert_eq!(source_extension(Path::new("a.jpg")), "jpg");
        assert!(supports_alpha(ImageFormat::Png));
        assert!(!supports_alpha(ImageFormat::Jpeg));
    }
}
