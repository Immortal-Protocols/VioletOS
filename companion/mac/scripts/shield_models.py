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
import concurrent.futures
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

from mac_build_utils import (
    clear_xattrs,
    clone_dir,
    clone_file,
    sha256_file,
    sha256_tree_manifest,
)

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


def has_required_staged_assets(root: Path) -> bool:
    return all((root / rel).is_file() for rel in REQUIRED_STAGED_FILES)


def copy_clean(src: Path, dst: Path) -> None:
    if src.is_dir():
        clone_dir(src, dst)
        ds = dst / ".DS_Store"
        if ds.exists():
            ds.unlink()
    else:
        clone_file(src, dst)


def _coremlc_env_key() -> str:
    parts = []
    for cmd in (["xcrun", "coremlc", "version"], ["xcrun", "--show-sdk-version"]):
        r = subprocess.run(cmd, capture_output=True, text=True)
        parts.append(r.stdout.strip() if r.returncode == 0 else "unknown")
    return "|".join(parts)


def _staged_assets_key(stage_dir: Path, lock_path: Path = LOCK_PATH) -> str:
    h = hashlib.sha256()
    if lock_path.is_file():
        h.update(sha256_file(lock_path).encode("utf-8"))
    for rel in REQUIRED_STAGED_FILES:
        p = stage_dir / rel
        h.update(f"\n{rel}:{sha256_file(p) if p.is_file() else 'missing'}".encode("utf-8"))
    fixtures = stage_dir / "ShieldFixtures.json"
    if fixtures.is_file():
        h.update(f"\nShieldFixtures.json:{sha256_file(fixtures)}".encode("utf-8"))
    return h.hexdigest()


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
            copy_clean(src, dst_root / name)
    fixtures = src_root / "ShieldFixtures.json"
    if fixtures.is_file():
        copy_clean(fixtures, dst_root / "ShieldFixtures.json")
    clear_xattrs(dst_root)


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
    lock = load_lock(lock_path)
    repo = lock["repo"]
    revision = lock["revision"]
    url_template = lock["url_template"]
    lock_sha = sha256_file(lock_path) if lock_path.is_file() else ""
    stamp_path = stage_dir / ".stage-lock-stamp.json"

    override = os.environ.get("VIOLET_SHIELD_ASSETS", "").strip()
    if override:
        override_dir = Path(override)
        if has_required_staged_assets(override_dir):
            override_key = _staged_assets_key(override_dir, lock_path)
            if not (has_required_staged_assets(stage_dir) and _staged_assets_key(stage_dir, lock_path) == override_key):
                copy_staged_tree(override_dir, stage_dir)
                stamp_path.unlink(missing_ok=True)
            return True
        msg = f"VIOLET_SHIELD_ASSETS={override_dir} is missing required Shield Core ML files"
        if require:
            raise SystemExit(msg)
        print(f"warning: {msg}; continuing with Tier 0 rules-only fallback.", file=sys.stderr)
        return False

    if has_required_staged_assets(stage_dir):
        # Preserve locally trained assets (`make shield-train`) that were not staged from lockfile cache;
        # otherwise re-verify staged assets against the lockfile revision, lock SHA-256, and file SHAs.
        if not stamp_path.is_file():
            return True
        try:
            prev = json.loads(stamp_path.read_text(encoding="utf-8"))
        except ValueError:
            prev = {}
        if (
            prev.get("revision") == revision
            and prev.get("lock_sha256") == lock_sha
            and prev.get("stage_key") == _staged_assets_key(stage_dir, lock_path)
        ):
            return True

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
    if not has_required_staged_assets(stage_dir):
        return False
    stamp_path.write_text(
        json.dumps(
            {
                "revision": revision,
                "lock_sha256": lock_sha,
                "stage_key": _staged_assets_key(stage_dir, lock_path),
            },
            indent=2,
        )
        + "\n",
        encoding="utf-8",
    )
    return True


def compile_models(stage_dir: Path, lock_path: Path = LOCK_PATH) -> tuple[Path, str]:
    compiled_dir = stage_dir / "compiled"
    compiled_dir.mkdir(parents=True, exist_ok=True)
    stamp_path = compiled_dir / ".compile-stamp.json"
    env_key = _coremlc_env_key()
    pkg_keys = {m: sha256_tree_manifest(stage_dir / f"{m}.mlpackage") for m in MODEL_NAMES}
    full_key = hashlib.sha256(
        json.dumps({"env": env_key, "pkgs": pkg_keys}, sort_keys=True).encode("utf-8")
    ).hexdigest()

    if stamp_path.is_file():
        try:
            stamp = json.loads(stamp_path.read_text(encoding="utf-8"))
            if (
                stamp.get("compile_key") == full_key
                and all((compiled_dir / f"{m}.mlmodelc").is_dir() for m in MODEL_NAMES)
            ):
                return compiled_dir, full_key
        except ValueError:
            pass

    def _compile_one(model: str) -> None:
        pkg = stage_dir / f"{model}.mlpackage"
        out_c = compiled_dir / f"{model}.mlmodelc"
        with tempfile.TemporaryDirectory(prefix=f".compile-{model}.", dir=str(compiled_dir)) as tmp_dir:
            subprocess.run(["xcrun", "coremlc", "compile", str(pkg), tmp_dir], check=True)
            built = Path(tmp_dir) / f"{model}.mlmodelc"
            if not built.is_dir():
                raise SystemExit(f"coremlc did not produce {built}")
            if out_c.exists():
                shutil.rmtree(out_c)
            shutil.move(str(built), str(out_c))
        clear_xattrs(out_c)

    with concurrent.futures.ThreadPoolExecutor(max_workers=len(MODEL_NAMES)) as pool:
        list(pool.map(_compile_one, MODEL_NAMES))

    stamp_path.write_text(
        json.dumps({"compile_key": full_key, "env": env_key, "pkgs": pkg_keys}, indent=2) + "\n",
        encoding="utf-8",
    )
    return compiled_dir, full_key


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

    compiled_dir, compile_key = compile_models(stage_dir, lock_path=lock_path)
    tok_key = sha256_tree_manifest(stage_dir / "ShieldTokenizer")
    fixtures = stage_dir / "ShieldFixtures.json"
    fix_key = sha256_file(fixtures) if fixtures.is_file() else ""
    bundle_key = hashlib.sha256(f"{compile_key}|{tok_key}|{fix_key}".encode("utf-8")).hexdigest()

    stamps_file = compiled_dir / ".bundle-stamps.json"
    res_key = str(resources_dir.resolve())
    stamps: dict[str, dict] = {}
    if stamps_file.is_file():
        try:
            stamps = json.loads(stamps_file.read_text(encoding="utf-8"))
        except ValueError:
            stamps = {}

    head_dst = resources_dir / "VioletShieldHead.mlmodelc"
    required_present = all(
        (resources_dir / item).exists()
        for item in ("VioletShieldEmbedder.mlmodelc", "VioletShieldHead.mlmodelc", "ShieldTokenizer")
    ) and (not fixtures.is_file() or (resources_dir / "ShieldFixtures.json").is_file())
    prev = stamps.get(res_key, {})
    if (
        required_present
        and prev.get("bundle_key") == bundle_key
        and prev.get("head_manifest") == sha256_tree_manifest(head_dst)
    ):
        return 0

    for model in MODEL_NAMES:
        copy_clean(compiled_dir / f"{model}.mlmodelc", resources_dir / f"{model}.mlmodelc")
    copy_clean(stage_dir / "ShieldTokenizer", resources_dir / "ShieldTokenizer")
    if fixtures.is_file():
        copy_clean(fixtures, resources_dir / "ShieldFixtures.json")
    clear_xattrs(resources_dir)
    stamps[res_key] = {
        "bundle_key": bundle_key,
        "head_manifest": sha256_tree_manifest(head_dst),
    }
    stamps_file.write_text(json.dumps(stamps, indent=2) + "\n", encoding="utf-8")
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
