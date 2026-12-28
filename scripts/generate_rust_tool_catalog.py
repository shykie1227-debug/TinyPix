#!/usr/bin/env python3
"""Generate crates/tinypix-core/src/tools.rs from the frozen C# oracle catalog.

Single source of truth: src/TinyPix.Core/Tools/ToolCatalog.cs.
Regenerate whenever the frozen 50-tool catalog changes; the Rust catalog must
never drift from the oracle.
"""

from __future__ import annotations

import re
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "src" / "TinyPix.Core" / "Tools" / "ToolCatalog.cs"
TARGET = ROOT / "crates" / "tinypix-core" / "src" / "tools.rs"

PATTERN = re.compile(
    r'D\("([^"]+)",\s*"([^"]+)",\s*ToolCategory\.(\w+),\s*'
    r'ToolTemplate\.(\w+),\s*(true|false),\s*JobWorkload\.(\w+)\)'
)

HEADER = '''//! Frozen 50-tool catalog, generated from `src/TinyPix.Core/Tools/ToolCatalog.cs`.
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
'''


def rs_string(value: str) -> str:
    return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'


def main() -> None:
    matches = list(PATTERN.finditer(SOURCE.read_text(encoding="utf-8")))
    if len(matches) != 50:
        raise SystemExit(f"expected 50 tools in oracle catalog, found {len(matches)}")

    rows = []
    for match in matches:
        tid, name, category, template, batch, workload = match.groups()
        rows.append(
            "        ToolDescriptor { "
            f"id: {rs_string(tid)}.into(), "
            f"display_name: {rs_string(name)}.into(), "
            f"category: ToolCategory::{category}, "
            f"template: ToolTemplate::{template}, "
            f"batch: {batch}, "
            f"workload: JobWorkload::{workload} "
            "},"
        )

    body = "\n".join(rows)
    tail = '''    ]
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
    all().iter().filter(|tool| tool.category == category).collect()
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
'''
    TARGET.write_text(HEADER + body + "\n" + tail, encoding="utf-8")
    print(f"generated {len(matches)} tools -> {TARGET}")


if __name__ == "__main__":
    main()
