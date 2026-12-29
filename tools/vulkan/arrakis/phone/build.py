"""Locally compile the trusted mesh renderer and sign only its verified recording."""

import argparse
import hashlib
import json
import struct
import subprocess as sp
import sys
import tempfile
import time
from pathlib import Path

here = Path(__file__).resolve().parent
src = here.parent
root = src.parents[2]
out = root / "build/arrakis-phone"
out.mkdir(exist_ok=True)
sys.path.insert(0, str(root / "tools/vulkan/app-trust"))
import importlib.util

spec = importlib.util.spec_from_file_location(
    "mesh_trust", root / "tools/vulkan/app-trust/sign.py"
)
trust = importlib.util.module_from_spec(spec)
spec.loader.exec_module(trust)
sha = lambda x: hashlib.sha256(x).hexdigest()


def pack(c, height=1528):
    if height not in (1528, 1600):
        raise ValueError("unsupported game canvas")
    m = json.loads((c / "arrakis.json").read_text())
    raw = (c / "arrakis.fixed").read_bytes()
    if not (
        sha(raw) == m["fixture_sha256"]
        and m["sysmem"]
        and m["reproduced_captures"] >= 2
        and m["format"] == "BGRA8"
    ):
        raise ValueError("bad capture")
    if [r["label"] for r in m["mutable_ranges"]] != [
        "opaque_vertices",
        "alpha_vertices",
        "additive_vertices",
        "wash_vertices",
        "uniforms",
        "sky_texture",
        "hud_texture",
        "draw_counts",
    ]:
        raise ValueError("incorrect input order")
    mutable = [(r["base"], r["bytes"]) for r in m["mutable_ranges"]]
    cmds = [(r["base"] + r["offset"], r["bytes"]) for r in m["commands"]]
    output = m["readback"]
    if (m["width"], m["height"], output["bytes"], output["row_pitch"]) != (
        720,
        height,
        3072 * height,
        3072,
    ):
        raise ValueError("unexpected output layout")
    for r in m["mutable_ranges"]:
        if m["buffers"][str(r["buffer"])]["name"] != "vkAlloc()":
            raise ValueError("unexpected writable allocation")
    for r in m["commands"]:
        if m["buffers"][str(r["base"])]["name"] != "cmd cs":
            raise ValueError("unexpected command buffer")
    limit = max(r["base"] + r["bytes"] for r in m["clear_ranges"]) - 0xF2C00000
    fixed = sorted(
        (a, w)
        for a, w in struct.iter_unpack("<II", raw)
        if not any(b <= a < b + n for b, n in mutable)
    )
    payload = b"".join(struct.pack("<II", *pair) for pair in cmds + mutable + fixed)
    msg = (
        struct.pack(
            "<8s6I32s",
            b"VKM4A610",
            m["width"],
            m["height"],
            limit,
            output["base"],
            len(cmds),
            len(mutable),
            hashlib.sha256(payload).digest(),
        )
        + payload
    )
    if len(msg) + 64 > 262144:
        raise ValueError("mesh exceeds staging capacity")
    return msg


def run(*cmd):
    sp.run(list(map(str, cmd)), check=True)


def prepare_program(out, driver, recorder, height, inputs=(), *, driver_builder=None):
    """Record a locally built trusted renderer twice and bind its exact layout."""
    def capture(check):
        run(
            sys.executable,
            src / "capture/capture.py",
            "--sysmem",
            "--bgra",
            "--pitch",
            "3072",
            "--width",
            "720",
            "--height",
            height,
            "--renderer",
            recorder,
            "--out",
            check,
            *inputs,
        )
        return pack(check, height)

    with tempfile.TemporaryDirectory(dir=out) as d:
        recording = Path(d) / "record"
        msg = capture(recording)
        if capture(Path(d) / "check") != msg:
            raise RuntimeError("independent capture differs")
        if driver_builder is None:
            run(sys.executable, src / "capture/build_hook.py", "--capture", recording, "--out", driver)
        else:
            driver_builder(recording, driver)
    sig = trust.program_signer()(msg)
    (out / "program.vkm").write_bytes(msg + sig)
    (out / "mesh.S").write_text(
        '.section .rodata\n.balign 8\n.global program_start,program_end\nprogram_start:\n.incbin "'
        + str(out / "program.vkm")
        + '"\nprogram_end:\n'
    )
    return msg


def build():
    start = time.monotonic()
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument(
        "--hud", action="store_true", help="Use native resolution linear HUD"
    )
    cli.add_argument("--bench", action="store_true", help="Run the repeatable chase instead of interactive play")
    cli.add_argument("--fast", action="store_true", help="Specialize shaders at full HUD resolution")
    cli.add_argument("--closeup", action="store_true", help="Benchmark a straight run through the rig encounter without steering or saving")
    cli.add_argument("--reuse", action="store_true", help="Upload shared grid and quad corners once on the fast renderer")
    cli.add_argument("--shots", action="store_true", help="Hold matching browser replay poses for capture, without saving or timing")
    cli.add_argument("--detail",action="store_true",help="Test procedural dunes, shell and full-density throat")
    args = cli.parse_args()
    if args.detail:
        args.reuse=True
    if args.shots:
        args.closeup=True
    if args.reuse:
        args.fast = True
    if args.closeup:
        args.bench = True
    if args.fast:
        args.hud = True
    variant = "detail" if args.detail else "reuse" if args.reuse else "fast" if args.fast else "hud" if args.hud else "linear"
    generated = root / f"build/vulkan-arrakis-renderer-{variant}"
    driver = root / f"build/arr-{variant}-driver"
    run(sys.executable, src / "game/prepare.py", *(["--detail"] if args.detail else []))
    game = src / "game"
    run(
        "clang",
        "-O2",
        "-ffast-math",
        "-fwrapv",
        "-I" + str(root / "apps/lib/violet/include"),
        game / "export.c",
        "-o",
        game / "build/export",
    )
    run(game / "build/export", "steer", game / "build/steer.frame")
    run(sys.executable, src / "renderer/build.py", "--" + variant)

    msg = prepare_program(out, driver, generated / "arrakis-record", 1528,
                          [src / "game/build/steer.frame"])
    sys.path.insert(0, str(root / "tools"))
    import build_initfs
    import elf_check
    import vbundle

    clang, flags, link, tail = build_initfs.c_toolchain("aarch64")
    runtime = root / "build/vulkan-cross/runtime/mbuild/lib"
    binary = out / "main"
    cmd = [
        clang,
        *flags,
        "-O3",
        "-D_GNU_SOURCE",
        "-DAR_LIBRARY",
        *(["-DAR_SHOTS=1"] if args.shots else []),
        *(["-DAR_CLOSEUP=1"] if args.closeup else []),
        *(["-DAR_BENCH=1"] if args.bench else []),
        *(["-DAR_DETAIL=1"] if args.detail else []),
        *(["-DAR_REUSE=1"] if args.reuse else []),
        *(["-DAR_FAST=1"] if args.fast else []),
        "-DAR_INDIRECT=1",
        "-DAR_LINEAR=1",
        f"-DAR_HUD={int(args.hud)}",
        "-ffast-math",
        "-fno-math-errno",
        "-fno-strict-aliasing",
        "-fwrapv",
        "-DVIOLET_MESH_PHONE",
        "-I" + str(root / "apps/lib/violet/include"),
        "-I"
        + str(root.parent / "VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK/include"),
        "-I" + str(src / "renderer"),
        "-I" + str(generated),
        *link,
        src / "game/phone.c",
        src / "renderer/main.c",
        here / "client.c",
        out / "mesh.S",
        root / "tools/vulkan/cross/entry.c",
        "-Wl,--build-id=sha1",
        "-Wl,--gc-sections",
        "-Wl,--strip-all",
        "-Wl,-Map," + str(out / "link.map"),
        "-Wl,--start-group",
        "-Wl,--whole-archive",
        driver / "libturnip-arrakis.a",
        "-Wl,--no-whole-archive",
        runtime / "libc++.a",
        runtime / "libc++abi.a",
        runtime / "libunwind.a",
        *tail,
        "-lz",
        "-Wl,--end-group",
        "-o",
        binary,
    ]
    run(*cmd)
    data = binary.read_bytes()
    issues = elf_check.problems(elf_check.inspect(data, "aarch64"))
    if issues:
        raise ValueError(issues)
    with tempfile.TemporaryDirectory(dir=out) as d:
        app = Path(d) / "main"
        app.write_bytes(data)
        app.chmod(0o755)
        blob = vbundle.pack_bundle(Path(d), "main", "caps: audio-out\n")
    (out / "arrakis.vbdl").write_bytes(blob)
    result = dict(
        variant=variant,
        benchmark=args.bench,
        closeup=args.closeup,
        shots=args.shots,
        allocation_bytes=struct.unpack_from("<I", msg, 16)[0],
        bytes=len(blob),
        sha256=sha(blob),
        tag=msg[32:36].hex(),
        program_bytes=len(msg) + 64,
        seconds=time.monotonic() - start,
    )
    (out / "bundle.json").write_text(json.dumps(result, indent=2) + "\n")
    print(result)


if __name__ == "__main__":
    build()
