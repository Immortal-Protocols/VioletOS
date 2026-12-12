#!/usr/bin/env python3
"""Stage, pack, extract, bundle, and verify VioletOS's hermetic arm64 toolchain.

Subcommands:
    stage [dest]                 Build standalone hermetic toolchain tree
    pack <src_dir> <archive>     Create .tar.xz or .tar.zst archive (+ .sha256)
    extract <archive> <dest>     Verify and atomically extract toolchain archive
    bundle <app> [--source DIR]  Split-bundle toolchain into .app Helpers/Resources
    verify <path> [--compile-smoke]
                                 Verify standalone toolchain or .app bundle
"""
from __future__ import annotations

import argparse
import concurrent.futures
import datetime
import hashlib
import json
import os
import platform
import re
import shutil
import stat
import subprocess
import sys
import tarfile
import tempfile
import zipfile
from pathlib import Path

SCRIPT_DIR = Path(__file__).resolve().parent
if str(SCRIPT_DIR) not in sys.path:
    sys.path.insert(0, str(SCRIPT_DIR))

from mac_build_utils import (  # noqa: E402
    clear_xattrs,
    clone_file,
    inspect_macho,
    remove_path,
    scan_user_paths,
    sha256_file,
)

REPO_ROOT = SCRIPT_DIR.parents[2]
LOCKFILE_PATH = SCRIPT_DIR / "toolchain.lock.json"
DEFAULT_STAGE_DIR = REPO_ROOT / "build" / "toolchain" / "staged"
APP_TOOLCHAIN_REL = "Contents/Helpers/toolchain"
APP_TOOLCHAIN_DATA_REL = "Contents/Resources/toolchain"

ALLOWED_DYLIB_PREFIXES = (
    "/System/",
    "/usr/lib/",
    "@rpath/",
    "@loader_path/",
    "@executable_path/",
)
USER_PATH_RE = re.compile(rb"(?<![A-Za-z]:)/Users/([A-Za-z0-9._-]+)")
FORBIDDEN_PY_DIRS = frozenset({
    "test",
    "tests",
    "idlelib",
    "tkinter",
    "__pycache__",
    "pip",
})
FORBIDDEN_PY_PREFIXES = ("tcl", "tk", "itcl", "thread", "pip-")
FORBIDDEN_PY_SUFFIXES = (".pyc", ".pyo", ".a", ".pem", ".key")
FORBIDDEN_TEST_RE = re.compile(r"(^|/)(tests?|test_[^/]+|[^/]+_test\.py)$", re.I)

HOST_CC_SCRIPT = """#!/bin/sh
here=${0%/*}
[ "$here" = "$0" ] && here=.
if [ -x "$here/../../../Helpers/toolchain/bin/clang" ]; then
  exec "$here/../../../Helpers/toolchain/bin/clang" --target=arm64-apple-macos11.0.0 -isysroot "$here/../sdk/macosx-tbd" -fuse-ld=lld "$@"
fi
exec "$here/clang" --target=arm64-apple-macos11.0.0 -isysroot "$here/../sdk/macosx-tbd" -fuse-ld=lld "$@"
"""

SITECUSTOMIZE_PY = """import sys
sys.dont_write_bytecode = True
"""


def load_lockfile(path: Path = LOCKFILE_PATH) -> dict:
    return json.loads(path.read_text(encoding="utf-8"))


def _run(cmd: list[str], *, cwd: Path | None = None, env: dict[str, str] | None = None, quiet: bool = False) -> subprocess.CompletedProcess:
    return subprocess.run(
        [str(c) for c in cmd],
        cwd=str(cwd) if cwd else None,
        env=env,
        check=True,
        capture_output=quiet,
        text=True,
    )


def _ensure_symlink(link: Path, target: str) -> None:
    link.parent.mkdir(parents=True, exist_ok=True)
    if link.is_symlink() or link.exists():
        remove_path(link)
    link.symlink_to(target)


def _resolve_hint(candidates: list[str], *, repo_root: Path, is_dir: bool | None = None) -> Path | None:
    for raw in candidates:
        p = Path(raw).expanduser()
        if not p.is_absolute():
            p = (repo_root / p).resolve()
        if is_dir is True and p.is_dir():
            return p
        if is_dir is False and p.is_file():
            return p
        if is_dir is None and p.exists():
            return p
    return None


def _parse_cargo_lock_packages(lock_path: Path) -> list[dict[str, str]]:
    """Parse [[package]] blocks from Cargo.lock without needing Python 3.11+ tomllib."""
    packages: list[dict[str, str]] = []
    cur: dict[str, str] | None = None
    key_re = re.compile(r'^([A-Za-z0-9_-]+)\s*=\s*"([^"]*)"\s*$')
    for raw_line in lock_path.read_text(encoding="utf-8").splitlines():
        line = raw_line.strip()
        if not line or line.startswith("#"):
            continue
        if line == "[[package]]":
            if cur is not None:
                packages.append(cur)
            cur = {}
            continue
        if line.startswith("["):
            if cur is not None:
                packages.append(cur)
                cur = None
            continue
        if cur is not None:
            m = key_re.match(line)
            if m:
                cur[m.group(1)] = m.group(2)
    if cur is not None:
        packages.append(cur)
    return packages


def _crate_cache_relpath(name: str) -> Path:
    n = name.lower()
    if len(n) == 1:
        return Path("1") / n
    if len(n) == 2:
        return Path("2") / n
    if len(n) == 3:
        return Path("3") / n[0] / n
    return Path(n[:2]) / n[2:4] / n


def _thin_arm64(path: Path) -> bool:
    info = inspect_macho(path)
    if info is None:
        return False
    archs = info["archs"]
    if archs == ["arm64"]:
        return False
    if "arm64" not in archs:
        raise RuntimeError(f"Mach-O lacks arm64 slice ({archs}): {path}")
    tmp = path.with_name(f".{path.name}.arm64.{os.getpid()}")
    _run(["/usr/bin/lipo", str(path), "-thin", "arm64", "-output", str(tmp)], quiet=True)
    mode = path.stat().st_mode & 0o777
    tmp.chmod(mode or 0o755)
    tmp.replace(path)
    return True


def _relocate_macho(path: Path, lib_dir: Path, *, is_executable: bool) -> None:
    info = inspect_macho(path)
    if info is None:
        return
    changed = _thin_arm64(path)
    info = inspect_macho(path)
    assert info is not None

    cmd_args: list[str] = []
    # Strip any absolute build-machine rpaths (e.g. /Users/runner/...)
    for rp in info["rpaths"]:
        if rp.startswith("/"):
            cmd_args.extend(["-delete_rpath", rp])

    if not is_executable:
        # Ensure dylib / extension .so id uses @loader_path/<name>, never /tmp or /Users
        libs = info["libs"]
        if libs and not libs[0].startswith("@"):
            # Wait: check whether libs[0] is actually LC_ID_DYLIB via otool -D
            id_out = subprocess.check_output(["/usr/bin/otool", "-D", str(path)], text=True).splitlines()
            if len(id_out) >= 2 and id_out[1].strip() and not id_out[1].strip().startswith("@"):
                cmd_args.extend(["-id", f"@loader_path/{path.name}"])

    needs_rpath = False
    for dep in info["libs"]:
        if dep.startswith("@rpath/"):
            needs_rpath = True
        if not dep.startswith(ALLOWED_DYLIB_PREFIXES):
            base = Path(dep).name
            if (lib_dir / base).exists():
                cmd_args.extend(["-change", dep, f"@rpath/{base}"])
                needs_rpath = True
            else:
                raise RuntimeError(f"Unsupported non-system dependency {dep!r} in {path}")

    if needs_rpath and "@loader_path/../lib" not in info["rpaths"] and path.parent.name == "bin":
        cmd_args.extend(["-add_rpath", "@loader_path/../lib"])

    if cmd_args:
        _run(["/usr/bin/install_name_tool", *cmd_args, str(path)], quiet=True)
        changed = True

    if changed:
        _run(["/usr/bin/codesign", "--force", "--sign", "-", str(path)], quiet=True)


def _relocate_all_machos(root: Path) -> int:
    lib_dir = root / "lib"
    targets: list[tuple[Path, bool]] = []
    for p in sorted(root.rglob("*")):
        if p.is_symlink() or not p.is_file():
            continue
        if inspect_macho(p) is not None:
            is_exec = p.parent == (root / "bin")
            targets.append((p, is_exec))
    if not targets:
        return 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=min(8, len(targets))) as pool:
        futs = [pool.submit(_relocate_macho, p, lib_dir, is_executable=is_exec) for p, is_exec in targets]
        for fut in futs:
            fut.result()
    return len(targets)


def _resolve_ndk_root(explicit: Path | None, lock: dict, repo_root: Path) -> Path:
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("ANDROID_NDK_HOME"):
        cands.append(os.environ["ANDROID_NDK_HOME"])
    cands.extend(lock["source_hints"]["ndk"])
    ndk = _resolve_hint(cands, repo_root=repo_root, is_dir=True)
    if ndk is None:
        raise SystemExit("Android NDK not found; set ANDROID_NDK_HOME or pass --ndk")
    prebuilt = next(iter(sorted(ndk.glob("toolchains/llvm/prebuilt/*"))), None)
    if prebuilt is None or not (prebuilt / "bin" / "clang-19").exists():
        raise SystemExit(f"NDK LLVM prebuilt missing under {ndk}")
    return ndk


def _resolve_rust_root(explicit: Path | None, lock: dict, repo_root: Path) -> Path:
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("VIOLET_RUST_TOOLCHAIN"):
        cands.append(os.environ["VIOLET_RUST_TOOLCHAIN"])
    cands.extend(lock["source_hints"]["rust"])
    rust = _resolve_hint(cands, repo_root=repo_root, is_dir=True)
    if rust is None or not (rust / "bin" / "rustc").is_file():
        raise SystemExit("Rust 1.91.1 aarch64-apple-darwin toolchain not found; pass --rust-dir")
    return rust


def _resolve_python_root(explicit: Path | None, lock: dict, repo_root: Path) -> Path:
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("VIOLET_PYTHON_HOME"):
        cands.append(os.environ["VIOLET_PYTHON_HOME"])
    cands.extend(lock["source_hints"]["python"])
    py = _resolve_hint(cands, repo_root=repo_root, is_dir=True)
    if py is None or not (py / "bin" / "python3.12").is_file():
        raise SystemExit("uv cpython-3.12-macos-aarch64-none not found; pass --python-dir")
    return py


def _resolve_cmake_root(explicit: Path | None, lock: dict, repo_root: Path) -> Path:
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("VIOLET_CMAKE_HOME"):
        cands.append(os.environ["VIOLET_CMAKE_HOME"])
    cands.extend(lock["source_hints"]["cmake"])
    cm = _resolve_hint(cands, repo_root=repo_root, is_dir=True)
    if cm is None or not (cm / "bin" / "cmake").is_file() or not (cm / "bin" / "ninja").is_file():
        raise SystemExit("CMake 3.22 + ninja not found; pass --cmake-dir")
    return cm


def _resolve_dtc_bin(explicit: Path | None, lock: dict, repo_root: Path) -> Path:
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("VIOLET_DTC_BIN"):
        cands.append(os.environ["VIOLET_DTC_BIN"])
    cands.extend(lock["source_hints"]["dtc"])
    which_dtc = shutil.which("dtc")
    if which_dtc:
        cands.append(which_dtc)
    dtc = _resolve_hint(cands, repo_root=repo_root, is_dir=False)
    if dtc is None:
        raise SystemExit("dtc binary not found; pass --dtc")
    return dtc


def _resolve_sdk_root(explicit: Path | None) -> Path:
    if explicit and explicit.is_dir():
        return explicit
    env_sdk = os.environ.get("SDKROOT")
    if env_sdk and Path(env_sdk).is_dir():
        return Path(env_sdk)
    r = subprocess.run(["/usr/bin/xcrun", "--sdk", "macosx", "--show-sdk-path"], capture_output=True, text=True)
    if r.returncode == 0 and r.stdout.strip() and Path(r.stdout.strip()).is_dir():
        return Path(r.stdout.strip())
    clt = Path("/Library/Developer/CommandLineTools/SDKs/MacOSX.sdk")
    if clt.is_dir():
        return clt
    raise SystemExit("MacOSX.sdk not found; pass --sdk-dir or set SDKROOT")


def _resolve_musl_tarball(explicit: Path | None, lock: dict, repo_root: Path, *, fetch: bool) -> Path:
    musl_meta = lock["versions"]["musl"]
    expected_sha = musl_meta["sha256"]
    cands: list[str] = []
    if explicit:
        cands.append(str(explicit))
    if os.environ.get("VIOLET_MUSL_TARBALL"):
        cands.append(os.environ["VIOLET_MUSL_TARBALL"])
    cands.append(str(repo_root / "build" / "downloads" / "musl-1.2.5.tar.gz"))
    cands.extend(lock["source_hints"]["musl_tarballs"])
    for raw in cands:
        p = Path(raw).expanduser()
        if not p.is_absolute():
            p = (repo_root / p).resolve()
        if p.is_file() and sha256_file(p) == expected_sha:
            return p
    if not fetch:
        raise SystemExit("musl-1.2.5.tar.gz not found locally; pass --musl-tarball or --fetch")
    dst = repo_root / "build" / "downloads" / "musl-1.2.5.tar.gz"
    dst.parent.mkdir(parents=True, exist_ok=True)
    tmp = dst.with_name(f".{dst.name}.{os.getpid()}")
    try:
        _run(["/usr/bin/curl", "-fLsS", "--retry", "2", musl_meta["url"], "-o", str(tmp)])
        if sha256_file(tmp) != expected_sha:
            raise SystemExit(f"SHA-256 mismatch downloading {musl_meta['url']}")
        tmp.replace(dst)
    finally:
        tmp.unlink(missing_ok=True)
    return dst


def _stage_llvm(ndk_root: Path, stage_dir: Path, lock: dict) -> dict[str, Path]:
    prebuilt = next(iter(sorted(ndk_root.glob("toolchains/llvm/prebuilt/*"))))
    ndk_bin = prebuilt / "bin"
    ndk_lib = prebuilt / "lib"
    bin_dir = stage_dir / "bin"
    lib_dir = stage_dir / "lib"

    for name in ("clang-19", "lld", "llvm-ar", "llvm-objcopy", "llvm-nm", "llvm-objdump", "llvm-readobj"):
        src = ndk_bin / name
        if not src.is_file():
            raise SystemExit(f"Missing NDK binary: {src}")
        clone_file(src, bin_dir / name, mode=0o755)

    symlinks = {
        "clang": "clang-19",
        "clang++": "clang",
        "ld.lld": "lld",
        "ld64.lld": "lld",
        "rust-lld": "lld",
        "llvm-ranlib": "llvm-ar",
        "ar": "llvm-ar",
        "ranlib": "llvm-ar",
        "llvm-strip": "llvm-objcopy",
        "strip": "llvm-objcopy",
        "llvm-readelf": "llvm-readobj",
    }
    for link_name, target in symlinks.items():
        _ensure_symlink(bin_dir / link_name, target)

    for dylib in ("libc++.dylib", "libxml2.2.dylib"):
        src = ndk_lib / dylib
        if not src.is_file():
            raise SystemExit(f"Missing NDK dylib: {src}")
        clone_file(src, lib_dir / dylib, mode=0o755)

    res_ver = lock["versions"]["llvm"]["clang_resource_version"]
    src_clang_res = ndk_lib / "clang" / res_ver
    dst_clang_res = lib_dir / "clang" / res_ver
    shutil.copytree(src_clang_res / "include", dst_clang_res / "include", symlinks=True)

    builtins_src = src_clang_res / "lib" / "linux" / "libclang_rt.builtins-aarch64-android.a"
    if not builtins_src.is_file():
        raise SystemExit(f"Missing NDK builtins archive: {builtins_src}")
    builtins_dst = dst_clang_res / "lib" / "linux" / "libclang_rt.builtins-aarch64-android.a"
    clone_file(builtins_src, builtins_dst, mode=0o644)
    _ensure_symlink(dst_clang_res / "lib" / "linux" / "libclang_rt.builtins-aarch64.a", "libclang_rt.builtins-aarch64-android.a")

    return {"ndk_prebuilt": prebuilt}


def _stage_rust(rust_root: Path, stage_dir: Path, lock: dict) -> None:
    bin_dir = stage_dir / "bin"
    lib_dir = stage_dir / "lib"
    for tool in ("rustc", "cargo"):
        src = rust_root / "bin" / tool
        if not src.is_file():
            raise SystemExit(f"Missing Rust binary: {src}")
        clone_file(src, bin_dir / tool, mode=0o755)

    driver_libs = sorted((rust_root / "lib").glob("librustc_driver-*.dylib"))
    if not driver_libs:
        raise SystemExit(f"Missing librustc_driver-*.dylib in {rust_root / 'lib'}")
    for drv in driver_libs:
        clone_file(drv, lib_dir / drv.name, mode=0o755)

    for target in lock["versions"]["rust"]["rust_targets"]:
        src_lib = rust_root / "lib" / "rustlib" / target / "lib"
        if not src_lib.is_dir():
            raise SystemExit(f"Missing Rust target sysroot: {src_lib}")
        dst_lib = lib_dir / "rustlib" / target / "lib"
        dst_lib.mkdir(parents=True, exist_ok=True)
        for item in sorted(src_lib.iterdir()):
            if item.name == "self-contained" and item.is_dir():
                shutil.copytree(item, dst_lib / "self-contained", symlinks=True)
            elif item.is_file():
                # Strip libstd-*.so from aarch64-unknown-linux-musl (VioletOS links static PIE)
                if target == "aarch64-unknown-linux-musl" and item.name.startswith("libstd-") and item.name.endswith(".so"):
                    continue
                mode = 0o755 if item.suffix == ".dylib" else 0o644
                clone_file(item, dst_lib / item.name, mode=mode)

    darwin_bin = lib_dir / "rustlib" / "aarch64-apple-darwin" / "bin"
    _ensure_symlink(darwin_bin / "rust-objcopy", "../../../../bin/llvm-objcopy")
    _ensure_symlink(darwin_bin / "rust-lld", "../../../../bin/lld")
    _ensure_symlink(darwin_bin / "gcc-ld" / "ld.lld", "../../../../../bin/lld")
    _ensure_symlink(darwin_bin / "gcc-ld" / "ld64.lld", "../../../../../bin/lld")


def _scrub_python_tree(py_lib: Path) -> None:
    """Remove forbidden tests, caches, keys, Tk/Tcl, and developer /Users strings."""
    for root, dirs, files in os.walk(py_lib, topdown=True):
        root_p = Path(root)
        keep_dirs: list[str] = []
        for d in sorted(dirs):
            low = d.lower()
            if low in FORBIDDEN_PY_DIRS or low.startswith(FORBIDDEN_PY_PREFIXES):
                shutil.rmtree(root_p / d)
            else:
                keep_dirs.append(d)
        dirs[:] = keep_dirs

        for fname in sorted(files):
            fp = root_p / fname
            low = fname.lower()
            if (
                low.endswith(FORBIDDEN_PY_SUFFIXES)
                or (low.startswith("test_") and low.endswith(".py"))
                or low.endswith("_test.py")
                or (fname.startswith("_tkinter") and fname.endswith(".so"))
                or fname == "EXTERNALLY-MANAGED"
            ):
                if fp.is_symlink() or fp.is_file():
                    fp.unlink()
                continue
            if (fname.startswith("_sysconfigdata") and fname.endswith(".py")) or (
                any(part.endswith(".dist-info") for part in root_p.parts)
                and low in ("metadata", "record", "top_level.txt")
            ):
                text = fp.read_text(encoding="utf-8", errors="replace")
                cleaned = re.sub(r"/Users/[A-Za-z0-9._-]+(?:/[^\s'\",:;)]*)?", "/opt/violet-toolchain", text)
                if cleaned != text:
                    fp.write_text(cleaned, encoding="utf-8")


def python_bootstrap_artifacts(stdlib: Path) -> list[Path]:
    """Files needed for offline `python -m venv` with its bundled pip wheel."""
    required = [stdlib / "venv/__init__.py", stdlib / "venv/__main__.py",
                stdlib / "venv/scripts/common/activate", stdlib / "ensurepip/__init__.py",
                stdlib / "ensurepip/__main__.py"]
    missing = [str(p) for p in required if not p.is_file()]
    wheels = sorted((stdlib / "ensurepip/_bundled").glob("pip-*.whl"))
    if missing or not wheels:
        raise ValueError("Offline Python venv bootstrap is incomplete: " + ", ".join(missing or ["ensurepip/_bundled/pip-*.whl"]))
    for wheel in wheels:
        with zipfile.ZipFile(wheel) as archive:
            for member in ("pip/__main__.py", "pip/_internal/__init__.py"):
                if member not in archive.namelist():
                    raise ValueError(f"Invalid bundled pip wheel {wheel.name}: missing {member}")
            if archive.testzip() is not None:
                raise ValueError(f"Corrupt bundled pip wheel: {wheel.name}")
    return sorted(p for name in ("venv", "ensurepip") for p in (stdlib / name).rglob("*") if p.is_file())


def stage_python_bootstrap(python_root: Path, stdlib_destination: Path) -> list[Path]:
    """Copy only pure Python venv/ensurepip resources into an existing toolchain."""
    source = python_root / "lib/python3.12"
    python_bootstrap_artifacts(source)
    stdlib_destination.mkdir(parents=True, exist_ok=True)
    for name in ("venv", "ensurepip"):
        target = stdlib_destination / name
        remove_path(target)
        shutil.copytree(source / name, target, symlinks=True)
        _scrub_python_tree(target)
    return python_bootstrap_artifacts(stdlib_destination)


def _stage_python(python_root: Path, stage_dir: Path, repo_root: Path, lock: dict, *, skip_pip: bool = False) -> None:
    bin_dir = stage_dir / "bin"
    py_bin = bin_dir / "python3.12"
    clone_file(python_root / "bin" / "python3.12", py_bin, mode=0o755)
    _ensure_symlink(bin_dir / "python3", "python3.12")

    py_ver = lock["versions"]["python"]["version"]
    src_stdlib = python_root / "lib" / f"python{py_ver}"
    dst_stdlib = stage_dir / "lib" / f"python{py_ver}"
    shutil.copytree(src_stdlib, dst_stdlib, symlinks=True)
    # Remove any pre-existing pip/tcl/tk/tests before installing requirements
    _scrub_python_tree(dst_stdlib)

    req_file = repo_root / lock["versions"]["python"]["requirements_file"]
    if not skip_pip and req_file.is_file():
        pre_bins = {p.name for p in bin_dir.iterdir()}
        uv_bin = shutil.which("uv") or str(Path("~/.local/bin/uv").expanduser())
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        if uv_bin and Path(uv_bin).is_file():
            _run(
                [
                    uv_bin,
                    "pip",
                    "install",
                    "--python",
                    str(py_bin),
                    "--break-system-packages",
                    "--no-compile",
                    "-r",
                    str(req_file),
                ],
                env=env,
            )
        else:
            _run(
                [
                    str(py_bin),
                    "-m",
                    "pip",
                    "install",
                    "--break-system-packages",
                    "--no-compile",
                    "-r",
                    str(req_file),
                ],
                env=env,
            )
        for p in list(bin_dir.iterdir()):
            if p.name not in pre_bins:
                remove_path(p)
        _scrub_python_tree(dst_stdlib)

    python_bootstrap_artifacts(dst_stdlib)

    # Ensure read-only .app runs of bundled python3 never emit __pycache__/*.pyc
    site_pkgs = dst_stdlib / "site-packages"
    site_pkgs.mkdir(parents=True, exist_ok=True)
    (site_pkgs / "sitecustomize.py").write_text(SITECUSTOMIZE_PY, encoding="utf-8")


def _stage_cmake_ninja_dtc(cmake_root: Path, dtc_bin: Path, stage_dir: Path, lock: dict) -> None:
    bin_dir = stage_dir / "bin"
    clone_file(cmake_root / "bin" / "cmake", bin_dir / "cmake", mode=0o755)
    clone_file(cmake_root / "bin" / "ninja", bin_dir / "ninja", mode=0o755)
    clone_file(dtc_bin, bin_dir / "dtc", mode=0o755)

    share_sub = lock["versions"]["cmake"]["share_subdir"]
    src_share = cmake_root / "share" / share_sub
    dst_share = stage_dir / "share" / share_sub
    for sub in ("Modules", "Templates", "include"):
        if (src_share / sub).is_dir():
            shutil.copytree(
                src_share / sub,
                dst_share / sub,
                symlinks=True,
                ignore=shutil.ignore_patterns("CPack*", "FindMPI", "test_*"),
            )


def _stage_sdk_tbd(sdk_root: Path, stage_dir: Path, lock: dict) -> None:
    src_lib = sdk_root / "usr" / "lib"
    dst_lib = stage_dir / "sdk" / "macosx-tbd" / "usr" / "lib"
    dst_lib.mkdir(parents=True, exist_ok=True)

    sdk_cfg = lock["sdk_tbd"]
    for fname in sdk_cfg["files"]:
        src = src_lib / fname
        if src.is_file():
            clone_file(src, dst_lib / fname, mode=0o644)
    for link_name, target in sdk_cfg["symlinks"].items():
        if (dst_lib / target).exists() or (dst_lib / target).is_symlink():
            _ensure_symlink(dst_lib / link_name, target)
    for sub in sdk_cfg["subdirs"]:
        src_sub = src_lib / sub
        if src_sub.is_dir():
            shutil.copytree(src_sub, dst_lib / sub, symlinks=True)


def _stage_cargo_home(repo_root: Path, stage_dir: Path, lock: dict, explicit_cargo_home: Path | None) -> None:
    lock_path = repo_root / lock["cargo_lock_path"]
    if not lock_path.is_file():
        raise SystemExit(f"Missing Cargo.lock: {lock_path}")
    pkgs = _parse_cargo_lock_packages(lock_path)
    reg_pkgs = [p for p in pkgs if p.get("source", "").startswith("registry+")]
    if not reg_pkgs:
        raise SystemExit(f"No registry packages parsed from {lock_path}")

    cache_roots: list[Path] = []
    if explicit_cargo_home:
        cache_roots.append(explicit_cargo_home)
    if os.environ.get("VIOLET_CARGO_HOME"):
        cache_roots.append(Path(os.environ["VIOLET_CARGO_HOME"]))
    if (repo_root / "build" / "cargo-home").is_dir():
        cache_roots.append(repo_root / "build" / "cargo-home")
    for raw in lock["source_hints"]["cargo_caches"]:
        p = Path(raw).expanduser()
        if not p.is_absolute():
            p = (repo_root / p).resolve()
        if p.is_dir():
            cache_roots.append(p)

    # Deduplicate while preserving priority
    ordered_roots = list(dict.fromkeys(r.resolve() for r in cache_roots if r.is_dir()))
    if not ordered_roots:
        raise SystemExit("No Cargo cache directories found; pass --cargo-home")

    crate_files: dict[str, Path] = {}
    reg_dirname = "index.crates.io-1949cf8c6b5b557f"
    config_json: Path | None = None
    index_cache_roots: list[Path] = []

    for r in ordered_roots:
        reg = r / "registry"
        if not reg.is_dir():
            continue
        for cdir in sorted((reg / "cache").glob("*")):
            if cdir.is_dir():
                reg_dirname = cdir.name
                for cf in cdir.glob("*.crate"):
                    crate_files.setdefault(cf.name, cf)
        for idir in sorted((reg / "index").glob("*")):
            if idir.is_dir():
                if (idir / ".cache").is_dir():
                    index_cache_roots.append(idir / ".cache")
                if config_json is None and (idir / "config.json").is_file():
                    config_json = idir / "config.json"

    dst_reg = stage_dir / "cargo-home" / "registry"
    dst_cache = dst_reg / "cache" / reg_dirname
    dst_index = dst_reg / "index" / reg_dirname
    dst_cache.mkdir(parents=True, exist_ok=True)
    (dst_index / ".cache").mkdir(parents=True, exist_ok=True)

    if config_json is not None:
        clone_file(config_json, dst_index / "config.json", mode=0o644)
    else:
        (dst_index / "config.json").write_text(
            json.dumps({"dl": "https://static.crates.io/crates", "api": "https://crates.io"}, indent=2) + "\n",
            encoding="utf-8",
        )

    missing_crates: list[str] = []
    unique_names: set[str] = set()
    for p in reg_pkgs:
        crate_name = f"{p['name']}-{p['version']}.crate"
        unique_names.add(p["name"])
        src = crate_files.get(crate_name)
        if src is None:
            missing_crates.append(crate_name)
            continue
        clone_file(src, dst_cache / crate_name, mode=0o644)

    if missing_crates:
        raise SystemExit(f"Missing {len(missing_crates)} Cargo.lock crates from caches: {missing_crates[:10]}")

    for name in sorted(unique_names):
        rel = _crate_cache_relpath(name)
        src_meta = next((root / rel for root in index_cache_roots if (root / rel).is_file()), None)
        if src_meta is None:
            raise SystemExit(f"Missing crates.io index cache entry for {name} ({rel})")
        clone_file(src_meta, dst_index / ".cache" / rel, mode=0o644)


def _seals_relro(obj_path: Path) -> bool:
    sys.path.insert(0, str(REPO_ROOT / "image" / "packages"))
    import violet_arch  # type: ignore

    data = obj_path.read_bytes()
    rows, names = violet_arch.sections(data)
    strings = data[rows[names][4] : rows[names][4] + rows[names][5]]
    return any(strings[r[0] :].split(b"\0")[0].startswith(b".init_array") and r[5] for r in rows)


def _build_musl_sysroot(
    stage_dir: Path,
    repo_root: Path,
    musl_tarball: Path,
    lock: dict,
) -> None:
    musl_cfg = lock["versions"]["musl"]
    cflags = musl_cfg["cflags"]
    dst_sysroot = stage_dir / "sysroot" / musl_cfg["target"]
    clang = stage_dir / "bin" / "clang"
    llvm_ar = stage_dir / "bin" / "llvm-ar"
    llvm_ranlib = stage_dir / "bin" / "llvm-ranlib"
    rustc = stage_dir / "bin" / "rustc"

    # musl Makefiles split paths containing spaces, so build in a clean /tmp dir.
    with tempfile.TemporaryDirectory(dir="/tmp", prefix="violet-musl-stage-") as td:
        tmp = Path(td)
        _run(["/usr/bin/tar", "-xf", str(musl_tarball), "-C", str(tmp)], quiet=True)
        src_dir = tmp / f"musl-{musl_cfg['version']}"
        if not src_dir.is_dir():
            raise SystemExit(f"Extracted musl directory missing: {src_dir}")
        inst_dir = tmp / "sysroot"
        build_env = {
            "PATH": "/usr/bin:/bin",
            "CC": f"{clang} {cflags} -ffile-prefix-map={src_dir}=/usr/src/musl",
            "AR": str(llvm_ar),
            "RANLIB": str(llvm_ranlib),
        }
        _run(
            ["./configure", "--prefix=/", f"--target={musl_cfg['clang_target']}", "--disable-shared"],
            cwd=src_dir,
            env=build_env,
            quiet=True,
        )
        jobs = str(os.cpu_count() or 4)
        _run(
            ["/usr/bin/make", f"-j{jobs}", f"AR={llvm_ar}", f"RANLIB={llvm_ranlib}"],
            cwd=src_dir,
            env=build_env,
            quiet=True,
        )
        _run(
            ["/usr/bin/make", f"DESTDIR={inst_dir}", "install"],
            cwd=src_dir,
            env=build_env,
            quiet=True,
        )
        shutil.copytree(inst_dir, dst_sysroot, symlinks=True)

    relro_src = repo_root / lock["relro_seal_source"]
    relro_dst = dst_sysroot / "relro-seal.o"
    _run(
        [
            str(rustc),
            "--edition=2021",
            "--crate-type=lib",
            "--emit=obj",
            "-C",
            "opt-level=2",
            "-C",
            "panic=abort",
            "-C",
            "relocation-model=pic",
            "-C",
            "codegen-units=1",
            "--target",
            musl_cfg["target"],
            "--remap-path-prefix",
            f"{repo_root}=/violet",
            "--remap-path-prefix",
            f"{stage_dir}=/toolchain",
            str(relro_src),
            "-o",
            str(relro_dst),
        ],
        env={"PATH": "/bin"},
        quiet=True,
    )
    if not _seals_relro(relro_dst):
        raise SystemExit(f"{relro_dst} lacks .init_array entry")

    libc_sha = sha256_file(dst_sysroot / "lib" / "libc.a")
    seal_sha = sha256_file(relro_dst)
    musl_manifest = {
        "musl_version": musl_cfg["version"],
        "target": musl_cfg["target"],
        "cflags": cflags,
        "source_sha256": musl_cfg["sha256"],
        "libc_sha256": libc_sha,
        "relro_seal_sha256": seal_sha,
        "sha256": {
            "lib/libc.a": libc_sha,
            "relro-seal.o": seal_sha,
        },
    }
    (dst_sysroot / ".violet-musl-manifest.json").write_text(
        json.dumps(musl_manifest, indent=2) + "\n", encoding="utf-8"
    )


def _write_notices(
    stage_dir: Path,
    lock: dict,
    *,
    ndk_root: Path,
    rust_root: Path,
    python_root: Path,
    cmake_root: Path,
    dtc_bin: Path,
) -> None:
    sections: list[str] = [
        "VioletOS Hermetic Toolchain — Third-Party Software Notices\n"
        "=========================================================\n"
        f"Architecture: {lock['arch']} | Generated: "
        + datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        + "\n",
    ]
    for name, meta in lock["versions"].items():
        sections.append(
            f"- {name}: version {meta['version']} | license: {meta['license']} | {meta['homepage']}"
        )

    notice_sources: list[tuple[str, Path]] = [
        ("LLVM / Clang / LLD / libc++ / compiler-rt (Android NDK LLVM)", ndk_root / "NOTICE.toolchain"),
        ("Rust 1.91.1 Copyright", rust_root / "share" / "doc" / "rust" / "COPYRIGHT.html"),
        ("Rust Apache-2.0 License", rust_root / "share" / "doc" / "rust" / "licenses" / "Apache-2.0.txt"),
        ("Rust MIT License", rust_root / "share" / "doc" / "rust" / "licenses" / "MIT.txt"),
        ("Python 3.12 PSF License", python_root / "lib" / "python3.12" / "LICENSE.txt"),
        ("CMake 3.22 Copyright", cmake_root / "doc" / "cmake-3.22" / "Copyright.txt"),
        ("DTC License", dtc_bin.parent / "README.license"),
        ("DTC GPL-2.0", dtc_bin.parent / "GPL"),
    ]
    for label, src in notice_sources:
        if src.is_file():
            text = src.read_text(encoding="utf-8", errors="replace")
            if len(text) > 120_000:
                text = text[:120_000] + "\n[... truncated; full text archived upstream ...]\n"
            sections.append(f"\n--- {label} ---\n{text.strip()}\n")

    sections.append(
        "\n--- musl 1.2.5 (MIT) ---\n"
        "Copyright © 2005-2024 Rich Felker, et al.\n"
        "Permission is hereby granted, free of charge, to any person obtaining a copy of this\n"
        "software and associated documentation files (the \"Software\"), to deal in the Software\n"
        "without restriction, including without limitation the rights to use, copy, modify,\n"
        "merge, publish, distribute, sublicense, and/or sell copies of the Software, subject to\n"
        "the standard MIT License conditions.\n"
    )
    sections.append(
        "\n--- Ninja 1.10.2 (Apache-2.0) ---\n"
        "Licensed under the Apache License, Version 2.0.\n"
    )
    (stage_dir / "THIRD_PARTY_TOOLCHAIN_NOTICES.txt").write_text("\n".join(sections), encoding="utf-8")


def _write_manifest(stage_dir: Path, lock: dict) -> dict:
    vers = lock["versions"]
    sha_map: dict[str, str] = {}
    key_paths = list(lock["key_artifacts"])
    key_paths.extend(p.relative_to(stage_dir).as_posix() for p in python_bootstrap_artifacts(stage_dir / "lib/python3.12"))
    for drv in sorted((stage_dir / "lib").glob("librustc_driver-*.dylib")):
        key_paths.append(drv.relative_to(stage_dir).as_posix())
    for rel in sorted(set(key_paths)):
        p = stage_dir / rel
        if not p.is_file():
            raise SystemExit(f"Manifest key artifact missing: {p}")
        sha_map[rel] = sha256_file(p)

    paths = {
        "musl_sysroot_aarch64": "sysroot/aarch64-unknown-linux-musl",
        "relro_seal_aarch64": "sysroot/aarch64-unknown-linux-musl/relro-seal.o",
        "clang_resource_dir": f"lib/clang/{vers['llvm']['clang_resource_version']}",
        "builtins_aarch64": (
            f"lib/clang/{vers['llvm']['clang_resource_version']}/lib/linux/"
            "libclang_rt.builtins-aarch64-android.a"
        ),
        "sdk": "sdk/macosx-tbd",
        "cargo_home": "cargo-home",
        "python_home": ".",
        "cmake_share": f"share/{vers['cmake']['share_subdir']}",
    }
    manifest = {
        "schema_version": lock["schema_version"],
        "schemaVersion": lock["schema_version"],
        "arch": lock["arch"],
        "rust_version": vers["rust"]["version"],
        "rustVersion": vers["rust"]["version"],
        "llvm_version": vers["llvm"]["version"],
        "llvmVersion": vers["llvm"]["version"],
        "python_version": vers["python"]["version"],
        "pythonVersion": vers["python"]["version"],
        "musl_version": vers["musl"]["version"],
        "muslVersion": vers["musl"]["version"],
        "cmake_version": vers["cmake"]["version"],
        "ninja_version": vers["ninja"]["version"],
        "dtc_version": vers["dtc"]["version"],
        "rust_targets": vers["rust"]["rust_targets"],
        "tools": lock["tools"],
        "paths": paths,
        "sha256": sha_map,
    }
    (stage_dir / "manifest.json").write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest


def stage_toolchain(
    out_dir: Path = DEFAULT_STAGE_DIR,
    *,
    repo_root: Path = REPO_ROOT,
    lockfile: Path = LOCKFILE_PATH,
    ndk_dir: Path | None = None,
    rust_dir: Path | None = None,
    python_dir: Path | None = None,
    cmake_dir: Path | None = None,
    dtc_bin: Path | None = None,
    sdk_dir: Path | None = None,
    cargo_home: Path | None = None,
    musl_tarball: Path | None = None,
    fetch: bool = False,
    force: bool = False,
    skip_pip: bool = False,
) -> Path:
    lock = load_lockfile(lockfile)
    repo_root = repo_root.resolve()
    out_dir = out_dir.resolve()
    if (out_dir / "manifest.json").is_file() and not force:
        rep = verify_toolchain(out_dir, compile_smoke=False)
        if rep["passed"]:
            return out_dir

    ndk_root = _resolve_ndk_root(ndk_dir, lock, repo_root)
    rust_root = _resolve_rust_root(rust_dir, lock, repo_root)
    py_root = _resolve_python_root(python_dir, lock, repo_root)
    cm_root = _resolve_cmake_root(cmake_dir, lock, repo_root)
    dtc_path = _resolve_dtc_bin(dtc_bin, lock, repo_root)
    sdk_root = _resolve_sdk_root(sdk_dir)
    musl_tgz = _resolve_musl_tarball(musl_tarball, lock, repo_root, fetch=fetch)

    out_dir.parent.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out_dir.parent, prefix=".toolchain-stage-") as td:
        staging = Path(td) / "staged"
        staging.mkdir(parents=True)

        _stage_llvm(ndk_root, staging, lock)
        _stage_rust(rust_root, staging, lock)
        _stage_python(py_root, staging, repo_root, lock, skip_pip=skip_pip)
        _stage_cmake_ninja_dtc(cm_root, dtc_path, staging, lock)
        _stage_sdk_tbd(sdk_root, staging, lock)
        (staging / "bin" / "host-cc").write_text(HOST_CC_SCRIPT, encoding="utf-8")
        (staging / "bin" / "host-cc").chmod(0o755)
        _stage_cargo_home(repo_root, staging, lock, cargo_home)

        _relocate_all_machos(staging)
        _build_musl_sysroot(staging, repo_root, musl_tgz, lock)
        _write_notices(
            staging,
            lock,
            ndk_root=ndk_root,
            rust_root=rust_root,
            python_root=py_root,
            cmake_root=cm_root,
            dtc_bin=dtc_path,
        )
        _write_manifest(staging, lock)
        clear_xattrs(staging)

        remove_path(out_dir)
        staging.rename(out_dir)
    return out_dir


def _iter_sorted_entries(root: Path) -> list[Path]:
    entries: list[Path] = []
    for cur, dirs, files in os.walk(root):
        dirs[:] = sorted(d for d in dirs if d != "__pycache__")
        files.sort()
        cur_p = Path(cur)
        for d in dirs:
            p = cur_p / d
            entries.append(p)
        for f in files:
            if f.endswith((".pyc", ".pyo")):
                continue
            entries.append(cur_p / f)
    return entries


def pack_toolchain(source_dir: Path, archive_path: Path, *, write_sha256: bool = True) -> Path:
    source_dir = source_dir.resolve()
    archive_path = archive_path.resolve()
    if not (source_dir / "manifest.json").is_file():
        raise SystemExit(f"Source toolchain missing manifest.json: {source_dir}")
    archive_path.parent.mkdir(parents=True, exist_ok=True)
    name_low = archive_path.name.lower()

    def _norm_filter(ti: tarfile.TarInfo) -> tarfile.TarInfo:
        ti.uid = 0
        ti.gid = 0
        ti.uname = ""
        ti.gname = ""
        return ti

    tmp = archive_path.with_name(f".{archive_path.name}.{os.getpid()}")
    try:
        if name_low.endswith(".tar.xz") or name_low.endswith(".txz"):
            with tarfile.open(tmp, "w:xz") as tf:
                for p in _iter_sorted_entries(source_dir):
                    arc = p.relative_to(source_dir).as_posix()
                    tf.add(p, arcname=arc, recursive=False, filter=_norm_filter)
        elif name_low.endswith(".tar.zst") or name_low.endswith(".tzst"):
            zstd_bin = shutil.which("zstd")
            raw_tar = archive_path.with_name(f".{archive_path.name}.{os.getpid()}.tar")
            try:
                with tarfile.open(raw_tar, "w") as tf:
                    for p in _iter_sorted_entries(source_dir):
                        arc = p.relative_to(source_dir).as_posix()
                        tf.add(p, arcname=arc, recursive=False, filter=_norm_filter)
                if zstd_bin:
                    _run([zstd_bin, "-T0", "-19", "-f", str(raw_tar), "-o", str(tmp)], quiet=True)
                else:
                    try:
                        import zstandard  # type: ignore
                    except ImportError as exc:
                        raise SystemExit("zstd CLI or python zstandard package required for .tar.zst") from exc
                    cctx = zstandard.ZstdCompressor(level=12)
                    with raw_tar.open("rb") as rf, tmp.open("wb") as wf:
                        cctx.copy_stream(rf, wf)
            finally:
                raw_tar.unlink(missing_ok=True)
        else:
            raise SystemExit(f"Unsupported archive format (expected .tar.xz or .tar.zst): {archive_path}")
        tmp.replace(archive_path)
    finally:
        tmp.unlink(missing_ok=True)

    if write_sha256:
        digest = sha256_file(archive_path)
        archive_path.with_name(archive_path.name + ".sha256").write_text(
            f"{digest}  {archive_path.name}\n", encoding="utf-8"
        )
    return archive_path


def _safe_extract_tar(tf: tarfile.TarFile, dest: Path) -> None:
    dest_resolved = dest.resolve()
    for member in tf.getmembers():
        rel = Path(member.name)
        if rel.is_absolute() or ".." in rel.parts:
            raise SystemExit(f"Unsafe tar member path: {member.name}")
        target_path = (dest_resolved / rel).resolve()
        if target_path != dest_resolved and dest_resolved not in target_path.parents:
            raise SystemExit(f"Tar member escapes destination: {member.name}")
        if member.issym():
            link_target = Path(member.linkname)
            if link_target.is_absolute():
                raise SystemExit(f"Unsafe absolute symlink in archive: {member.name} -> {member.linkname}")
            resolved_link = (dest_resolved / rel.parent / link_target).resolve()
            if resolved_link != dest_resolved and dest_resolved not in resolved_link.parents:
                raise SystemExit(f"Symlink escapes archive root: {member.name} -> {member.linkname}")
    tf.extractall(dest_resolved)


def extract_toolchain(
    archive_path: Path,
    dest_dir: Path,
    *,
    expected_sha256: str | None = None,
) -> Path:
    archive_path = archive_path.resolve()
    dest_dir = dest_dir.resolve()
    if not archive_path.is_file():
        raise SystemExit(f"Toolchain archive not found: {archive_path}")
    if expected_sha256:
        actual = sha256_file(archive_path)
        if actual != expected_sha256.lower():
            raise SystemExit(f"Toolchain archive SHA-256 mismatch: {actual} != {expected_sha256}")

    dest_dir.parent.mkdir(parents=True, exist_ok=True)
    name_low = archive_path.name.lower()
    with tempfile.TemporaryDirectory(dir=dest_dir.parent, prefix=".toolchain-extract-") as td:
        extract_dir = Path(td) / "extracted"
        extract_dir.mkdir(parents=True)
        if name_low.endswith(".tar.xz") or name_low.endswith(".txz"):
            with tarfile.open(archive_path, "r:xz") as tf:
                _safe_extract_tar(tf, extract_dir)
        elif name_low.endswith(".tar.zst") or name_low.endswith(".tzst"):
            zstd_bin = shutil.which("zstd")
            raw_tar = Path(td) / "archive.tar"
            if zstd_bin:
                _run([zstd_bin, "-dc", str(archive_path), "-o", str(raw_tar)], quiet=True)
            else:
                try:
                    import zstandard  # type: ignore
                except ImportError as exc:
                    raise SystemExit("zstd CLI or python zstandard package required to extract .tar.zst") from exc
                dctx = zstandard.ZstdDecompressor()
                with archive_path.open("rb") as rf, raw_tar.open("wb") as wf:
                    dctx.copy_stream(rf, wf)
            with tarfile.open(raw_tar, "r:") as tf:
                _safe_extract_tar(tf, extract_dir)
        else:
            with tarfile.open(archive_path, "r:*") as tf:
                _safe_extract_tar(tf, extract_dir)

        root_dir = extract_dir
        if not (root_dir / "manifest.json").is_file():
            children = [c for c in extract_dir.iterdir() if c.is_dir()]
            if len(children) == 1 and (children[0] / "manifest.json").is_file():
                root_dir = children[0]
        if not (root_dir / "manifest.json").is_file():
            raise SystemExit(f"Extracted archive missing manifest.json: {archive_path}")

        clear_xattrs(root_dir)
        remove_path(dest_dir)
        root_dir.rename(dest_dir)
    return dest_dir


def _mangle_dotted_dirs(rel: Path) -> Path:
    parts = list(rel.parts)
    if len(parts) <= 1:
        return rel
    mangled = [p.replace(".", "_") for p in parts[:-1]] + [parts[-1]]
    return Path(*mangled)


def _has_dotted_dir(rel: Path) -> bool:
    return any("." in part for part in rel.parts)


def refresh_manifest(app_bundle: Path) -> Path:
    """Recompute manifest.json SHA-256 digests after Mach-Os inside Helpers/toolchain are signed."""
    app_bundle = app_bundle.resolve()
    tc_root = app_bundle / APP_TOOLCHAIN_REL
    res_manifest = app_bundle / APP_TOOLCHAIN_DATA_REL / "manifest.json"
    manifest_path = res_manifest if res_manifest.is_file() else (tc_root / "manifest.json")
    if not manifest_path.is_file():
        raise FileNotFoundError(f"Toolchain manifest missing: {manifest_path}")
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    sha_map = manifest.get("sha256") or {}
    if (tc_root / "bin/python-speech").is_file():
        sha_map["bin/python-speech"] = sha256_file(tc_root / "bin/python-speech")
    for p in python_bootstrap_artifacts(tc_root / "lib/python3.12"):
        sha_map[p.relative_to(tc_root).as_posix()] = sha256_file(p)
    for rel in sorted(sha_map):
        target = tc_root / rel
        if target.is_file():
            sha_map[rel] = sha256_file(target)
    manifest["sha256"] = sha_map
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    return manifest_path


def bundle_into_app(app: Path, source: Path) -> dict:
    """Split-bundle a staged toolchain into <app>/Contents/Helpers/toolchain and Contents/Resources/toolchain.

    codesign rejects non-Mach-O files inside Contents/Helpers/ and rejects real directories
    containing '.' in their name inside Contents/Helpers/. So Mach-Os live under Helpers
    (with dotted parent directories mangled '.' -> '_') while non-Mach-O data lives under
    Resources, bridged cleanly with relative symlinks so Contents/Helpers/toolchain remains
    the canonical toolchain root.
    """
    app = app.resolve()
    source = source.resolve()
    if not (app / "Contents" / "Info.plist").is_file():
        raise SystemExit(f"Invalid .app bundle: {app}")

    if source.is_file():
        with tempfile.TemporaryDirectory(prefix="violet-tc-bundle-") as td:
            extracted = extract_toolchain(source, Path(td) / "tc")
            return bundle_into_app(app, extracted)

    if not (source / "manifest.json").is_file():
        raise SystemExit(f"Toolchain source missing manifest.json: {source}")

    helpers_tc = app / APP_TOOLCHAIN_REL
    resources_tc = app / APP_TOOLCHAIN_DATA_REL
    remove_path(helpers_tc)
    remove_path(resources_tc)
    helpers_tc.mkdir(parents=True, exist_ok=True)
    resources_tc.mkdir(parents=True, exist_ok=True)

    # Pass 1: discover Mach-O files and ancestor directories containing Mach-Os (or symlinks to Mach-Os).
    macho_files: set[Path] = set()
    symlink_entries: list[tuple[Path, str]] = []
    regular_files: list[Path] = []
    macho_dirs: set[Path] = {Path(".")}

    for cur, dirs, files in os.walk(source):
        dirs[:] = sorted(d for d in dirs if d != "__pycache__")
        files.sort()
        cur_p = Path(cur)
        rel_dir = cur_p.relative_to(source)
        for d in dirs:
            dp = cur_p / d
            if dp.is_symlink():
                symlink_entries.append((dp.relative_to(source), os.readlink(dp)))
        for f in files:
            if f.endswith((".pyc", ".pyo")):
                continue
            fp = cur_p / f
            rel = fp.relative_to(source)
            if fp.is_symlink():
                symlink_entries.append((rel, os.readlink(fp)))
            elif fp.is_file():
                regular_files.append(rel)
                if inspect_macho(fp) is not None:
                    macho_files.add(rel)

    for rel in macho_files:
        for parent in rel.parents:
            macho_dirs.add(parent)

    # Identify symlinks that resolve to Mach-Os inside unmangled directories (e.g. bin/clang -> clang-19).
    macho_symlinks: set[Path] = set()
    for rel, link_target in symlink_entries:
        resolved = Path(os.path.normpath((rel.parent / link_target).as_posix()))
        # Resolve one hop further in case of chained bin symlinks (e.g. clang++ -> clang -> clang-19).
        seen = {rel}
        cur_res = resolved
        symlink_map = dict(symlink_entries)
        while cur_res in symlink_map and cur_res not in seen:
            seen.add(cur_res)
            cur_res = Path(os.path.normpath((cur_res.parent / symlink_map[cur_res]).as_posix()))
        if cur_res in macho_files:
            macho_symlinks.add(rel)
            for parent in rel.parents:
                macho_dirs.add(parent)

    # Pass 2: place regular files into Helpers (Mach-O) or Resources (non-Mach-O), bridging Resources -> Helpers.
    copied_machos = 0
    copied_data = 0
    for rel in regular_files:
        src = source / rel
        mode = 0o755 if (src.stat().st_mode & 0o111) else 0o644
        if rel in macho_files:
            h_dst = helpers_tc / _mangle_dotted_dirs(rel)
            r_dst = resources_tc / rel
            clone_file(src, h_dst, mode=mode)
            _ensure_symlink(r_dst, os.path.relpath(h_dst, r_dst.parent))
            copied_machos += 1
        else:
            clone_file(src, resources_tc / rel, mode=mode)
            copied_data += 1

    # Only the Speech interpreter loads native wheels installed outside the signed app.
    # Give it a separate signature, keeping the build interpreter unchanged.
    if Path("bin/python3.12") in macho_files:
        clone_file(helpers_tc / "bin/python3.12", helpers_tc / "bin/python-speech", mode=0o755)
        copied_machos += 1

    # Pass 3: recreate original symlinks in Resources, and Mach-O symlinks in un-dotted Helpers dirs.
    for rel, link_target in symlink_entries:
        r_dst = resources_tc / rel
        _ensure_symlink(r_dst, link_target)
        if not _has_dotted_dir(rel.parent) and rel in macho_symlinks:
            h_dst = helpers_tc / rel
            resolved = Path(os.path.normpath((rel.parent / link_target).as_posix()))
            target_in_helpers = helpers_tc / _mangle_dotted_dirs(resolved)
            _ensure_symlink(h_dst, os.path.relpath(target_in_helpers, h_dst.parent))

    # Pass 4: symlink non-Mach-O files and directories (or dotted subtrees) from Helpers -> Resources.
    def _bridge_helpers(rel_dir: Path) -> None:
        r_dir = resources_tc / rel_dir
        h_dir = helpers_tc / rel_dir
        h_dir.mkdir(parents=True, exist_ok=True)
        for entry in sorted(r_dir.iterdir()):
            rel_entry = entry.relative_to(resources_tc)
            h_entry = helpers_tc / rel_entry
            if entry.is_symlink():
                if not h_entry.exists() and not h_entry.is_symlink():
                    _ensure_symlink(h_entry, os.path.relpath(entry, h_entry.parent))
                continue
            if entry.is_dir():
                if not _has_dotted_dir(rel_entry) and rel_entry in macho_dirs:
                    _bridge_helpers(rel_entry)
                else:
                    if not h_entry.exists() and not h_entry.is_symlink():
                        _ensure_symlink(h_entry, os.path.relpath(entry, h_entry.parent))
                continue
            if rel_entry not in macho_files and not h_entry.exists() and not h_entry.is_symlink():
                _ensure_symlink(h_entry, os.path.relpath(entry, h_entry.parent))

    _bridge_helpers(Path("."))
    clear_xattrs(helpers_tc)
    clear_xattrs(resources_tc)
    return {
        "helpers_toolchain": str(helpers_tc),
        "resources_toolchain": str(resources_tc),
        "machos": copied_machos,
        "data_files": copied_data,
    }


def _check_smoke_compile(tc_root: Path) -> list[str]:
    problems: list[str] = []
    with tempfile.TemporaryDirectory(prefix="violet-tc-smoke-") as td:
        work = Path(td)
        clean_env = {
            "PATH": "/bin",
            "HOME": str(work),
            "TMPDIR": str(work),
            "PYTHONDONTWRITEBYTECODE": "1",
        }
        sysroot = tc_root / "sysroot" / "aarch64-unknown-linux-musl"
        builtins = tc_root / "lib" / "clang" / "19" / "lib" / "linux" / "libclang_rt.builtins-aarch64-android.a"
        clang = tc_root / "bin" / "clang"
        rustc = tc_root / "bin" / "rustc"
        host_cc = tc_root / "bin" / "host-cc"
        ld_lld = tc_root / "bin" / "ld.lld"

        # 1. C static PIE against musl-1.2.5
        c_src = work / "smoke.c"
        c_src.write_text("#include <stdio.h>\nint main(void) { puts(\"ok\"); return 0; }\n", encoding="utf-8")
        c_out = work / "smoke_c"
        r = subprocess.run(
            [
                str(clang),
                "--target=aarch64-linux-musl",
                "-march=armv8-a",
                "-mcpu=cortex-a53",
                "-mno-outline-atomics",
                f"--sysroot={sysroot}",
                "-isystem",
                str(sysroot / "include"),
                "-fPIE",
                "-static-pie",
                "-Wl,-z,text",
                "-Wl,-z,relro",
                "-fuse-ld=lld",
                "-nostdlib",
                str(sysroot / "lib" / "rcrt1.o"),
                str(sysroot / "lib" / "crti.o"),
                str(c_src),
                f"-L{sysroot / 'lib'}",
                "-lc",
                str(builtins),
                str(sysroot / "relro-seal.o"),
                str(sysroot / "lib" / "crtn.o"),
                "-o",
                str(c_out),
            ],
            env=clean_env,
            capture_output=True,
            text=True,
        )
        if r.returncode != 0 or not c_out.is_file() or c_out.read_bytes()[:4] != b"\x7fELF":
            problems.append(f"C musl smoke failed: {r.stderr.strip()}")

        # 2. Rust aarch64-unknown-linux-musl static PIE
        rs_musl = work / "musl_smoke.rs"
        rs_musl.write_text('fn main() { println!("musl-ok"); }\n', encoding="utf-8")
        rs_musl_out = work / "smoke_rs_musl"
        crt_dir = tc_root / "lib" / "rustlib" / "aarch64-unknown-linux-musl" / "lib" / "self-contained"
        r = subprocess.run(
            [
                str(rustc),
                "--edition=2021",
                "--target",
                "aarch64-unknown-linux-musl",
                "-C",
                f"linker={ld_lld}",
                "-C",
                "linker-flavor=ld.lld",
                "-C",
                "target-cpu=cortex-a53",
                "-C",
                "target-feature=-outline-atomics",
                "-C",
                "relocation-model=pic",
                "-C",
                "link-self-contained=no",
                "-C",
                "link-arg=-pie",
                "-C",
                "link-arg=--no-dynamic-linker",
                "-C",
                "link-arg=-static",
                "-C",
                "link-arg=-z",
                "-C",
                "link-arg=text",
                "-C",
                "link-arg=-z",
                "-C",
                "link-arg=relro",
                "-C",
                f"link-arg={crt_dir / 'rcrt1.o'}",
                "-C",
                f"link-arg={crt_dir / 'crti.o'}",
                "-C",
                f"link-arg={crt_dir / 'crtbeginS.o'}",
                "-C",
                f"link-arg=-L{crt_dir}",
                "-C",
                f"link-arg={sysroot / 'relro-seal.o'}",
                "-C",
                f"link-arg={crt_dir / 'crtendS.o'}",
                "-C",
                f"link-arg={crt_dir / 'crtn.o'}",
                str(rs_musl),
                "-o",
                str(rs_musl_out),
            ],
            env=clean_env,
            capture_output=True,
            text=True,
        )
        if r.returncode != 0 or not rs_musl_out.is_file() or rs_musl_out.read_bytes()[:4] != b"\x7fELF":
            problems.append(f"Rust aarch64-unknown-linux-musl smoke failed: {r.stderr.strip()}")

        # 3. Rust aarch64-unknown-none bare metal (default rust-lld symlink)
        rs_none = work / "none_smoke.rs"
        rs_none.write_text(
            "#![no_std]\n#![no_main]\n"
            "#[panic_handler] fn p(_: &core::panic::PanicInfo) -> ! { loop {} }\n"
            "#[no_mangle] pub extern \"C\" fn _start() -> ! { loop {} }\n",
            encoding="utf-8",
        )
        rs_none_out = work / "smoke_rs_none"
        r = subprocess.run(
            [str(rustc), "--edition=2021", "--target", "aarch64-unknown-none", str(rs_none), "-o", str(rs_none_out)],
            env=clean_env,
            capture_output=True,
            text=True,
        )
        if r.returncode != 0 or not rs_none_out.is_file() or rs_none_out.read_bytes()[:4] != b"\x7fELF":
            problems.append(f"Rust aarch64-unknown-none smoke failed: {r.stderr.strip()}")

        # 4. host-cc Mach-O compile + link + execute (and Rust proc-macro dylib)
        host_c = work / "host_smoke.c"
        host_c.write_text("int printf(const char*, ...);\nint main(void) { printf(\"host-ok\\n\"); return 0; }\n", encoding="utf-8")
        host_out = work / "smoke_host"
        r = subprocess.run([str(host_cc), str(host_c), "-o", str(host_out)], env=clean_env, capture_output=True, text=True)
        if r.returncode != 0 or not host_out.is_file():
            problems.append(f"host-cc compile/link failed: {r.stderr.strip()}")
        elif platform.machine() == "arm64":
            rr = subprocess.run([str(host_out)], env=clean_env, capture_output=True, text=True)
            if rr.returncode != 0 or "host-ok" not in rr.stdout:
                problems.append(f"host-cc binary execution failed: rc={rr.returncode} out={rr.stdout!r} err={rr.stderr!r}")

        pm_src = work / "pm_smoke.rs"
        pm_src.write_text(
            "extern crate proc_macro;\nuse proc_macro::TokenStream;\n"
            "#[proc_macro] pub fn id(item: TokenStream) -> TokenStream { item }\n",
            encoding="utf-8",
        )
        pm_out = work / "libpm_smoke.dylib"
        pm_env = dict(clean_env, SDKROOT=str(tc_root / "sdk" / "macosx-tbd"))
        r = subprocess.run(
            [
                str(rustc),
                "--edition=2021",
                "--crate-type=proc-macro",
                "-C",
                f"linker={host_cc}",
                str(pm_src),
                "-o",
                str(pm_out),
            ],
            env=pm_env,
            capture_output=True,
            text=True,
        )
        if r.returncode != 0 or inspect_macho(pm_out) is None:
            problems.append(f"host-cc rustc proc-macro smoke failed: {r.stderr.strip()}")

        # 5. Python 3.12 + requirements-sel4 imports + zero __pycache__ mutation
        py = tc_root / "bin" / "python3"
        r = subprocess.run(
            [str(py), "-c", "import jinja2, yaml, lxml.etree, jsonschema, pyfdt, zopfli, ply, future, six, typing_extensions; print('py-ok')"],
            env=clean_env,
            capture_output=True,
            text=True,
        )
        if r.returncode != 0 or "py-ok" not in r.stdout:
            problems.append(f"Python requirements smoke failed: {r.stderr.strip()}")
        offline_env = dict(clean_env, PIP_NO_INDEX="1", PIP_CONFIG_FILE=os.devnull)
        venv = work / "python-venv"
        try:
            subprocess.run([str(py), "-m", "venv", str(venv)], env=offline_env,
                           check=True, capture_output=True, text=True, timeout=45)
            subprocess.run([str(venv / "bin/python"), "-m", "pip", "--version"],
                           env=offline_env, check=True, capture_output=True, text=True, timeout=20)
        except (subprocess.CalledProcessError, subprocess.TimeoutExpired, OSError) as exc:
            problems.append(f"Offline Python venv/pip smoke failed: {exc}")

        for tool, args in (("cmake", ["--version"]), ("ninja", ["--version"]), ("dtc", ["--version"])):
            rr = subprocess.run([str(tc_root / "bin" / tool), *args], env=clean_env, capture_output=True, text=True)
            if rr.returncode != 0:
                problems.append(f"{tool} smoke failed: {rr.stderr.strip()}")

    return problems


def verify_toolchain(
    root: Path,
    *,
    compile_smoke: bool = False,
    check_codesign: bool = False,
) -> dict:
    root = root.resolve()
    problems: list[str] = []
    warnings: list[str] = []

    is_app = (root / "Contents" / "Info.plist").is_file()
    if (
        not is_app
        and root.name == "toolchain"
        and root.parent.name == "Helpers"
        and len(root.parents) >= 3
        and (root.parents[2] / "Contents" / "Info.plist").is_file()
    ):
        root = root.parents[2]
        is_app = True
    tc_root = (root / APP_TOOLCHAIN_REL) if is_app else root
    data_root = (root / APP_TOOLCHAIN_DATA_REL) if is_app else root

    manifest_path = tc_root / "manifest.json"
    if not manifest_path.is_file():
        return {"passed": False, "root": str(tc_root), "problems": [f"Missing manifest.json at {tc_root}"], "warnings": []}
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except Exception as exc:
        return {"passed": False, "root": str(tc_root), "problems": [f"Invalid manifest.json: {exc}"], "warnings": []}

    if manifest.get("schema_version") != 1:
        problems.append(f"Unexpected schema_version: {manifest.get('schema_version')!r}")
    if manifest.get("arch") != "arm64":
        problems.append(f"Unexpected arch: {manifest.get('arch')!r}")

    for name, rel in (manifest.get("tools") or {}).items():
        tp = tc_root / rel
        if not tp.exists():
            problems.append(f"Missing tool {name} at {rel}")
        elif not os.access(tp, os.X_OK):
            problems.append(f"Tool not executable: {rel}")

    if is_app and (not os.access(tc_root / "bin/python-speech", os.X_OK)
                   or "bin/python-speech" not in (manifest.get("sha256") or {})):
        problems.append("Missing signed Speech interpreter or manifest entry: bin/python-speech")
    try:
        bootstrap_files = python_bootstrap_artifacts(tc_root / "lib/python3.12")
        for bootstrap_file in bootstrap_files:
            if bootstrap_file.relative_to(tc_root).as_posix() not in (manifest.get("sha256") or {}):
                problems.append(f"Python bootstrap resource missing from manifest: {bootstrap_file.name}")
    except (ValueError, OSError, zipfile.BadZipFile) as exc:
        problems.append(str(exc))

    req_paths = [
        "THIRD_PARTY_TOOLCHAIN_NOTICES.txt",
        "lib/libc++.dylib",
        "lib/libxml2.2.dylib",
        "lib/clang/19/include/stddef.h",
        "lib/clang/19/lib/linux/libclang_rt.builtins-aarch64-android.a",
        "lib/clang/19/lib/linux/libclang_rt.builtins-aarch64.a",
        "lib/rustlib/aarch64-apple-darwin/bin/rust-objcopy",
        "lib/rustlib/aarch64-apple-darwin/bin/rust-lld",
        "lib/rustlib/aarch64-apple-darwin/bin/gcc-ld/ld.lld",
        "lib/rustlib/aarch64-apple-darwin/bin/gcc-ld/ld64.lld",
        "sysroot/aarch64-unknown-linux-musl/include/stdio.h",
        "sysroot/aarch64-unknown-linux-musl/lib/libc.a",
        "sysroot/aarch64-unknown-linux-musl/lib/crt1.o",
        "sysroot/aarch64-unknown-linux-musl/lib/rcrt1.o",
        "sysroot/aarch64-unknown-linux-musl/lib/Scrt1.o",
        "sysroot/aarch64-unknown-linux-musl/lib/crti.o",
        "sysroot/aarch64-unknown-linux-musl/lib/crtn.o",
        "sysroot/aarch64-unknown-linux-musl/relro-seal.o",
        "sysroot/aarch64-unknown-linux-musl/.violet-musl-manifest.json",
        "sdk/macosx-tbd/usr/lib/libSystem.B.tbd",
        "sdk/macosx-tbd/usr/lib/libSystem.tbd",
        "sdk/macosx-tbd/usr/lib/libc.tbd",
        "sdk/macosx-tbd/usr/lib/libm.tbd",
        "sdk/macosx-tbd/usr/lib/libiconv.tbd",
        "cargo-home/registry/config.json" if (tc_root / "cargo-home/registry/config.json").exists() else "cargo-home/registry",
    ]
    for rel in req_paths:
        if not (tc_root / rel).exists():
            problems.append(f"Missing required toolchain artifact: {rel}")

    if list((tc_root / "lib/rustlib/aarch64-unknown-linux-musl/lib").glob("libstd-*.so")):
        problems.append("libstd-*.so must be removed from rustlib/aarch64-unknown-linux-musl/lib")

    # Verify manifest SHA-256 digests
    sha_map = manifest.get("sha256") or {}
    for rel, expected_sha in sha_map.items():
        p = tc_root / rel
        if not p.is_file():
            problems.append(f"Missing sha256 target: {rel}")
        elif sha256_file(p) != expected_sha:
            problems.append(f"SHA-256 mismatch for {rel}")

    # Verify split invariants when inside .app, and inspect all Mach-Os + forbidden files + /Users leaks
    scan_roots = [tc_root] if tc_root == data_root else [tc_root, data_root]
    macho_count = 0
    for scan_root in scan_roots:
        for p in sorted(scan_root.rglob("*")):
            if p.is_symlink():
                continue
            rel = p.relative_to(scan_root).as_posix()
            if p.is_dir():
                if is_app and scan_root == tc_root and "." in p.name:
                    problems.append(f"Dotted directory inside Helpers/toolchain breaks codesign: {rel}")
                if p.name.lower() in ("test", "tests", "__pycache__", "idlelib", "tkinter"):
                    problems.append(f"Forbidden directory inside toolchain: {rel}")
                continue
            if not p.is_file():
                continue

            minfo = inspect_macho(p)
            if is_app and scan_root == tc_root and minfo is None:
                problems.append(f"Non-Mach-O regular file inside Helpers/toolchain breaks codesign: {rel}")
            if is_app and scan_root == data_root and minfo is not None:
                problems.append(f"Mach-O regular file inside Resources/toolchain: {rel}")

            if FORBIDDEN_TEST_RE.search(rel) or p.name.lower().endswith(FORBIDDEN_PY_SUFFIXES):
                # Allow .a archives inside clang builtins, rustlib, and musl sysroot (but NOT python3.12!)
                if not (p.name.endswith(".a") and ("python3.12" not in rel)):
                    problems.append(f"Forbidden file in toolchain: {rel}")

            if minfo is not None:
                macho_count += 1
                if minfo["archs"] != ["arm64"]:
                    problems.append(f"Mach-O not thin arm64 ({minfo['archs']}): {rel}")
                bad_libs = [lib for lib in minfo["all_libs"] if not lib.startswith(ALLOWED_DYLIB_PREFIXES)]
                if bad_libs:
                    problems.append(f"Non-relocated dylib deps in {rel}: {bad_libs}")
                bad_rpaths = [rp for rp in minfo["all_rpaths"] if rp.startswith("/Users/")]
                if bad_rpaths:
                    problems.append(f"Absolute /Users rpath in {rel}: {bad_rpaths}")
                if check_codesign:
                    cs = subprocess.run(["/usr/bin/codesign", "--verify", "--strict", str(p)], capture_output=True, text=True)
                    if cs.returncode != 0:
                        problems.append(f"codesign --verify failed on {rel}: {cs.stderr.strip()}")

            for uname in scan_user_paths(p, USER_PATH_RE):
                if uname == "runner":
                    continue
                if p.name == "ntpath.py" and uname == "Barney":
                    continue
                problems.append(f"Developer path '/Users/{uname}' in {rel}")

    if compile_smoke and not problems:
        problems.extend(_check_smoke_compile(tc_root))

    return {
        "passed": len(problems) == 0,
        "root": str(tc_root),
        "macho_count": macho_count,
        "problems": problems,
        "warnings": warnings,
    }


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description="Stage, pack, extract, bundle, and verify VioletOS hermetic toolchain.")
    sub = ap.add_subparsers(dest="cmd", required=True)

    p_stage = sub.add_parser("stage", help="Stage standalone hermetic arm64 toolchain")
    p_stage.add_argument("dest", nargs="?", type=Path, default=DEFAULT_STAGE_DIR)
    p_stage.add_argument("--ndk", type=Path, default=None)
    p_stage.add_argument("--rust-dir", type=Path, default=None)
    p_stage.add_argument("--python-dir", type=Path, default=None)
    p_stage.add_argument("--cmake-dir", type=Path, default=None)
    p_stage.add_argument("--dtc", type=Path, default=None)
    p_stage.add_argument("--sdk-dir", type=Path, default=None)
    p_stage.add_argument("--cargo-home", type=Path, default=None)
    p_stage.add_argument("--musl-tarball", type=Path, default=None)
    p_stage.add_argument("--fetch", action="store_true")
    p_stage.add_argument("--force", action="store_true")
    p_stage.add_argument("--skip-pip", action="store_true")

    p_pack = sub.add_parser("pack", help="Pack staged toolchain into .tar.xz or .tar.zst")
    p_pack.add_argument("source_dir", type=Path)
    p_pack.add_argument("archive_path", type=Path)
    p_pack.add_argument("--no-sha256", action="store_true")

    p_extract = sub.add_parser("extract", help="Extract and verify toolchain archive")
    p_extract.add_argument("archive_path", type=Path)
    p_extract.add_argument("dest_dir", type=Path)
    p_extract.add_argument("--sha256", default=None)

    p_bundle = sub.add_parser("bundle", help="Split-bundle toolchain into Violet Agent.app")
    p_bundle.add_argument("app_bundle", type=Path)
    p_bundle.add_argument("--source", type=Path, default=DEFAULT_STAGE_DIR)

    p_verify = sub.add_parser("verify", help="Verify staged toolchain or bundled .app toolchain")
    p_verify.add_argument("target", nargs="?", type=Path, default=DEFAULT_STAGE_DIR)
    p_verify.add_argument("--compile-smoke", action="store_true")
    p_verify.add_argument("--check-codesign", action="store_true")

    args = ap.parse_args(argv)
    if args.cmd == "stage":
        out = stage_toolchain(
            args.dest,
            ndk_dir=args.ndk,
            rust_dir=args.rust_dir,
            python_dir=args.python_dir,
            cmake_dir=args.cmake_dir,
            dtc_bin=args.dtc,
            sdk_dir=args.sdk_dir,
            cargo_home=args.cargo_home,
            musl_tarball=args.musl_tarball,
            fetch=args.fetch,
            force=args.force,
            skip_pip=args.skip_pip,
        )
        print(f"Staged hermetic toolchain at: {out}")
        return 0
    if args.cmd == "pack":
        out = pack_toolchain(args.source_dir, args.archive_path, write_sha256=not args.no_sha256)
        print(f"Packed toolchain archive: {out}")
        return 0
    if args.cmd == "extract":
        out = extract_toolchain(args.archive_path, args.dest_dir, expected_sha256=args.sha256)
        print(f"Extracted toolchain to: {out}")
        return 0
    if args.cmd == "bundle":
        info = bundle_into_app(args.app_bundle, args.source)
        print(json.dumps(info, indent=2))
        return 0
    if args.cmd == "verify":
        rep = verify_toolchain(
            args.target,
            compile_smoke=args.compile_smoke,
            check_codesign=args.check_codesign,
        )
        print(json.dumps(rep, indent=2))
        return 0 if rep["passed"] else 1
    return 2


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
