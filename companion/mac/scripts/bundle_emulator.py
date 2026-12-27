#!/usr/bin/env python3
"""Stage, relocate, bundle, and verify the self-contained VioletOS QEMU emulator
for Violet Agent for macOS (arm64, macOS 15.0+, zero Homebrew/repo dependencies).

Bundle layout inside Violet Agent.app:
  Contents/Helpers/emulator/
    qemu-system-aarch64          # arm64 Mach-O, relocated to @loader_path/lib/*
    lib/*.dylib                  # transitive runtime dylibs, relocated to @loader_path/*
  Contents/Resources/Emulator/
    manifest.json                # pinned metadata + SHA-256 digests
    image/
      qemu64.json                # VioletOS AArch64 boot plan
      qemu64.bin                 # VioletOS AArch64 kernel + supervisor + services
      initfs.cpio                # VioletOS Open Runtime initfs
      [rollback-floor]           # optional verified-boot rollback floor
    LICENSES/
      THIRD_PARTY_EMULATOR_NOTICES.txt
      <formula>/*                # upstream COPYING / LICENSE / NOTICE files

Usage:
  bundle_emulator.py stage <cache_dir> [--fetch]
  bundle_emulator.py bundle <app_bundle> --cache-dir <cache_dir> --image-dir <dir> \
      [--fetch] [--sign-identity <id>] [--hardened-runtime] [--timestamp]
  bundle_emulator.py refresh-manifest <app_bundle>
  bundle_emulator.py verify <app_bundle> [--skip-codesign]
"""
from __future__ import annotations

from collections.abc import Iterable
import argparse
import concurrent.futures
import fcntl
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tarfile
import time
import urllib.request
from pathlib import Path
from typing import Iterator

from mac_build_utils import (
    clear_xattrs,
    clone_dir,
    clone_file,
    inspect_macho,
    scan_user_paths,
    sha256_file,
)

SCRIPT_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPT_DIR.parents[2] / "tools"))
import elf_check  # noqa: E402

PREVIEW_LOADER = elf_check.ARCHES["aarch64"]["loader"].lstrip("/")
LOCKFILE_PATH = SCRIPT_DIR / "qemu_emulator.lock.json"
QEMU_ENTITLEMENTS_PATH = SCRIPT_DIR / "qemu_entitlements.plist"

ALLOWED_DYLIB_PREFIXES = (
    "/System/",
    "/usr/lib/",
    "@loader_path/",
    "@rpath/",
    "@executable_path/",
)
FORBIDDEN_LINK_PREFIXES = (
    "/opt/homebrew",
    "/usr/local",
    "@@HOMEBREW",
)
USER_PATH_RE = re.compile(rb"/Users/([A-Za-z0-9._-]+)")


def load_lockfile(path: Path = LOCKFILE_PATH) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def _download_bottle(url: str, dst: Path, expected_sha256: str) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    tmp = dst.with_suffix(dst.suffix + ".part")
    req = urllib.request.Request(url, headers={"Authorization": "Bearer QQ=="})
    with urllib.request.urlopen(req, timeout=180) as resp, tmp.open("wb") as out:
        while True:
            chunk = resp.read(1 << 20)
            if not chunk:
                break
            out.write(chunk)
    got = sha256_file(tmp)
    if got != expected_sha256:
        tmp.unlink(missing_ok=True)
        raise SystemExit(
            f"SHA-256 mismatch for {dst.name}: got {got}, expected {expected_sha256}"
        )
    tmp.replace(dst)


def _normalize_tar_path(path_str: str) -> str:
    parts: list[str] = []
    for part in path_str.split("/"):
        if part == "..":
            if parts:
                parts.pop()
        elif part and part != ".":
            parts.append(part)
    return "/".join(parts)


def _extract_member_following_symlinks(
    tf: tarfile.TarFile, members: dict[str, tarfile.TarInfo], target: str
) -> bytes:
    seen: set[str] = set()
    cur = target
    while members[cur].issym():
        if cur in seen:
            raise SystemExit(f"Symlink cycle in tar archive at {cur}")
        seen.add(cur)
        link = members[cur].linkname
        parent = str(Path(cur).parent)
        cur = _normalize_tar_path(f"{parent}/{link}")
        if cur not in members:
            raise FileNotFoundError(f"Broken symlink in tar archive: {target} -> {cur}")
    extracted = tf.extractfile(members[cur])
    if extracted is None:
        raise FileNotFoundError(f"Could not extract {cur}")
    return extracted.read()


def otool_deps(path: Path) -> list[str]:
    info = inspect_macho(path)
    if info is not None:
        return info["libs"]
    out = subprocess.check_output(["otool", "-L", str(path)], text=True).splitlines()[1:]
    return [line.strip().split(" (")[0] for line in out if line.strip()]


def otool_rpaths(path: Path) -> list[str]:
    info = inspect_macho(path)
    if info is not None:
        return info["rpaths"]
    out = subprocess.check_output(["otool", "-l", str(path)], text=True)
    rpaths: list[str] = []
    lines = out.splitlines()
    for i, line in enumerate(lines):
        if "cmd LC_RPATH" in line:
            for j in range(i + 1, min(i + 6, len(lines))):
                m = re.search(r"path\s+(.+?)\s+\(offset", lines[j])
                if m:
                    rpaths.append(m.group(1))
                    break
    return rpaths


def relocate_macho(path: Path, *, is_executable: bool) -> None:
    for rp in otool_rpaths(path):
        if not rp.startswith("@"):
            subprocess.check_call(
                ["install_name_tool", "-delete_rpath", rp, str(path)],
                stderr=subprocess.DEVNULL,
            )
    if not is_executable:
        subprocess.check_call(
            ["install_name_tool", "-id", f"@loader_path/{path.name}", str(path)],
            stderr=subprocess.DEVNULL,
        )
    for dep in otool_deps(path):
        if dep.startswith(ALLOWED_DYLIB_PREFIXES):
            continue
        base = Path(dep).name
        new_ref = f"@loader_path/lib/{base}" if is_executable else f"@loader_path/{base}"
        subprocess.check_call(
            ["install_name_tool", "-change", dep, new_ref, str(path)],
            stderr=subprocess.DEVNULL,
        )


def _write_emulator_notices(lock: dict, licenses_dir: Path) -> None:
    lines = [
        "VioletOS Bundled Emulator — Third-Party Software Notices",
        "========================================================",
        "",
        "Violet Agent bundles a self-contained build of QEMU (qemu-system-aarch64)",
        "and its runtime dynamic library dependencies for Apple Silicon (arm64).",
        "Upstream license and copyright files extracted from each component are",
        "included in subdirectories alongside this notice.",
        "",
        "GPL / LGPL Source Availability Notice:",
        "QEMU (GPL-2.0-only) and several bundled runtime libraries (including",
        "glib, gnutls, gmp, nettle, gettext, libidn2, libunistring, libusb,",
        "libssh, libtasn1, dtc, lzo, and vde) are licensed under the GNU GPL or",
        "GNU LGPL. Corresponding source code for the exact versions listed below",
        "is available from each project's upstream homepage and from Homebrew",
        "core source mirrors, and will be provided upon written request to",
        "Immortal Company for at least three years following distribution.",
        "",
        "Bundled Components:",
        "",
    ]
    for idx, (formula, info) in enumerate(sorted(lock["bottles"].items()), start=1):
        lines.append(f"{idx}. {formula} ({info['version']})")
        lines.append(f"   - License: {info['license']}")
        if info.get("homepage"):
            lines.append(f"   - Homepage: {info['homepage']}")
        if info.get("dylibs"):
            lines.append(f"   - Bundled dylibs: {', '.join(info['dylibs'])}")
        if info.get("license_members"):
            rel_names = [Path(m).name for m in info["license_members"]]
            lines.append(f"   - License files: {formula}/" + f", {formula}/".join(rel_names))
        lines.append("")
    (licenses_dir / "THIRD_PARTY_EMULATOR_NOTICES.txt").write_text(
        "\n".join(lines), encoding="utf-8"
    )


def _codesign_with_retry(cmd: list[str], *, retries: int = 4) -> None:
    delay = 0.25
    for attempt in range(retries):
        proc = subprocess.run(cmd, capture_output=True, text=True)
        if proc.returncode == 0:
            return
        err = (proc.stderr or proc.stdout or "").lower()
        transient = "--timestamp" in cmd and any(
            tok in err for tok in ("timestamp", "timed out", "connection", "503", "429", "temporarily unavailable")
        )
        if not transient or attempt + 1 == retries:
            raise subprocess.CalledProcessError(proc.returncode, cmd, output=proc.stdout, stderr=proc.stderr)
        time.sleep(delay)
        delay *= 2


def _ensure_bottle(formula: str, info: dict, bottles_dir: Path, fetch: bool) -> tuple[str, Path]:
    ver = info["version"]
    tag = info["bottle_tag"]
    expected = info["sha256"]
    dst = bottles_dir / f"{formula}-{ver}.{tag}.bottle.tar.gz"
    if not dst.is_file():
        if not fetch:
            raise SystemExit(
                f"Missing cached bottle {dst}. Re-run with --fetch to download pinned bottles."
            )
        print(f"[emulator] Fetching {formula} {ver} ({tag})...")
        _download_bottle(info["url"], dst, expected)
    else:
        got = sha256_file(dst)
        if got != expected:
            if not fetch:
                raise SystemExit(
                    f"Cached bottle {dst.name} SHA-256 mismatch ({got} != {expected})"
                )
            print(f"[emulator] Re-fetching {formula} {ver} (cache checksum mismatch)...")
            _download_bottle(info["url"], dst, expected)
    return formula, dst


def stage_qemu(cache_dir: Path, *, fetch: bool, lockfile: Path = LOCKFILE_PATH) -> Path:
    cache_dir = cache_dir.resolve()
    cache_dir.mkdir(parents=True, exist_ok=True)
    lock = load_lockfile(lockfile)
    lock_sha = sha256_file(lockfile)
    ent_sha = sha256_file(QEMU_ENTITLEMENTS_PATH)
    staged_dir = cache_dir / "staged"
    stage_info_path = staged_dir / "stage-info.json"

    with (cache_dir / ".stage.lock").open("a+") as stage_lock:
        fcntl.flock(stage_lock, fcntl.LOCK_EX)
        if stage_info_path.is_file():
            try:
                info = json.loads(stage_info_path.read_text(encoding="utf-8"))
                if (
                    info.get("stage_schema") == 2
                    and info.get("lockfile_sha256") == lock_sha
                    and info.get("entitlements_sha256") == ent_sha
                    and (staged_dir / "bin" / "qemu-system-aarch64").is_file()
                    and (staged_dir / "bin" / "lib").is_symlink()
                    and (staged_dir / "LICENSES" / "THIRD_PARTY_EMULATOR_NOTICES.txt").is_file()
                ):
                    return staged_dir
            except Exception:
                pass

        bottles_dir = cache_dir / "bottles"
        bottles_dir.mkdir(parents=True, exist_ok=True)

        # 1. Ensure all pinned bottles exist and match SHA-256 (in parallel)
        items = sorted(lock["bottles"].items())
        bottle_paths: dict[str, Path] = {}
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            for formula, dst in pool.map(lambda kv: _ensure_bottle(kv[0], kv[1], bottles_dir, fetch), items):
                bottle_paths[formula] = dst

        # 2. Extract qemu-system-aarch64, dylibs, and license texts into clean staging dir
        tmp_staged = cache_dir / "staged.tmp"
        if tmp_staged.exists():
            shutil.rmtree(tmp_staged)
        bin_dir = tmp_staged / "bin"
        lib_dir = tmp_staged / "lib"
        licenses_dir = tmp_staged / "LICENSES"
        bin_dir.mkdir(parents=True)
        lib_dir.mkdir(parents=True)
        licenses_dir.mkdir(parents=True)

        # Extract qemu-system-aarch64
        qemu_bottle = bottle_paths[lock["qemu_formula"]]
        qemu_member = lock["qemu_binary_member"]
        qemu_out = bin_dir / "qemu-system-aarch64"
        with tarfile.open(qemu_bottle) as tf:
            members = {m.name: m for m in tf.getmembers()}
            if qemu_member not in members:
                raise SystemExit(f"Expected {qemu_member} in {qemu_bottle}")
            qemu_out.write_bytes(_extract_member_following_symlinks(tf, members, qemu_member))
            qemu_out.chmod(0o755)

        # Extract dylibs and license files from every bottle
        for formula, info in items:
            bpath = bottle_paths[formula]
            with tarfile.open(bpath) as tf:
                members = {m.name: m for m in tf.getmembers()}
                for libname in info.get("dylibs", []):
                    target = next((n for n in members if n.endswith(f"/lib/{libname}")), None)
                    if target is None:
                        raise SystemExit(f"Expected lib/{libname} in {bpath}")
                    out_lib = lib_dir / libname
                    out_lib.write_bytes(_extract_member_following_symlinks(tf, members, target))
                    out_lib.chmod(0o755)
                for lic_member in info.get("license_members", []):
                    if lic_member not in members:
                        continue
                    out_lic = licenses_dir / formula / Path(lic_member).name
                    out_lic.parent.mkdir(parents=True, exist_ok=True)
                    data = _extract_member_following_symlinks(tf, members, lic_member)
                    out_lic.write_bytes(data)
                    out_lic.chmod(0o644)

        _write_emulator_notices(lock, licenses_dir)

        # 3. Relocate all Mach-O binaries in parallel + create bin/lib -> ../lib symlink
        dylibs = sorted(lib_dir.glob("*.dylib"))
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            futs = [pool.submit(relocate_macho, d, is_executable=False) for d in dylibs]
            futs.append(pool.submit(relocate_macho, qemu_out, is_executable=True))
            for fut in futs:
                fut.result()

        bin_lib_link = bin_dir / "lib"
        if bin_lib_link.exists() or bin_lib_link.is_symlink():
            bin_lib_link.unlink()
        bin_lib_link.symlink_to("../lib")

        # 4. Verify relocation in-process before signing & promoting staged dir
        machos = [qemu_out, *dylibs]
        for macho in machos:
            minfo = inspect_macho(macho)
            if minfo is None:
                raise SystemExit(f"Expected Mach-O at {macho}")
            bad = [d for d in minfo["libs"] if not d.startswith(ALLOWED_DYLIB_PREFIXES)]
            if bad:
                raise SystemExit(f"Relocation failed for {macho.name}: remaining bad deps {bad}")
            bad_rpaths = [rp for rp in minfo["rpaths"] if not rp.startswith("@")]
            if bad_rpaths:
                raise SystemExit(f"Relocation failed for {macho.name}: remaining rpaths {bad_rpaths}")

        # 5. Clear xattrs & ad-hoc sign staged dylibs and qemu-system-aarch64 so staged binary is runnable directly
        clear_xattrs(tmp_staged)
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            list(pool.map(lambda d: _codesign_with_retry(["codesign", "--force", "--sign", "-", str(d)]), dylibs))
        _codesign_with_retry([
            "codesign", "--force", "--sign", "-", "--entitlements", str(QEMU_ENTITLEMENTS_PATH), str(qemu_out)
        ])

        clean_env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": "/tmp"}
        ver_chk = subprocess.run([str(qemu_out), "--version"], env=clean_env, capture_output=True, text=True, timeout=15)
        if ver_chk.returncode != 0:
            raise SystemExit(f"Staged qemu-system-aarch64 --version failed (rc={ver_chk.returncode}): {ver_chk.stderr.strip()}")

        (tmp_staged / "stage-info.json").write_text(
            json.dumps(
                {
                    "stage_schema": 2,
                    "lockfile_sha256": lock_sha,
                    "entitlements_sha256": ent_sha,
                    "qemu_version": lock["qemu_version"],
                    "dylib_count": len(dylibs),
                },
                indent=2,
            )
            + "\n",
            encoding="utf-8",
        )

        if staged_dir.exists():
            shutil.rmtree(staged_dir)
        tmp_staged.replace(staged_dir)
        print(
            f"[emulator] Staged QEMU {lock['qemu_version']} + "
            f"{len(list((staged_dir / 'lib').glob('*.dylib')))} dylibs at {staged_dir}"
        )
        return staged_dir


def sign_emulator_binaries(
    app_bundle: Path,
    *,
    identity: str,
    hardened_runtime: bool,
    timestamp: bool,
    entitlements: Path = QEMU_ENTITLEMENTS_PATH,
    max_workers: int = 6,
) -> None:
    helpers_dir = app_bundle / "Contents" / "Helpers" / "emulator"
    qemu_bin = helpers_dir / "qemu-system-aarch64"
    lib_dir = helpers_dir / "lib"
    if not qemu_bin.is_file():
        raise SystemExit(f"Bundled QEMU binary not found at {qemu_bin}")

    base_cmd = ["codesign", "--force", "--sign", identity]
    if hardened_runtime and identity != "-":
        base_cmd += ["--options", "runtime"]
    if timestamp and identity != "-":
        base_cmd += ["--timestamp"]

    dylibs = sorted(lib_dir.glob("*.dylib"))
    workers = 1 if identity == "-" and len(dylibs) <= 2 else max(1, min(max_workers, len(dylibs)))
    with concurrent.futures.ThreadPoolExecutor(max_workers=workers) as pool:
        list(pool.map(lambda d: _codesign_with_retry([*base_cmd, str(d)]), dylibs))
    _codesign_with_retry([*base_cmd, "--entitlements", str(entitlements), str(qemu_bin)])


def _git_short_rev(repo_dir: Path) -> str:
    r = subprocess.run(
        ["git", "-C", str(repo_dir), "rev-parse", "--short", "HEAD"],
        capture_output=True,
        text=True,
    )
    return r.stdout.strip() if r.returncode == 0 else "unknown"


def parse_required_builtins(raw: str | Iterable[str] | None) -> list[str]:
    if raw is None:
        return []
    if isinstance(raw, str):
        tokens = re.split(r"[\s,]+", raw.strip())
    else:
        tokens = [str(item).strip() for item in raw]
    out: list[str] = []
    seen: set[str] = set()
    for tok in tokens:
        if not tok:
            continue
        name = tok[5:] if tok.startswith("apps/") else tok
        if not name or name.startswith(".") or "/" in name:
            continue
        if name not in seen:
            seen.add(name)
            out.append(name)
    return sorted(out)


def _initfs_entries(initfs_path: Path) -> Iterator[tuple[str, int, memoryview]]:
    """Read newc records without copying the bodies of unrelated files."""
    if not initfs_path.is_file():
        return
    data = initfs_path.read_bytes()
    off = 0
    total = len(data)
    while off + 110 <= total:
        magic = data[off : off + 6]
        if magic not in (b"070701", b"070702"):
            break
        try:
            mode = int(data[off + 14 : off + 22], 16)
            filesize = int(data[off + 54 : off + 62], 16)
            namesize = int(data[off + 94 : off + 102], 16)
        except ValueError:
            break
        name_start = off + 110
        name_end = name_start + namesize
        if namesize < 1 or filesize < 0 or name_end > total or data[name_end - 1] != 0:
            break
        raw_name = data[name_start:name_end].rstrip(b"\x00").decode("utf-8", errors="replace")
        if raw_name == "TRAILER!!!":
            break
        data_start = (name_end + 3) & ~3
        data_end = data_start + filesize
        if data_end > total:
            break
        yield raw_name, mode, memoryview(data)[data_start:data_end]
        off = (data_end + 3) & ~3


def list_initfs_builtin_apps(initfs_path: Path) -> list[str]:
    """Return sorted built-in app names directly under apps/<name>."""
    apps: set[str] = set()
    for name, mode, _ in _initfs_entries(initfs_path):
        clean = name.lstrip("./")
        if mode & 0o170000 == 0o100000 and clean.startswith("apps/"):
            tail = clean[5:]
            if tail and "/" not in tail and not tail.startswith("."):
                apps.add(tail)
    return sorted(apps)


def preview_loader_problem(initfs_path: Path) -> str | None:
    """Reused images can predate the Mac target's loader, even with all built-ins present."""
    matches = [(mode, body) for name, mode, body in _initfs_entries(initfs_path) if name == PREVIEW_LOADER]
    message = f"Preview requires one executable AArch64 /{PREVIEW_LOADER} in {initfs_path}. Run 'make mac-emulator-image'."
    if len(matches) != 1:
        return message
    mode, body = matches[0]
    if mode & 0o170000 != 0o100000 or not mode & 0o111:
        return message
    info = elf_check.inspect(bytes(body), arch="aarch64")
    if not info or not info["pie"] or info["interp"] is not None:
        return message
    # Check the entry point is backed by executable file bytes, including on a
    # truncated cache hit. inspect() validates the program header table itself.
    entry, phoff = struct.unpack_from("<QQ", body, 24)
    stride, count = struct.unpack_from("<HH", body, 54)
    executable = False
    for i in range(count):
        kind, flags, offset, va, _, size, mem = struct.unpack_from("<IIQQQQQ", body, phoff + i * stride)
        if kind == 1:  # PT_LOAD
            if size > mem or offset + size > len(body):
                return message
            executable |= bool(flags & 1) and va <= entry < va + size
    if not executable or elf_check.problems(info, loader=True):
        return message
    return None


def check_builtin_parity(initfs_path: Path, required_builtins: str | Iterable[str] | None) -> list[str]:
    required = parse_required_builtins(required_builtins)
    if not required:
        return []
    present = set(list_initfs_builtin_apps(initfs_path))
    return [name for name in required if name not in present]


def _compute_manifest(
    app_bundle: Path,
    *,
    qemu_version: str,
    image_version: str,
) -> dict:
    emu_res = app_bundle / "Contents" / "Resources" / "Emulator"
    emu_helpers = app_bundle / "Contents" / "Helpers" / "emulator"
    qemu_bin = emu_helpers / "qemu-system-aarch64"
    plan_path = emu_res / "image" / "qemu64.json"
    plan = json.loads(plan_path.read_text(encoding="utf-8"))
    image_filename = plan["image"]
    image_path = emu_res / "image" / image_filename
    initfs_path = emu_res / "image" / "initfs.cpio"
    rollback_path = emu_res / "image" / "rollback-floor"

    digests = {
        "qemuBinary": sha256_file(qemu_bin),
        "imagePlan": sha256_file(plan_path),
        "image": sha256_file(image_path),
        "initfs": sha256_file(initfs_path),
    }
    if rollback_path.is_file():
        digests["rollbackFloor"] = sha256_file(rollback_path)

    return {
        "schemaVersion": 1,
        "arch": "aarch64",
        "hostArch": "arm64",
        "board": plan.get("board", "qemu64"),
        "qemuVersion": qemu_version,
        "imageVersion": image_version,
        "qemuBinary": "../../Helpers/emulator/qemu-system-aarch64",
        "imageDir": "image",
        "imagePlan": "image/qemu64.json",
        "initfs": "image/initfs.cpio",
        "builtinApps": list_initfs_builtin_apps(initfs_path),
        "machine": "virt,gic-version=3",
        "cpu": "cortex-a53",
        "cores": int(plan.get("cores", 4)),
        "memory": "1G",
        "licensesDir": "LICENSES",
        "sha256": digests,
    }


def refresh_manifest(app_bundle: Path) -> Path:
    app_bundle = app_bundle.resolve()
    manifest_path = app_bundle / "Contents" / "Resources" / "Emulator" / "manifest.json"
    if not manifest_path.is_file():
        raise SystemExit(f"Emulator manifest not found at {manifest_path}")
    existing = json.loads(manifest_path.read_text(encoding="utf-8"))
    updated = _compute_manifest(
        app_bundle,
        qemu_version=existing.get("qemuVersion", "unknown"),
        image_version=existing.get("imageVersion", "unknown"),
    )
    manifest_path.write_text(json.dumps(updated, indent=2) + "\n", encoding="utf-8")
    return manifest_path


def bundle_emulator(
    app_bundle: Path,
    *,
    cache_dir: Path,
    image_dir: Path,
    fetch: bool,
    sign_identity: str | None,
    hardened_runtime: bool,
    timestamp: bool,
    lockfile: Path = LOCKFILE_PATH,
    required_builtins: str | Iterable[str] | None = None,
) -> Path:
    app_bundle = app_bundle.resolve()
    image_dir = image_dir.resolve()
    if not (app_bundle / "Contents").is_dir():
        raise SystemExit(f"Invalid .app bundle: {app_bundle}")

    plan_src = image_dir / "qemu64.json"
    initfs_src = image_dir / "initfs.cpio"
    if not plan_src.is_file():
        raise SystemExit(f"Missing VioletOS emulator boot plan: {plan_src}")
    plan = json.loads(plan_src.read_text(encoding="utf-8"))
    image_filename = plan.get("image", "qemu64.bin")
    image_src = image_dir / image_filename
    if not image_src.is_file():
        raise SystemExit(f"Missing VioletOS emulator image: {image_src}")
    if not initfs_src.is_file():
        raise SystemExit(f"Missing VioletOS emulator initfs: {initfs_src}")
    effective_required = (
        required_builtins
        if required_builtins is not None
        else os.environ.get("VIOLET_PREVIEW_REQUIRED_BUILTINS")
    )
    missing_builtins = check_builtin_parity(initfs_src, effective_required)
    if missing_builtins:
        raise SystemExit(
            f"Preview initfs {initfs_src} is missing required phone built-in app(s): "
            f"{', '.join(missing_builtins)}"
        )

    if problem := preview_loader_problem(initfs_src):
        raise SystemExit(problem)
    staged_dir = stage_qemu(cache_dir, fetch=fetch, lockfile=lockfile)
    lock = load_lockfile(lockfile)

    helpers_dir = app_bundle / "Contents" / "Helpers" / "emulator"
    res_dir = app_bundle / "Contents" / "Resources" / "Emulator"
    for d in (helpers_dir, res_dir):
        if d.exists():
            shutil.rmtree(d)

    # 1. Clone Mach-O binaries into Contents/Helpers/emulator/
    (helpers_dir / "lib").mkdir(parents=True)
    clone_file(
        staged_dir / "bin" / "qemu-system-aarch64",
        helpers_dir / "qemu-system-aarch64",
        mode=0o755,
    )
    for dylib in sorted((staged_dir / "lib").glob("*.dylib")):
        dst = helpers_dir / "lib" / dylib.name
        clone_file(dylib, dst, mode=0o755)

    # 2. Clone read-only VioletOS image files into Contents/Resources/Emulator/image/
    img_out = res_dir / "image"
    img_out.mkdir(parents=True)
    for src in (plan_src, image_src, initfs_src):
        dst = img_out / src.name
        clone_file(src, dst, mode=0o644)
    rollback_src = image_dir / "rollback-floor"
    if rollback_src.is_file():
        dst = img_out / "rollback-floor"
        clone_file(rollback_src, dst, mode=0o644)

    # 3. Clone licenses into Contents/Resources/Emulator/LICENSES/
    clone_dir(staged_dir / "LICENSES", res_dir / "LICENSES")
    clear_xattrs(helpers_dir)
    clear_xattrs(res_dir)

    # 4. Sign before hashing manifest so sha256.qemuBinary matches final binary.
    # Staged binaries already carry clean ad-hoc signatures + entitlements, so skip redundant '-' re-sign.
    if sign_identity and sign_identity != "-":
        sign_emulator_binaries(
            app_bundle,
            identity=sign_identity,
            hardened_runtime=hardened_runtime,
            timestamp=timestamp,
        )

    # 5. Write manifest.json
    repo_root = SCRIPT_DIR.parents[2]
    image_rev = _git_short_rev(image_dir)
    if image_rev == "unknown":
        image_rev = _git_short_rev(repo_root)
    image_ver = f"v{plan.get('verified', {}).get('version', 1)}-{image_rev}"
    manifest = _compute_manifest(
        app_bundle,
        qemu_version=lock["qemu_version"],
        image_version=image_ver,
    )
    manifest_path = res_dir / "manifest.json"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    manifest_path.chmod(0o644)
    print(f"[emulator] Bundled VioletOS emulator ({image_ver}, QEMU {lock['qemu_version']}) into {app_bundle}")
    return manifest_path


def verify_bundled_emulator(
    app_bundle: Path,
    *,
    skip_codesign: bool = False,
    required_builtins: str | Iterable[str] | None = None,
) -> dict:
    app_bundle = app_bundle.resolve()
    problems: list[str] = []
    res_dir = app_bundle / "Contents" / "Resources" / "Emulator"
    helpers_dir = app_bundle / "Contents" / "Helpers" / "emulator"
    manifest_path = res_dir / "manifest.json"

    if not manifest_path.is_file():
        return {"passed": False, "problems": [f"Missing manifest: {manifest_path}"]}

    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    if manifest.get("schemaVersion") != 1:
        problems.append(f"Unexpected schemaVersion: {manifest.get('schemaVersion')}")
    if manifest.get("arch") != "aarch64":
        problems.append(f"Unexpected arch: {manifest.get('arch')}")

    qemu_bin = (res_dir / manifest["qemuBinary"]).resolve()
    try:
        qemu_bin.relative_to(helpers_dir.resolve())
    except ValueError:
        problems.append(f"qemuBinary resolves outside Contents/Helpers/emulator/: {qemu_bin}")

    if not qemu_bin.is_file():
        problems.append(f"Missing qemuBinary: {qemu_bin}")

    plan_path = res_dir / manifest["imagePlan"]
    initfs_path = res_dir / manifest["initfs"]
    if not plan_path.is_file():
        problems.append(f"Missing imagePlan: {plan_path}")
        image_path = None
    else:
        plan = json.loads(plan_path.read_text(encoding="utf-8"))
        image_path = res_dir / manifest["imageDir"] / plan["image"]
        if not image_path.is_file():
            problems.append(f"Missing image binary: {image_path}")
    if not initfs_path.is_file():
        problems.append(f"Missing initfs: {initfs_path}")
    else:
        if problem := preview_loader_problem(initfs_path):
            problems.append(problem)
        actual_builtins = list_initfs_builtin_apps(initfs_path)
        manifest_builtins = manifest.get("builtinApps")
        if manifest_builtins is not None and sorted(manifest_builtins) != actual_builtins:
            problems.append(
                f"manifest.json builtinApps mismatch vs initfs.cpio "
                f"(manifest={sorted(manifest_builtins)}, initfs={actual_builtins})"
            )
        effective_required = (
            required_builtins
            if required_builtins is not None
            else os.environ.get("VIOLET_PREVIEW_REQUIRED_BUILTINS")
        )
        missing_builtins = check_builtin_parity(initfs_path, effective_required)
        if missing_builtins:
            problems.append(
                f"Bundled Preview initfs is missing required phone built-in app(s): {', '.join(missing_builtins)}"
            )

    # Verify SHA-256 digests (in parallel)
    sha_map = manifest.get("sha256", {})
    digest_targets = {
        "qemuBinary": qemu_bin,
        "imagePlan": plan_path,
        "image": image_path,
        "initfs": initfs_path,
    }
    digest_items = [(k, t) for k, t in digest_targets.items() if t is not None and t.is_file()]
    with concurrent.futures.ThreadPoolExecutor(max_workers=4) as pool:
        actual_digests = dict(zip([k for k, _ in digest_items], pool.map(sha256_file, [t for _, t in digest_items])))
    for key, _target in digest_items:
        expected = sha_map.get(key)
        actual = actual_digests[key]
        if not expected:
            problems.append(f"Missing sha256.{key} in manifest.json")
        elif actual != expected:
            problems.append(f"SHA-256 mismatch for {key}: got {actual}, expected {expected}")

    # Verify Mach-O linkage, architecture, minos, and zero external paths (in-process Mach-O + parallel codesign)
    machos = [qemu_bin, *sorted((helpers_dir / "lib").glob("*.dylib"))] if qemu_bin.is_file() else []

    def _check_macho(macho: Path) -> list[str]:
        local_probs: list[str] = []
        rel = macho.relative_to(app_bundle).as_posix()
        minfo = inspect_macho(macho)
        if minfo is None:
            archs = subprocess.check_output(["lipo", "-archs", str(macho)], text=True).split()
            deps = otool_deps(macho)
            rpaths = otool_rpaths(macho)
        else:
            archs = minfo["archs"]
            deps = minfo["libs"]
            rpaths = minfo["rpaths"]
        if "arm64" not in archs:
            local_probs.append(f"Mach-O missing arm64 slice ({archs}): {rel}")
        bad_deps = [d for d in deps if not d.startswith(ALLOWED_DYLIB_PREFIXES)]
        if bad_deps:
            local_probs.append(f"External dylib deps in {rel}: {bad_deps}")
        bad_rpaths = [rp for rp in rpaths if not rp.startswith("@")]
        if bad_rpaths:
            local_probs.append(f"Non-relative LC_RPATH in {rel}: {bad_rpaths}")
        users = scan_user_paths(macho, USER_PATH_RE)
        if users:
            local_probs.append(f"Developer path /Users/{users[0]} found in {rel}")
        if not skip_codesign:
            v = subprocess.run(
                ["codesign", "--verify", "--strict", str(macho)],
                capture_output=True,
                text=True,
            )
            if v.returncode != 0:
                local_probs.append(f"codesign --verify failed on {rel}: {v.stderr.strip()}")
        return local_probs

    if machos:
        with concurrent.futures.ThreadPoolExecutor(max_workers=8) as pool:
            for mprobs in pool.map(_check_macho, machos):
                problems.extend(mprobs)

    # Verify licenses
    lic_dir = res_dir / manifest.get("licensesDir", "LICENSES")
    for required in (
        lic_dir / "THIRD_PARTY_EMULATOR_NOTICES.txt",
        lic_dir / "qemu" / "COPYING",
        lic_dir / "qemu" / "LICENSE",
    ):
        if not required.is_file():
            problems.append(f"Missing required license file: {required.relative_to(app_bundle)}")

    # Clean-host smoke run of qemu-system-aarch64 --version (stripped PATH, no DYLD_*)
    version_out = ""
    if qemu_bin.is_file():
        clean_env = {"PATH": "/usr/bin:/bin:/usr/sbin:/sbin", "HOME": "/tmp"}
        r = subprocess.run(
            [str(qemu_bin), "--version"],
            env=clean_env,
            capture_output=True,
            text=True,
            timeout=15,
        )
        if r.returncode != 0:
            problems.append(f"Clean-host qemu --version failed (rc={r.returncode}): {r.stderr.strip()}")
        else:
            version_out = r.stdout.strip().splitlines()[0] if r.stdout.strip() else ""

    return {
        "passed": len(problems) == 0,
        "qemu_version_output": version_out,
        "macho_count": len(machos),
        "problems": problems,
    }


def main(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(description="Stage, bundle, and verify the VioletOS emulator.")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_stage = sub.add_parser("stage", help="Download, extract, and relocate pinned QEMU bottles")
    p_stage.add_argument("cache_dir", type=Path)
    p_stage.add_argument("--fetch", action="store_true")

    p_bundle = sub.add_parser("bundle", help="Bundle QEMU + VioletOS image into Violet Agent.app")
    p_bundle.add_argument("app_bundle", type=Path)
    p_bundle.add_argument("--cache-dir", type=Path, required=True)
    p_bundle.add_argument("--image-dir", type=Path, required=True)
    p_bundle.add_argument("--fetch", action="store_true")
    p_bundle.add_argument("--sign-identity", default=None)
    p_bundle.add_argument("--hardened-runtime", action="store_true")
    p_bundle.add_argument("--timestamp", action="store_true")
    p_bundle.add_argument("--require-builtins", default=None, help="Comma-separated built-in app names required in initfs.cpio")

    p_refresh = sub.add_parser(
        "refresh-manifest",
        help="Recompute manifest.json SHA-256 digests (e.g. after re-signing qemu-system-aarch64)",
    )
    p_refresh.add_argument("app_bundle", type=Path)

    p_verify = sub.add_parser("verify", help="Verify bundled emulator inside Violet Agent.app")
    p_verify.add_argument("app_bundle", type=Path)
    p_verify.add_argument("--skip-codesign", action="store_true")
    p_verify.add_argument("--require-builtins", default=None, help="Comma-separated built-in app names required in initfs.cpio")

    p_parity = sub.add_parser("check-parity", help="Check initfs.cpio built-in app parity against required built-ins")
    p_parity.add_argument("--initfs", type=Path, required=True)
    p_parity.add_argument("--require-builtins", required=True, help="Comma-separated built-in app names required in initfs.cpio")

    args = ap.parse_args(argv)
    if args.cmd == "stage":
        stage_qemu(args.cache_dir, fetch=args.fetch)
        return 0
    if args.cmd == "bundle":
        bundle_emulator(
            args.app_bundle,
            cache_dir=args.cache_dir,
            image_dir=args.image_dir,
            fetch=args.fetch,
            sign_identity=args.sign_identity,
            hardened_runtime=args.hardened_runtime,
            timestamp=args.timestamp,
            required_builtins=args.require_builtins,
        )
        return 0
    if args.cmd == "refresh-manifest":
        refresh_manifest(args.app_bundle)
        return 0
    if args.cmd == "verify":
        report = verify_bundled_emulator(
            args.app_bundle,
            skip_codesign=args.skip_codesign,
            required_builtins=args.require_builtins,
        )
        print(json.dumps(report, indent=2))
        return 0 if report["passed"] else 1
    if args.cmd == "check-parity":
        present = list_initfs_builtin_apps(args.initfs)
        missing = check_builtin_parity(args.initfs, args.require_builtins)
        print(json.dumps({"passed": len(missing) == 0, "present": present, "missing": missing}, indent=2))
        return 0 if not missing else 1
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
