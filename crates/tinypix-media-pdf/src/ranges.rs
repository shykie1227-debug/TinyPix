//! Frozen page-range parsing, ported 1:1 from `PdfPageRanges.cs` (FEATURE-MATRIX §6).

use tinypix_core::{Result, TinyPixError};

fn invalid(code: &str, message: impl Into<String>) -> TinyPixError {
    TinyPixError::Validation(format!("{code}: {}", message.into()))
}

/// Empty/whitespace means "all pages". Explicit specs like `1-3,5` are parsed
/// into ascending, de-duplicated 1-based page numbers and range-checked.
pub fn parse(text: Option<&str>, page_count: usize) -> Result<Vec<usize>> {
    if page_count == 0 {
        return Err(invalid("pdf.ranges.empty-document", "文档没有可用页面。"));
    }
    let Some(raw) = text else {
        return Ok((1..=page_count).collect());
    };
    if raw.trim().is_empty() {
        return Ok((1..=page_count).collect());
    }

    let mut pages = std::collections::BTreeSet::new();
    for part in raw.split(',').map(str::trim).filter(|p| !p.is_empty()) {
        if let Some(dash) = part.find('-') {
            let from_text = part[..dash].trim();
            let to_text = part[dash + 1..].trim();
            let (Ok(from), Ok(to)) = (from_text.parse::<usize>(), to_text.parse::<usize>()) else {
                return Err(invalid(
                    "pdf.ranges.unparsable",
                    format!("无法解析页码范围：{part}"),
                ));
            };
            if from > to {
                return Err(invalid(
                    "pdf.ranges.reversed",
                    format!("页码范围起点大于终点：{part}"),
                ));
            }
            if from < 1 || to > page_count {
                return Err(invalid(
                    "pdf.ranges.out-of-range",
                    format!("页码范围 {part} 超出 1-{page_count}。"),
                ));
            }
            for page in from..=to {
                pages.insert(page);
            }
        } else {
            let Ok(single) = part.parse::<usize>() else {
                return Err(invalid(
                    "pdf.ranges.unparsable",
                    format!("无法解析页码：{part}"),
                ));
            };
            if single < 1 || single > page_count {
                return Err(invalid(
                    "pdf.ranges.out-of-range",
                    format!("页码 {single} 超出范围（共 {page_count} 页）。"),
                ));
            }
            pages.insert(single);
        }
    }
    if pages.is_empty() {
        return Err(invalid("pdf.ranges.empty", "页码范围为空。"));
    }
    Ok(pages.into_iter().collect())
}

/// Frozen rotate selectors: current / all / odd / even / explicit.
pub fn select(
    scope: Option<&str>,
    explicit: &[usize],
    current_page: usize,
    page_count: usize,
) -> Result<Vec<usize>> {
    match scope
        .unwrap_or("current")
        .trim()
        .to_ascii_lowercase()
        .as_str()
    {
        "current" => {
            if current_page < 1 || current_page > page_count {
                return Err(invalid(
                    "pdf.ranges.current-out-of-range",
                    format!("当前页 {current_page} 超出范围（共 {page_count} 页）。"),
                ));
            }
            Ok(vec![current_page])
        }
        "all" => Ok((1..=page_count).collect()),
        "odd" => Ok((1..=page_count).filter(|p| p % 2 == 1).collect()),
        "even" => Ok((1..=page_count).filter(|p| p % 2 == 0).collect()),
        "explicit" => {
            for page in explicit {
                if *page < 1 || *page > page_count {
                    return Err(invalid(
                        "pdf.ranges.explicit-out-of-range",
                        format!("页码 {page} 超出范围（共 {page_count} 页）。"),
                    ));
                }
            }
            if explicit.is_empty() {
                return Err(invalid("pdf.ranges.explicit-missing", "未指定页码。"));
            }
            let mut pages: Vec<usize> = explicit.to_vec();
            pages.sort_unstable();
            pages.dedup();
            Ok(pages)
        }
        other => Err(invalid(
            "pdf.ranges.scope-unknown",
            format!("未知页码范围类型：{other}（支持 current/all/odd/even/explicit）。"),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn empty_spec_means_all_pages() {
        assert_eq!(parse(None, 4).expect("pages"), [1, 2, 3, 4]);
        assert_eq!(parse(Some("  "), 3).expect("pages"), [1, 2, 3]);
    }

    #[test]
    fn explicit_specs_are_ascending_and_deduplicated() {
        assert_eq!(parse(Some("1-3,5"), 6).expect("pages"), [1, 2, 3, 5]);
        assert_eq!(parse(Some("5,1-2,2"), 6).expect("pages"), [1, 2, 5]);
        assert_eq!(parse(Some("3, 1 , 3"), 3).expect("pages"), [1, 3]);
    }

    #[test]
    fn malformed_and_out_of_range_specs_are_rejected() {
        assert!(parse(Some("abc"), 5).is_err());
        assert!(parse(Some("2-1"), 5).is_err());
        assert!(parse(Some("1-6"), 5).is_err());
        assert!(parse(Some("0"), 5).is_err());
        assert!(parse(Some("9"), 5).is_err());
        assert!(parse(Some(",,,"), 5).is_err());
        assert!(parse(None, 0).is_err());
    }

    #[test]
    fn frozen_rotate_selectors() {
        assert_eq!(select(None, &[], 2, 5).expect("pages"), [2]);
        assert_eq!(
            select(Some("ALL"), &[], 2, 5).expect("pages"),
            [1, 2, 3, 4, 5]
        );
        assert_eq!(select(Some("odd"), &[], 2, 5).expect("pages"), [1, 3, 5]);
        assert_eq!(select(Some("even"), &[], 2, 5).expect("pages"), [2, 4]);
        assert_eq!(
            select(Some("explicit"), &[3, 1, 3], 1, 5).expect("pages"),
            [1, 3]
        );
        assert!(select(Some("explicit"), &[], 1, 5).is_err());
        assert!(select(Some("explicit"), &[9], 1, 5).is_err());
        assert!(select(Some("current"), &[], 9, 5).is_err());
        assert!(select(Some("bogus"), &[], 1, 5).is_err());
    }
}
