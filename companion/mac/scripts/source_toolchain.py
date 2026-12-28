"""Supply Xcode builds with the same standalone tools used by locked chat builds."""
from __future__ import annotations

import fcntl
from pathlib import Path
import shutil
import subprocess
import tempfile

import bundle_toolchain as bt
from mac_build_utils import sha256_file

# Pin independently of the app being built. Only the compiler tree is imported.
URL = "https://downloads.tellviolet.com/mac/Violet-Agent-1.4.12-macos-arm64.dmg"
SHA256 = "e060ba9be401720aafd6ec632751df1bb511b1c5b435ddf1b3e833d3dcae4006"


def unpack(app: Path, target: Path) -> None:
    # Resources mirrors the standalone tree. Materialize its links into Helpers
    # while preserving internal aliases (clang++, python3, etc.).
    subprocess.run(["/usr/bin/rsync", "-a", "--copy-unsafe-links",
                    str(app / bt.APP_TOOLCHAIN_DATA_REL) + "/", str(target)], check=True)
    # This separately signed interpreter exists only in Helpers.
    shutil.copy2(app / bt.APP_TOOLCHAIN_REL / "bin/python-speech", target / "bin/python-speech")


def fetch(work: Path, target: Path) -> None:
    print(f"Downloading compiler tools from {URL} (764 MiB)", flush=True)
    dmg = work / "compiler.dmg"
    subprocess.run(["/usr/bin/curl", "--proto", "=https", "-fsSL", "--retry", "2",
                    "-o", str(dmg), URL], check=True)
    if sha256_file(dmg) != SHA256:
        raise SystemExit("Violet compiler disk image checksum mismatch")
    mount = work / "volume"
    subprocess.run(["/usr/bin/hdiutil", "attach", "-readonly", "-nobrowse",
                    "-mountpoint", str(mount), str(dmg)], check=True)
    try:
        app = mount / "Violet Agent.app"
        subprocess.run(["/usr/bin/codesign", "--verify", "--deep", "--strict",
                        '-R=anchor apple generic and certificate leaf[subject.OU] = "3UGCLFLDJ6"',
                        str(app)], check=True)
        unpack(app, target)
    finally:
        subprocess.run(["/usr/bin/hdiutil", "detach", str(mount)], check=True)


def ensure(dest: Path) -> None:
    dest.parent.mkdir(parents=True, exist_ok=True)
    with (dest.parent / "source.lock").open("a") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        if dest.exists():
            report = bt.verify_toolchain(dest)
            if not report["passed"]:
                raise SystemExit(f"Invalid toolchain at {dest}. Re-stage with bundle_toolchain.py stage --force. "
                                 + "; ".join(report["problems"][:3]))
            return
        with tempfile.TemporaryDirectory(dir=dest.parent) as tmp:
            staged = Path(tmp) / "staged"
            fetch(Path(tmp), staged)
            print("Verifying the compiler tools and building test programs", flush=True)
            report = bt.verify_toolchain(staged, compile_smoke=True)
            if not report["passed"]:
                raise SystemExit("Compiler verification failed: " + "; ".join(report["problems"][:3]))
            staged.rename(dest)


if __name__ == "__main__":
    ensure(bt.DEFAULT_STAGE_DIR)
