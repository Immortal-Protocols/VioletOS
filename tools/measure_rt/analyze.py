#!/usr/bin/env python3
"""Tables from the measurement runs (harness.py's JSON files).

    python3 tools/measure_rt/analyze.py data/open-runtime-instances > summary.md
    python3 tools/measure_rt/analyze.py data/open-runtime-instances --json summary.json

For every (profile, mode, state, N): the median and the spread (min-max)
over the repeats of each reading; the cost of each extra runtime (the slope
of a least-squares line through N = 1..12, with how far each point is off
it), and where each phone's pool, kernel memory and app slots run out.
"""
import argparse
import json
import statistics
import sys
from collections import defaultdict
from pathlib import Path

MIB = 1 << 20
PAGE = 4096
KINDS = ["tcb", "cnode", "vspace", "tables", "data", "stack", "ipc", "windows", "kernel", "ipc_objects", "timer", "other"]
# The pool the phones have (pages.rs BOARD_POOL_BITS): 2 GiB both.
POOL_PAGES = (2 << 30) // PAGE


def med(xs):
    xs = [x for x in xs if x is not None]
    return statistics.median(xs) if xs else None


def spread(xs):
    xs = [x for x in xs if x is not None]
    return (min(xs), max(xs)) if xs else (None, None)


def fit(points):
    """Least squares y = a + b (N - 1): b the cost of each extra runtime; the
    largest residual as a share of b says how straight the line is."""
    pts = [(n, y) for n, y in points if y is not None]
    if len(pts) < 2:
        return None
    xs, ys = [n - 1 for n, _ in pts], [y for _, y in pts]
    mx, my = sum(xs) / len(xs), sum(ys) / len(ys)
    sxx = sum((x - mx) ** 2 for x in xs)
    if not sxx:
        return None
    b = sum((x - mx) * (y - my) for x, y in zip(xs, ys)) / sxx
    a = my - b * mx
    worst = max(abs(y - (a + b * x)) for x, y in zip(xs, ys))
    return {"per_runtime": b, "at_one": a, "worst_residual": worst, "points": len(pts)}


def readings(r):
    """The numbers of one boot, flat: what the tables compare."""
    out = {}
    plan, count = r["plan"], r["plan"]["count"]
    ev = r.get("events", {})
    for name in ("rt0_ready", "home_shown", "all_ready"):
        out[f"boot_{name}_s"] = ev.get(name)
    if r.get("home_shown_guest_ns"):
        out["boot_home_shown_guest_ms"] = r["home_shown_guest_ns"] / 1e6
    if r.get("all_ready_guest_ns"):
        out["boot_all_ready_guest_ms"] = r["all_ready_guest_ns"] / 1e6
    boot = r.get("boot", {})
    readies = [v["ready_ns"] - v["enter_ns"] for v in boot.values() if v.get("ready_ns")]
    if readies:
        out["runtime_start_ms_max"] = max(readies) / 1e6
        out["runtime_start_ms_rt0"] = (boot.get("0", {}).get("ready_ns", 0) - boot.get("0", {}).get("enter_ns", 0)) / 1e6
    recs = r.get("supervisor_records", {})
    kinds = defaultdict(int)
    for v in recs.values():
        for k in KINDS:
            kinds[k] += v.get(k, 0)
    for k in KINDS:
        out[f"kobj_{k}_kib"] = kinds[k] / 1024
    out["kobj_total_kib"] = sum(kinds.values()) / 1024
    pm = r.get("pm", {})
    out["pm_held_mib"] = sum((v or {}).get("held_pages", 0) for k, v in pm.items() if k != "0") * PAGE / MIB
    out["pm_view_tables_kib"] = sum((v or {}).get("view_tables", 0) for k, v in pm.items() if k != "0") * PAGE / 1024
    out["pool_free_mib"] = (r.get("pool_free_pages") or 0) * PAGE / MIB if r.get("pool_free_pages") is not None else None
    out["pool_touched_mib"] = (r.get("pool_touched_pages") or 0) * PAGE / MIB if r.get("pool_touched_pages") is not None else None
    scan = r.get("scan", {})
    for key in ("heap_touched_pages", "surface_touched_pages", "stack_touched_pages", "data_touched_pages", "bss_touched_pages"):
        out[f"touched_{key.replace('_pages', '')}_kib_all"] = sum((v or {}).get(key, 0) for v in scan.values()) * 4
        out[f"touched_{key.replace('_pages', '')}_kib_extra"] = sum((v or {}).get(key, 0) for k, v in scan.items() if k != "0") * 4
    out["heap_used_kib_extra"] = sum((v or {}).get("heap_used_kib", 0) for k, v in scan.items() if k != "0")
    out["heap_used_kib_rt0"] = (scan.get("0") or {}).get("heap_used_kib")
    idle = r.get("idle") or []
    if idle:
        w = idle[0]
        out["idle_qemu_cpu_pct"] = 100 * w["qemu_cpu_s"] / w["host_s"] if w.get("qemu_cpu_s") is not None else None
        rts = w.get("runtimes", {})
        gs = [v["guest_s"] for v in rts.values() if v.get("guest_s")]
        g = med(gs) or w["host_s"]
        out["idle_passes_per_s_all"] = sum(v["passes"] for v in rts.values()) / g if g else None
        out["idle_passes_per_s_extra"] = sum(v["passes"] for k, v in rts.items() if k != "0") / g if g else None
        out["idle_calls_per_s_all"] = sum(v["calls"] for v in rts.values()) / g if g else None
        out["idle_wakes_per_s_all"] = sum(v["wakes"] for v in rts.values()) / g if g else None
        p = w.get("plugin")
        if p:
            v = p["vcpus"]
            out["icount_insns"] = sum(c["user"] + c["kernel"] for c in v)
            per = (lambda n: n / g) if g else (lambda n: None)
            out["icount_kernel_insns_per_s"] = per(sum(c["kernel"] for c in v))
            out["icount_irqs_per_s"] = per(sum(c["irq"] for c in v))
            out["icount_exceptions_per_s"] = per(sum(c["exc"] for c in v))
            out["icount_switches_per_s"] = per(sum(c["switches"] for c in v))
            out["icount_wfi_per_s"] = per(sum(c["wfi"] for c in v))
            tags = r.get("code_tags", {})
            by = defaultdict(int)
            for s in p["spaces"]:
                t = s["tag"]
                name = tags.get(t[5:], "service?") if t.startswith("code:") else "apps" if t.startswith("app-pc") else t or "boot"
                by[name] += s["user"] + s["kernel"]
            for name, n in by.items():
                out[f"icount_per_s_{name}"] = n / g if g else None
            out["icount_per_s_runtimes_all"] = sum(n for name, n in by.items() if name.startswith("open-runtime-")) / g if g else None
            out["icount_per_s_runtimes_extra"] = sum(n for name, n in by.items() if name.startswith("open-runtime-") and name != "open-runtime-0") / g if g else None
            out["icount_per_s_total"] = out["icount_insns"] / g if g else None
            out["icount_window_s"] = g
    bench = r.get("bench", {})
    for k, v in bench.items():
        who = "rt0" if k == "0" else "last"
        for name, val in v.items():
            if isinstance(val, dict):
                out[f"bench_{who}_{name}"] = val["median"]
            elif name in ("launch_to_main_ms", "launch_call_ms"):
                out[f"bench_{who}_{name}"] = val
    fr = r.get("frames") or {}
    for key in ("input_avg_us", "input_max_us", "present_avg_us", "compose_avg_us"):
        if key in fr:
            try:
                out[f"frames_{key}"] = float(fr[key])
            except ValueError:
                pass
    od = r.get("ondemand") or {}
    if od and not od.get("refused"):
        rt, sup = od.get("runtime", {}), od.get("supervisor", {})
        if rt.get("ready_ns") and sup.get("build_t0_ns"):
            out["ondemand_start_ms"] = (rt["ready_ns"] - sup["build_t0_ns"]) / 1e6
            out["ondemand_build_ms"] = (sup["build_t1_ns"] - sup["build_t0_ns"]) / 1e6
        out["ondemand_host_ready_s"] = od.get("host_ready_s")
        if rt.get("heap_ns") and rt.get("seeded_ns") and rt.get("enter_ns"):
            out["ondemand_phase_heap_ms"] = (rt["heap_ns"] - rt["enter_ns"]) / 1e6
            out["ondemand_phase_entropy_ms"] = (rt["seeded_ns"] - rt["heap_ns"]) / 1e6
            out["ondemand_phase_rest_ms"] = (rt["ready_ns"] - rt["seeded_ns"]) / 1e6
            out["ondemand_phase_supervisor_ms"] = (rt["enter_ns"] - sup["build_t0_ns"]) / 1e6 if sup.get("build_t0_ns") else None
        after = od.get("supervisor_after_stop", {})
        if after.get("stop_t1_ns"):
            out["ondemand_stop_ms"] = (after["stop_t1_ns"] - after["stop_t0_ns"]) / 1e6
        f0, f1, f2 = od.get("pool_free_before"), od.get("pool_free_running"), od.get("pool_free_after")
        if None not in (f0, f1, f2):
            out["ondemand_pool_taken_mib"] = (f0 - f1) * PAGE / MIB
            out["ondemand_pool_not_back_kib"] = (f0 - f2) * 4
        out["ondemand_returned_mib"] = after.get("returned_pages", 0) * PAGE / MIB
        out["ondemand_tables_kept"] = after.get("tables_kept")
        again = od.get("runtime_again", {})
        sup2 = od.get("supervisor_again", {})
        if again.get("ready_ns") and sup2.get("build_t0_ns"):
            out["ondemand_restart_ms"] = (again["ready_ns"] - sup2["build_t0_ns"]) / 1e6
    co = r.get("contend") or {}
    if co:
        for key in ("syscall_ns", "pipe_roundtrip_us", "page_fault_us", "fork_exit_wait_ms", "data_write_mib_s", "data_read_mib_s",
                    "net_down_mib_s", "net_up_mib_s", "tmp_write_mib_s"):
            vals = [v[key]["median"] for v in co.values() if isinstance(v.get(key), dict)]
            if vals:
                out[f"contend_{key}_median_of_runtimes"] = statistics.median(vals)
                out[f"contend_{key}_worst"] = max(vals) if key.endswith(("_ns", "_us", "_ms")) else min(vals)
                if key.endswith("_mib_s"):
                    out[f"contend_{key}_sum"] = sum(vals)
        out["contend_runtimes"] = len(co)
        out["contend_refused"] = len(r.get("contend_refused", []))
    lr = r.get("launch_results") or {}
    out["launches_refused"] = sum(1 for v in lr.values() if v & 0x80000000)
    out["errors"] = len(r.get("errors", []))
    out["limit"] = (r.get("limit") or {}).get("code")
    out["started"] = len((r.get("limit") or {}).get("started", [])) or count
    return out


# The report's table: one row per N (docs/open-runtime-instances.md).
COLUMNS = [
    ("pm_held_mib", "pool held by extra runtimes, MiB", "{:.1f}"),
    ("pool_free_mib", "pool free for apps, MiB", "{:.0f}"),
    ("touched_extra_mib", "of it touched, MiB", "{:.2f}"),
    ("kernel_extra_mib", "kernel memory for extra runtimes, MiB", "{:.2f}"),
    ("boot_all_ready_guest_ms", "boot to all runtimes ready, s", "{:.2f}", 1e-3),
    ("idle_qemu_cpu_pct", "idle: QEMU CPU, % of a core", "{:.1f}"),
    ("idle_passes_per_s_all", "idle: runtime loop passes/s, all", "{:.0f}"),
    ("bench_rt0_syscall_ns", "runtime 0: syscall, us", "{:.2f}", 1e-3),
    ("bench_rt0_pipe_roundtrip_us", "pipe round trip, us", "{:.1f}"),
    ("bench_rt0_page_fault_us", "page fault, us", "{:.2f}"),
    ("bench_rt0_data_write_mib_s", "/data write, MiB/s", "{:.2f}"),
    ("bench_rt0_net_down_mib_s", "TCP down, MiB/s", "{:.2f}"),
    ("bench_rt0_launch_to_main_ms", "launch to main(), ms", "{:.2f}"),
    ("frames_input_avg_us", "input to frame, ms", "{:.1f}", 1e-3),
]


def derived(o):
    o["touched_extra_mib"] = sum(o.get(f"touched_{k}_kib_extra", 0) or 0 for k in ("heap_touched", "surface_touched", "stack_touched", "data_touched", "bss_touched")) / 1024
    o["kernel_extra_mib"] = ((o.get("kobj_total_kib") or 0) + (o.get("pm_view_tables_kib") or 0)) / 1024
    return o


def report_table(rows):
    """rows: {N: {reading: {median, spread}}} for one profile, mode and state."""
    head = "| N | " + " | ".join(c[1] for c in COLUMNS) + " |"
    lines = [head, "| ---: | " + " | ".join("---:" for _ in COLUMNS) + " |"]
    for n in sorted(rows):
        cells = []
        for col in COLUMNS:
            key, fmt = col[0], col[2]
            scale = col[3] if len(col) > 3 else 1
            v = rows[n].get(key)
            if not v or v["median"] is None:
                cells.append("")
                continue
            lo, hi = v["spread"]
            cell = fmt.format(v["median"] * scale)
            if v["n"] > 1 and lo is not None and hi != lo:
                cell += " (" + fmt.format(lo * scale) + "-" + fmt.format(hi * scale) + ")"
            cells.append(cell)
        lines.append(f"| {n} | " + " | ".join(cells) + " |")
    return "\n".join(lines)


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("dirs", nargs="+", type=Path)
    ap.add_argument("--json", type=Path)
    ap.add_argument("--report", action="store_true", help="only the report's one-row-per-N tables")
    args = ap.parse_args()
    groups = defaultdict(list)
    for d in args.dirs:
        for f in sorted(d.rglob("*.json")):
            try:
                r = json.loads(f.read_text())
            except ValueError:
                continue
            if "plan" not in r or "count" not in r["plan"]:
                continue
            key = (r["plan"].get("profile", "?"), r.get("mode", "?"), r["plan"]["state"], r["plan"]["count"])
            groups[key].append(derived(readings(r)))
    table = {}
    for key, runs in sorted(groups.items()):
        names = sorted({n for r in runs for n in r})
        table[key] = {n: {"median": med([r.get(n) for r in runs]), "spread": spread([r.get(n) for r in runs]), "n": len(runs)} for n in names}
    lines = []
    by = defaultdict(dict)
    for (profile, mode, state, count), row in table.items():
        by[(profile, mode, state)][count] = row
    if args.report:
        for (profile, mode, state), rows in sorted(by.items()):
            print(f"\n### {profile}, {mode}, {state}\n")
            print(report_table(rows))
        return
    summary = {}
    for (profile, mode, state), rows in sorted(by.items()):
        lines.append(f"\n## {profile}, {mode}, {state}\n")
        names = sorted({n for row in rows.values() for n in row})
        counts = sorted(rows)
        lines.append("| reading | " + " | ".join(f"N={c}" for c in counts) + " | per extra runtime | straight? |")
        lines.append("| --- | " + " | ".join("---:" for _ in counts) + " | ---: | --- |")
        for n in names:
            cells = []
            pts = []
            for c in counts:
                v = rows[c].get(n)
                if not v or v["median"] is None:
                    cells.append("")
                    continue
                lo, hi = v["spread"]
                pts.append((c, v["median"]))
                cells.append(f"{v['median']:.4g}" + (f" ({lo:.3g}-{hi:.3g})" if v["n"] > 1 and lo != hi else ""))
            f = fit(pts)
            slope = f"{f['per_runtime']:.4g}" if f else ""
            straight = ""
            if f:
                mean = sum(y for _, y in pts) / len(pts)
                if abs(f["per_runtime"]) * 11 <= 0.1 * abs(mean) and f["worst_residual"] <= 0.25 * abs(mean):
                    straight = "flat"
                elif f["per_runtime"] and f["worst_residual"] <= 0.25 * abs(f["per_runtime"]):
                    straight = "yes"
                else:
                    straight = f"no (off by {f['worst_residual']:.3g})"
            lines.append(f"| {n} | " + " | ".join(cells) + f" | {slope} | {straight} |")
            summary.setdefault(f"{profile}/{mode}/{state}", {})[n] = {"by_n": dict(pts), "fit": f}
    print("\n".join(lines))
    if args.json:
        args.json.write_text(json.dumps(summary, indent=1, default=str))


if __name__ == "__main__":
    main()
