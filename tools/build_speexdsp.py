#!/usr/bin/env python3
"""Build the vendored R4 SpeexDSP echo canceller for AArch64 Linux/musl."""
from pathlib import Path
import argparse
import json
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import violet_toolchain as tc

SOURCE = ROOT / "apps/open/agent/vendor/speexdsp"
UNITS = ("fftwrap", "mdf", "smallft")


def build(out):
    out = Path(out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    clang = tc.find_llvm_bin("clang", repo=ROOT)
    ar = tc.find_llvm_bin("llvm-ar", repo=ROOT)
    if clang is None or ar is None:
        raise SystemExit("speaker-aec needs the hermetic LLVM toolchain or Android NDK (clang and llvm-ar)")
    sysroot = tc.find_musl_sysroot("aarch64", repo=ROOT)
    if sysroot is None:
        import build_python
        target = build_python.TARGETS["aarch64"]
        if not (target.sysroot / "include/stdlib.h").is_file():
            build_python.build_musl(target)
        sysroot = target.sysroot
    if not (sysroot / "include/stdlib.h").is_file():
        raise SystemExit("speaker-aec needs the AArch64 musl headers; build tools/build_python.py musl")
    flags = ["--target=aarch64-linux-musl", f"--sysroot={sysroot}",
             "-march=armv8-a", "-mno-outline-atomics", "-O3", "-fPIC",
             "-fno-stack-protector", "-U_FORTIFY_SOURCE", "-DEXPORT=",
             "-DFLOATING_POINT", "-DUSE_SMALLFT",
             f"-ffile-prefix-map={ROOT}=/violet", f"-ffile-prefix-map={out}=/violet-out",
             "-I" + str(SOURCE / "include"), "-I" + str(SOURCE / "libspeexdsp")]
    objects = []
    for unit in UNITS:
        obj = out / (unit + ".o")
        subprocess.run([str(clang), *flags, "-c", str(SOURCE / "libspeexdsp" / (unit + ".c")), "-o", str(obj)], check=True)
        objects.append(obj)
    archive = out / "libspeexdsp.a"
    # Replace rather than append so no stale translation unit survives a recipe change.
    archive.unlink(missing_ok=True)
    subprocess.run([str(ar), "rcsD", str(archive), *map(str, objects)], check=True)
    print(json.dumps({"archive": str(archive), "target": "aarch64-unknown-linux-musl",
                      "mode": "floating-point smallft", "units": list(UNITS)}))
    return archive


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--out-dir", type=Path, required=True)
    build(parser.parse_args().out_dir)


if __name__ == "__main__":
    main()
