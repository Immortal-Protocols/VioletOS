#!/usr/bin/env python3
"""The readings the emulator cannot give, on a spare phone (docs/open-runtime-instances.md).

    VIOLET_USB_PORT=list build/moto-debug              # find the phone's port
    python3 tools/measure_rt/phone_readings.py --port PORT [--label NAME]

The phone runs its own image, with one Open Runtime: the emulator's numbers
for each extra runtime are multiples of what one runtime costs, so these are
the calibration they need on real hardware:

1. rtbench (tools/measure_rt/apps/rtbench): system call, pipe round trip,
   page fault, fork, /tmp, /data and TCP throughput, pushed into /apps over
   USB (`moto-package open-push`, gone at the next restart) and started
   (`open-run`); its lines come back through the Open Runtime's log
   (`open-log`). Compare them with the emulator's rtbench lines.
2. The runtime's own account from the same log: its heap and the pool
   (`ready: ... MiB for apps`, `stats: ... heap ... free blocks`), and, with an
   image built with VIOLET_LOOP_METER=1, its loop at idle.
3. rtidle started N times (`--idle-apps N`): how the pool and the idle loop
   change with more apps waiting, the closest a one-runtime phone comes to
   the per-runtime idle cost.

Battery and heat: with `--minutes M` it samples moto-debug's status every
30 s for M minutes with the phone idle on Home (screen off if you turn it
off), so a drain rate can be read from the battery level words.

Nothing here flashes or changes the phone beyond the pushed apps, which go at
its next restart. It needs USB Diagnostics access (docs/developing-on-your-violet.md).
Results: build/measure_rt/phone-LABEL.json.
"""
import argparse
import json
import os
import re
import subprocess
import sys
import time
from pathlib import Path
from tempfile import TemporaryDirectory

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
APPS = Path(__file__).resolve().parent / "apps"


def tool(name, *args, env, stdin=None, check=True):
    return subprocess.run([str(ROOT / "build" / name), *args], env=env, stdin=stdin, capture_output=True, text=stdin is None,
                          check=check, timeout=120)


def log(env):
    return tool("moto-package", "open-log", env=env, check=False).stdout


def push(app, env):
    import build_initfs
    with TemporaryDirectory() as tmp:
        binary = Path(tmp) / app
        build_initfs.build_c(APPS / app, binary, "aarch64")
        for _ in range(10):
            with binary.open("rb") as f:
                if tool("moto-package", f"open-push={app}", env=env, stdin=f, check=False).returncode == 0:
                    return True
            time.sleep(3)
    return False


def lines_since(env, old, pattern, timeout):
    deadline, got = time.monotonic() + timeout, []
    while time.monotonic() < deadline:
        for line in log(env).splitlines():
            if re.search(pattern, line) and line not in old and line not in got:
                got.append(line)
        if any("rtbench: done" in l for l in got):
            break
        time.sleep(2)
    return got


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--port", required=True)
    ap.add_argument("--label", default="phone")
    ap.add_argument("--idle-apps", type=int, default=4)
    ap.add_argument("--minutes", type=float, default=0)
    args = ap.parse_args()
    env = dict(os.environ, VIOLET_USB_PORT=args.port)
    out = {"label": args.label, "when": time.strftime("%Y-%m-%d %H:%M:%S")}
    out["status_before"] = tool("moto-debug", env=env, check=False).stdout
    old = set(log(env).splitlines())
    out["runtime_lines"] = [l for l in old if re.search(r"ready: |stats: |memory: |apps: up to", l)][-20:]
    # 1. rtbench.
    if push("rtbench", env):
        tool("moto-package", "open-run=/apps/rtbench", env=env)
        out["rtbench"] = lines_since(env, old, r"rtbench: ", 300)
    # 3. Idle apps.
    if args.idle_apps and push("rtidle", env):
        before = set(log(env).splitlines())
        for _ in range(args.idle_apps):
            tool("moto-package", "open-run=/apps/rtidle", env=env, check=False)
            time.sleep(2)
        time.sleep(35)  # one 30-second stats line with them running
        out["idle_lines"] = [l for l in log(env).splitlines() if l not in before and re.search(r"stats: |rtidle|started ", l)]
    # Battery and heat.
    if args.minutes:
        samples = []
        end = time.monotonic() + args.minutes * 60
        while time.monotonic() < end:
            samples.append({"t": time.time(), "status": tool("moto-debug", env=env, check=False).stdout})
            time.sleep(30)
        out["status_samples"] = samples
    out["status_after"] = tool("moto-debug", env=env, check=False).stdout
    path = ROOT / f"build/measure_rt/phone-{args.label}.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(out, indent=1))
    print(path)
    for line in out.get("rtbench", []):
        print(line)


if __name__ == "__main__":
    main()
