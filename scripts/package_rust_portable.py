#!/usr/bin/env python3
"""Assemble the Rust 4.0 Portable ZIP from local, already-built inputs.

No downloads, no subprocess calls to package managers, no network access:
everything comes from `assets/Portable/`, `Cargo.lock`, the release binary and
optional pre-staged engines/models. The produced layout is validated by the
existing `build/verify-portable-layout.ps1` gate.

Usage:
    python3 scripts/package_rust_portable.py \
        --exe target/release/tinypix-app.exe \
        --output artifacts/rust-portable/TinyPix \
        [--engine path/to/ffmpeg.exe ...] \
        [--zip artifacts/rust-portable/TinyPix-4.0-Windows-x64-Portable.zip]
"""

from __future__ import annotations

import argparse
import hashlib
import json
import shutil
import tomllib
import zipfile
from datetime import datetime, timezone
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
TEMPLATE = ROOT / "assets" / "Portable"
LOCK = ROOT / "Cargo.lock"

REQUIRED_FILES = (
    "TinyPix.exe",
    "portable.flag",
    "Config/settings.json",
    "THIRD_PARTY_NOTICES.txt",
    "OFFLINE_SECURITY.md",
    "dependencies.json",
    "sbom.cdx.json",
    "build-manifest.json",
)
REQUIRED_DIRS = (
    "Runtime",
    "Engines",
    "Templates",
    "Models",
    "Licenses",
    "Config",
    "Data",
    "Cache",
    "Logs",
)


def sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as stream:
        for block in iter(lambda: stream.read(1024 * 1024), b""):
            digest.update(block)
    return digest.hexdigest()


def cargo_packages() -> list[dict[str, str]]:
    """Read Cargo.lock with the stdlib TOML parser; no external SBOM wheel."""
    data = tomllib.loads(LOCK.read_text(encoding="utf-8"))
    return [
        {
            "name": package["name"],
            "version": package["version"],
            "checksum": package.get("checksum", ""),
            "source": package.get("source", "local-workspace"),
        }
        for package in data.get("package", [])
    ]


def cyclonedx_sbom(packages: list[dict[str, str]]) -> dict:
    return {
        "bomFormat": "CycloneDX",
        "specVersion": "1.5",
        "serialNumber": "urn:uuid:tinypix-rust-portable-4.0",
        "version": 1,
        "metadata": {
            "type": "application",
            "name": "TinyPix",
            "version": "4.0.0",
            "timestamp": datetime.now(timezone.utc).isoformat(),
            "tools": [{"vendor": "TinyPix", "name": "package_rust_portable.py"}],
        },
        "components": [
            {
                "type": "library",
                "name": pkg["name"],
                "version": pkg["version"],
                "purl": f"pkg:cargo/{pkg['name']}@{pkg['version']}",
                "hashes": (
                    [{"alg": "SHA-256", "content": pkg["checksum"]}]
                    if pkg["checksum"]
                    else []
                ),
            }
            for pkg in packages
        ],
    }


def rust_settings() -> dict:
    """Config shape consumed by `tinypix_core::Config` / `SettingsStore`."""
    return {
        "portable_root": ".",
        "output_dir": None,
        "max_concurrent_jobs": 2,
        "preview_cache_ttl_secs": 7 * 24 * 3600,
    }


def write_json(path: Path, payload: dict | list) -> None:
    path.write_text(
        json.dumps(payload, ensure_ascii=False, indent=2, sort_keys=True) + "\n",
        encoding="utf-8",
    )


def copy_template(output: Path) -> None:
    shutil.copytree(TEMPLATE, output, dirs_exist_ok=True)
    for name in REQUIRED_DIRS:
        (output / name).mkdir(parents=True, exist_ok=True)
    # The template ships the old WinUI settings schema; the Rust shell needs
    # its own typed Config keys or `SettingsStore::load` would fail.
    write_json(output / "Config" / "settings.json", rust_settings())
    notices = ROOT / "THIRD_PARTY_NOTICES"
    if notices.is_file():
        shutil.copy2(notices, output / "Licenses" / "THIRD_PARTY_NOTICES")


def build_manifest(output: Path, engine_names: list[str]) -> dict:
    files = []
    for path in sorted(p for p in output.rglob("*") if p.is_file()):
        relative = path.relative_to(output).as_posix()
        if relative in {"build-manifest.json", "dependencies.json", "sbom.cdx.json"}:
            continue
        files.append(
            {
                "path": relative,
                "size": path.stat().st_size,
                "sha256": sha256_file(path),
            }
        )
    return {
        "product": "TinyPix 4.0",
        "version": "4.0.0",
        "runtimeIdentifier": "win-x64",
        "runtime": "rust-2024-tauri-2",
        "generatedAt": datetime.now(timezone.utc).isoformat(),
        "stagedEngines": engine_names,
        "files": files,
    }


def verify(output: Path) -> None:
    missing = [name for name in REQUIRED_FILES if not (output / name).is_file()]
    missing += [f"{name}/" for name in REQUIRED_DIRS if not (output / name).is_dir()]
    if missing:
        raise SystemExit(f"Portable layout is incomplete: {', '.join(missing)}")
    manifest = json.loads((output / "build-manifest.json").read_text(encoding="utf-8"))
    if manifest["product"] != "TinyPix 4.0" or manifest["runtimeIdentifier"] != "win-x64":
        raise SystemExit("build-manifest.json does not describe the Rust 4.0 win-x64 release")


def make_zip(output: Path, zip_path: Path) -> str:
    zip_path.parent.mkdir(parents=True, exist_ok=True)
    with zipfile.ZipFile(zip_path, "w", compression=zipfile.ZIP_DEFLATED) as archive:
        for path in sorted(p for p in output.rglob("*") if p.is_file()):
            info = zipfile.ZipInfo.from_file(path, path.relative_to(output).as_posix())
            info.date_time = (2026, 1, 1, 0, 0, 0)
            info.compress_type = zipfile.ZIP_DEFLATED
            info.external_attr = 0o644 << 16
            archive.writestr(info, path.read_bytes())
    digest = sha256_file(zip_path)
    zip_path.with_suffix(zip_path.suffix + ".sha256").write_text(
        f"{digest}  {zip_path.name}\n", encoding="utf-8"
    )
    return digest


def main() -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--exe", type=Path, required=True, help="Built tinypix-app binary")
    parser.add_argument("--output", type=Path, required=True, help="Portable root to assemble")
    parser.add_argument("--engine", type=Path, action="append", default=[])
    parser.add_argument("--license", type=Path, action="append", default=[])
    parser.add_argument("--zip", type=Path)
    args = parser.parse_args()

    exe = args.exe.resolve()
    if not exe.is_file():
        raise SystemExit(f"Release binary not found: {exe}")
    output = args.output.resolve()
    if output.exists() and any(output.iterdir()):
        raise SystemExit(f"Output directory is not empty: {output}")
    output.mkdir(parents=True, exist_ok=True)

    copy_template(output)
    shutil.copy2(exe, output / "TinyPix.exe")
    engine_names = []
    for engine in args.engine:
        if not engine.is_file():
            raise SystemExit(f"Staged engine not found: {engine}")
        shutil.copy2(engine, output / "Engines" / engine.name)
        engine_names.append(engine.name)
    for license_file in args.license:
        if not license_file.is_file():
            raise SystemExit(f"Staged license not found: {license_file}")
        shutil.copy2(license_file, output / "Licenses" / license_file.name)

    packages = cargo_packages()
    write_json(output / "sbom.cdx.json", cyclonedx_sbom(packages))
    write_json(
        output / "dependencies.json",
        {"packageManager": "cargo", "lockFile": "Cargo.lock", "packages": packages},
    )
    write_json(output / "build-manifest.json", build_manifest(output, engine_names))
    verify(output)

    result = {
        "portableRoot": str(output),
        "files": len(list(output.rglob("*"))),
        "sbomComponents": len(packages),
        "engines": engine_names,
    }
    if args.zip:
        result["zip"] = str(args.zip.resolve())
        result["zipSha256"] = make_zip(output, args.zip.resolve())
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
