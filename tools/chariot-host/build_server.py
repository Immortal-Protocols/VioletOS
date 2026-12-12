#!/usr/bin/env python3
"""Cross-build a static trial server for the preflighted Chariot architecture."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import build_initfs
import build_python
import violet_toolchain as tc


def prepare(workspace, arch):
    """Install SQLite's target C headers while setting up a fresh trial workspace."""
    build_initfs.toolchain(arch + "-unknown-linux-musl")
    with tempfile.TemporaryDirectory(dir=workspace) as stage:
        source = build_python.fetch(build_python.MUSL, Path(stage))
        destination = workspace / "server-sysroot" / arch
        subprocess.run(["make", f"ARCH={arch}", "prefix=/", f"DESTDIR={destination}", "install-headers"],
                       cwd=source, stdout=subprocess.DEVNULL, check=True)


def build(source, workspace, arch):
    target = arch + "-unknown-linux-musl"
    rustc, lld = build_initfs.toolchain(target)
    clang = tc.find_llvm_bin("clang", repo=ROOT)
    ar = tc.find_llvm_bin("llvm-ar", repo=ROOT)
    if clang is None or ar is None:
        sys.exit("Install the hermetic toolchain or Android NDK for its LLVM cross-compiler and archiver")
    cargo = tc.find_cargo(rustc, repo=ROOT) or (rustc.parent / "cargo")
    prepared = workspace / "server-sysroot" / arch
    hermetic_sysroot = tc.find_musl_sysroot(arch, repo=ROOT)
    sysroot = os.environ.get("VIOLET_SERVER_SYSROOT") or (str(prepared) if prepared.is_dir() else None)
    if not sysroot and hermetic_sysroot is not None:
        sysroot = str(hermetic_sysroot)
    if not sysroot and arch == "aarch64":
        sysroot = str(ROOT / "build/open-toolchain/aarch64/sysroot")
    if not sysroot or not (Path(sysroot) / "include/stdio.h").exists():
        sys.exit("Set VIOLET_SERVER_SYSROOT to the target architecture's musl sysroot")
    key = target.replace("-", "_")
    key_dir = hashlib.sha256(os.fsencode(source)).hexdigest()[:16]
    artifacts = workspace / "target/server" / key_dir
    cargo_home = workspace / ".cargo-home"
    env = tc.apply_build_env(
        os.environ,
        arch="aarch64" if arch == "aarch64" else arch,
        rust_target=target,
        repo=ROOT,
        cargo_home=cargo_home if cargo_home.is_dir() else None,
    )
    if not env.get("CARGO_HOME"):
        env["CARGO_HOME"] = str(cargo_home)
    env.update({
        "RUSTC": str(rustc),
        "VIOLET_HOST_RUSTC": str(rustc),
        "CARGO_TARGET_DIR": str(artifacts),
        f"CC_{key}": str(clang),
        f"AR_{key}": str(ar),
        f"CFLAGS_{key}": f"--target={target} --sysroot={sysroot}",
        f"CARGO_TARGET_{key.upper()}_LINKER": str(lld),
        f"CARGO_TARGET_{key.upper()}_RUSTFLAGS": "-C linker-flavor=ld.lld -C target-feature=+crt-static",
    })
    result = subprocess.run([cargo, "build", "--locked", "--offline", "--release",
                             "--bins", "--message-format=json-render-diagnostics", "--target", target,
                             "--manifest-path", source / "Cargo.toml"], env=env, stdout=subprocess.PIPE,
                            text=True, check=True)
    messages = (json.loads(line) for line in result.stdout.splitlines())
    binaries = [Path(m["executable"]) for m in messages if m.get("executable") and "bin" in m["target"]["kind"]]
    if len(binaries) != 1:
        sys.exit("A trial server crate must define one binary")
    return binaries[0]


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("--prepare", action="store_true")
    p.add_argument("source", type=Path)
    p.add_argument("arch", choices=("aarch64", "x86_64"))
    args = p.parse_args()
    if args.prepare:
        prepare(args.source.resolve(), args.arch)
    else:
        print(build(args.source.resolve(), Path.cwd(), args.arch))
