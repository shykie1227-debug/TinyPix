"""Cross-platform contract for the Rust Portable packager (P7).

Mirrors `build/verify-portable-layout.ps1` so the Windows release gate and the
local Python gate cannot drift apart.
"""

from __future__ import annotations

import hashlib
import importlib.util
import json
import zipfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SCRIPT = ROOT / "scripts" / "package_rust_portable.py"

spec = importlib.util.spec_from_file_location("package_rust_portable", SCRIPT)
assert spec and spec.loader
module = importlib.util.module_from_spec(spec)
spec.loader.exec_module(module)


def assemble(tmp_path: Path, with_zip: bool = True) -> dict:
    exe = tmp_path / "tinypix-app.exe"
    exe.write_bytes(b"fake offline release binary")
    engine = tmp_path / "ffmpeg.exe"
    engine.write_bytes(b"controlled LGPL engine")
    args = [
        "--exe", str(exe),
        "--output", str(tmp_path / "TinyPix"),
        "--engine", str(engine),
    ]
    zip_path = tmp_path / "portable.zip"
    if with_zip:
        args += ["--zip", str(zip_path)]
    import sys
    old = sys.argv
    sys.argv = ["package_rust_portable.py", *args]
    try:
        # main() prints its summary; capture nothing and assert on disk instead.
        module.main()
    finally:
        sys.argv = old
    return {"root": tmp_path / "TinyPix", "zip": zip_path}


def test_portable_layout_matches_windows_gate(tmp_path: Path) -> None:
    result = assemble(tmp_path, with_zip=False)
    root: Path = result["root"]
    for name in module.REQUIRED_FILES:
        assert (root / name).is_file(), name
    for name in module.REQUIRED_DIRS:
        assert (root / name).is_dir(), name
    assert (root / "Engines" / "ffmpeg.exe").is_file()
    assert (root / "Licenses" / "THIRD_PARTY_NOTICES").is_file()


def test_manifest_sbom_and_rust_settings_are_consistent(tmp_path: Path) -> None:
    root: Path = assemble(tmp_path, with_zip=False)["root"]
    manifest = json.loads((root / "build-manifest.json").read_text(encoding="utf-8"))
    assert manifest["product"] == "TinyPix 4.0"
    assert manifest["runtimeIdentifier"] == "win-x64"
    assert manifest["runtime"] == "rust-2024-tauri-2"
    assert manifest["stagedEngines"] == ["ffmpeg.exe"]
    paths = {entry["path"] for entry in manifest["files"]}
    assert "TinyPix.exe" in paths and "portable.flag" in paths
    exe = next(entry for entry in manifest["files"] if entry["path"] == "TinyPix.exe")
    assert exe["sha256"] == hashlib.sha256((root / "TinyPix.exe").read_bytes()).hexdigest()

    sbom = json.loads((root / "sbom.cdx.json").read_text(encoding="utf-8"))
    assert sbom["bomFormat"] == "CycloneDX" and sbom["specVersion"] == "1.5"
    assert sbom["components"]
    assert any(c["name"] == "tauri" for c in sbom["components"])
    assert all(c["purl"].startswith("pkg:cargo/") for c in sbom["components"])
    dependencies = json.loads((root / "dependencies.json").read_text(encoding="utf-8"))
    assert dependencies["packageManager"] == "cargo"
    assert len(dependencies["packages"]) == len(sbom["components"])

    settings = json.loads((root / "Config" / "settings.json").read_text(encoding="utf-8"))
    assert settings["max_concurrent_jobs"] == 2
    assert settings["preview_cache_ttl_secs"] == 7 * 24 * 3600
    assert "schemaVersion" not in settings  # old WinUI schema must not leak


def test_zip_is_deterministic_and_sha256_sidecar_matches(tmp_path: Path) -> None:
    result = assemble(tmp_path)
    root: Path = result["root"]
    zip_path: Path = result["zip"]
    with zipfile.ZipFile(zip_path) as archive:
        names = archive.namelist()
        assert "portable.flag" in names and "TinyPix.exe" in names
        assert names == sorted(names)
        assert archive.read("TinyPix.exe") == (root / "TinyPix.exe").read_bytes()
    digest = hashlib.sha256(zip_path.read_bytes()).hexdigest()
    assert zip_path.with_suffix(".zip.sha256").read_text(encoding="utf-8").startswith(digest)


def test_packager_refuses_dirty_output(tmp_path: Path) -> None:
    root = tmp_path / "TinyPix"
    root.mkdir()
    (root / "stray.txt").write_text("keep me", encoding="utf-8")
    import pytest

    with pytest.raises(SystemExit):
        assemble(tmp_path, with_zip=False)
    assert (root / "stray.txt").read_text(encoding="utf-8") == "keep me"
