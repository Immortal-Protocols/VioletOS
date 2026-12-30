"""Compare shared geometry to the existing fast pipeline on the Mac."""
import os
from pathlib import Path
import subprocess as sp
from contextlib import ExitStack

game = Path(__file__).resolve().parent
root = game.parents[3]
mvk = root.parent / "VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK"
env = dict(os.environ, MVK_CONFIG_LOG_LEVEL="1",
           VIOLET_VULKAN_LIBRARY=str(mvk / "dynamic/dylib/macOS/libMoltenVK.dylib"))
if not (root / "build/vulkan-arrakis-renderer-fast").is_dir() or not mvk.is_dir():
    raise SystemExit(print("skipped: needs the desktop build of the Arrakis renderer (tools/vulkan/arrakis)"))
programs = []
for variant in ("fast", "reuse"):
    out = root / ("build/vulkan-arrakis-renderer-" + variant)
    exe = out / "test-closeup"
    sp.run(["clang", "-O3", "-ffast-math", "-fwrapv", "-fno-strict-aliasing",
            "-I"+str(root/"apps/lib/violet/include"), "-I"+str(mvk/"include"),
            "-I"+str(out), "-DAR_LIBRARY", "-DAR_FAST=1", "-DAR_INDIRECT=1",
            "-DAR_LINEAR=1", "-DAR_HUD=1", "-DAR_REUSE="+str(int(variant=="reuse")),
            game/"test_closeup.c", game.parent/"renderer/main.c", "-o", exe], check=True)
    programs.append(exe)

length = 720*1528*4
with ExitStack() as stack:
    pair = [stack.enter_context(sp.Popen([exe], stdout=sp.PIPE, env=env)) for exe in programs]
    try:
        for frame in range(600):
            a,b = (p.stdout.read(length) for p in pair)
            if len(a)!=length or len(b)!=length:
                raise RuntimeError(f"Missing output at frame {frame}")
            if a!=b:
                changes = [abs(x-y) for x,y in zip(a,b) if x!=y]
                raise RuntimeError(f"Frame {frame}: {len(changes)} differing channels, max delta {max(changes)}")
        if any(p.stdout.read(1) or p.wait() for p in pair):
            raise RuntimeError("Unexpected extra frames or failed exit")
    finally:
        for p in pair:
            if p.poll() is None:
                p.kill()
print("600 matched 720x1528 frames, including the rig encounter")
