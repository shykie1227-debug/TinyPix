//! Frozen 50-tool catalog, generated from `src/TinyPix.Core/Tools/ToolCatalog.cs`.
//! Run `python3 scripts/generate_rust_tool_catalog.py` to sync with the oracle.

use std::sync::LazyLock;

use serde::{Deserialize, Serialize};
use ts_rs::TS;

use crate::error::{Result, TinyPixError};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
#[ts(export)]
pub enum ToolCategory {
    Video,
    Image,
    IdPhoto,
    Pdf,
    Recognition,
    Toolbox,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
#[ts(export)]
pub enum ToolTemplate {
    Conversion,
    Timeline,
    ImageEdit,
    IdPhoto,
    PdfPages,
    OcrAndCode,
    GeneratorAndFiles,
    Settings,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, TS)]
#[serde(rename_all = "PascalCase")]
#[ts(export)]
pub enum JobWorkload {
    HeavyMedia,
    LightFile,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, TS)]
#[ts(export)]
pub struct ToolDescriptor {
    pub id: String,
    pub display_name: String,
    pub category: ToolCategory,
    pub template: ToolTemplate,
    pub batch: bool,
    pub workload: JobWorkload,
}

static CATALOG: LazyLock<Vec<ToolDescriptor>> = LazyLock::new(|| {
    vec![
        ToolDescriptor {
            id: "video.convert".into(),
            display_name: "视频格式转换".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Conversion,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.compress".into(),
            display_name: "视频压缩".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Conversion,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.gif".into(),
            display_name: "GIF 制作".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.trim".into(),
            display_name: "视频时间剪辑".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.split".into(),
            display_name: "视频分段".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.merge".into(),
            display_name: "视频合并".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.geometry".into(),
            display_name: "裁切、缩放与旋转".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.speed-volume".into(),
            display_name: "速度与音量".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.audio".into(),
            display_name: "音频处理".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.overlay".into(),
            display_name: "水印与字幕".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.frames".into(),
            display_name: "截图与帧提取".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Timeline,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "video.metadata".into(),
            display_name: "媒体信息与元数据清理".into(),
            category: ToolCategory::Video,
            template: ToolTemplate::Settings,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "image.resize".into(),
            display_name: "图片缩放".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.crop".into(),
            display_name: "图片裁切".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.transform".into(),
            display_name: "旋转与翻转".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.convert".into(),
            display_name: "图片格式转换".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::Conversion,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.compress".into(),
            display_name: "图片压缩".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::Conversion,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.color".into(),
            display_name: "亮度与色彩".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.watermark".into(),
            display_name: "图片水印".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.exif".into(),
            display_name: "EXIF 查看与清理".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::Settings,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "image.collage".into(),
            display_name: "拼图与联系表".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.batch".into(),
            display_name: "图片批量处理".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "image.background".into(),
            display_name: "人像背景移除与替换".into(),
            category: ToolCategory::Image,
            template: ToolTemplate::ImageEdit,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "idphoto.create".into(),
            display_name: "智能证件照".into(),
            category: ToolCategory::IdPhoto,
            template: ToolTemplate::IdPhoto,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "idphoto.check".into(),
            display_name: "证件照规格检查".into(),
            category: ToolCategory::IdPhoto,
            template: ToolTemplate::IdPhoto,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "idphoto.print".into(),
            display_name: "证件照排版".into(),
            category: ToolCategory::IdPhoto,
            template: ToolTemplate::IdPhoto,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.merge".into(),
            display_name: "PDF 合并".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.split".into(),
            display_name: "PDF 拆分".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.reorder".into(),
            display_name: "PDF 页面排序与删除".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.rotate".into(),
            display_name: "PDF 页面旋转".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.watermark".into(),
            display_name: "PDF 水印".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.to-image".into(),
            display_name: "PDF 转图片".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.from-image".into(),
            display_name: "图片转 PDF".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::PdfPages,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "pdf.compress".into(),
            display_name: "PDF 压缩".into(),
            category: ToolCategory::Pdf,
            template: ToolTemplate::Conversion,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "ocr.image".into(),
            display_name: "图片文字识别".into(),
            category: ToolCategory::Recognition,
            template: ToolTemplate::OcrAndCode,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "ocr.pdf".into(),
            display_name: "扫描 PDF 文字识别".into(),
            category: ToolCategory::Recognition,
            template: ToolTemplate::OcrAndCode,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "code.scan".into(),
            display_name: "二维码与条码识别".into(),
            category: ToolCategory::Recognition,
            template: ToolTemplate::OcrAndCode,
            batch: true,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "code.generate".into(),
            display_name: "二维码与条码生成".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "capture.screenshot".into(),
            display_name: "截图".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: false,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "capture.record".into(),
            display_name: "屏幕录制".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: false,
            workload: JobWorkload::HeavyMedia,
        },
        ToolDescriptor {
            id: "color.picker".into(),
            display_name: "屏幕取色器".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: false,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "color.convert".into(),
            display_name: "颜色值转换".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "file.rename".into(),
            display_name: "批量重命名副本".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "file.hash".into(),
            display_name: "文件校验值".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "file.metadata".into(),
            display_name: "文件与媒体信息".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::Settings,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "file.clipboard-image".into(),
            display_name: "剪贴板图片保存".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::GeneratorAndFiles,
            batch: false,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "file.batch-history".into(),
            display_name: "任务历史与批处理队列".into(),
            category: ToolCategory::Toolbox,
            template: ToolTemplate::Settings,
            batch: true,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "settings.general".into(),
            display_name: "通用设置".into(),
            category: ToolCategory::Settings,
            template: ToolTemplate::Settings,
            batch: false,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "settings.engines".into(),
            display_name: "离线引擎与许可证".into(),
            category: ToolCategory::Settings,
            template: ToolTemplate::Settings,
            batch: false,
            workload: JobWorkload::LightFile,
        },
        ToolDescriptor {
            id: "settings.cache".into(),
            display_name: "缓存管理".into(),
            category: ToolCategory::Settings,
            template: ToolTemplate::Settings,
            batch: false,
            workload: JobWorkload::LightFile,
        },
    ]
});

pub fn all() -> &'static [ToolDescriptor] {
    &CATALOG
}

pub fn get(id: &str) -> Result<&'static ToolDescriptor> {
    all()
        .iter()
        .find(|tool| tool.id == id)
        .ok_or_else(|| TinyPixError::UnsupportedTool(id.to_owned()))
}

pub fn by_category(category: ToolCategory) -> Vec<&'static ToolDescriptor> {
    all()
        .iter()
        .filter(|tool| tool.category == category)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalog_has_exactly_50_unique_tools() {
        assert_eq!(all().len(), 50);
        let unique: std::collections::HashSet<&str> = all().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(unique.len(), 50);
    }

    #[test]
    fn lookup_matches_oracle_entries() {
        let video = get("video.convert").expect("video.convert");
        assert_eq!(video.display_name, "视频格式转换");
        assert_eq!(video.category, ToolCategory::Video);
        assert_eq!(video.template, ToolTemplate::Conversion);
        assert!(video.batch);
        assert_eq!(video.workload, JobWorkload::HeavyMedia);
        assert!(get("not.a.tool").is_err());
    }

    #[test]
    fn category_filter_is_consistent() {
        assert_eq!(by_category(ToolCategory::Video).len(), 12);
        assert_eq!(by_category(ToolCategory::Image).len(), 11);
        assert_eq!(by_category(ToolCategory::Pdf).len(), 8);
    }
}
