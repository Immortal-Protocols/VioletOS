"""Capture one trusted Arrakis Vulkan renderer with deterministic A610 BO addresses."""

import argparse
import hashlib
import importlib.util
import json
import os
import struct
import subprocess
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[3]


def load_record():
    spec = importlib.util.spec_from_file_location(
        "arrakis_record", HERE.parents[1] / "record/run.py"
    )
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def instrument(out):
    record = load_record()
    private = out / "instrument"
    private.mkdir()
    code = (record.HERE / "record.cc").read_text()
    assert code.count("0xf4000000") == 1
    code = code.replace("0xf4000000", "0xf3c00000").replace("0xf1200000", "0xf1120000")
    code += "\n" + (HERE / "record_hooks.cc").read_text()
    (private / "record.cc").write_text(code)
    record.HERE = private
    native = ROOT / "build/turnip-modern"
    return record, record.instrument(native, native / "mesa-26.3.3", private)


def metadata(record, directory, stdout, width, height, pitch=None):
    if pitch is None:
        pitch = width * 4
    if pitch < width * 4 or pitch % 4 or pitch > 4096:
        raise ValueError("invalid pitch")
    image = record.inspect(directory, stdout)
    ranges = []
    readbacks = []
    for line in stdout.splitlines():
        parts = line.split()
        if parts and parts[0] in ("MUTABLE", "READBACK"):
            if parts[0] == "MUTABLE":
                _, label, address, length = parts
            else:
                _, address, length = parts
                label = "color_readback"
            address, length = int(address, 16), int(length)
            found = [
                (base, bo)
                for base, bo in image["buffers"].items()
                if base <= address and address + length <= base + bo["size"]
            ]
            if len(found) != 1 or length <= 0:
                raise ValueError("metadata range outside a single tracked BO")
            base, bo = found[0]
            if bo["name"] == "pipeline_suballoc":
                raise ValueError("mutable/readback metadata in executable BO")
            item = dict(
                label=label,
                base=address,
                buffer=base,
                offset=address - base,
                bytes=length,
            )
            (ranges if parts[0] == "MUTABLE" else readbacks).append(item)
    if len(readbacks) != 1 or readbacks[0]["bytes"] != pitch * height:
        raise ValueError("one explicit packed color readback required")
    if len({r["label"] for r in ranges}) != len(ranges):
        raise ValueError("duplicate mutable label")
    for base, bo in image["buffers"].items():
        if (
            bo["name"] != "pipeline_suballoc"
            and base + ((bo["size"] + 4095) & ~4095) > 0xF3C00000
        ):
            raise ValueError("data exceeds16MiB")
    if image["reserved"] > 18 * 1024 * 1024:
        raise ValueError("allocation budget exceeds18MiB")
    return dict(
        **image,
        mutable_ranges=ranges,
        readback=dict(**readbacks[0], row_pitch=pitch),
        width=width,
        height=height,
        format="RGBA8",
        hardware_replay=False,
    )


def main():
    p = argparse.ArgumentParser()
    p.add_argument("--renderer", type=Path, required=True)
    p.add_argument("--out", type=Path, required=True)
    p.add_argument("--width", type=int, default=360)
    p.add_argument("--height", type=int, default=764)
    p.add_argument("--repeat", type=int, default=3)
    p.add_argument("--pitch", type=int)
    p.add_argument("--bgra", action="store_true")
    p.add_argument("--sysmem", action="store_true")
    p.add_argument("renderer_args", nargs="*")
    a = p.parse_args()
    if a.repeat < 2:
        p.error("at least two independent captures required")
    out = a.out.resolve()
    out.mkdir(parents=True, exist_ok=True)
    if any(out.iterdir()):
        p.error("output must be empty")
    record, dylib = instrument(out)
    env = dict(
        os.environ, VIOLET_VULKAN_LIBRARY=str(dylib), MESA_SHADER_CACHE_DISABLE="true"
    )
    for key in ("TU_DEBUG", "MESA_VK_VERSION_OVERRIDE", "MESA_VK_DEVICE_SELECT"):
        env.pop(key, None)
    if a.sysmem:
        env["TU_DEBUG"] = "sysmem"
    baseline = None
    for i in range(a.repeat):
        dest = out / f"run{i}"
        dest.mkdir()
        proc = subprocess.run(
            [str(a.renderer.resolve()), *a.renderer_args],
            cwd=dest,
            env=env,
            text=True,
            capture_output=True,
            timeout=120,
        )
        (dest / "resources.txt").write_text(proc.stdout)
        (dest / "stderr.txt").write_text(proc.stderr)
        if proc.returncode:
            raise RuntimeError(
                f"renderer exited{proc.returncode}: {proc.stderr[-1000:]}"
            )
        meta = metadata(record, dest, proc.stdout, a.width, a.height, a.pitch)
        if a.bgra:
            meta["format"] = "BGRA8"
        if baseline is None:
            baseline = meta
        elif meta != baseline:
            raise ValueError(f"capture changed on repetition{i + 1}")
    memory = {
        base: (out / "run0" / f"{base:x}.bin").read_bytes()
        for base in baseline["buffers"]
    }
    sparse = b"".join(
        struct.pack("<II", base + i * 4, w)
        for base, b in memory.items()
        for i, (w,) in enumerate(struct.iter_unpack("<I", b))
        if w
    )
    (out / "arrakis.fixed").write_bytes(sparse)
    baseline.update(
        sysmem=a.sysmem,
        clear_ranges=[
            dict(base=base, bytes=(bo["size"] + 4095) & ~4095)
            for base, bo in baseline["buffers"].items()
        ],
        fixture_sha256=hashlib.sha256(sparse).hexdigest(),
        fixture_bytes=len(sparse),
        renderer_sha256=hashlib.sha256(a.renderer.read_bytes()).hexdigest(),
        reproduced_captures=a.repeat,
    )
    (out / "arrakis.json").write_text(json.dumps(baseline, indent=2) + "\n")
    print(
        json.dumps(
            dict(
                output=str(out),
                footprint=baseline["reserved"],
                fixed_bytes=len(sparse),
                mutable_ranges=baseline["mutable_ranges"],
                readback=baseline["readback"],
                repeated=a.repeat,
            ),
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
