"""Generate bounded, reproducible A610 resources without queue submission."""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shlex
import subprocess as sp
import sys
import tempfile

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[2]
if str(ROOT / "tools/vulkan") not in sys.path:
    sys.path.insert(0, str(ROOT / "tools/vulkan"))
import repo_paths

BUILD = ROOT / "build"
NINJA = repo_paths.ninja_bin(ROOT)
LIB = "src/freedreno/vulkan/libvulkan_freedreno.dylib"
OBJ = LIB + ".p/tu_knl_offline.cc.o"


def once(src, old, new):
    if src.count(old) != 1:
        raise RuntimeError("offline allocation interface changed: " + old)
    return src.replace(old, new)


def instrument(native, mesa, out):
    # Rebuild just the allocator, then relink in a separate output folder.
    # Leave both original Mesa trees, build objects and Vulkan probes untouched.
    src = (mesa / "src/freedreno/vulkan/tu_knl_offline.cc").read_text()
    src = once(src, "VkMemoryPropertyFlags,tu_bo_alloc_flags,",
               "VkMemoryPropertyFlags,tu_bo_alloc_flags flags,")
    src = once(src, "bo->iova=(uintptr_t)bo->map;", "track(bo, flags, name);")
    src = once(src, "free(bo->map);", "untrack(bo);free(bo->map);")
    (out / "record.cc").write_text((HERE / "record.cc").read_text() + src)
    mb = native / "mbuild"
    commands = sp.check_output([NINJA, "-t", "commands", LIB], cwd=mb, text=True)
    compile_cmd, link = [shlex.split(x) for x in commands.splitlines() if OBJ in x]
    sp.run(compile_cmd[:compile_cmd.index("-MD")] + [
        "-o", out/"record.o", "-c", out/"record.cc"], cwd=mb, check=True)
    dylib = out / "record.dylib"
    link[link.index(OBJ)] = out / "record.o"
    link[link.index(LIB)] = dylib
    sp.run(link, cwd=mb, check=True)
    return dylib


def inspect(directory, stdout):
    buffers, commands, ranges = {}, [], []
    for line in stdout.splitlines():
        if line.startswith("BO "):
            _, address, length, flags, name = line.split(" ", 4)
            pa, size = int(address, 16), int(length)
            code = name == "pipeline_suballoc"
            lo, hi = (0xf1100000, 0xf1200000) if code else (0xf2c00000, 0xf4000000)
            end = pa + ((size + 4095) & ~4095)
            if size <= 0 or pa % 4096 or not (lo <= pa < end <= hi):
                raise ValueError("allocation outside reserved range")
            if any(pa < b and a < end for a, b in ranges):
                raise ValueError("overlapping buffers")
            if code and not int(flags) & 2:
                raise ValueError("writable pipeline")
            ranges.append((pa, end))
            data = (directory / f"{pa:x}.bin").read_bytes()
            if len(data) != size:
                raise ValueError("truncated buffer")
            buffers[pa] = dict(name=name, size=size, flags=int(flags),
                               sha256=hashlib.sha256(data).hexdigest())
        elif line.startswith("IB "):
            _, address, offset, size = line.split()
            pa, offset, size = int(address, 16), int(offset), int(size)
            if (pa not in buffers or offset < 0 or size <= 0 or (offset | size) % 4
                    or offset + size > buffers[pa]["size"]):
                raise ValueError("invalid primary command range")
            commands.append(dict(base=pa, offset=offset, bytes=size))
    if not commands or not any(b["name"] == "pipeline_suballoc" for b in buffers.values()):
        raise ValueError("missing pipeline or command buffer")
    return dict(buffers=buffers, commands=commands, reserved=sum(b-a for a,b in ranges))


def run(mode, mesa, out, dylib, repeat):
    work = out / mode
    work.mkdir(exist_ok=True)
    sp.run(["clang", "-DVIOLET_OFFLINE_RECORD", "-I", mesa/"include",
            "-I", BUILD/("vulkan-"+mode), HERE.parent/mode/"main.c",
            "-o", work/"record"], check=True)
    env = dict(os.environ, VIOLET_VULKAN_LIBRARY=str(dylib), MESA_SHADER_CACHE_DISABLE="true")
    for key in ("TU_DEBUG", "MESA_VK_VERSION_OVERRIDE", "MESA_VK_DEVICE_SELECT"):
        env.pop(key, None)
    baseline = None
    for i in range(repeat):
        with tempfile.TemporaryDirectory(dir=work) as tmp:
            proc = sp.run([work/"record"], cwd=tmp, env=env, text=True,
                          capture_output=True, timeout=12)
            if proc.returncode:
                raise RuntimeError(f"{mode} rc={proc.returncode}: {proc.stdout} {proc.stderr}")
            observed = inspect(Path(tmp), proc.stdout)
            if i == 0:
                baseline = observed
                for addr in observed["buffers"]:
                    name = f"{addr:x}.bin"
                    (Path(tmp)/name).replace(work/name)
                (work/"resources.txt").write_text(proc.stdout+proc.stderr)
            elif observed != baseline:
                raise ValueError(f"{mode} capture changed at repetition {i+1}")
    print(f"{mode}: {repeat} identical captures, {len(baseline['buffers'])} allocations, "
          f"{baseline['reserved']} bytes reserved. No submission.")
    return baseline


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--legacy", action="store_true")
    parser.add_argument("--repeat", type=int, default=5)
    args = parser.parse_args()
    if args.repeat < 2:
        parser.error("two or more repetitions required")
    ver = "24.3.4" if args.legacy else "26.3.3"
    native = BUILD / "turnip-native" if args.legacy else repo_paths.turnip_modern_dir(ROOT)
    mesa = native / ("mesa-"+ver)
    out = BUILD / ("vulkan-record-"+ver)
    out.mkdir(parents=True, exist_ok=True)
    summary = out / "results.json"
    summary.unlink(missing_ok=True)
    dylib = instrument(native, mesa, out)
    modes = ["probe", "triangle"]
    if not args.legacy:
        modes.append("dynamic")
    results = {m:run(m,mesa,out,dylib,args.repeat) for m in modes}
    summary.write_text(json.dumps(dict(mesa=ver, repeats=args.repeat, submitted=False,
                                       recordings=results), indent=2)+"\n")


if __name__ == "__main__":
    main()
