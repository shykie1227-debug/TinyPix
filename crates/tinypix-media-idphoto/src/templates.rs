//! Exact port of `src/TinyPix.Media/IdPhoto/IdPhotoTemplates.cs` (FEATURE-MATRIX §5.1).
//! Output pixels = mm ÷ 25.4 × DPI (rounded), except us-visa's official fixed 600×600.

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HeadRules {
    pub head_width_min_mm: Option<f64>,
    pub head_width_max_mm: Option<f64>,
    pub chin_to_top_min_mm: Option<f64>,
    pub chin_to_top_max_mm: Option<f64>,
    pub top_margin_min_mm: Option<f64>,
    pub top_margin_max_mm: Option<f64>,
    pub chin_below_min_mm: Option<f64>,
    pub head_height_ratio_min: Option<f64>,
    pub head_height_ratio_max: Option<f64>,
    pub eye_line_ratio_min: Option<f64>,
    pub eye_line_ratio_max: Option<f64>,
    pub face_height_ratio_min: Option<f64>,
    pub face_height_ratio_max: Option<f64>,
}

impl HeadRules {
    pub const EMPTY: Self = Self {
        head_width_min_mm: None,
        head_width_max_mm: None,
        chin_to_top_min_mm: None,
        chin_to_top_max_mm: None,
        top_margin_min_mm: None,
        top_margin_max_mm: None,
        chin_below_min_mm: None,
        head_height_ratio_min: None,
        head_height_ratio_max: None,
        eye_line_ratio_min: None,
        eye_line_ratio_max: None,
        face_height_ratio_min: None,
        face_height_ratio_max: None,
    };
}

impl Default for HeadRules {
    fn default() -> Self {
        Self::EMPTY
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct IdPhotoPreset {
    pub preset_id: &'static str,
    pub display_name: &'static str,
    pub width_mm: f64,
    pub height_mm: f64,
    pub output_width_px: u32,
    pub output_height_px: u32,
    pub dpi: u32,
    pub background_description: &'static str,
    pub head_rules: HeadRules,
    pub source_url: &'static str,
    pub verification_date: &'static str,
}

pub const ALL: &[IdPhotoPreset] = &[
    IdPhotoPreset {
        preset_id: "office-1in",
        display_name: "办公一寸（25×35 mm，非通用证件标准）",
        width_mm: 25.0,
        height_mm: 35.0,
        output_width_px: 295,
        output_height_px: 413,
        dpi: 300,
        background_description: "白/蓝/红/自定义（按业务选择）",
        head_rules: HeadRules::EMPTY,
        source_url: "https://hrss.wuxi.gov.cn/doc/2022/11/09/1761316.shtml",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "office-2in",
        display_name: "办公二寸（35×49 mm，非通用证件标准）",
        width_mm: 35.0,
        height_mm: 49.0,
        output_width_px: 413,
        output_height_px: 579,
        dpi: 300,
        background_description: "白/蓝/红/自定义（按业务选择）",
        head_rules: HeadRules::EMPTY,
        source_url: "https://gat.hunan.gov.cn/gat/jwgk/zfxxgk/xxgkml/rsxx/202506/t20250612_33707473.html",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "cn-passport-travel",
        display_name: "中国因私护照／旅行证（33×48 mm）",
        width_mm: 33.0,
        height_mm: 48.0,
        output_width_px: 390,
        output_height_px: 567,
        dpi: 300,
        background_description: "白底彩色",
        head_rules: HeadRules {
            head_width_min_mm: Some(15.0),
            head_width_max_mm: Some(22.0),
            chin_to_top_min_mm: Some(28.0),
            chin_to_top_max_mm: Some(33.0),
            top_margin_min_mm: Some(3.0),
            top_margin_max_mm: Some(5.0),
            chin_below_min_mm: Some(7.0),
            ..HeadRules::EMPTY
        },
        source_url: "https://pg.china-embassy.gov.cn/chn/lsyw/lszj/hzlxz/hzlzyq/",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "us-visa",
        display_name: "美国签证照片（51×51 mm／600×600 px）",
        width_mm: 51.0,
        height_mm: 51.0,
        output_width_px: 600,
        output_height_px: 600,
        dpi: 300,
        background_description: "白/米白",
        head_rules: HeadRules {
            head_height_ratio_min: Some(0.50),
            head_height_ratio_max: Some(0.69),
            eye_line_ratio_min: Some(0.56),
            eye_line_ratio_max: Some(0.69),
            ..HeadRules::EMPTY
        },
        source_url: "https://travel.state.gov/content/travel/en/us-visas/visa-information-resources/photos.html",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "de-schengen-short",
        display_name: "德国申根签证（短期停留，35×45 mm）",
        width_mm: 35.0,
        height_mm: 45.0,
        output_width_px: 413,
        output_height_px: 531,
        dpi: 300,
        background_description: "白底",
        head_rules: HeadRules {
            face_height_ratio_min: Some(0.70),
            face_height_ratio_max: Some(0.80),
            ..HeadRules::EMPTY
        },
        source_url: "https://china.diplo.de/cn-zh/service/visa-einreise/faq/faq-schengenvisa-1434980",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "jp-visa-cn",
        display_name: "日本签证（中国境内申请，35×45 mm）",
        width_mm: 35.0,
        height_mm: 45.0,
        output_width_px: 413,
        output_height_px: 531,
        dpi: 300,
        background_description: "白底",
        head_rules: HeadRules::EMPTY,
        source_url: "https://www.cn.emb-japan.go.jp/itpr_zh/visa_tankishoyo.html",
        verification_date: "2026-07-17",
    },
    IdPhotoPreset {
        preset_id: "ca-trv-paper",
        display_name: "加拿大临时居民签证纸质照片（最小35×45 mm）",
        width_mm: 35.0,
        height_mm: 45.0,
        output_width_px: 413,
        output_height_px: 531,
        dpi: 300,
        background_description: "纯白/浅色；彩色默认",
        head_rules: HeadRules {
            chin_to_top_min_mm: Some(31.0),
            chin_to_top_max_mm: Some(36.0),
            ..HeadRules::EMPTY
        },
        source_url: "https://www.canada.ca/en/immigration-refugees-citizenship/services/application/application-forms-guides/temporary-resident-visa-application-photograph-specifications.html",
        verification_date: "2026-07-17",
    },
];

pub fn find(preset_id: &str) -> Option<&'static IdPhotoPreset> {
    ALL.iter()
        .find(|preset| preset.preset_id.eq_ignore_ascii_case(preset_id))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_seven_frozen_presets_match_mm_dpi_math() {
        assert_eq!(ALL.len(), 7);
        for preset in ALL {
            let expected_w = (preset.width_mm / 25.4 * preset.dpi as f64).round() as u32;
            let expected_h = (preset.height_mm / 25.4 * preset.dpi as f64).round() as u32;
            if preset.preset_id != "us-visa" {
                assert_eq!(
                    (preset.output_width_px, preset.output_height_px),
                    (expected_w, expected_h),
                    "{}",
                    preset.preset_id
                );
            }
            assert_eq!(find(preset.preset_id), Some(preset));
        }
        assert_eq!(find("unknown"), None);
    }
}
