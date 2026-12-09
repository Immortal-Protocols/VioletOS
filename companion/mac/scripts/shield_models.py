#!/usr/bin/env python3
"""Stage, compile, and bundle Violet Shield Core ML assets for Violet Agent (macOS).

Sources in priority order:
  1. Existing local build/shield assets (for example from `make shield-train`).
  2. Explicit VIOLET_SHIELD_ASSETS directory override.
  3. Shared local cache populated from the documented Hugging Face model repo
     pinned in companion/mac/scripts/shield_models.lock.json (SHA-256 verified).

When assets are unavailable (offline without cache) or VIOLET_SHIELD_SKIP=1 is set,
bundling exits cleanly without failing the build so Violet Agent falls back honestly
to Tier 0 deterministic rules.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tempfile
import urllib.error
import urllib.request
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
LOCK_PATH = SCRIPT_DIR / "shield_models.lock.json"
DEFAULT_CACHE_ROOT = Path.home() / "Library/Caches/VioletAgent/shield"

MODEL_NAMES = ("VioletShieldEmbedder", "VioletShieldHead")
REQUIRED_STAGED_FILES = (
    "VioletShieldEmbedder.mlpackage/Manifest.json",
    "VioletShieldEmbedder.mlpackage/Data/com.apple.CoreML/model.mlmodel",
    "VioletShieldEmbedder.mlpackage/Data/com.apple.CoreML/weights/weight.bin",
    "VioletShieldHead.mlpackage/Manifest.json",
    "VioletShieldHead.mlpackage/Data/com.apple.CoreML/model.mlmodel",
    "VioletShieldHead.mlpackage/Data/com.apple.CoreML/weights/weight.bin",
    "ShieldTokenizer/tokenizer.json",
    "ShieldTokenizer/tokenizer_config.json",
)
BUNDLED_ITEMS = (
    "VioletShieldEmbedder.mlmodelc",
    "VioletShieldHead.mlmodelc",
    "ShieldTokenizer",
    "ShieldFixtures.json",
)


def load_lock(lock_path: Path = LOCK_PATH) -> dict:
    return json.loads(lock_path.read_text(encoding="utf-8"))


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def has_required_staged_assets(root: Path) -> bool:
    return all((root / rel).is_file() for rel in REQUIRED_STAGED_FILES)


def newest_mtime(path: Path) -> float:
    if path.is_file():
        return path.stat().st_mtime
    newest = path.stat().st_mtime
    for child in path.rglob("*"):
        try:
            mt = child.stat().st_mtime
        except OSError:
            continue
        if mt > newest:
            newest = mt
    return newest


def copy_clean(src: Path, dst: Path) -> None:
    if dst.exists() or dst.is_symlink():
        if dst.is_dir() and not dst.is_symlink():
            shutil.rmtree(dst)
        else:
            dst.unlink()
    dst.parent.mkdir(parents=True, exist_ok=True)
    if src.is_dir():
        shutil.copytree(src, dst, ignore=shutil.ignore_patterns(".DS_Store"))
    else:
        shutil.copy2(src, dst)


def sync_if_newer(src: Path, dst: Path) -> bool:
    if dst.exists() and newest_mtime(dst) >= newest_mtime(src):
        return False
    copy_clean(src, dst)
    return True


def remove_bundled_assets(resources_dir: Path) -> None:
    for name in BUNDLED_ITEMS:
        target = resources_dir / name
        if target.exists() or target.is_symlink():
            if target.is_dir() and not target.is_symlink():
                shutil.rmtree(target)
            else:
                target.unlink()


def copy_staged_tree(src_root: Path, dst_root: Path) -> None:
    dst_root.mkdir(parents=True, exist_ok=True)
    for name in ("VioletShieldEmbedder.mlpackage", "VioletShieldHead.mlpackage", "ShieldTokenizer"):
        src = src_root / name
        if src.is_dir():
            sync_if_newer(src, dst_root / name)
    fixtures = src_root / "ShieldFixtures.json"
    if fixtures.is_file():
        sync_if_newer(fixtures, dst_root / "ShieldFixtures.json")


def verify_cache_file(path: Path, entry: dict) -> bool:
    if not path.is_file():
        return False
    expected_size = entry.get("size")
    if isinstance(expected_size, int) and path.stat().st_size != expected_size:
        return False
    expected_sha = str(entry.get("sha256", "")).lower()
    if len(expected_sha) != 64:
        return False
    return sha256_file(path) == expected_sha


def download_verified(url: str, dest: Path, entry: dict) -> None:
    expected_sha = str(entry["sha256"]).lower()
    expected_size = entry.get("size")
    dest.parent.mkdir(parents=True, exist_ok=True)
    fd, tmp_name = tempfile.mkstemp(prefix=f".{dest.name}.", suffix=".tmp", dir=str(dest.parent))
    tmp = Path(tmp_name)
    try:
        h = hashlib.sha256()
        total = 0
        with os.fdopen(fd, "wb") as out, urllib.request.urlopen(url, timeout=120) as resp:
            while True:
                chunk = resp.read(1 << 20)
                if not chunk:
                    break
                out.write(chunk)
                h.update(chunk)
                total += len(chunk)
        if isinstance(expected_size, int) and total != expected_size:
            raise ValueError(f"{dest.name}: size {total} != expected {expected_size}")
        got_sha = h.hexdigest()
        if got_sha != expected_sha:
            raise ValueError(f"{dest.name}: sha256 {got_sha} != expected {expected_sha}")
        tmp.replace(dest)
    except Exception:
        tmp.unlink(missing_ok=True)
        raise


def stage_assets(
    stage_dir: Path,
    cache_root: Path | None = None,
    allow_fetch: bool = False,
    require: bool = False,
    lock_path: Path = LOCK_PATH,
) -> bool:
    if has_required_staged_assets(stage_dir):
        return True

    override = os.environ.get("VIOLET_SHIELD_ASSETS", "").strip()
    if override:
        override_dir = Path(override)
        if has_required_staged_assets(override_dir):
            copy_staged_tree(override_dir, stage_dir)
            return True
        msg = f"VIOLET_SHIELD_ASSETS={override_dir} is missing required Shield Core ML files"
        if require:
            raise SystemExit(msg)
        print(f"warning: {msg}; continuing with Tier 0 rules-only fallback.", file=sys.stderr)
        return False

    lock = load_lock(lock_path)
    repo = lock["repo"]
    revision = lock["revision"]
    url_template = lock["url_template"]
    cache_base = cache_root or Path(os.environ.get("VIOLET_SHIELD_CACHE", str(DEFAULT_CACHE_ROOT)))
    rev_cache = cache_base / revision

    missing: list[dict] = []
    for entry in lock["files"]:
        dest = rev_cache / entry["local"]
        if not verify_cache_file(dest, entry):
            missing.append(entry)

    if missing:
        if not allow_fetch:
            msg = f"Shield Core ML assets not present in {stage_dir} or {rev_cache}"
            if require:
                raise SystemExit(msg)
            print(f"{msg}; continuing with Tier 0 rules-only fallback.")
            return False
        for entry in missing:
            url = url_template.format(repo=repo, revision=revision, remote=entry["remote"])
            dest = rev_cache / entry["local"]
            print(f"Fetching Violet Shield asset {entry['local']}...")
            try:
                download_verified(url, dest, entry)
            except (OSError, urllib.error.URLError, ValueError) as exc:
                msg = f"Failed to fetch Violet Shield asset {entry['local']}: {exc}"
                if require:
                    raise SystemExit(msg)
                print(f"warning: {msg}; continuing with Tier 0 rules-only fallback.", file=sys.stderr)
                return False

    copy_staged_tree(rev_cache, stage_dir)
    return has_required_staged_assets(stage_dir)


def compile_models(stage_dir: Path) -> Path:
    compiled_dir = stage_dir / "compiled"
    compiled_dir.mkdir(parents=True, exist_ok=True)
    for model in MODEL_NAMES:
        pkg = stage_dir / f"{model}.mlpackage"
        out_c = compiled_dir / f"{model}.mlmodelc"
        if out_c.is_dir() and newest_mtime(out_c) >= newest_mtime(pkg):
            continue
        with tempfile.TemporaryDirectory(prefix=f".compile-{model}.", dir=str(compiled_dir)) as tmp_dir:
            subprocess.run(
                ["xcrun", "coremlc", "compile", str(pkg), tmp_dir],
                check=True,
            )
            built = Path(tmp_dir) / f"{model}.mlmodelc"
            if not built.is_dir():
                raise SystemExit(f"coremlc did not produce {built}")
            if out_c.exists():
                shutil.rmtree(out_c)
            shutil.move(str(built), str(out_c))
    return compiled_dir


def bundle_assets(
    stage_dir: Path,
    resources_dir: Path,
    cache_root: Path | None = None,
    allow_fetch: bool = False,
    require: bool = False,
    lock_path: Path = LOCK_PATH,
) -> int:
    resources_dir.mkdir(parents=True, exist_ok=True)
    if os.environ.get("VIOLET_SHIELD_SKIP") == "1":
        remove_bundled_assets(resources_dir)
        print("Violet Shield bundling skipped (VIOLET_SHIELD_SKIP=1); Tier 0 rules-only fallback active.")
        return 0

    ready = stage_assets(
        stage_dir=stage_dir,
        cache_root=cache_root,
        allow_fetch=allow_fetch,
        require=require,
        lock_path=lock_path,
    )
    if not ready:
        remove_bundled_assets(resources_dir)
        return 0

    compiled_dir = compile_models(stage_dir)
    for model in MODEL_NAMES:
        sync_if_newer(compiled_dir / f"{model}.mlmodelc", resources_dir / f"{model}.mlmodelc")
    sync_if_newer(stage_dir / "ShieldTokenizer", resources_dir / "ShieldTokenizer")
    fixtures = stage_dir / "ShieldFixtures.json"
    if fixtures.is_file():
        sync_if_newer(fixtures, resources_dir / "ShieldFixtures.json")
    return 0


def verify_resources(resources_dir: Path) -> int:
    required = [
        resources_dir / "VioletShieldEmbedder.mlmodelc",
        resources_dir / "VioletShieldHead.mlmodelc",
        resources_dir / "ShieldTokenizer" / "tokenizer.json",
        resources_dir / "ShieldTokenizer" / "tokenizer_config.json",
    ]
    missing = [str(p) for p in required if not p.exists()]
    if missing:
        print("Missing bundled Violet Shield assets:", file=sys.stderr)
        for item in missing:
            print(f"  - {item}", file=sys.stderr)
        return 1
    print(f"Verified Violet Shield assets in {resources_dir}")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__)
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_stage = sub.add_parser("stage", help="Stage Shield Core ML packages and tokenizer into a build directory")
    p_stage.add_argument("stage_dir", type=Path)
    p_stage.add_argument("--cache-dir", type=Path, default=None)
    p_stage.add_argument("--fetch", action="store_true")
    p_stage.add_argument("--require", action="store_true")

    p_bundle = sub.add_parser("bundle", help="Stage, compile with coremlc, and copy Shield assets into app Resources")
    p_bundle.add_argument("stage_dir", type=Path)
    p_bundle.add_argument("resources_dir", type=Path)
    p_bundle.add_argument("--cache-dir", type=Path, default=None)
    p_bundle.add_argument("--fetch", action="store_true")
    p_bundle.add_argument("--require", action="store_true")

    p_verify = sub.add_parser("verify", help="Verify compiled Shield assets inside an app Resources directory")
    p_verify.add_argument("resources_dir", type=Path)

    args = ap.parse_args(argv)
    if args.cmd == "stage":
        ok = stage_assets(
            stage_dir=args.stage_dir,
            cache_root=args.cache_dir,
            allow_fetch=args.fetch,
            require=args.require,
        )
        return 0 if ok or not args.require else 1
    if args.cmd == "bundle":
        return bundle_assets(
            stage_dir=args.stage_dir,
            resources_dir=args.resources_dir,
            cache_root=args.cache_dir,
            allow_fetch=args.fetch,
            require=args.require,
        )
    if args.cmd == "verify":
        return verify_resources(args.resources_dir)
    return 2


if __name__ == "__main__":
    raise SystemExit(main())
