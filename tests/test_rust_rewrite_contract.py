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
    for member in (
        "crates/tinypix-core",
        "crates/tinypix-infra",
        "crates/tinypix-media-video",
        "crates/tinypix-media-image",
        "crates/tinypix-media-idphoto",
        "crates/tinypix-media-pdf",
        "crates/tinypix-media-tools",
        "crates/tinypix-ipc",
        "crates/tinypix-app",
    ):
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
    for crate in (
        "tinypix-core",
        "tinypix-infra",
        "tinypix-media-video",
        "tinypix-media-image",
        "tinypix-media-idphoto",
        "tinypix-media-pdf",
        "tinypix-media-tools",
        "tinypix-ipc",
        "tinypix-app",
    ):
        src = RUST_ROOT / crate / "src"
        files = sorted(src.rglob("*.rs"))
        assert files, crate
        combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
        assert "thiserror" in combined or "TinyPixError" in combined
        assert ".unwrap()" not in combined, crate
        # Explicitly disabling ONNX Runtime telemetry is allowed; enabling any
        # network/telemetry client is not.
        sanitized = combined.replace(".with_telemetry(false)", "")
        for forbidden in ("reqwest", "ureq", "hyper", "HttpClient", "sentry", "telemetry"):
            assert forbidden not in sanitized, (crate, forbidden)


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


def test_p3_video_crate_covers_all_12_tools_with_lgpl_only_encoders() -> None:
    src = RUST_ROOT / "tinypix-media-video" / "src"
    files = sorted(src.rglob("*.rs"))
    assert files, "tinypix-media-video"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)

    video_tools = [
        "video.convert", "video.compress", "video.gif", "video.trim",
        "video.split", "video.merge", "video.geometry", "video.speed-volume",
        "video.audio", "video.overlay", "video.frames", "video.metadata",
    ]
    for tool_id in video_tools:
        assert f'"{tool_id}"' in combined, tool_id

    for suffix in ("_转换", "_压缩", "_GIF", "_剪辑", "_片段_", "_合并", "_画面调整"):
        assert suffix in combined, suffix

    # LGPL gate: forbidden GPL / nonfree encoders must never appear as literals.
    for forbidden in ('"libx264"', '"libx265"', '"libfdk-aac"'):
        assert forbidden not in combined, forbidden
    assert '"libopenh264"' in combined


def test_p4a_image_crate_covers_all_11_tools_and_frozen_suffixes() -> None:
    src = RUST_ROOT / "tinypix-media-image" / "src"
    files = sorted(src.rglob("*.rs"))
    assert files, "tinypix-media-image"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
    image_tools = [
        "image.resize", "image.crop", "image.transform", "image.convert",
        "image.compress", "image.color", "image.watermark", "image.exif",
        "image.collage", "image.batch", "image.background",
    ]
    for tool_id in image_tools:
        assert f'"{tool_id}"' in combined, tool_id
    for suffix in ("_缩放", "_裁切", "_旋转", "_翻转", "_转换", "_压缩", "_调色", "_水印", "_已清理", "_批量", "_背景", "_联系表", "_拼图"):
        assert suffix in combined, suffix
    assert "100_000_000" in combined, "100 MP frozen pixel cap"


def test_p4b_idphoto_crate_covers_3_tools_and_frozen_model_hashes() -> None:
    src = RUST_ROOT / "tinypix-media-idphoto" / "src"
    files = sorted(src.rglob("*.rs"))
    assert files, "tinypix-media-idphoto"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
    for tool_id in ("idphoto.create", "idphoto.check", "idphoto.print"):
        assert f'"{tool_id}"' in combined, tool_id
    for preset in (
        "office-1in", "office-2in", "cn-passport-travel", "us-visa",
        "de-schengen-short", "jp-visa-cn", "ca-trv-paper",
    ):
        assert f'"{preset}"' in combined, preset
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    for model_hash in (
        data["artifact_sha256"]["Models/Face/face_detection_yunet_2023mar.onnx"],
        data["artifact_sha256"]["Models/Portrait/modnet_photographic_portrait_matting.onnx"],
    ):
        assert model_hash in combined, model_hash


def test_p5a_pdf_crate_covers_8_tools_and_frozen_rules() -> None:
    src = RUST_ROOT / "tinypix-media-pdf" / "src"
    files = sorted(src.rglob("*.rs"))
    assert files, "tinypix-media-pdf"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
    for tool_id in (
        "pdf.merge", "pdf.split", "pdf.reorder", "pdf.rotate",
        "pdf.watermark", "pdf.to-image", "pdf.from-image", "pdf.compress",
    ):
        assert f'"{tool_id}"' in combined, tool_id
    for suffix in ("_合并", "_页", "_重排", "_旋转", "_水印", "_图片合成", "_压缩"):
        assert suffix in combined, suffix
    # Frozen signature hard-block markers (byte-level scan, 64 MiB cap).
    for marker in ("/ByteRange", "/Type/Sig", "/Type /Sig", "64 * 1024 * 1024"):
        assert marker in combined, marker
    for marker in ("confirmLossy", "60", "150", "300", "TinyPix"):
        assert marker in combined, marker


def test_p5b_tools_crate_covers_6_tools_and_frozen_defaults() -> None:
    src = RUST_ROOT / "tinypix-media-tools" / "src"
    files = sorted(src.rglob("*.rs"))
    assert files, "tinypix-media-tools"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
    for tool_id in (
        "code.generate", "code.scan", "file.rename",
        "file.hash", "file.metadata", "capture.record",
    ):
        assert f'"{tool_id}"' in combined, tool_id
    for marker in (
        "二维码_", "条码_", "_码识别", "已整理_", "SHA256", "MD5",
        "1024 * 1024", "512", "此电脑缺少可用的 Windows H.264 编码器",
    ):
        assert marker in combined, marker


def test_p6a_ipc_registers_all_40_executable_tools_and_typed_commands() -> None:
    ipc = RUST_ROOT / "tinypix-ipc" / "src"
    files = sorted(ipc.rglob("*.rs"))
    assert files, "tinypix-ipc"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in files)
    for marker in (
        "ExecutorRouter", "AppServices", "list_tools", "submit_job",
        "cancel_job", "get_settings", "update_settings", "list_history",
        "clear_cache", "engine_status", "ts_rs::TS", "portable.flag",
    ):
        assert marker in combined, marker

    # The router must own exactly the 40 executable handlers from the frozen
    # oracle catalog -- no more, no less, and no duplication.
    router = (ipc / "router.rs").read_text(encoding="utf-8")
    assert "pub const ROUTER_TOOLS: [&str; 40]" in router
    import re

    block = router.split("pub const ROUTER_TOOLS: [&str; 40] = [", 1)[1].split("];", 1)[0]
    routed = re.findall(r'"([^"]+)"', block)
    assert len(routed) == 40
    assert len(set(routed)) == 40
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    handlers = [t["id"] for t in data["tools"] if t["handler"]]
    assert set(routed) == set(handlers)


def test_p6b_tauri_shell_wires_typed_commands_offline() -> None:
    app = ROOT / "crates" / "tinypix-app"
    src = sorted((app / "src").rglob("*.rs")) if (app / "src").is_dir() else []
    assert src, "tinypix-app"
    combined = "\n".join(path.read_text(encoding="utf-8") for path in src)
    for marker in (
        "#[tauri::command]", "generate_handler", "AppServices", "job_progress",
        "list_tools", "submit_job", "cancel_job", "get_settings",
        "update_settings", "list_history", "clear_cache", "engine_status",
        "portable.flag", "TinyPixError",
    ):
        assert marker in combined, marker
    assert ".unwrap()" not in combined

    config = (app / "tauri.conf.json").read_text(encoding="utf-8")
    parsed = json.loads(config)
    assert parsed["build"]["frontendDist"]
    assert "devUrl" not in parsed["build"]
    assert parsed["app"]["security"]["csp"]
    # Only Tauri's local IPC pseudo-host is allowed; no remote URLs at runtime.
    assert "https://" not in config
    assert "http://" not in config.replace("ipc: http://ipc.localhost", "")
    assert "updater" not in config.lower()
    capabilities = list((app / "capabilities").glob("*.json"))
    assert capabilities


def test_p7_rust_ci_and_portable_packaging_replace_dotnet_pipeline() -> None:
    workflow = ROOT / ".github" / "workflows" / "build-rust.yml"
    assert workflow.is_file()
    ci = workflow.read_text(encoding="utf-8")
    for marker in (
        "cargo test --workspace", "cargo clippy", "cargo fmt",
        "cargo audit", "cargo build --release -p tinypix-app",
        "package_rust_portable.py", "verify-portable-layout.ps1",
        "upload-artifact", "windows-latest",
    ):
        assert marker in ci, marker
    for forbidden in ("setup-dotnet", "dotnet build", "dotnet test", "msbuild"):
        assert forbidden not in ci, forbidden

    packager = ROOT / "scripts" / "package_rust_portable.py"
    assert packager.is_file()
    code = packager.read_text(encoding="utf-8")
    for marker in (
        "TinyPix.exe", "portable.flag", "Config/settings.json",
        "sbom.cdx.json", "dependencies.json", "build-manifest.json",
        "CycloneDX", "win-x64", "max_concurrent_jobs", "sha256",
    ):
        assert marker in code, marker
    # Build-time packaging must stay offline and use only local inputs.
    for forbidden in ("urllib", "requests.", "http.client", "curl "):
        assert forbidden not in code, forbidden
    assert (ROOT / "tests" / "test_rust_portable_package.py").is_file()
