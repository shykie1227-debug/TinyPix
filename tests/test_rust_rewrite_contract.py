"""Contract tests for the Rust rewrite branch (P1+).

These guard the agreed architecture: a feature-first Cargo workspace built on
mature crates, 50 frozen tool contracts, typed errors, and the offline /
Portable / source-file protection red lines in LOCAL_RULES.md.
"""

from __future__ import annotations

import json
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
RUST_ROOT = ROOT / "crates"
MANIFEST = ROOT / "docs" / "rust-rewrite" / "baseline-manifest.json"


def test_rules_name_rust_tauri_as_formal_target_and_keep_red_lines() -> None:
    rules = (ROOT / "LOCAL_RULES.md").read_text(encoding="utf-8")
    for marker in (
        "Rust 2024 edition + Tauri 2",
        "行为 oracle",
        "必须完全离线",
        "禁止上传用户文件",
        "原文件与用户数据保护",
        "portable.flag",
        "受控 LGPL 构建",
    ):
        assert marker in rules, marker


def test_workspace_uses_mature_crates_and_rust_2024() -> None:
    cargo = (ROOT / "Cargo.toml").read_text(encoding="utf-8")
    assert 'edition = "2024"' in cargo
    assert 'resolver = "3"' in cargo
    for crate in (
        "thiserror",
        "serde",
        "tokio",
        "tokio-util",
        "tracing",
        "rusqlite",
        "sha2",
        "atomicwrites",
        "ts-rs",
    ):
        assert crate in cargo, crate
    for member in ("crates/tinypix-core", "crates/tinypix-infra"):
        assert member in cargo
        assert (ROOT / member / "Cargo.toml").is_file()


def test_baseline_manifest_has_50_frozen_tools() -> None:
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    assert data["counts"]["catalog_tools"] == 50
    assert len(data["tools"]) == 50
    assert len({t["id"] for t in data["tools"]}) == 50


def test_core_catalog_matches_frozen_50_tool_contract() -> None:
    catalog = (RUST_ROOT / "tinypix-core" / "src" / "tools.rs").read_text(
        encoding="utf-8"
    )
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for tool in data["tools"]:
        assert f'"{tool["id"]}"' in catalog, tool["id"]


def test_runtime_crates_have_typed_errors_no_unwrap_and_no_network() -> None:
    for crate in ("tinypix-core", "tinypix-infra"):
        src = RUST_ROOT / crate / "src"
        files = sorted(src.rglob("*.rs"))
        assert files, crate
        combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
        assert "thiserror" in combined or "TinyPixError" in combined
        assert ".unwrap()" not in combined, crate
        for forbidden in ("reqwest", "ureq", "hyper", "HttpClient", "sentry", "telemetry"):
            assert forbidden not in combined, (crate, forbidden)


def test_portable_and_source_protection_red_lines_are_implemented() -> None:
    core = "\n".join(
        path.read_text(encoding="utf-8")
        for path in (RUST_ROOT / "tinypix-core" / "src").rglob("*.rs")
    )
    for marker in ("portable.flag", "reject_same_as_inputs", "ensure_within_allowed"):
        assert marker in core, marker

    infra = "\n".join(
        path.read_text(encoding="utf-8")
        for path in (RUST_ROOT / "tinypix-infra" / "src").rglob("*.rs")
    )
    for marker in ("settings.json", "tinypix.db", "Cache", "Logs"):
        assert marker in infra, marker
