//! PDF structure operations built on the mature `lopdf` crate.
//!
//! Covers the frozen merge / split / reorder / rotate / watermark / from-image /
//! compress page-composition semantics. Every write goes to a NEW output file via
//! `atomicwrites`; source PDFs are only ever opened for reading.
//!
//! No network, no crash reporting, no panicking unwraps.

use std::{
    collections::{BTreeMap, BTreeSet},
    io::Cursor,
    path::Path,
};

use atomicwrites::{AllowOverwrite, AtomicFile};
use image::{DynamicImage, ExtendedColorType, ImageEncoder, codecs::jpeg::JpegEncoder};
use lopdf::{Dictionary, Document, Object, ObjectId, Stream, dictionary};
use tinypix_core::{Result, TinyPixError};

/// Frozen A4 geometry (210×297 mm) and 10 mm margins, in PDF points.
pub const A4_WIDTH_PT: f64 = 210.0 / 25.4 * 72.0;
pub const A4_HEIGHT_PT: f64 = 297.0 / 25.4 * 72.0;
pub const MARGIN_PT: f64 = 10.0 / 25.4 * 72.0;

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

fn lerr(err: lopdf::Error) -> TinyPixError {
    invalid("pdf.lopdf", format!("PDF 对象操作失败：{err}"))
}

pub fn load(path: &Path) -> Result<Document> {
    Document::load(path).map_err(|err| invalid("pdf.load.failed", format!("无法解析该 PDF：{err}")))
}

pub fn page_ids(doc: &Document) -> Vec<ObjectId> {
    doc.get_pages().into_values().collect()
}

pub fn page_count(doc: &Document) -> usize {
    page_ids(doc).len()
}

/// Serialize into memory, then write atomically to the target path.
pub fn write_document(mut doc: Document, output: &Path) -> Result<()> {
    doc.adjust_zero_pages();
    let mut bytes = Vec::new();
    doc.save_to(&mut bytes)
        .map_err(|err| invalid("pdf.save.failed", format!("PDF 写入失败：{err}")))?;
    if let Some(parent) = output.parent() {
        std::fs::create_dir_all(parent)?;
    }
    AtomicFile::new(output, AllowOverwrite)
        .write(|file| {
            use std::io::Write;
            file.write_all(&bytes)
        })
        .map_err(|err| TinyPixError::Io(std::io::Error::other(format!("原子写入失败: {err}"))))
}

/// Rotate selected 1-based pages by a multiple of 90 degrees (frozen 90/180/270).
pub fn rotate_document(doc: &mut Document, pages: &[usize], angle: i64) -> Result<()> {
    if !(90..=270).contains(&angle) || angle % 90 != 0 {
        return Err(invalid(
            "pdf.rotate.angle-invalid",
            format!("旋转角度必须是 90/180/270，当前 {angle}°。"),
        ));
    }
    let ids = page_ids(doc);
    for page in pages {
        let id = *ids.get(page.saturating_sub(1)).ok_or_else(|| {
            invalid(
                "pdf.rotate.page-out-of-range",
                format!("页号 {page} 超出范围。"),
            )
        })?;
        let current = doc
            .get_dictionary(id)
            .map_err(lerr)?
            .get(b"Rotate")
            .and_then(Object::as_i64)
            .unwrap_or(0);
        doc.get_dictionary_mut(id)
            .map_err(lerr)?
            .set("Rotate", (current + angle) % 360);
    }
    Ok(())
}

/// Keep only the given 1-based pages (delete the complement, prune orphan objects).
pub fn select_document(mut doc: Document, keep: &[usize]) -> Result<Document> {
    let count = page_count(&doc);
    let keep_set: BTreeSet<usize> = keep.iter().copied().collect();
    let drop: Vec<u32> = (1..=count)
        .filter(|page| !keep_set.contains(page))
        .map(|page| page as u32)
        .collect();
    doc.delete_pages(&drop);
    doc.prune_objects();
    doc.renumber_objects();
    Ok(doc)
}

/// Compose a fresh document from `(source_index, 1-based page)` picks.
/// Duplicate picks clone the whole referenced object graph again, which is the
/// frozen `pdf.reorder` semantics (repetition = copy, omission = delete).
pub fn compose(sources: &[Document], picks: &[(usize, usize)]) -> Result<Document> {
    if picks.is_empty() {
        return Err(invalid("pdf.compose.empty", "输出至少需要 1 页。"));
    }
    let mut target = Document::with_version("1.7");
    let pages_id = target.new_object_id();
    let mut kids = Vec::with_capacity(picks.len());

    for &(source_index, page) in picks {
        let source = sources.get(source_index).ok_or_else(|| {
            invalid(
                "pdf.compose.source",
                format!("源文档 {source_index} 不存在。"),
            )
        })?;
        let ids = page_ids(source);
        let source_page = *ids.get(page.saturating_sub(1)).ok_or_else(|| {
            invalid(
                "pdf.compose.page-out-of-range",
                format!("页号 {page} 超出范围（共 {} 页）。", ids.len()),
            )
        })?;
        // A fresh map per pick makes repeated pages independent clones.
        let mut map = BTreeMap::new();
        let new_page = graft_id(&mut target, source, source_page, &mut map)?;
        target
            .get_dictionary_mut(new_page)
            .map_err(lerr)?
            .set("Parent", Object::Reference(pages_id));
        kids.push(Object::Reference(new_page));
    }

    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => picks.len() as i64,
    };
    target.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = target.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    target.trailer.set("Root", catalog_id);
    Ok(target)
}

fn graft(
    target: &mut Document,
    source: &Document,
    id: ObjectId,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> Result<Object> {
    Ok(Object::Reference(graft_id(target, source, id, map)?))
}

fn graft_id(
    target: &mut Document,
    source: &Document,
    id: ObjectId,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> Result<ObjectId> {
    if let Some(existing) = map.get(&id) {
        return Ok(*existing);
    }
    let new_id = target.new_object_id();
    map.insert(id, new_id);
    let original = source
        .get_object(id)
        .map_err(|err| invalid("pdf.graft.missing", format!("对象缺失：{err}")))?
        .clone();
    let mapped = graft_object(target, source, original, map)?;
    target.objects.insert(new_id, mapped);
    Ok(new_id)
}

fn graft_object(
    target: &mut Document,
    source: &Document,
    object: Object,
    map: &mut BTreeMap<ObjectId, ObjectId>,
) -> Result<Object> {
    Ok(match object {
        Object::Reference(id) => graft(target, source, id, map)?,
        Object::Array(items) => Object::Array(
            items
                .into_iter()
                .map(|item| graft_object(target, source, item, map))
                .collect::<Result<Vec<_>>>()?,
        ),
        Object::Dictionary(dict) => {
            let mut mapped = Dictionary::new();
            for (key, value) in dict.iter() {
                mapped.set(
                    key.clone(),
                    graft_object(target, source, value.clone(), map)?,
                );
            }
            Object::Dictionary(mapped)
        }
        Object::Stream(stream) => {
            let dict = match graft_object(target, source, Object::Dictionary(stream.dict), map)? {
                Object::Dictionary(dict) => dict,
                _ => Dictionary::new(),
            };
            Object::Stream(Stream::new(dict, stream.content))
        }
        other => other,
    })
}

/// Page size in points, falling back to A4 when the box is missing or unusable.
pub fn page_size(doc: &Document, page_id: ObjectId) -> (f64, f64) {
    let box_values = doc
        .get_dictionary(page_id)
        .ok()
        .and_then(|dict| dict.get(b"MediaBox").ok())
        .and_then(|object| object.as_array().ok())
        .cloned();
    if let Some(values) = box_values {
        if values.len() >= 4 {
            let width =
                extract_f64(&values[2]).unwrap_or(0.0) - extract_f64(&values[0]).unwrap_or(0.0);
            let height =
                extract_f64(&values[3]).unwrap_or(0.0) - extract_f64(&values[1]).unwrap_or(0.0);
            if width > 0.0 && height > 0.0 {
                return (width, height);
            }
        }
    }
    (A4_WIDTH_PT, A4_HEIGHT_PT)
}

fn extract_f64(object: &Object) -> Option<f64> {
    object
        .as_f32()
        .ok()
        .map(f64::from)
        .or_else(|| object.as_i64().ok().map(|v| v as f64))
}

/// Text watermark: frozen Segoe UI/Helvetica 36 pt, grey (128,128,128),
/// 20% opacity, 45°, centered, above page content (Append semantics).
pub fn append_text_watermark(doc: &mut Document, page_id: ObjectId, text: &str) -> Result<()> {
    let gs_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => 0.2_f64,
        "CA" => 0.2_f64,
    });
    let font_id = doc.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
        "Encoding" => "WinAnsiEncoding",
    });
    doc.add_graphics_state(page_id, "GS1", gs_id)
        .map_err(|err| invalid("pdf.watermark.graphics-state", format!("{err}")))?;
    if let Ok(resources) = doc
        .get_or_create_resources(page_id)
        .and_then(Object::as_dict_mut)
    {
        if !resources.has(b"Font") {
            resources.set("Font", Dictionary::new());
        }
        if let Ok(fonts) = resources.get_mut(b"Font").map_err(lerr)?.as_dict_mut() {
            fonts.set("F1", Object::Reference(font_id));
        }
    }
    let (width, height) = page_size(doc, page_id);
    let escaped = text
        .replace('\\', r"\\")
        .replace('(', r"\(")
        .replace(')', r"\)");
    let content = format!(
        "q /GS1 gs 0.501961 0.501961 0.501961 rg BT /F1 36 Tf \
         0.707107 0.707107 -0.707107 0.707107 {cx:.3} {cy:.3} Tm ({text}) Tj ET Q\n",
        cx = width / 2.0,
        cy = height / 2.0,
        text = escaped,
    );
    doc.add_page_contents(page_id, content.into_bytes())
        .map_err(|err| invalid("pdf.watermark.content", format!("{err}")))
}

/// Image watermark: centered, scaled to at most 50% of the page, 20% opacity.
pub fn append_image_watermark(
    doc: &mut Document,
    page_id: ObjectId,
    image_path: &Path,
) -> Result<()> {
    let image = image::open(image_path)
        .map_err(|err| invalid("pdf.watermark.image-unreadable", format!("{err}")))?;
    let (xobject_id, width_px, height_px) = embed_jpeg_xobject(doc, &image)?;
    doc.add_xobject(page_id, "Im1", xobject_id)
        .map_err(|err| invalid("pdf.watermark.xobject", format!("{err}")))?;
    let gs_id = doc.add_object(dictionary! {
        "Type" => "ExtGState",
        "ca" => 0.2_f64,
        "CA" => 0.2_f64,
    });
    doc.add_graphics_state(page_id, "GS1", gs_id)
        .map_err(|err| invalid("pdf.watermark.graphics-state", format!("{err}")))?;
    let (page_width, page_height) = page_size(doc, page_id);
    let scale = (page_width / width_px as f64 * 0.5).min(page_height / height_px as f64 * 0.5);
    let draw_width = width_px as f64 * scale;
    let draw_height = height_px as f64 * scale;
    let x = (page_width - draw_width) / 2.0;
    let y = (page_height - draw_height) / 2.0;
    let content =
        format!("q /GS1 gs {draw_width:.3} 0 0 {draw_height:.3} {x:.3} {y:.3} cm /Im1 Do Q\n");
    doc.add_page_contents(page_id, content.into_bytes())
        .map_err(|err| invalid("pdf.watermark.content", format!("{err}")))
}

/// Encode an image as a JPEG XObject (`/DCTDecode`), the PDF-native way to embed
/// raster data. Used by from-image and compress (no custom codec needed).
pub fn embed_jpeg_xobject(
    doc: &mut Document,
    image: &DynamicImage,
) -> Result<(ObjectId, u32, u32)> {
    let rgb = image.to_rgb8();
    let mut bytes = Vec::new();
    JpegEncoder::new_with_quality(&mut Cursor::new(&mut bytes), 80)
        .write_image(
            rgb.as_raw(),
            rgb.width(),
            rgb.height(),
            ExtendedColorType::Rgb8,
        )
        .map_err(|err| invalid("pdf.image.encode", format!("{err}")))?;
    let mut dict = Dictionary::new();
    dict.set("Type", "XObject");
    dict.set("Subtype", "Image");
    dict.set("Width", rgb.width() as i64);
    dict.set("Height", rgb.height() as i64);
    dict.set("ColorSpace", "DeviceRGB");
    dict.set("BitsPerComponent", 8_i64);
    dict.set("Filter", "DCTDecode");
    let id = doc.add_object(Stream::new(dict, bytes));
    Ok((id, rgb.width(), rgb.height()))
}

/// New A4 document with one image per page (frozen orientation / fit / margins).
pub fn document_from_images(images: &[DynamicImage]) -> Result<Document> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(images.len());
    for image in images {
        let (xobject_id, width_px, height_px) = embed_jpeg_xobject(&mut doc, image)?;
        let landscape = width_px > height_px;
        let page_width = if landscape { A4_HEIGHT_PT } else { A4_WIDTH_PT };
        let page_height = if landscape { A4_WIDTH_PT } else { A4_HEIGHT_PT };
        let avail_width = page_width - 2.0 * MARGIN_PT;
        let avail_height = page_height - 2.0 * MARGIN_PT;
        let scale = (avail_width / width_px as f64).min(avail_height / height_px as f64);
        let draw_width = width_px as f64 * scale;
        let draw_height = height_px as f64 * scale;
        let x = (page_width - draw_width) / 2.0;
        let y = (page_height - draw_height) / 2.0;
        let content = format!(
            "q 1 1 1 rg 0 0 {page_width:.3} {page_height:.3} re f Q\n\
             q {draw_width:.3} 0 0 {draw_height:.3} {x:.3} {y:.3} cm /Im1 Do Q\n"
        );
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        let mut resources = Dictionary::new();
        resources.set(
            "XObject",
            dictionary! { "Im1" => Object::Reference(xobject_id) },
        );
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), page_width.into(), page_height.into()],
            "Resources" => resources,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => images.len() as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    Ok(doc)
}

/// Full-page image document used by `pdf.compress` (150 DPI page geometry).
pub fn document_from_rasters(images: &[DynamicImage], dpi: u32) -> Result<Document> {
    let mut doc = Document::with_version("1.7");
    let pages_id = doc.new_object_id();
    let mut kids = Vec::with_capacity(images.len());
    for image in images {
        let (xobject_id, _, _) = embed_jpeg_xobject(&mut doc, image)?;
        let page_width = image.width() as f64 * 72.0 / dpi as f64;
        let page_height = image.height() as f64 * 72.0 / dpi as f64;
        let content = format!("q {page_width:.3} 0 0 {page_height:.3} 0 0 cm /Im1 Do Q\n");
        let content_id = doc.add_object(Stream::new(Dictionary::new(), content.into_bytes()));
        let mut resources = Dictionary::new();
        resources.set(
            "XObject",
            dictionary! { "Im1" => Object::Reference(xobject_id) },
        );
        let page_id = doc.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), page_width.into(), page_height.into()],
            "Resources" => resources,
            "Contents" => content_id,
        });
        kids.push(Object::Reference(page_id));
    }
    let pages = dictionary! {
        "Type" => "Pages",
        "Kids" => kids,
        "Count" => images.len() as i64,
    };
    doc.objects.insert(pages_id, Object::Dictionary(pages));
    let catalog_id = doc.add_object(dictionary! { "Type" => "Catalog", "Pages" => pages_id });
    doc.trailer.set("Root", catalog_id);
    Ok(doc)
}

/// Clean metadata: clear the Info dictionary and remove the XMP reference.
/// Only ever writes a NEW copy; the caller must run the signed-PDF hard gate first.
pub fn clean_metadata(doc: &mut Document) -> Result<()> {
    if let Ok(info_id) = doc.trailer.get(b"Info").and_then(Object::as_reference) {
        if let Ok(info) = doc.get_dictionary_mut(info_id) {
            for key in [
                "Title",
                "Author",
                "Subject",
                "Keywords",
                "Creator",
                "Producer",
                "CreationDate",
                "ModDate",
            ] {
                info.remove(key.as_bytes());
            }
        }
    }
    if let Ok(catalog) = doc.catalog_mut() {
        catalog.remove(b"Metadata");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample(dir: &Path, name: &str, pages: &[&str]) -> std::path::PathBuf {
        let mut doc = crate::testutil::sample_document(pages);
        let path = dir.join(name);
        doc.save_to(&mut std::fs::File::create(&path).expect("create"))
            .expect("save");
        path
    }

    #[test]
    fn compose_merges_split_reorders_and_duplicates_pages() {
        let dir = tempfile::tempdir().expect("tempdir");
        let a = sample(dir.path(), "a.pdf", &["A1", "A2", "A3"]);
        let b = sample(dir.path(), "b.pdf", &["B1", "B2"]);
        let docs = [load(&a).expect("a"), load(&b).expect("b")];
        assert_eq!(page_count(&docs[0]), 3);
        assert_eq!(page_count(&docs[1]), 2);

        let merged = compose(&docs, &[(0, 1), (0, 2), (0, 3), (1, 1), (1, 2)]).expect("merge");
        assert_eq!(page_count(&merged), 5);
        let reordered = compose(&docs, &[(0, 3), (0, 1), (0, 1)]).expect("reorder");
        assert_eq!(page_count(&reordered), 3);
        let single = compose(&docs, &[(1, 2)]).expect("split");
        assert_eq!(page_count(&single), 1);

        let out = dir.path().join("out.pdf");
        write_document(reordered, &out).expect("write");
        assert_eq!(page_count(&load(&out).expect("reload")), 3);
        assert!(docs[0].get_pages().len() == 3, "source docs are untouched");
    }

    #[test]
    fn rotate_and_select_keep_frozen_semantics() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = sample(dir.path(), "rotate.pdf", &["1", "2", "3", "4"]);
        let mut doc = load(&path).expect("load");
        rotate_document(&mut doc, &[1, 3], 90).expect("rotate");
        let ids = page_ids(&doc);
        let first = doc.get_dictionary(ids[0]).expect("dict");
        assert_eq!(
            first.get(b"Rotate").and_then(Object::as_i64).unwrap_or(0),
            90
        );
        assert!(
            doc.get_dictionary(ids[1])
                .expect("dict")
                .get(b"Rotate")
                .is_err()
        );
        rotate_document(&mut doc, &[1], 270).expect("rotate again");
        assert_eq!(
            doc.get_dictionary(ids[0])
                .expect("dict")
                .get(b"Rotate")
                .and_then(Object::as_i64)
                .unwrap_or(0),
            0
        );
        assert!(rotate_document(&mut doc, &[1], 45).is_err());

        let kept = select_document(doc, &[2, 4]).expect("select");
        assert_eq!(page_count(&kept), 2);
    }

    #[test]
    fn watermark_appends_content_and_resources() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = sample(dir.path(), "wm.pdf", &["hello"]);
        let mut doc = load(&path).expect("load");
        let id = page_ids(&doc)[0];
        append_text_watermark(&mut doc, id, "TinyPix (测试)").expect("watermark");
        let content =
            String::from_utf8_lossy(&doc.get_page_content(id).expect("content")).to_string();
        assert!(content.contains("/GS1 gs"));
        assert!(content.contains("TinyPix \\(测试\\)"));
        assert!(content.contains("0.501961"));
        assert!(doc.get_page_resources(id).is_ok());
    }

    #[test]
    fn from_images_creates_a4_pages_with_frozen_margins() {
        let image = DynamicImage::new_rgb8(400, 200);
        let doc = document_from_images(&[image.clone(), image]).expect("from images");
        assert_eq!(page_count(&doc), 2);
        let id = page_ids(&doc)[0];
        let (width, height) = page_size(&doc, id);
        assert!((width - A4_HEIGHT_PT).abs() < 0.01, "landscape A4");
        assert!((height - A4_WIDTH_PT).abs() < 0.01);
        assert!((MARGIN_PT - 28.346).abs() < 0.01, "10 mm margin");
    }

    #[test]
    fn compress_document_uses_150dpi_page_geometry() {
        let image = DynamicImage::new_rgb8(1240, 1754);
        let doc = document_from_rasters(&[image], 150).expect("rasters");
        let (width, height) = page_size(&doc, page_ids(&doc)[0]);
        assert!((width - 595.2).abs() < 0.1);
        assert!((height - 841.92).abs() < 0.1);
    }

    #[test]
    fn clean_metadata_removes_info_and_xmp() {
        let dir = tempfile::tempdir().expect("tempdir");
        let path = sample(dir.path(), "clean.pdf", &["x"]);
        let mut doc = load(&path).expect("load");
        clean_metadata(&mut doc).expect("clean");
        let info_id = doc
            .trailer
            .get(b"Info")
            .and_then(Object::as_reference)
            .expect("info");
        assert!(
            doc.get_dictionary(info_id)
                .expect("dict")
                .get(b"Title")
                .is_err()
        );
    }
}
