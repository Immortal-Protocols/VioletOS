#!/usr/bin/env python3
"""One boot of a runtime-overhead measurement (docs/open-runtime-instances.md).

tools/run.py starts this as its "viewer" with the guest's RAM file; it talks
to the system only through guest RAM pages:

- the supervisor's control page (system/supervisor/measure_rt.h): how many
  runtimes run from boot, start and stop commands, and what it made for
  each runtime, by kind;
- each runtime's config page (runtime/open/measure.rs): its counters, which
  it publishes on every pass of its loop, and requests (launch, memory scan,
  frame benchmark);
- each runtime's log page.

The plan (MRT_PLAN, JSON) says what to run; the results go to MRT_OUT (JSON).
When this exits, run.py stops QEMU.
"""
import json
import mmap
import os
import re
import struct
import subprocess
import sys
import threading
import time

RAM_BASE = 0x40000000
CFG_PA, LOG0_PA, LOG_PA, CTL_PA = 0x49310000, 0x49220000, 0x49320000, 0x49330000
POOL_PA, POOL_BYTES = 0x80000000, 2 << 30
# runtime/open/measure.rs
W_STATE, W_ENTER_NS, W_READY_NS, W_NOW_NS, W_PASSES, W_CALLS, W_WAKES, W_APPS = 16, 18, 20, 22, 24, 26, 28, 30
W_SCAN_SEQ, W_SCAN_ACK, W_LAUNCH_SEQ, W_LAUNCH_ACK, W_LAUNCH_RESULT, W_BENCH_SEQ, W_BENCH_ACK, W_LAUNCH_NS = 48, 49, 50, 51, 52, 53, 54, 56
W_SCAN, W_PATHS = 64, 128
SCAN_KEYS = ["heap_touched_pages", "heap_used_kib", "surface_touched_pages", "stack_touched_pages", "data_touched_pages",
             "bss_touched_pages", "scan_us", "heap_kib"]
# system/supervisor/measure_rt.h
C_SEQ, C_CMD, C_ARG, C_ACK, C_RESULT, C_STATE, C_FREQ, C_TICKS, C_RUNNING, C_SLOTS_FREE, C_ROOT_SLOT, C_LIMIT = 4, 5, 6, 7, 8, 16, 17, 18, 20, 21, 22, 23
C_PER, REC = 64, 32
KINDS = ["tcb", "cnode", "vspace", "tables", "data", "stack", "ipc", "windows", "kernel", "ipc_objects", "timer", "other"]
R_STATE, R_BUILD_T0, R_BUILD_T1, R_START_T, R_STOP_T0, R_STOP_T1, R_RETURNED, R_TABLES_KEPT, R_FAULTS, R_SLOTS = 16, 18, 20, 22, 24, 26, 28, 29, 30, 31
CMD_START, CMD_STOP, CMD_INFO = 1, 2, 3

ram = open(sys.argv[1], "r+b")
mem = mmap.mmap(ram.fileno(), 0)
plan = json.loads(os.environ["MRT_PLAN"])
out_path = os.environ["MRT_OUT"]
result = {"plan": plan, "events": {}, "errors": []}
T0 = time.monotonic()


def now():
    return time.monotonic() - T0


def r32(pa, i=0):
    return struct.unpack_from("<I", mem, pa - RAM_BASE + 4 * i)[0]


def r64(pa, i=0):
    return r32(pa, i) | r32(pa, i + 1) << 32


def w32(pa, i, v):
    struct.pack_into("<I", mem, pa - RAM_BASE + 4 * i, v & 0xFFFFFFFF)


def cfg(k):
    return CFG_PA + k * 0x1000


def rec(k):
    return CTL_PA + 4 * (C_PER + k * REC)


# ---- logs: each runtime's ring (word 1: bytes written in all), read as it grows ----
logs, seen = {}, {}
log_lock = threading.Lock()


def poll_logs(count):
    for k in range(count):
        pa = LOG0_PA if k == 0 else LOG_PA + k * 0x1000
        if r32(pa) != 0x474F4C4F:
            continue
        total = r32(pa, 1)
        old = seen.get(k, 0)
        if total == old:
            continue
        size = 4096 - 8
        data = mem[pa - RAM_BASE + 8:pa - RAM_BASE + 4096]
        new = min(total - old, size)
        start = (total - new) % size
        chunk = (data[start:] + data[:start])[:new] if start + new > size else data[start:start + new]
        with log_lock:
            if total - old > size:
                logs[k] = logs.get(k, "") + "\n[... lost %d bytes ...]\n" % (total - old - size)
            logs[k] = logs.get(k, "") + chunk.decode(errors="replace")
        seen[k] = total


stop_logs = False
MAX_K = 16


def log_thread():
    while not stop_logs:
        try:
            poll_logs(MAX_K)
        except Exception as e:  # the RAM file is there for the whole boot
            result["errors"].append(f"log: {e}")
        time.sleep(0.02)


threading.Thread(target=log_thread, daemon=True).start()


def log(k):
    with log_lock:
        return logs.get(k, "")


def until(what, check, timeout):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        v = check()
        if v:
            return v
        time.sleep(0.02)
    result["errors"].append(f"timed out: {what}")
    return None


def event(name):
    result["events"][name] = now()


# ---- the plugin's counters (insn_plugin.c), when it runs ----
TRIGGER, PLUGIN_OUT = os.environ.get("MRT_TRIGGER"), os.environ.get("MRT_PLUGIN_OUT")
trigger_seq = [0]


def plugin_dump():
    if not TRIGGER:
        return None
    before = sum(1 for _ in open(PLUGIN_OUT)) if os.path.exists(PLUGIN_OUT) else 0
    trigger_seq[0] += 1
    with open(TRIGGER, "w") as f:
        f.write(str(trigger_seq[0]))
    if not until("plugin dump", lambda: os.path.exists(PLUGIN_OUT) and sum(1 for _ in open(PLUGIN_OUT)) > before, 60):
        return None
    with open(PLUGIN_OUT) as f:
        return json.loads(f.readlines()[-1])


# ---- QEMU's own CPU time (the Mac's view) ----
def qemu_pid():
    out = subprocess.run(["pgrep", "-f", "mem-path=" + sys.argv[1]], capture_output=True, text=True).stdout.split()
    return int(out[0]) if out else None


def cpu_seconds(pid):
    t = subprocess.run(["ps", "-o", "cputime=", "-p", str(pid)], capture_output=True, text=True).stdout.strip()
    if not t:
        return None
    parts = [float(p) for p in t.replace("-", ":").split(":")]
    s = 0.0
    for p in parts:
        s = s * 60 + p
    return s


# ---- the supervisor ----
def command(cmd, arg, timeout=60):
    seq = r32(CTL_PA, C_SEQ) + 1
    w32(CTL_PA, C_CMD, cmd)
    w32(CTL_PA, C_ARG, arg)
    w32(CTL_PA, C_SEQ, seq)
    if not until(f"supervisor command {cmd} {arg}", lambda: r32(CTL_PA, C_ACK) == seq, timeout):
        return None
    return r32(CTL_PA, C_RESULT)


def supervisor_record(k):
    p = rec(k)
    freq = r32(CTL_PA, C_FREQ) or 1
    d = {kind: r32(p, i) for i, kind in enumerate(KINDS)}
    for name, w in [("build_t0", R_BUILD_T0), ("build_t1", R_BUILD_T1), ("start_t", R_START_T), ("stop_t0", R_STOP_T0), ("stop_t1", R_STOP_T1)]:
        d[name + "_ns"] = r64(p, w) * 1e9 / freq
    d.update(state=r32(p, R_STATE), returned_pages=r32(p, R_RETURNED), tables_kept=r32(p, R_TABLES_KEPT),
             faults=r32(p, R_FAULTS), root_slots=r32(p, R_SLOTS))
    return d


def pm_info(k):
    """What the process manager holds for runtime k outside app slots (CLIENT_INFO)."""
    if command(CMD_INFO, k) is None:
        return None
    w = [r32(CTL_PA, 32 + i) for i in range(10)]
    return {"held_pages": w[0], "heap_pages": w[2] | w[3] << 32, "surface_pages": w[4] | w[5] << 32,
            "view_tables": w[6] | w[7] << 32, "pool_free_pages": w[8] | w[9] << 32}


def pool_free_pages():
    """The process manager's free pool pages."""
    info = pm_info(0)
    return info and info["pool_free_pages"]


# ---- one runtime ----
def runtime(k):
    c = cfg(k)
    return {"state": r32(c, W_STATE), "enter_ns": r64(c, W_ENTER_NS), "heap_ns": r64(c, 36), "seeded_ns": r64(c, 38),
            "ready_ns": r64(c, W_READY_NS), "now_ns": r64(c, W_NOW_NS),
            "passes": r64(c, W_PASSES), "calls": r64(c, W_CALLS), "wakes": r64(c, W_WAKES), "apps": r32(c, W_APPS)}


def launch(k, paths):
    c = cfg(k)
    text = "\n".join(paths).encode() + b"\0"
    mem[c - RAM_BASE + 4 * W_PATHS:c - RAM_BASE + 4 * W_PATHS + len(text)] = text
    seq = r32(c, W_LAUNCH_SEQ) + 1
    w32(c, W_LAUNCH_SEQ, seq)
    return seq


def launched(k, seq):
    return r32(cfg(k), W_LAUNCH_ACK) == seq


def scan(k):
    c = cfg(k)
    seq = r32(c, W_SCAN_SEQ) + 1
    w32(c, W_SCAN_SEQ, seq)
    if not until(f"scan of runtime {k}", lambda: r32(c, W_SCAN_ACK) == seq, 30):
        return None
    return {key: r32(c, W_SCAN + i) for i, key in enumerate(SCAN_KEYS)}


def pool_touched():
    """Non-zero 4 KiB pages of the 2 GiB pool (the guest's RAM file). The file
    is sparse: holes were never written, and are skipped."""
    zero = bytes(4096)
    fd = ram.fileno()
    lo, hi = POOL_PA - RAM_BASE, POOL_PA - RAM_BASE + POOL_BYTES
    n, at = 0, lo
    while at < hi:
        try:
            data = os.lseek(fd, at, os.SEEK_DATA)
        except OSError:
            break
        if data >= hi:
            break
        try:
            hole = min(os.lseek(fd, data, os.SEEK_HOLE), hi)
        except OSError:
            hole = hi
        page = data & ~0xFFF
        while page < hole:
            if mem[page:page + 4096] != zero:
                n += 1
            page += 4096
        at = hole
    return n


def window(seconds, count):
    """Idle cost over `seconds`: each runtime's counters, QEMU's CPU, the plugin's."""
    pid = qemu_pid()
    before = {k: runtime(k) for k in range(count)}
    cpu0, p0, t0 = cpu_seconds(pid) if pid else None, plugin_dump(), now()
    time.sleep(seconds)
    after = {k: runtime(k) for k in range(count)}
    cpu1, p1, t1 = cpu_seconds(pid) if pid else None, plugin_dump(), now()
    w = {"host_s": t1 - t0, "qemu_cpu_s": (cpu1 - cpu0) if cpu0 is not None and cpu1 is not None else None, "runtimes": {}}
    for k in range(count):
        b, a = before[k], after[k]
        guest_s = (a["now_ns"] - b["now_ns"]) / 1e9
        w["runtimes"][k] = {"guest_s": guest_s, "passes": a["passes"] - b["passes"], "calls": a["calls"] - b["calls"],
                            "wakes": a["wakes"] - b["wakes"], "apps": a["apps"]}
    if p0 and p1:
        w["plugin"] = {"vcpus": [{key: v1[key] - v0[key] for key in v1} for v0, v1 in zip(p0["vcpus"], p1["vcpus"])]}
        spaces0 = {s["base"]: s for s in p0["spaces"]}
        w["plugin"]["spaces"] = [{"tag": s["tag"], "base": s["base"],
                                  "user": s["user"] - spaces0.get(s["base"], {}).get("user", 0),
                                  "kernel": s["kernel"] - spaces0.get(s["base"], {}).get("kernel", 0),
                                  "in": s["in"] - spaces0.get(s["base"], {}).get("in", 0)} for s in p1["spaces"]]
    return w


def parse_rtbench(text):
    out = {}
    for m in re.finditer(r"rtbench: (\w+) median=([\d.]+) min=([\d.]+) max=([\d.]+) n=(\d+)", text):
        out[m.group(1)] = {"median": float(m.group(2)), "min": float(m.group(3)), "max": float(m.group(4)), "n": int(m.group(5))}
    m = re.search(r"rtbench: fork failed errno=(\d+)", text)
    if m:
        out["fork_failed_errno"] = int(m.group(1))
    m = re.search(r"rtbench: main mono_ns=(\d+)", text)
    if m:
        out["main_ns"] = int(m.group(1))
    return out


def parse_frames(text):
    m = None
    for m in re.finditer(r"meas: frames (.*)", text):
        pass
    if not m:
        return None
    return dict((k, v) for k, v in re.findall(r"(\w+(?:_\w+)*(?:<)?)=(\S+)", m.group(1)))


def main():
    count = plan["count"]
    # 1. Boot: runtime 0, Home, then the others (started once runtime 0 is ready).
    if not until("supervisor up", lambda: r32(CTL_PA, C_STATE) == 0x5354524D, 120):
        return
    event("supervisor")
    result["supervisor"] = {"root_slot_after_boot": r32(CTL_PA, C_ROOT_SLOT)}
    if not until("runtime 0 ready", lambda: r32(cfg(0), W_STATE) >= 3, 180):
        return
    event("rt0_ready")
    if not until("Home shown", lambda: "home: shown" in log(0), 180):
        return
    event("home_shown")
    result["home_shown_guest_ns"] = r64(cfg(0), W_NOW_NS)
    ready = until("all runtimes ready", lambda: all(r32(cfg(k), W_STATE) >= 3 for k in range(count)) or r32(CTL_PA, C_LIMIT), 300)
    event("all_ready")
    result["all_ready_guest_ns"] = max(r64(cfg(k), W_READY_NS) for k in range(count))
    if r32(CTL_PA, C_LIMIT):
        result["limit"] = {"code": r32(CTL_PA, C_LIMIT), "started": [k for k in range(count) if r32(cfg(k), W_STATE) >= 3]}
    result["boot"] = {k: runtime(k) for k in range(count)}
    result["supervisor_records"] = {k: supervisor_record(k) for k in range(1, count)}
    # 2. The apps of this state.
    launches = {int(k): v for k, v in plan.get("launches", {}).items()}
    seqs = {}
    for k, paths in launches.items():
        if k < count and r32(cfg(k), W_STATE) >= 3:
            seqs[k] = launch(k, paths)
    until("launches answered", lambda: all(launched(k, s) for k, s in seqs.items()), 60)
    result["launch_results"] = {k: r32(cfg(k), W_LAUNCH_RESULT) for k in seqs}
    event("launched")
    time.sleep(plan.get("settle_s", 15))
    # Home warms apps behind it for a while after it shows: wait until every
    # runtime serves fewer than 50 calls a guest second, three samples running.
    t_settle, quiet, prev = now(), 0, {k: runtime(k) for k in range(count)}
    while quiet < 3 and now() - t_settle < plan.get("settle_max_s", 180):
        time.sleep(2)
        cur = {k: runtime(k) for k in range(count)}
        calls = sum(cur[k]["calls"] - prev[k]["calls"] for k in range(count))
        gs = max((cur[k]["now_ns"] - prev[k]["now_ns"]) / 1e9 for k in range(count)) or 1e-9
        quiet = quiet + 1 if calls / gs < 50 else 0
        prev = cur
    result["settle"] = {"host_s": now() - t_settle, "quiet": quiet >= 3}
    event("settled")
    # 3. Idle cost.
    result["idle"] = [window(plan.get("idle_s", 20), count) for _ in range(plan.get("idle_windows", 1))]
    event("idle_done")
    # 4. Memory.
    result["scan"] = {k: scan(k) for k in range(count)}
    result["pm"] = {k: pm_info(k) for k in range(count)}
    result["pool_free_pages"] = pool_free_pages()
    result["pool_touched_pages"] = pool_touched()
    result["supervisor_records"] = {k: supervisor_record(k) for k in range(1, count)}
    result["slots_free"] = r32(CTL_PA, C_SLOTS_FREE)
    event("memory_done")
    # 5. Speed: rtbench in runtime 0 (and in the last runtime), then the frame benchmark.
    if plan.get("bench"):
        for k in sorted({0, count - 1}):
            if r32(cfg(k), W_STATE) < 3:
                continue
            mark = log(k).count("rtbench: done")
            s = launch(k, ["/apps/rtbench"])
            until(f"rtbench launched in {k}", lambda: launched(k, s), 60)
            launch_ns = r64(cfg(k), W_LAUNCH_NS)
            if r32(cfg(k), W_LAUNCH_RESULT) & 0x80000000:
                # Refused (no free app slot, or no memory): what the log says, not a time.
                why = re.findall(r"meas: launch /apps/rtbench failed: (.*)", log(k))
                result.setdefault("bench", {})[k] = {"refused": why[-1] if why else "?"}
                continue
            until(f"rtbench done in {k}", lambda: log(k).count("rtbench: done") > mark, 180)
            text = log(k)
            text = text[text.rfind("rtbench: main"):]
            r = parse_rtbench(text)
            if "main_ns" in r and launch_ns:
                r["launch_to_main_ms"] = (r["main_ns"] - launch_ns) / 1e6
            m = None
            for m in re.finditer(r"meas: launched /apps/rtbench as app \d+ in (\d+) us", log(k)):
                pass
            if m:
                r["launch_call_ms"] = int(m.group(1)) / 1000
            result.setdefault("bench", {})[k] = r
        # Frames: Settings in front of runtime 0, ten drags.
        if plan.get("frames", True):
            s = launch(0, ["/apps/settings"])
            until("Settings launched", lambda: launched(0, s), 60)
            if r32(cfg(0), W_LAUNCH_RESULT) & 0x80000000:
                result["frames"] = {"refused": "Settings could not start"}
            else:
                time.sleep(4)
                c = cfg(0)
                seq = r32(c, W_BENCH_SEQ) + 1
                mark = log(0).count("meas: frames")
                w32(c, W_BENCH_SEQ, seq)
                until("frame benchmark", lambda: log(0).count("meas: frames") > mark, 90)
                result["frames"] = parse_frames(log(0))
        event("bench_done")
    # 5b. Contention (plan "contend"): rtbench in every runtime at once.
    if plan.get("contend"):
        ks = [k for k in range(count) if r32(cfg(k), W_STATE) >= 3]
        marks = {k: len(log(k)) for k in ks}
        seqs = {k: launch(k, ["/apps/rtbench"]) for k in ks}
        until("contended rtbench launched", lambda: all(launched(k, s) for k, s in seqs.items()), 60)
        started = [k for k in ks if not r32(cfg(k), W_LAUNCH_RESULT) & 0x80000000]
        until("contended rtbench done", lambda: all("rtbench: done" in log(k)[marks[k]:] for k in started), 600)
        result["contend"] = {k: parse_rtbench(log(k)[log(k).rfind("rtbench: main"):]) for k in started}
        result["contend_refused"] = [k for k in ks if k not in started]
        event("contend_done")
    # 6. One more runtime on demand, then stopped: how long, and is the memory back.
    if plan.get("ondemand") and count < 16:
        k = count
        free0 = pool_free_pages()
        t = now()
        ok = command(CMD_START, k)
        if ok:
            until(f"runtime {k} ready", lambda: r32(cfg(k), W_STATE) >= 3, 120)
            host_ready = now() - t
            rt = runtime(k)
            sup = supervisor_record(k)
            free1 = pool_free_pages()
            time.sleep(plan.get("ondemand_idle_s", 5))
            od = {"host_ready_s": host_ready, "runtime": rt, "supervisor": sup, "pool_free_before": free0, "pool_free_running": free1,
                  "pm": pm_info(k), "scan": scan(k)}
            t = now()
            command(CMD_STOP, k)
            od["host_stop_s"] = now() - t
            od["supervisor_after_stop"] = supervisor_record(k)
            od["pool_free_after"] = pool_free_pages()
            # And again: the same arena, the memory reused.
            t = now()
            if command(CMD_START, k):
                until(f"runtime {k} ready again", lambda: r32(cfg(k), W_STATE) >= 3, 120)
                od["host_ready_again_s"] = now() - t
                od["runtime_again"] = runtime(k)
                od["supervisor_again"] = supervisor_record(k)
                command(CMD_STOP, k)
                od["pool_free_after_second"] = pool_free_pages()
            result["ondemand"] = od
        else:
            result["ondemand"] = {"refused": True, "limit": r32(CTL_PA, C_LIMIT)}
        event("ondemand_done")
    result["final"] = {k: runtime(k) for k in range(count)}
    result["faults"] = {k: [r32(cfg(k), 100 + i) for i in range(9)] for k in range(1, 16) if r32(cfg(k), 100)}


try:
    main()
except Exception as e:
    import traceback
    result["errors"].append("session: " + traceback.format_exc())
finally:
    time.sleep(0.2)
    poll_logs(MAX_K)
    stop_logs = True
    result["logs"] = {k: v[-20000:] for k, v in logs.items()}
    result["peek"] = {name: [r32(pa, i) for i in range(6)] for name, pa in plan.get("peek", {}).items()}
    result["control"] = [r32(CTL_PA, i) for i in range(64)]
    result["config0"] = [r32(cfg(0), i) for i in range(64)]
    result["host_s"] = now()
    with open(out_path, "w") as f:
        json.dump(result, f, indent=1)
