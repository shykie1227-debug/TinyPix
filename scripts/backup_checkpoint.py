#!/usr/bin/env python3
"""Create and verify a recoverable local checkpoint backup outside the git repo.

Stdlib-only. Outputs to /Users/huashu/TinyPix/backups/<timestamp>-<label>/ by default
(or --out-dir). Never stores credentials or modifies repository history.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path


def run_git(repo: Path, *args: str, check: bool = True) -> subprocess.CompletedProcess[str]:
    return subprocess.run(
        ["git", "-C", str(repo), *args],
        text=True,
        capture_output=True,
        check=check,
    )


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1024 * 1024), b""):
            h.update(chunk)
    return h.hexdigest()


def verify_backup(backup_dir: Path, repo: Path) -> int:
    sha_file = backup_dir / "SHA256.txt"
    bundle_file = backup_dir / "repo.bundle"
    if not sha_file.is_file() or not bundle_file.is_file():
        print(f"ERROR: missing SHA256.txt or repo.bundle in {backup_dir}", file=sys.stderr)
        return 1

    # Verify SHA-256 entries.
    for line in sha_file.read_text(encoding="utf-8").splitlines():
        line = line.strip()
        if not line:
            continue
        expected, name = line.split("  ", 1)
        target = backup_dir / name
        if not target.is_file():
            print(f"ERROR: listed file missing: {name}", file=sys.stderr)
            return 1
        actual = sha256_file(target)
        if actual != expected:
            print(f"ERROR: checksum mismatch for {name}: expected {expected}, got {actual}", file=sys.stderr)
            return 1

    # Verify git bundle integrity.
    res = run_git(repo, "bundle", "verify", str(bundle_file), check=False)
    if res.returncode != 0:
        print(f"ERROR: git bundle verify failed:\n{res.stdout}\n{res.stderr}", file=sys.stderr)
        return 1

    print(f"OK: backup verified at {backup_dir}")
    return 0


def create_backup(repo: Path, out_root: Path, label: str, do_verify: bool) -> int:
    safe_label = "".join(c if c.isalnum() or c in "-_." else "-" for c in label).strip("-") or "checkpoint"
    stamp = datetime.now(timezone.utc).strftime("%Y%m%d-%H%M%SZ")
    backup_dir = out_root / f"{stamp}-{safe_label}"
    backup_dir.mkdir(parents=True, exist_ok=True)

    branch = run_git(repo, "rev-parse", "--abbrev-ref", "HEAD").stdout.strip()
    head = run_git(repo, "rev-parse", "HEAD").stdout.strip()
    short_head = run_git(repo, "rev-parse", "--short", "HEAD").stdout.strip()
    status_out = run_git(repo, "status", "-sb").stdout
    diff_out = run_git(repo, "diff").stdout
    staged_diff = run_git(repo, "diff", "--cached").stdout
    untracked_out = run_git(repo, "ls-files", "--others", "--exclude-standard").stdout

    # Create a full self-contained bundle for HEAD (recoverable with `git clone repo.bundle`).
    bundle_path = backup_dir / "repo.bundle"
    bundle_res = run_git(repo, "bundle", "create", str(bundle_path), "HEAD", branch, check=False)
    if bundle_res.returncode != 0:
        print(f"ERROR: git bundle create failed:\n{bundle_res.stderr}", file=sys.stderr)
        return 1

    written_files: list[Path] = [bundle_path]

    (backup_dir / "git-status.txt").write_text(status_out, encoding="utf-8")
    written_files.append(backup_dir / "git-status.txt")

    if diff_out:
        p = backup_dir / "uncommitted.patch"
        p.write_text(diff_out, encoding="utf-8")
        written_files.append(p)

    if staged_diff:
        p = backup_dir / "staged.patch"
        p.write_text(staged_diff, encoding="utf-8")
        written_files.append(p)

    if untracked_out.strip():
        p = backup_dir / "untracked-files.txt"
        p.write_text(untracked_out, encoding="utf-8")
        written_files.append(p)

    meta = {
        "label": safe_label,
        "timestamp_utc": stamp,
        "branch": branch,
        "head": head,
        "short_head": short_head,
        "has_uncommitted_diff": bool(diff_out),
        "has_staged_diff": bool(staged_diff),
        "has_untracked_files": bool(untracked_out.strip()),
        "restore_hint": "git clone repo.bundle restored-repo && cd restored-repo",
    }
    meta_path = backup_dir / "manifest.json"
    meta_path.write_text(json.dumps(meta, indent=2, ensure_ascii=False) + "\n", encoding="utf-8")
    written_files.append(meta_path)

    # Write SHA256.txt for all files except SHA256.txt itself.
    sha_lines = [f"{sha256_file(p)}  {p.name}" for p in sorted(written_files, key=lambda x: x.name)]
    (backup_dir / "SHA256.txt").write_text("\n".join(sha_lines) + "\n", encoding="utf-8")

    print(f"BACKUP_DIR={backup_dir}")
    print(f"SHORT_HEAD={short_head}")
    print(f"BUNDLE_SHA256={sha256_file(bundle_path)}")

    if do_verify:
        return verify_backup(backup_dir, repo)
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="Create or verify a TinyPix checkpoint backup.")
    parser.add_argument("--repo", type=Path, default=Path(__file__).resolve().parents[1])
    parser.add_argument("--out-dir", type=Path, default=Path(__file__).resolve().parents[2] / "backups")
    parser.add_argument("--label", type=str, default="checkpoint")
    parser.add_argument("--verify", action="store_true", help="Verify backup integrity after creating it.")
    parser.add_argument("--verify-only", type=Path, default=None, help="Verify an existing backup directory.")
    args = parser.parse_args()

    if args.verify_only is not None:
        return verify_backup(args.verify_only, args.repo)
    return create_backup(args.repo, args.out_dir, args.label, args.verify)


if __name__ == "__main__":
    raise SystemExit(main())
