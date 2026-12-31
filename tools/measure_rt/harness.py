#!/usr/bin/env python3
"""Measure what several Open Runtimes cost (docs/open-runtime-instances.md).

    python3 tools/measure_rt/harness.py run --profile pure --counts 1,2,3,4,6,8,12 \
        --states idle,one,mix --repeats 3 --mode hvf --out data/open-runtime-instances/pure
    python3 tools/measure_rt/harness.py run --profile pure --counts 1 --states idle --repeats 1 --mode icount ...

Each run is one boot of the measurement image (tools/measure_rt/build.sh) in
QEMU, with N runtimes from boot, in one of three states, driven by
session.py through guest RAM. Modes: `hvf` (Apple's hypervisor: wall times,
QEMU's CPU time), `icount` (TCG with -icount shift=0 and insn_plugin.c:
instruction counts that do not depend on the Mac's load). Every boot takes
the shared heavy-job lock (lockf -k -t 2700 /tmp/violet-heavy.lock), so no
other session's build or test runs while it measures, and runs anyway when the
wait runs out (and says so in its result).

Writes one JSON file per boot; analyze.py makes the tables.
"""
import argparse
import fcntl
import json
import os
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
HERE = Path(__file__).resolve().parent
LOCK = "/tmp/violet-heavy.lock"
BENCH_PORT = 18555

# The apps of each state, per runtime count (runtime 0 always has Home).
MIX = ["/apps/ladybird", "/apps/music", "/apps/calculator"]


def launches(state, count):
    """What each runtime runs, by index: idle (nothing but Home in runtime 0),
    one (one app in every runtime: rtidle, an app that waits), mix (Home,
    Ladybird, Music and a small Agent-style app, spread over the runtimes
    as the split would place them, the rest one app each)."""
    if state == "idle":
        return {}
    if state == "one":
        return {k: ["/apps/rtidle"] for k in range(count)}
    if state == "mix":
        plan = {k: [] for k in range(count)}
        # With three or more: Ladybird in runtime 2 (OPEN_JIT's place), Music and
        # the small app in runtime 1 (OPEN_APP's), as #569 places them.
        if count == 1:
            plan[0] = MIX[:]
        elif count == 2:
            plan[1] = MIX[:]
        else:
            plan[2] = ["/apps/ladybird"]
            plan[1] = ["/apps/music", "/apps/calculator"]
            for k in range(3, count):
                plan[k] = ["/apps/rtidle"]
        return {k: v for k, v in plan.items() if v}
    raise SystemExit(f"unknown state {state}")


def bench_server(stop):
    """The far end of rtbench's TCP test: 4 MiB to each connection, then read to EOF."""
    s = socket.socket()
    s.setsockopt(socket.SOL_SOCKET, socket.SO_REUSEADDR, 1)
    s.bind(("127.0.0.1", BENCH_PORT))
    s.listen(8)
    s.settimeout(0.5)
    block = b"\xa5" * (1 << 16)
    while not stop.is_set():
        try:
            c, _ = s.accept()
        except socket.timeout:
            continue
        def serve(c):
            try:
                for _ in range(64):
                    c.sendall(block)
                while c.recv(1 << 16):
                    pass
            except OSError:
                pass
            finally:
                c.close()
        threading.Thread(target=serve, args=(c,), daemon=True).start()
    s.close()


def take_lock():
    """lockf -k -t 2700: wait up to 45 minutes for the heavy-job lock, then run anyway."""
    f = open(LOCK, "a+")
    deadline = time.monotonic() + 2700
    while True:
        try:
            fcntl.lockf(f, fcntl.LOCK_EX | fcntl.LOCK_NB)
            return f, True
        except OSError:
            if time.monotonic() > deadline:
                return f, False
            time.sleep(2)


def load():
    out = subprocess.run(["sysctl", "-n", "vm.loadavg"], capture_output=True, text=True).stdout.strip("{} \n").split()
    return [float(x) for x in out[:3]]


def seed_disk(image, work):
    """One boot that formats /data, so every measured boot starts from the same disk."""
    disk = work / "seed.disk"
    if disk.exists():
        return disk
    plan = {"count": 1, "state": "idle", "launches": {}, "settle_s": 5, "idle_s": 1}
    boot(image, plan, work / "seed.json", disk, "hvf", work)
    return disk


PEEK = ["check_failed", "stop_caller", "open_setup", "open_fault", "last_fault", "mrt_on", "mrt_mapped", "mrt_want", "next_slot"]


def peeks(image):
    """The supervisor's own words a failed boot leaves (memory.h check_failed,
    stop_caller...), as guest physical addresses: the root task's window is at
    0x40400000 (targets/board/qemu64.json), its image linked at 0x100000."""
    import glob
    nm = sorted(glob.glob(str(Path.home() / "Library/Android/sdk/ndk/*/toolchains/llvm/prebuilt/*/bin/llvm-nm")))
    if not nm:
        return {}
    out = subprocess.run([nm[-1], str(image / "root.elf")], capture_output=True, text=True).stdout
    found = {}
    for line in out.splitlines():
        parts = line.split()
        if len(parts) == 3 and parts[2] in PEEK:
            found[parts[2]] = int(parts[0], 16) - 0x100000 + 0x40400000
    return found


def code_tags(image):
    """The first 16 bytes of each package's code (at 0x100000 in its process),
    which the plugin reports for an address space it cannot name otherwise."""
    tags = {}
    for f in sorted((image / "packages").glob("*.vpk")):
        tags[f.read_bytes()[24:40].hex()] = f.stem
    tags[(image / "root.bin").read_bytes()[:16].hex()] = "supervisor"
    return tags


def boot(image, plan, out, disk, mode, work, plugin=None):
    plan = dict(plan, peek=peeks(image))
    tmp = Path(tempfile.mkdtemp(prefix="mrt-", dir=work))
    img = tmp / "image"
    img.mkdir()
    for name in ("qemu64.bin", "qemu64.json", "initfs.cpio"):
        (img / name).symlink_to(image / name)
    env = dict(os.environ, VIOLET_ARCH="aarch64", VIOLET_QEMU_RAM_GIB="4", MRT_PLAN=json.dumps(plan), MRT_OUT=str(out),
               VIOLET_NET_HOSTS=json.dumps({"bench.local": f"127.0.0.1:{BENCH_PORT}"}))
    extra = ["-device", "loader,addr=0x49330000,data=0x5154524d,data-len=4",
             "-device", f"loader,addr=0x49330004,data={plan['count']},data-len=4"]
    if mode == "icount":
        env["VIOLET_EMULATOR_ACCEL"] = "tcg"
        extra += ["-icount", "shift=0,align=off,sleep=off"]
        if plugin:
            trigger, plugin_out = tmp / "trigger", tmp / "plugin.jsonl"
            trigger.write_text("0")
            extra += ["-plugin", f"{plugin},out={plugin_out},trigger={trigger}"]
            env.update(MRT_TRIGGER=str(trigger), MRT_PLUGIN_OUT=str(plugin_out))
    else:
        env["VIOLET_EMULATOR_ACCEL"] = mode
    env["VIOLET_QEMU_EXTRA"] = json.dumps(extra)
    # The measured disk: a copy of the seed (an APFS clone), with its root key and package volume.
    run_disk = tmp / "guest.disk"
    if disk.exists():
        for suffix in ("", ".rootkey", ".packages"):
            if Path(str(disk) + suffix).exists():
                subprocess.run(["cp", "-c", str(disk) + suffix, str(run_disk) + suffix], check=True)
        env["VIOLET_EMULATOR_DISK"] = str(run_disk)
    else:
        env["VIOLET_EMULATOR_DISK"] = str(disk)
    code = ("import sys; from pathlib import Path; sys.path.insert(0, 'tools'); import run; "
            f"run.IMAGES['aarch64'] = Path({str(img)!r}); sys.exit(run.main({str(HERE / 'session.py')!r}))")
    t = time.monotonic()
    p = subprocess.run([sys.executable, "-c", code], cwd=ROOT, env=env, capture_output=True, text=True, timeout=3600)
    wall = time.monotonic() - t
    try:
        result = json.loads(out.read_text())
    except (OSError, ValueError):
        result = {"plan": plan, "errors": ["no result"]}
    result.update(mode=mode, wall_s=wall, run_status=p.returncode, run_stderr=p.stderr[-4000:], code_tags=code_tags(image))
    if plugin and mode == "icount" and (tmp / "plugin.jsonl").exists():
        result["plugin_lines"] = (tmp / "plugin.jsonl").read_text().splitlines()[-3:]
    out.write_text(json.dumps(result, indent=1))
    shutil.rmtree(tmp, ignore_errors=True)
    return result


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("what", choices=["run"])
    ap.add_argument("--profile", default="pure")
    ap.add_argument("--image", type=Path)
    ap.add_argument("--counts", default="1,2,3,4,6,8,12")
    ap.add_argument("--states", default="idle,one,mix")
    ap.add_argument("--repeats", type=int, default=3)
    ap.add_argument("--mode", default="hvf", choices=["hvf", "tcg", "icount"])
    ap.add_argument("--bench", action="store_true", help="speed tests (rtbench, frames) in each boot")
    ap.add_argument("--ondemand", action="store_true", help="start and stop one more runtime in each boot")
    ap.add_argument("--contend", action="store_true", help="rtbench in every runtime at once")
    ap.add_argument("--idle-s", type=float, default=20)
    ap.add_argument("--settle-s", type=float, default=15)
    ap.add_argument("--quiet", type=float, default=6.0, help="boot when the 1-minute load is below this")
    ap.add_argument("--out", type=Path, required=True)
    args = ap.parse_args()
    image = args.image or ROOT / f"build/sel4/measure-{args.profile}"
    if not (image / "qemu64.bin").exists():
        raise SystemExit(f"{image}: build it first (tools/measure_rt/build.sh {args.profile})")
    args.out.mkdir(parents=True, exist_ok=True)
    work = ROOT / "build/measure_rt" / args.profile
    work.mkdir(parents=True, exist_ok=True)
    plugin = None
    if args.mode == "icount":
        subprocess.run(["make", "-s", "-f", str(HERE / "Makefile.plugin")], cwd=ROOT, check=True)
        plugin = ROOT / "build/measure_rt/libinsn_plugin.dylib"
    stop = threading.Event()
    threading.Thread(target=bench_server, args=(stop,), daemon=True).start()
    try:
        lock, locked = take_lock()
        try:
            disk = seed_disk(image, work)
        finally:
            lock.close()
        for rep in range(args.repeats):
            for state in args.states.split(","):
                for count in [int(c) for c in args.counts.split(",")]:
                    name = f"{args.mode}-{state}{'-contend' if args.contend else ''}-n{count:02d}-r{rep}.json"
                    if (args.out / name).exists():
                        continue
                    plan = {"count": count, "state": state, "profile": args.profile, "repeat": rep,
                            "launches": launches(state, count), "bench": args.bench, "ondemand": args.ondemand, "contend": args.contend,
                            "idle_s": args.idle_s if args.mode != "icount" else min(args.idle_s, 10),
                            "settle_s": args.settle_s}
                    # One boot is one heavy job: the lock is held for it alone.
                    # Other sessions' work that does not take the lock: wait for a quiet Mac
                    # first (HVF timings follow the host's load), at most 5 minutes, then
                    # the lock, so no locked job waits on this one meanwhile.
                    waited = time.monotonic()
                    while args.mode != "icount" and load()[0] > args.quiet and time.monotonic() - waited < 300:
                        time.sleep(10)
                    quiet = time.monotonic() - waited
                    lock, locked = take_lock()
                    try:
                        before = load()
                        r = boot(image, plan, args.out / name, disk, args.mode, work, plugin)
                        r["load_before"], r["load_after"], r["lock_held"] = before, load(), locked
                        r["quiet_wait_s"] = quiet
                    finally:
                        lock.close()
                    # The whole result under build/; the committed copy with each log's last 2000 characters.
                    full = work / "full" / args.out.name
                    full.mkdir(parents=True, exist_ok=True)
                    (full / name).write_text(json.dumps(r, indent=1))
                    compact = dict(r, logs={k: v[-2000:] for k, v in r.get("logs", {}).items()},
                                   run_stderr=r.get("run_stderr", "")[-1000:])
                    compact.pop("plugin_lines", None)
                    (args.out / name).write_text(json.dumps(compact, indent=1))
                    errors = r.get("errors", [])
                    print(f"{name}: {r.get('wall_s', 0):.0f} s, load {before[0]:.1f}, {len(errors)} errors {errors[:2]}", flush=True)
    finally:
        stop.set()


if __name__ == "__main__":
    main()
