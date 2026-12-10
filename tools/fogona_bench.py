#!/usr/bin/env python3
"""Workstream 1 Benchmark Harness & Hardware Gatekeeper for Fogona 0x04100000.

Strict hardware safety rules (enforced unconditionally in code):
- ONLY targets USB location 0x04100000 (port 4-1) and fastboot serial ZL8326SLQF.
- REFUSES 0x05100000 (Speedup), 0x01100000 (Daily Quote), or any unknown target.
- ONLY RAM-boots via `fastboot -s ZL8326SLQF boot <boot.img>`. Never flashes slots.
"""
from __future__ import annotations

import argparse
import json
import math
import os
from pathlib import Path
import re
import subprocess
import sys
import time
from typing import Any

REPO = Path(__file__).resolve().parents[1]

ALLOWED_LOCATION = "0x04100000"
ALLOWED_SERIAL = "ZL8326SLQF"
FORBIDDEN_LOCATIONS = frozenset({"0x05100000", "0x01100000"})
FORBIDDEN_FASTBOOT_SUBCMDS = frozenset({"flash", "erase", "format", "oem", "flashing", "set_active"})

FASTBOOT_BIN = Path("/Users/bigdaddy/Library/Android/sdk/platform-tools/fastboot")
DEFAULT_LIBUSB_DIR = Path("/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/host-tools/libusb-1.0.30")
DEFAULT_HOST_ENV = {
    "ANDROID_NDK_HOME": "/Users/bigdaddy/Library/Android/sdk/ndk/28.2.13676358",
    "RUSTUP_HOME": "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/host-tools/rustup",
    "CARGO_HOME": "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/cargo-home",
    "PATH": (
        "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/host-tools/rustup/toolchains/"
        "1.91.1-aarch64-apple-darwin/bin:/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/"
        "host-tools/bin:/Users/bigdaddy/Library/Android/sdk/cmake/3.22.1/bin:"
        "/Users/bigdaddy/Library/Android/sdk/platform-tools:" + os.environ.get("PATH", "")
    ),
}

# Exact canonical firmware paths verified on this host:
CANONICAL_FIRMWARE_ARGS = [
    "--wlan-firmware", "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/moto-fogona/wlan-firmware.tar",
    "--audio-firmware", "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/moto-fogona/audio-dsp.tar",
    "--speaker-acdb", "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS-att-cellular/build/moto-fogona-att/IDP_acdb_cal.acdb",
    "--speaker-profile", "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS-att-cellular/build/moto-fogona-att/aw882xx_acf.bin",
    "--ipa-firmware", "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS-att-cellular/build/moto-fogona-att/ipa-firmware.tar",
    "--gpu-firmware", "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/factory/fogona-modem-observer-package-next/authenticated-start-next/research/stockstart/vendor/firmware",
    "--gpu-zap-dir", "/Users/bigdaddy/Documents/Codex/2026-11-23/ok-x20/work/factory/fogona-modem-observer-package-next/authenticated-start-next/rfs/stock-image/image",
]

SCREEN_W_LOGICAL = 360
SCREEN_H_LOGICAL = 800
SCALE = 2
HZ120_DT_US = 8333

MS_HIST_BOUNDS_US = (1000, 2000, 4000, 8000, 16000, 33000, 66000, None)
SUBMS_HIST_BOUNDS_US = (250, 500, 1000, 2000, 4000, 8000, 16000, None)


def normalize_location(loc: str) -> str:
    raw = str(loc).strip().lower()
    if raw.startswith("0x"):
        val = int(raw, 16)
    else:
        val = int(raw, 16) if all(c in "0123456789abcdef" for c in raw) else int(raw)
    return f"0x{val:08x}"


def assert_safe_location(location: str | None) -> str:
    if not location:
        raise ValueError(f"Refusing USB call without explicit --location (must be {ALLOWED_LOCATION})")
    norm = normalize_location(location)
    if norm in FORBIDDEN_LOCATIONS or norm != ALLOWED_LOCATION:
        raise ValueError(f"Refusing hardware target {norm}: ONLY {ALLOWED_LOCATION} is permitted")
    return norm


def assert_safe_fastboot_cmd(argv: list[str]) -> None:
    if "-s" not in argv:
        raise ValueError(f"Refusing fastboot invocation without -s {ALLOWED_SERIAL}")
    idx = argv.index("-s")
    if idx + 1 >= len(argv) or argv[idx + 1] != ALLOWED_SERIAL:
        got = argv[idx + 1] if idx + 1 < len(argv) else "<missing>"
        raise ValueError(f"Refusing fastboot serial {got}: ONLY {ALLOWED_SERIAL} is permitted")
    for tok in argv:
        if tok in FORBIDDEN_FASTBOOT_SUBCMDS:
            raise ValueError(f"FORBIDDEN fastboot command '{tok}': NEVER flash or mutate slots on {ALLOWED_SERIAL}")


def build_host_tool(repo: Path, out_bin: Path | None = None, libusb_dir: Path = DEFAULT_LIBUSB_DIR) -> Path:
    src = repo / "targets/moto-g-play-2024/fogona_host.c"
    if out_bin is None:
        out_bin = repo / "build/fogona-tools/fogona-host"
    out_bin.parent.mkdir(parents=True, exist_ok=True)
    cmd = [
        "cc", "-O2", "-Wall", "-Wextra",
        f"-I{libusb_dir / 'libusb'}",
        str(src),
        str(libusb_dir / "libusb/.libs/libusb-1.0.a"),
        "-framework", "IOKit",
        "-framework", "CoreFoundation",
        "-framework", "Security",
        "-o", str(out_bin),
    ]
    subprocess.run(cmd, check=True)
    return out_bin


def build_fogona_cmd(
    repo: Path,
    output_dir: Path,
    *,
    perf_bench: bool = True,
) -> list[str]:
    cmd = [
        sys.executable,
        str(repo / "targets/moto-g-play-2024/build.py"),
        "--out", str(output_dir),
        *CANONICAL_FIRMWARE_ARGS,
    ]
    if perf_bench:
        cmd.append("--perf-bench")
    return cmd


def build_fogona_image(
    repo: Path,
    output_dir: Path,
    skip_apps: str = "gputest,ladybird",
    perf_bench: bool = True,
) -> Path:
    env = os.environ.copy()
    env.update(DEFAULT_HOST_ENV)
    env["VIOLET_OPEN_NO_PYTHON"] = "1"
    env["VIOLET_OPEN_SKIP"] = skip_apps
    cmd = build_fogona_cmd(repo, output_dir, perf_bench=perf_bench)
    subprocess.run(cmd, cwd=repo, env=env, check=True)
    boot_img = output_dir / "boot.img"
    if not boot_img.is_file():
        raise FileNotFoundError(f"Expected boot.img missing at {boot_img}")
    return boot_img


def run_host(
    host_bin: Path,
    args: list[str],
    *,
    location: str = ALLOWED_LOCATION,
    stdin_text: str | None = None,
    timeout: float = 30.0,
) -> str:
    safe_loc = assert_safe_location(location)
    cmd = [str(host_bin), "--location", safe_loc, *args]
    res = subprocess.run(
        cmd,
        input=stdin_text,
        capture_output=True,
        text=True,
        timeout=timeout,
    )
    if res.returncode != 0:
        raise RuntimeError(f"Command failed ({res.returncode}): {' '.join(cmd)}\n{res.stderr.strip()}")
    return res.stdout


def scale_point(x: float, y: float) -> tuple[int, int]:
    px = max(0, min(719, round(x * SCALE)))
    py = max(0, min(1599, round(y * SCALE)))
    return px, py


def format_steps(steps: list[tuple[int, int, int, int]]) -> str:
    return "".join(f"{dt} {px} {py} {down}\n" for dt, px, py, down in steps)


def make_line_gesture_120hz(
    x0: float,
    y0: float,
    x1: float,
    y1: float,
    *,
    duration_ms: float,
    cadence_us: int = HZ120_DT_US,
    hold_end_ms: float = 0.0,
    release: bool = True,
) -> list[tuple[int, int, int, int]]:
    """Generate physical 720x1600 touch steps at exact cadence_us intervals."""
    n_moves = max(1, round((duration_ms * 1000.0) / cadence_us))
    steps: list[tuple[int, int, int, int]] = []
    px0, py0 = scale_point(x0, y0)
    steps.append((0, px0, py0, 1))
    for i in range(1, n_moves + 1):
        t = i / n_moves
        px, py = scale_point(x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
        steps.append((cadence_us, px, py, 1))
    if hold_end_ms > 0:
        px_end, py_end = scale_point(x1, y1)
        steps.append((round(hold_end_ms * 1000.0), px_end, py_end, 1))
    if release:
        px_end, py_end = scale_point(x1, y1)
        steps.append((cadence_us, px_end, py_end, 0))
    return steps


def make_poly_gesture_120hz(
    waypoints: list[tuple[float, float, float]],
    *,
    cadence_us: int = HZ120_DT_US,
    hold_end_ms: float = 0.0,
    release: bool = True,
) -> list[tuple[int, int, int, int]]:
    """Generate multi-segment touch gesture [(x, y, seg_ms_from_prev), ...]; first entry has seg_ms=0."""
    assert len(waypoints) >= 2
    steps: list[tuple[int, int, int, int]] = []
    x_prev, y_prev, _ = waypoints[0]
    px0, py0 = scale_point(x_prev, y_prev)
    steps.append((0, px0, py0, 1))
    for x_next, y_next, seg_ms in waypoints[1:]:
        n = max(1, round((seg_ms * 1000.0) / cadence_us))
        for i in range(1, n + 1):
            t = i / n
            px, py = scale_point(x_prev + (x_next - x_prev) * t, y_prev + (y_next - y_prev) * t)
            steps.append((cadence_us, px, py, 1))
        x_prev, y_prev = x_next, y_next
    px_end, py_end = scale_point(x_prev, y_prev)
    if hold_end_ms > 0:
        steps.append((round(hold_end_ms * 1000.0), px_end, py_end, 1))
    if release:
        steps.append((cadence_us, px_end, py_end, 0))
    return steps


def make_tap_120hz(x: float, y: float, hold_ms: float = 80.0) -> list[tuple[int, int, int, int]]:
    px, py = scale_point(x, y)
    return [(0, px, py, 1), (round(hold_ms * 1000.0), px, py, 0)]


def u32_delta(b: int, a: int) -> int:
    return (int(b) - int(a)) & 0xFFFFFFFF


def decode_hist_percentiles(hist_delta: list[int], bounds_us: tuple[int | None, ...]) -> dict[str, Any]:
    total = sum(hist_delta)
    if total <= 0:
        return {"count": 0, "p50_le_us": None, "p95_le_us": None, "max_bucket_us": None, "buckets": hist_delta}

    def pct(p: int) -> str | int:
        want = math.ceil(total * p / 100.0)
        seen = 0
        for count, bound in zip(hist_delta, bounds_us):
            seen += count
            if seen >= want:
                return f">={bounds_us[-2]}" if bound is None else bound
        return f">={bounds_us[-2]}"

    max_b: str | int | None = None
    for count, bound in zip(hist_delta, bounds_us):
        if count > 0:
            max_b = f">={bounds_us[-2]}" if bound is None else bound
    return {
        "count": total,
        "p50_le_us": pct(50),
        "p95_le_us": pct(95),
        "max_bucket_us": max_b,
        "buckets": hist_delta,
    }


def compute_perf_delta(s0: dict[str, Any], s1: dict[str, Any]) -> dict[str, Any]:
    freq = max(1, int(s1.get("cntfrq", 19200000)))
    dt_ticks = max(1, int(s1["cntvct_now"]) - int(s0["cntvct_now"]))
    duration_ms = dt_ticks * 1000.0 / freq

    d0, d1 = s0["disp"], s1["disp"]
    g0, g1 = s0["gpu"], s1["gpu"]

    def stage_stat(prefix: str, hist_key: str | None = None, bounds: tuple[int | None, ...] = MS_HIST_BOUNDS_US) -> dict[str, Any]:
        cnt = u32_delta(d1[f"{prefix}_count"], d0[f"{prefix}_count"])
        us_sum = u32_delta(d1[f"{prefix}_us_sum"], d0[f"{prefix}_us_sum"])
        out: dict[str, Any] = {
            "count": cnt,
            "avg_us": round(us_sum / cnt, 1) if cnt else 0.0,
            "sum_us": us_sum,
            "cum_max_us": int(d1[f"{prefix}_us_max"]),
        }
        if hist_key:
            hd = [u32_delta(b, a) for a, b in zip(d0[hist_key], d1[hist_key])]
            out["hist"] = decode_hist_percentiles(hd, bounds)
        return out

    cores = []
    num_cores = min(8, int(s1.get("num_cores", 8)))
    for c in range(num_cores):
        win = int(s1["core_window"][c]) - int(s0["core_window"][c])
        busy = int(s1["core_busy"][c]) - int(s0["core_busy"][c])
        runs = u32_delta(s1["core_runs"][c], s0["core_runs"][c])
        pct = round(100.0 * busy / win, 2) if win > 0 else None
        cores.append({"core": c, "runs": runs, "busy_pct": pct})

    budget_frames = u32_delta(d1["budget_frames"], d0["budget_frames"])
    budget_us_sum = u32_delta(d1["budget_us_sum"], d0["budget_us_sum"])
    gpu_blits = u32_delta(g1["blit_count"], g0["blit_count"])
    gpu_blit_us_sum = u32_delta(g1["blit_us_sum"], g0["blit_us_sum"])
    gpu_waits = u32_delta(g1["wait_count"], g0["wait_count"])
    gpu_wait_us_sum = u32_delta(g1["wait_us_sum"], g0["wait_us_sum"])

    return {
        "duration_ms": round(duration_ms, 1),
        "tk_ticks": u32_delta(s1["tk_ticks"], s0["tk_ticks"]),
        "usb_polls": u32_delta(s1["usb_polls"], s0["usb_polls"]),
        "usb_ep0_err": u32_delta(s1["usb_ep0_err"], s0["usb_ep0_err"]),
        "touch": {
            "irqs": u32_delta(s1["touch_irqs"], s0["touch_irqs"]),
            "ring_wr": u32_delta(s1["touch_ring_wr"], s0["touch_ring_wr"]),
            "ok": u32_delta(s1["touch_ok"], s0["touch_ok"]),
            "err": u32_delta(s1["touch_err"], s0["touch_err"]),
        },
        "cpu": {
            "little_mhz": int(s1["little_mhz"]),
            "big_mhz": int(s1["big_mhz"]),
            "big_temp_c": round(int(s1["big_temp_mc"]) / 1000.0, 1),
            "little_temp_c": round(int(s1["little_temp_mc"]) / 1000.0, 1),
            "cores": cores,
        },
        "display": {
            "frames": budget_frames,
            "over_budget": u32_delta(d1["budget_over"], d0["budget_over"]),
            "budget_avg_us": round(budget_us_sum / budget_frames, 1) if budget_frames else 0.0,
            "flips_all": u32_delta(d1["flips_all"] & 0xFFFF, d0["flips_all"] & 0xFFFF),
            "irqs_all": u32_delta(d1["irqs_all"] & 0xFFFF, d0["irqs_all"] & 0xFFFF),
            "zc_flips": u32_delta(d1["zc_flips"], d0["zc_flips"]),
            "disp_gpu_blits": u32_delta(d1["gpu_blits"], d0["gpu_blits"]),
            "beam_none": u32_delta(d1["beam_none"], d0["beam_none"]),
            "beam_late": u32_delta(d1["beam_late"], d0["beam_late"]),
            "beam_forced": u32_delta(d1["beam_forced"], d0["beam_forced"]),
            "disp_scan": hex(int(d1["scan"])),
            "clean": stage_stat("clean", "clean_hist", SUBMS_HIST_BOUNDS_US),
            "gpu_blit": stage_stat("gpu_blit", "gpu_blit_hist", SUBMS_HIST_BOUNDS_US),
            "cpu_copy": stage_stat("cpu_copy"),
            "touch_to_commit": stage_stat("touch_to_commit", "touch_to_commit_hist", MS_HIST_BOUNDS_US),
            "touch_to_flip": stage_stat("touch_to_flip", "touch_to_flip_hist", MS_HIST_BOUNDS_US),
            "vsync_flip": stage_stat("vsync_flip"),
        },
        "gpu": {
            "ops": u32_delta(g1["ops"], g0["ops"]),
            "blits": gpu_blits,
            "blit_avg_us": round(gpu_blit_us_sum / gpu_blits, 1) if gpu_blits else 0.0,
            "blit_cum_max_us": int(g1["blit_us_max"]),
            "submits": u32_delta(g1["submit_count"], g0["submit_count"]),
            "waits": gpu_waits,
            "wait_avg_us": round(gpu_wait_us_sum / gpu_waits, 1) if gpu_waits else 0.0,
            "wait_cum_max_us": int(g1["wait_us_max"]),
            "irqs": u32_delta(g1["irq_count"], g0["irq_count"]),
            "yields": u32_delta(g1["yield_count"], g0["yield_count"]),
            "faults": u32_delta(g1["faults"], g0["faults"]),
        },
    }


def parse_status_fields(text: str) -> dict[str, str]:
    out: dict[str, str] = {}
    for line in text.splitlines():
        if line.startswith("---"):
            break
        parts = line.split(None, 1)
        if len(parts) == 2:
            out[parts[0]] = parts[1].strip()
    return out


def extract_open_log_lines(status_text: str) -> list[str]:
    if "--- open log ---" not in status_text:
        return []
    return status_text.split("--- open log ---", 1)[1].splitlines()


def diff_log_lines(before: list[str], after: list[str]) -> list[str]:
    if not after:
        return []
    if not before:
        return after
    # Handle circular open_log ring wraps where after[0] may be a newly truncated head line.
    max_drop = min(len(after), 16)
    for drop in range(max_drop):
        rem = len(after) - drop
        for k in range(min(len(before), rem), 1, -1):
            if before[-k:] == after[drop : drop + k]:
                return after[drop + k :]
    for k in range(min(len(before), len(after)), 0, -1):
        if before[-k:] == after[:k]:
            return after[k:]
    return after


def parse_motion_metrics(lines: list[str]) -> dict[str, Any]:
    res: dict[str, Any] = {"lines": lines}

    def num(s: str, key: str) -> float | None:
        m = re.search(re.escape(key) + r"\s+([0-9.]+)", s)
        return float(m.group(1)) if m else None

    for l in lines:
        for tag in ("open", "close", "back"):
            if f"{tag}: movement " in l:
                res.setdefault(tag, {})["frames"] = num(l, "movement")
                res[tag]["span_ms"] = num(l, "frames in")
                res[tag]["first_ms"] = num(l, "first after")
                res[tag]["waited_ms"] = num(l, "waited for the app")
                res[tag]["gap_avg_ms"] = num(l, "gap avg")
                res[tag]["gap_max_ms"] = num(l, "max")
                res[tag]["over_20ms"] = num(l, "over 20 ms")
                res[tag]["draw_avg_ms"] = num(l, "draw avg")
            elif f"{tag}: longest gap " in l:
                res.setdefault(tag, {})["longest_at"] = num(l, "longest gap at frame")
                res[tag]["let_go_at"] = num(l, "let go at")
                res[tag]["after_over_20ms"] = num(l, "over 20 ms")
                res[tag]["after_longest_ms"] = num(l, "longest")
                res[tag]["display_held_ms"] = num(l, "display held")
                res[tag]["hand_over_ms"] = num(l, "hand-over")
                res[tag]["landed_in_tile"] = "landed in its tile" in l
            elif f"{tag}: stages " in l:
                res.setdefault(tag, {})["stages_line"] = l
        if l.startswith("home: coast ") and "stages" not in l:
            res["home_coast"] = {"frames": num(l, "coast"), "every_ms": num(l, "every"), "max_ms": num(l, "max"), "raw": l}
        elif l.startswith("home: coast stages "):
            res["home_coast_stages"] = l
        elif l.startswith("home: drag stages "):
            res["home_drag_stages"] = l
        elif l.startswith("home: pull ") and "stages" not in l:
            res["home_pull"] = {"frames": num(l, "pull"), "first_ms": num(l, "first"), "longest_ms": num(l, "longest"), "raw": l}
        elif l.startswith("home: pull stages "):
            res["home_pull_stages"] = l
    return res


def ppm_to_png(ppm_path: Path, png_path: Path) -> Path:
    try:
        from PIL import Image  # type: ignore
        Image.open(ppm_path).save(png_path)
        ppm_path.unlink(missing_ok=True)
        return png_path
    except ImportError:
        sips = Path("/usr/bin/sips")
        if sips.exists():
            subprocess.run([str(sips), "-s", "format", "png", str(ppm_path), "--out", str(png_path)], check=True, capture_output=True)
            ppm_path.unlink(missing_ok=True)
            return png_path
        return ppm_path


def capture_screenshot(host_bin: Path, out_png: Path, *, location: str = ALLOWED_LOCATION) -> Path:
    out_png.parent.mkdir(parents=True, exist_ok=True)
    ppm = out_png.with_suffix(".ppm")
    run_host(host_bin, ["screenshot", str(ppm)], location=location, timeout=120.0)
    return ppm_to_png(ppm, out_png)


def ram_boot_and_verify(host_bin: Path, boot_img: Path, *, location: str = ALLOWED_LOCATION, timeout_sec: float = 120.0) -> dict[str, str]:
    assert_safe_location(location)
    if not boot_img.is_file():
        raise FileNotFoundError(boot_img)

    # Check if already in fastboot, else reboot-bootloader via safe USB location
    fb_devs = subprocess.run([str(FASTBOOT_BIN), "devices"], capture_output=True, text=True, timeout=10).stdout
    if ALLOWED_SERIAL not in fb_devs:
        run_host(host_bin, ["reboot-bootloader"], location=location, timeout=10)
        deadline = time.time() + 45.0
        while time.time() < deadline:
            time.sleep(1.5)
            fb_devs = subprocess.run([str(FASTBOOT_BIN), "devices"], capture_output=True, text=True, timeout=10).stdout
            if ALLOWED_SERIAL in fb_devs:
                break
        if ALLOWED_SERIAL not in fb_devs:
            raise RuntimeError(f"Fastboot device {ALLOWED_SERIAL} did not appear")

    gv_cmd = [str(FASTBOOT_BIN), "-s", ALLOWED_SERIAL, "getvar", "product"]
    assert_safe_fastboot_cmd(gv_cmd)
    gv = subprocess.run(gv_cmd, capture_output=True, text=True, timeout=10)
    if "fogona" not in (gv.stdout + gv.stderr).lower():
        raise RuntimeError(f"Unexpected fastboot product: {gv.stdout} {gv.stderr}")

    boot_cmd = [str(FASTBOOT_BIN), "-s", ALLOWED_SERIAL, "boot", str(boot_img)]
    assert_safe_fastboot_cmd(boot_cmd)
    subprocess.run(boot_cmd, check=True, timeout=60)

    deadline = time.time() + timeout_sec
    last_fields: dict[str, str] = {}
    while time.time() < deadline:
        time.sleep(1.5)
        try:
            st = run_host(host_bin, ["status"], location=location, timeout=5)
        except Exception:
            continue
        fields = parse_status_fields(st)
        lines = extract_open_log_lines(st)
        last_fields = fields
        if fields.get("wifi_ready") == "0x574c414e" and (
            any(l.startswith("home: ") for l in lines) or int(fields.get("disp_flips", "0"), 16) > 5
        ):
            # Give apps/modem a few seconds to settle cleanly
            time.sleep(3.0)
            st = run_host(host_bin, ["status"], location=location, timeout=5)
            fields = parse_status_fields(st)
            for k in ("open_fault0", "last_fault0"):
                if fields.get(k) not in ("0x0", "0"):
                    raise RuntimeError(f"Hardware boot fault {k}={fields.get(k)}")
            return fields
    raise TimeoutError(f"Timed out waiting for full Fogona boot on {ALLOWED_LOCATION}: {last_fields}")


def replay_and_measure(
    host_bin: Path,
    name: str,
    steps: list[tuple[int, int, int, int]],
    *,
    settle_sec: float = 1.8,
    location: str = ALLOWED_LOCATION,
    shot_path: Path | None = None,
) -> dict[str, Any]:
    safe_loc = assert_safe_location(location)
    # Reset fast loadmeter & take exact BEFORE snapshot
    snap0 = json.loads(run_host(host_bin, ["perf", "--reset", "--json"], location=safe_loc, timeout=10))
    st0 = run_host(host_bin, ["status"], location=safe_loc, timeout=10)
    log0 = extract_open_log_lines(st0)

    seen = list(log0)
    captured_lines: list[str] = []

    def poll_log():
        nonlocal seen
        cur = extract_open_log_lines(run_host(host_bin, ["status"], location=safe_loc, timeout=10))
        new = diff_log_lines(seen, cur)
        if new:
            captured_lines.extend(new)
        seen = cur

    replay_res = json.loads(
        run_host(host_bin, ["touch-replay"], location=safe_loc, stdin_text=format_steps(steps), timeout=30)
    )
    end_settle = time.time() + settle_sec
    while time.time() < end_settle:
        time.sleep(0.25)
        poll_log()

    if shot_path is not None:
        capture_screenshot(host_bin, shot_path, location=safe_loc)
        poll_log()

    snap1 = json.loads(run_host(host_bin, ["perf", "--json"], location=safe_loc, timeout=10))
    st_end = run_host(host_bin, ["status"], location=safe_loc, timeout=10)
    fields_end = parse_status_fields(st_end)
    for l in diff_log_lines(seen, extract_open_log_lines(st_end)):
        captured_lines.append(l)

    return {
        "name": name,
        "replay": replay_res,
        "perf_delta": compute_perf_delta(snap0, snap1),
        "log": parse_motion_metrics(captured_lines),
        "faults": {"open_fault0": fields_end.get("open_fault0"), "last_fault0": fields_end.get("last_fault0")},
    }


def _wait_for_home(host_bin: Path, *, location: str = ALLOWED_LOCATION) -> None:
    """Return Home to scroll=0 with search/editing dismissed cleanly."""
    run_host(host_bin, ["touch-replay"], location=location, stdin_text=format_steps(make_line_gesture_120hz(180, 796, 180, 320, duration_ms=140)), timeout=15)
    time.sleep(1.5)
    for _ in range(3):
        run_host(host_bin, ["touch-replay"], location=location, stdin_text=format_steps(make_line_gesture_120hz(180, 260, 180, 740, duration_ms=140)), timeout=15)
        time.sleep(1.0)
    # Close search if pull opened it cleanly
    run_host(host_bin, ["touch-replay"], location=location, stdin_text=format_steps(make_line_gesture_120hz(180, 796, 180, 360, duration_ms=140)), timeout=15)
    time.sleep(1.2)


def run_benchmark_suite(host_bin: Path, out_dir: Path, *, location: str = ALLOWED_LOCATION) -> dict[str, Any]:
    safe_loc = assert_safe_location(location)
    out_dir.mkdir(parents=True, exist_ok=True)
    shots = out_dir / "screenshots"
    shots.mkdir(exist_ok=True)

    boot_st = parse_status_fields(run_host(host_bin, ["status"], location=safe_loc, timeout=10))
    _wait_for_home(host_bin, location=safe_loc)
    capture_screenshot(host_bin, shots / "01-home-idle.png", location=safe_loc)

    results: dict[str, Any] = {
        "location": safe_loc,
        "serial": ALLOWED_SERIAL,
        "boot_health": {k: boot_st.get(k) for k in (
            "open_fault0", "last_fault0", "wifi_ready", "modem_state", "ipa_state",
            "gpu_2d_ok", "gpu_3d_ok", "touch_fwid", "mdss_vig0", "disp_scan",
            "cpu_little_mhz", "cpu_big_mhz", "tsens_big_mc", "tsens_little_mc",
        )},
        "scenarios": [],
    }

    # 1. Idle sanity window (2 s)
    snap_i0 = json.loads(run_host(host_bin, ["perf", "--reset", "--json"], location=safe_loc))
    time.sleep(2.0)
    snap_i1 = json.loads(run_host(host_bin, ["perf", "--json"], location=safe_loc))
    results["scenarios"].append({"name": "idle_2s", "perf_delta": compute_perf_delta(snap_i0, snap_i1)})

    # 2. Continuous 120 Hz Home drag (down-drag scrolling list smoothly, hold 120 ms to suppress coast)
    _wait_for_home(host_bin, location=safe_loc)
    drag_steps = make_line_gesture_120hz(180, 650, 180, 220, duration_ms=600, hold_end_ms=120)
    results["scenarios"].append(
        replay_and_measure(host_bin, "home_drag_120hz", drag_steps, settle_sec=1.5, location=safe_loc, shot_path=shots / "02-home-drag-scrolled.png")
    )

    # 3. Home flick + coast deceleration
    _wait_for_home(host_bin, location=safe_loc)
    flick_steps = make_line_gesture_120hz(180, 660, 180, 300, duration_ms=125)
    results["scenarios"].append(
        replay_and_measure(host_bin, "home_flick_coast_120hz", flick_steps, settle_sec=2.5, location=safe_loc, shot_path=shots / "03-home-coast-end.png")
    )

    # 4. Search pull-down & dismiss (start from scrolled=0)
    _wait_for_home(host_bin, location=safe_loc)
    pull_steps = make_line_gesture_120hz(180, 220, 180, 640, duration_ms=260)
    results["scenarios"].append(
        replay_and_measure(host_bin, "search_pull_down_120hz", pull_steps, settle_sec=1.8, location=safe_loc, shot_path=shots / "04-search-open.png")
    )
    dismiss_steps = make_line_gesture_120hz(180, 796, 180, 360, duration_ms=140)
    results["scenarios"].append(
        replay_and_measure(host_bin, "search_dismiss_120hz", dismiss_steps, settle_sec=1.5, location=safe_loc, shot_path=shots / "05-search-dismissed.png")
    )

    # 5. Cold App Open (Settings at (95, 550) on scroll=0) & Close
    _wait_for_home(host_bin, location=safe_loc)
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_open_cold_settings", make_tap_120hz(95, 550), settle_sec=2.2, location=safe_loc, shot_path=shots / "06-app-settings-cold.png")
    )
    # 5b. Fast-flick App Close (120 Hz)
    fast_close = make_line_gesture_120hz(180, 796, 180, 560, duration_ms=100)
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_close_fast_flick_120hz", fast_close, settle_sec=2.0, location=safe_loc, shot_path=shots / "07-close-fast-home.png")
    )

    # 6. Warm App Open (Settings again) & Slow-drag Close (120 Hz)
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_open_warm_settings", make_tap_120hz(95, 550), settle_sec=1.8, location=safe_loc)
    )
    slow_close = make_line_gesture_120hz(180, 796, 180, 316, duration_ms=600, hold_end_ms=350)
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_close_slow_drag_120hz", slow_close, settle_sec=2.0, location=safe_loc)
    )

    # 7. Warm App Open (Messages at (265, 250)) & Interrupted/Cancelled Close (120 Hz)
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_open_cold_messages", make_tap_120hz(265, 250), settle_sec=2.2, location=safe_loc, shot_path=shots / "08-app-messages-cold.png")
    )
    cancelled_close = make_poly_gesture_120hz([(180, 796, 0), (180, 580, 167), (180, 580, 50), (180, 790, 167)])
    results["scenarios"].append(
        replay_and_measure(host_bin, "app_close_cancelled_120hz", cancelled_close, settle_sec=2.0, location=safe_loc, shot_path=shots / "09-close-cancelled-back.png")
    )
    # Clean exit back to Home
    replay_and_measure(host_bin, "app_close_cleanup", fast_close, settle_sec=1.5, location=safe_loc)

    report_path = out_dir / "report.json"
    report_path.write_text(json.dumps(results, indent=2) + "\n", encoding="utf-8")
    return results


def main(argv: list[str] | None = None) -> int:
    p = argparse.ArgumentParser(description="Safe 0x04100000/ZL8326SLQF benchmark runner")
    p.add_argument("--location", default=ALLOWED_LOCATION, help=f"USB location (must be {ALLOWED_LOCATION})")
    p.add_argument("--host-bin", type=Path, default=None)
    sub = p.add_subparsers(dest="cmd", required=True)

    p_build = sub.add_parser("build", help="Build full-radio+GPU+15-app boot.img + fogona-host")
    p_build.add_argument("--repo", type=Path, default=REPO)
    p_build.add_argument("--out", type=Path, default=None)
    p_build.add_argument(
        "--perf-bench",
        action=argparse.BooleanOptionalAction,
        default=True,
        help="enable -DFOGONA_PERF_BENCH (0x53 replay + 0x50 telemetry + load meters; default: enabled)",
    )

    p_boot = sub.add_parser("boot", help=f"RAM-boot ONLY (no flash!) via fastboot -s {ALLOWED_SERIAL} boot")
    p_boot.add_argument("boot_img", type=Path)

    p_suite = sub.add_parser("suite", help="Run full 120 Hz benchmark suite and capture screenshots")
    p_suite.add_argument("--out-dir", type=Path, required=True)

    sub.add_parser("perf", help="Print JSON perf snapshot")
    sub.add_parser("status", help="Print status & open log")

    args = p.parse_args(argv)
    safe_loc = assert_safe_location(args.location)
    host_bin = args.host_bin or (REPO / "build/fogona-tools/fogona-host")

    if args.cmd == "build":
        repo = args.repo.resolve()
        h = build_host_tool(repo)
        out = args.out or (repo / "build/sel4/fogona-bench")
        boot_img = build_fogona_image(repo, out, perf_bench=args.perf_bench)
        print(json.dumps({"host_bin": str(h), "boot_img": str(boot_img), "bytes": boot_img.stat().st_size}))
        return 0
    if args.cmd == "boot":
        fields = ram_boot_and_verify(host_bin, args.boot_img, location=safe_loc)
        print(json.dumps(fields, indent=2))
        return 0
    if args.cmd == "suite":
        res = run_benchmark_suite(host_bin, args.out_dir, location=safe_loc)
        print(f"Wrote benchmark report to {args.out_dir / 'report.json'}")
        return 0
    if args.cmd == "perf":
        print(run_host(host_bin, ["perf", "--json"], location=safe_loc), end="")
        return 0
    if args.cmd == "status":
        print(run_host(host_bin, ["status"], location=safe_loc), end="")
        return 0
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
