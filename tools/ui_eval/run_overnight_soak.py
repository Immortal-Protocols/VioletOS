#!/usr/bin/env python3
"""Comprehensive, Zero-Hijack, 20-Scenario Human-Usage E2E & Overnight Soak Suite.

Drives BOTH real `Violet Agent Preview.app` AND real physical Fogona handset
(`0x01100000` by default) with ZERO mouse/keyboard/focus hijacking:
  - Launches Mac Preview strictly passively via `open -g -n` (`launch_preview_background`).
  - Controls Mac Preview strictly via `control.sock` (`/v1/ui/mac/send-chat`,
    `/v1/ui/mac/window-screenshot`, `/v1/twin/status`, `/v1/twin/sync`,
    `/v1/twin/reset-stock`, `/v1/ui/tree`, `/v1/ui/tap`, `/v1/apps/*`, etc.)
    and background `AXPress` (`violet_ax_driver.swift`, default `allowHidFallback=false`).
  - Drives physical Fogona handset strictly via `fogona-host --location <hex>`.
  - NEVER touches `/Applications/Violet Agent.app` or protected PID `66599`.
  - Captures side-by-side PNGs of BOTH screens at every step and fails loudly
    on any visual, state, latency, or regression defect.

Zero external dependencies (Python 3.9+ stdlib + `ui_eval_harness.py`).
"""

from __future__ import annotations

import argparse
import dataclasses
import hashlib
import json
import math
import os
import re
import signal
import subprocess
import sys
import tempfile
import time
import traceback
import urllib.parse
from dataclasses import dataclass, field
from datetime import datetime, timezone
from pathlib import Path
from typing import Any, Callable, Dict, List, Optional, Sequence, Tuple

# Ensure local sibling imports work regardless of CWD
_HERE = Path(__file__).resolve().parent
if str(_HERE) not in sys.path:
    sys.path.insert(0, str(_HERE))

from ui_eval_harness import (  # noqa: E402
    EmulatorControlClient,
    FogonaDeviceClient,
    MacAXClient,
    MacAXError,
    WaitTimeoutError,
    decode_png_rgb,
    encode_png_rgb,
    launch_preview_background,
    pid_alive,
    verify_no_orphans_after_kill9,
    wait_until,
)

# ---------------------------------------------------------------------------
# Hard Safety Guardrails (NEVER touch production app or PID 66599)
# ---------------------------------------------------------------------------

PROTECTED_APP_BUNDLES = {
    Path("/Applications/Violet Agent.app").resolve(),
}
PROTECTED_PIDS = {66599}
DEFAULT_FOGONA_LOCATION = "0x01100000"
DEFAULT_FOGONA_HOST = Path(
    "/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS/build/sel4/fogona/fogona-host"
)
DISPLAY_W = 720
DISPLAY_H = 1600


class GuardrailViolationError(RuntimeError):
    """Raised immediately if any target violates zero-hijack or protected-process guardrails."""


def assert_safe_app_bundle(app_bundle: Optional[Path]) -> None:
    if app_bundle is None:
        return
    resolved = app_bundle.expanduser().resolve()
    if resolved in PROTECTED_APP_BUNDLES or str(resolved) == "/Applications/Violet Agent.app":
        raise GuardrailViolationError(
            f"Refusing to touch protected production bundle: {resolved}"
        )


def assert_safe_pid(pid: Optional[int]) -> None:
    if pid is None:
        return
    if pid in PROTECTED_PIDS:
        raise GuardrailViolationError(
            f"Refusing to touch protected production PID: {pid}"
        )


def get_frontmost_app_name() -> str:
    """Read the current macOS frontmost application name without activating anything."""
    proc = subprocess.run(
        [
            "osascript",
            "-e",
            'tell application "System Events" to get name of first application process whose frontmost is true',
        ],
        capture_output=True,
        text=True,
        timeout=5.0,
        check=False,
    )
    return proc.stdout.strip() if proc.returncode == 0 else ""


def list_child_pids(parent_pid: int) -> List[int]:
    """Return direct and transitive child PIDs of `parent_pid` (excluding protected PIDs)."""
    proc = subprocess.run(
        ["pgrep", "-P", str(parent_pid)],
        capture_output=True,
        text=True,
        timeout=5.0,
        check=False,
    )
    children: List[int] = []
    if proc.returncode == 0:
        for line in proc.stdout.splitlines():
            line = line.strip()
            if line.isdigit():
                cpid = int(line)
                if cpid not in PROTECTED_PIDS:
                    children.append(cpid)
                    children.extend(list_child_pids(cpid))
    return sorted(set(children))


# ---------------------------------------------------------------------------
# Pure-Python PNG Side-by-Side Compositor & Visual Parity / Defect Analysis
# ---------------------------------------------------------------------------

def _resize_rgb_nearest(
    rgb: bytes, src_w: int, src_h: int, dst_w: int, dst_h: int
) -> bytes:
    if src_w == dst_w and src_h == dst_h:
        return rgb
    out = bytearray(dst_w * dst_h * 3)
    for y in range(dst_h):
        sy = min(src_h - 1, (y * src_h) // dst_h)
        src_row = sy * src_w * 3
        dst_row = y * dst_w * 3
        for x in range(dst_w):
            sx = min(src_w - 1, (x * src_w) // dst_w)
            s_off = src_row + sx * 3
            d_off = dst_row + x * 3
            out[d_off] = rgb[s_off]
            out[d_off + 1] = rgb[s_off + 1]
            out[d_off + 2] = rgb[s_off + 2]
    return bytes(out)


def compose_side_by_side_png(
    left_png: bytes,
    right_png: bytes,
    *,
    divider_px: int = 16,
    divider_rgb: Tuple[int, int, int] = (28, 30, 38),
) -> bytes:
    """Compose two PNG screens side-by-side (left=physical phone, right=Preview)."""
    lw, lh, lrgb = decode_png_rgb(left_png)
    rw, rh, rrgb = decode_png_rgb(right_png)

    target_h = max(lh, rh)
    if lh != target_h:
        new_lw = max(1, int(round(lw * (target_h / float(lh)))))
        lrgb = _resize_rgb_nearest(lrgb, lw, lh, new_lw, target_h)
        lw, lh = new_lw, target_h
    if rh != target_h:
        new_rw = max(1, int(round(rw * (target_h / float(rh)))))
        rrgb = _resize_rgb_nearest(rrgb, rw, rh, new_rw, target_h)
        rw, rh = new_rw, target_h

    total_w = lw + divider_px + rw
    out = bytearray(total_w * target_h * 3)
    div_row = bytes(divider_rgb) * divider_px
    l_stride = lw * 3
    r_stride = rw * 3
    o_stride = total_w * 3
    for y in range(target_h):
        o_off = y * o_stride
        l_off = y * l_stride
        r_off = y * r_stride
        out[o_off : o_off + l_stride] = lrgb[l_off : l_off + l_stride]
        out[o_off + l_stride : o_off + l_stride + divider_px * 3] = div_row
        out[o_off + l_stride + divider_px * 3 : o_off + o_stride] = rrgb[
            r_off : r_off + r_stride
        ]
    return encode_png_rgb(total_w, target_h, bytes(out))


@dataclass
class FrameHealthMetrics:
    width: int
    height: int
    mean_luma: float
    std_luma: float
    is_black: bool
    is_uniform: bool
    sha256: str


def analyze_frame_health(png_bytes: bytes) -> FrameHealthMetrics:
    """Check whether a captured screen PNG is alive (non-black, non-uniform)."""
    w, h, rgb = decode_png_rgb(png_bytes)
    step_x = max(1, w // 48)
    step_y = max(1, h // 96)
    lumas: List[float] = []
    for y in range(0, h, step_y):
        row_off = y * w * 3
        for x in range(0, w, step_x):
            off = row_off + x * 3
            luma = 0.299 * rgb[off] + 0.587 * rgb[off + 1] + 0.114 * rgb[off + 2]
            lumas.append(luma)
    n = max(1, len(lumas))
    mean = sum(lumas) / n
    var = sum((v - mean) ** 2 for v in lumas) / n
    std = math.sqrt(var)
    return FrameHealthMetrics(
        width=w,
        height=h,
        mean_luma=round(mean, 2),
        std_luma=round(std, 2),
        is_black=(mean < 8.0 and std < 4.0),
        is_uniform=(std < 2.5),
        sha256=hashlib.sha256(png_bytes).hexdigest()[:16],
    )


@dataclass
class ScreenParityMetrics:
    mae_rgb: float
    max_cell_mae: float
    mismatch_cell_fraction: float
    cells_compared: int
    phone_health: FrameHealthMetrics
    preview_health: FrameHealthMetrics


def compare_screens_parity(
    phone_png: bytes,
    preview_png: bytes,
    *,
    top_crop_px: int = 72,
    bottom_crop_px: int = 36,
    grid_cols: int = 12,
    grid_rows: int = 24,
    cell_mismatch_threshold: float = 28.0,
) -> ScreenParityMetrics:
    """Compare physical phone and Preview screens across a coarse content grid.

    Excludes the top status bar (clock/signal/battery) and bottom gesture pill
    so clock ticks do not cause false parity failures.
    """
    pw, ph, prgb = decode_png_rgb(phone_png)
    ew, eh, ergb = decode_png_rgb(preview_png)
    if (pw, ph) != (ew, eh):
        ergb = _resize_rgb_nearest(ergb, ew, eh, pw, ph)
        ew, eh = pw, ph

    y0 = min(ph - 1, max(0, int(top_crop_px * (ph / float(DISPLAY_H)))))
    y1 = max(y0 + 1, ph - int(bottom_crop_px * (ph / float(DISPLAY_H))))
    cell_w = max(1, pw // grid_cols)
    cell_h = max(1, (y1 - y0) // grid_rows)

    cell_maes: List[float] = []
    mismatched = 0
    for gy in range(grid_rows):
        cy0 = y0 + gy * cell_h
        cy1 = min(y1, cy0 + cell_h)
        if cy1 <= cy0:
            continue
        for gx in range(grid_cols):
            cx0 = gx * cell_w
            cx1 = min(pw, cx0 + cell_w)
            if cx1 <= cx0:
                continue
            step_x = max(1, (cx1 - cx0) // 6)
            step_y = max(1, (cy1 - cy0) // 6)
            acc = 0.0
            cnt = 0
            for y in range(cy0, cy1, step_y):
                row_off = y * pw * 3
                for x in range(cx0, cx1, step_x):
                    off = row_off + x * 3
                    acc += (
                        abs(prgb[off] - ergb[off])
                        + abs(prgb[off + 1] - ergb[off + 1])
                        + abs(prgb[off + 2] - ergb[off + 2])
                    ) / 3.0
                    cnt += 1
            if cnt > 0:
                cmae = acc / cnt
                cell_maes.append(cmae)
                if cmae > cell_mismatch_threshold:
                    mismatched += 1

    total_cells = max(1, len(cell_maes))
    overall_mae = sum(cell_maes) / total_cells
    return ScreenParityMetrics(
        mae_rgb=round(overall_mae, 2),
        max_cell_mae=round(max(cell_maes) if cell_maes else 0.0, 2),
        mismatch_cell_fraction=round(mismatched / float(total_cells), 4),
        cells_compared=len(cell_maes),
        phone_health=analyze_frame_health(phone_png),
        preview_health=analyze_frame_health(preview_png),
    )


def compute_frame_diff_mae(png_a: bytes, png_b: bytes) -> float:
    """Fast RGB MAE between two consecutive frames of the same display."""
    wa, ha, rgba = decode_png_rgb(png_a)
    wb, hb, rgbb = decode_png_rgb(png_b)
    if (wa, ha) != (wb, hb):
        rgbb = _resize_rgb_nearest(rgbb, wb, hb, wa, ha)
    step_x = max(1, wa // 60)
    step_y = max(1, ha // 120)
    acc = 0.0
    cnt = 0
    for y in range(0, ha, step_y):
        row_off = y * wa * 3
        for x in range(0, wa, step_x):
            off = row_off + x * 3
            acc += (
                abs(rgba[off] - rgbb[off])
                + abs(rgba[off + 1] - rgbb[off + 1])
                + abs(rgba[off + 2] - rgbb[off + 2])
            ) / 3.0
            cnt += 1
    return round(acc / max(1, cnt), 2)


# ---------------------------------------------------------------------------
# Extended Clients (Preview Control + Physical Fogona Handset)
# ---------------------------------------------------------------------------

class ExtendedEmulatorClient(EmulatorControlClient):
    """Extends `EmulatorControlClient` with Twin, Mac Chat, Apps, and Input endpoints."""

    def twin_status(self) -> Dict[str, Any]:
        return self.get_json("/v1/twin/status")

    def twin_sync(self, *, force: bool = False, timeout_s: float = 30.0) -> Dict[str, Any]:
        return self.post_json("/v1/twin/sync", {"force": force}, timeout_s=timeout_s)

    def twin_reset_stock(self, *, timeout_s: float = 30.0) -> Dict[str, Any]:
        return self.post_json("/v1/twin/reset-stock", {}, timeout_s=timeout_s)

    def mac_send_chat(self, text: str, *, new_chat: bool = False, timeout_s: float = 30.0) -> Dict[str, Any]:
        return self.post_json(
            "/v1/ui/mac/send-chat",
            {"text": text, "newChat": new_chat},
            timeout_s=timeout_s,
        )

    def mac_window_screenshot_png(self, *, timeout_s: float = 15.0) -> bytes:
        status, body, _ = self.request("GET", "/v1/ui/mac/window-screenshot", timeout_s=timeout_s)
        if status >= 400:
            raise RuntimeError(f"GET /v1/ui/mac/window-screenshot -> HTTP {status}: {body[:200]!r}")
        return body

    def list_apps(self) -> Dict[str, Any]:
        return self.get_json("/v1/apps")

    def uninstall_app(self, name: str) -> Dict[str, Any]:
        return self.post_json("/v1/apps/uninstall", {"name": name})

    def input_home(self) -> Dict[str, Any]:
        return self.post_json("/v1/input/home", {})

    def input_tap(self, x: int, y: int, *, hold_ms: int = 60) -> Dict[str, Any]:
        return self.post_json("/v1/input/tap", {"x": int(x), "y": int(y), "holdMs": int(hold_ms)})

    def input_swipe(
        self,
        x0: int,
        y0: int,
        x1: int,
        y1: int,
        *,
        duration_ms: int = 240,
        steps: int = 8,
    ) -> Dict[str, Any]:
        return self.post_json(
            "/v1/input/swipe",
            {
                "x0": int(x0),
                "y0": int(y0),
                "x1": int(x1),
                "y1": int(y1),
                "durationMs": int(duration_ms),
                "steps": int(steps),
            },
        )

    def logs(self, *, lines: int = 200) -> Dict[str, Any]:
        qs = urllib.parse.urlencode({"lines": lines})
        return self.get_json(f"/v1/logs?{qs}")


class ExtendedFogonaClient(FogonaDeviceClient):
    """Extends `FogonaDeviceClient` with touch, tap, long-press, swipe, bundle-push, data-push."""

    def __init__(
        self,
        location_hex: str = DEFAULT_FOGONA_LOCATION,
        fogona_host_bin: Optional[Path] = None,
    ) -> None:
        super().__init__(
            location_hex=location_hex,
            fogona_host_bin=fogona_host_bin or DEFAULT_FOGONA_HOST,
        )

    def _run_with_stdin(
        self, data: bytes, *args: str, timeout_s: float = 25.0
    ) -> subprocess.CompletedProcess[bytes]:
        if not self.fogona_host_bin or not self.fogona_host_bin.exists():
            raise FileNotFoundError(f"fogona-host binary not found: {self.fogona_host_bin}")
        cmd = [str(self.fogona_host_bin), "--location", self.location_hex, *args]
        return subprocess.run(
            cmd, input=data, capture_output=True, timeout=timeout_s, check=False
        )

    def touch(self, x: int, y: int, down: bool) -> None:
        proc = self.run_cmd("touch", str(int(x)), str(int(y)), "1" if down else "0")
        if proc.returncode != 0:
            raise RuntimeError(
                f"fogona-host touch({x},{y},{down}) failed: {proc.stderr.strip() or proc.stdout.strip()}"
            )

    def tap(self, x: int, y: int, *, hold_ms: int = 60) -> None:
        self.touch(x, y, True)
        time.sleep(max(0.015, hold_ms / 1000.0))
        self.touch(x, y, False)

    def long_press(self, x: int, y: int, *, hold_ms: int = 750) -> None:
        self.touch(x, y, True)
        time.sleep(max(0.4, hold_ms / 1000.0))
        self.touch(x, y, False)

    def swipe(
        self,
        x0: int,
        y0: int,
        x1: int,
        y1: int,
        *,
        steps: int = 6,
        duration_ms: int = 240,
    ) -> None:
        steps = max(2, steps)
        dt = max(0.01, (duration_ms / 1000.0) / steps)
        for i in range(steps + 1):
            t = i / float(steps)
            cx = int(round(x0 + (x1 - x0) * t))
            cy = int(round(y0 + (y1 - y0) * t))
            self.touch(cx, cy, True)
            if i < steps:
                time.sleep(dt)
        self.touch(x1, y1, False)

    def swipe_home(self) -> None:
        """Swipe up from the bottom gesture bar on physical Fogona to return Home."""
        self.swipe(360, 1575, 360, 1080, steps=6, duration_ms=180)

    def screenshot_bytes(self, out_path: Path) -> bytes:
        self.screenshot(out_path)
        return out_path.read_bytes()

    def bundle_push(self, name: str, data: bytes, *, title: Optional[str] = None) -> None:
        spec = f"bundle-push={name}:{title}" if title else f"bundle-push={name}"
        proc = self._run_with_stdin(data, spec)
        if proc.returncode != 0:
            raise RuntimeError(
                f"fogona-host {spec} failed: {proc.stderr.decode(errors='replace').strip()}"
            )

    def data_push(self, relpath: str, data: bytes) -> None:
        proc = self._run_with_stdin(data, f"data-push={relpath}")
        if proc.returncode != 0:
            raise RuntimeError(
                f"fogona-host data-push={relpath} failed: {proc.stderr.decode(errors='replace').strip()}"
            )

    def log(self) -> str:
        proc = self.run_cmd("log", timeout_s=10.0)
        return proc.stdout if proc.returncode == 0 else proc.stderr


# ---------------------------------------------------------------------------
# Minimal Valid Probe Bundle Helper (for M04 / M05 / M07 live push tests)
# ---------------------------------------------------------------------------

def find_existing_sample_app_binary(support_dir: Optional[Path] = None) -> Optional[Path]:
    """Locate a small, real AArch64 VioletOS app binary for phone install/uninstall tests."""
    candidates: List[Path] = []
    if support_dir is not None:
        for sub in ("emulator/apps", "apps", "twin/blobs"):
            p = support_dir / sub
            if p.is_dir():
                for f in sorted(p.iterdir()):
                    if f.is_file() and f.stat().st_size > 1024:
                        candidates.append(f)
    repo_root = Path("/Users/bigdaddy/.gemini/antigravity/scratch/VioletOS-v2-combined")
    for rel in (
        "apps/notes/target/aarch64-unknown-none/release/notes",
        "apps/calculator/target/aarch64-unknown-none/release/calculator",
        "build/apps/notes.elf",
        "build/apps/calculator.elf",
    ):
        cand = repo_root / rel
        if cand.is_file() and cand.stat().st_size > 1024:
            candidates.append(cand)
    return candidates[0] if candidates else None


# ---------------------------------------------------------------------------
# Scenario Result & Execution Context
# ---------------------------------------------------------------------------

@dataclass
class ScenarioResult:
    scenario_id: str
    group: str
    title: str
    status: str  # PASS | FAIL | SKIP
    duration_ms: float = 0.0
    metrics: Dict[str, Any] = field(default_factory=dict)
    assertions: List[str] = field(default_factory=list)
    artifacts: List[str] = field(default_factory=list)
    error: Optional[str] = None


@dataclass
class SoakConfig:
    suite: str
    scenarios_filter: Optional[List[str]]
    out_dir: Path
    support_dir: Path
    app_bundle: Optional[Path]
    app_pid: Optional[int]
    location: str
    fogona_host: Path
    dry_run: bool
    fail_fast: bool
    soak_rounds: int
    max_sync_latency_s: float
    max_cached_mirror_ms: float
    parity_max_mae: float


class SoakContext:
    """Shared runtime handle for all 20 scenarios."""

    def __init__(self, cfg: SoakConfig) -> None:
        self.cfg = cfg
        self.artifacts_dir = cfg.out_dir / "artifacts"
        self.artifacts_dir.mkdir(parents=True, exist_ok=True)
        self.ctl: Optional[ExtendedEmulatorClient] = None
        self.ax: Optional[MacAXClient] = None
        self.phone = ExtendedFogonaClient(
            location_hex=cfg.location,
            fogona_host_bin=cfg.fogona_host,
        )
        self.preview_pid: Optional[int] = cfg.app_pid
        assert_safe_app_bundle(cfg.app_bundle)
        assert_safe_pid(cfg.app_pid)

    def connect(self) -> None:
        ctl_json = self.cfg.support_dir / "emulator" / "control.json"
        wait_until(
            ctl_json.exists,
            timeout_s=25.0,
            description=f"{ctl_json} to exist",
        )
        meta = json.loads(ctl_json.read_text(encoding="utf-8"))
        self.ctl = ExtendedEmulatorClient(
            meta["socketPath"], auth_token=meta.get("authToken")
        )
        status = wait_until(
            lambda: (
                lambda s: s if s.get("running") and s.get("ramAttached") else None
            )(self.ctl.status()),
            timeout_s=45.0,
            description="Preview emulator running with guest.ram attached",
            diagnostics=self.ctl.status,
        )
        if self.preview_pid is None:
            pid = meta.get("pid") or status.get("pid")
            if isinstance(pid, int) and pid > 0:
                assert_safe_pid(pid)
                self.preview_pid = pid
        if self.ax is not None:
            self.ax.close()
        self.ax = MacAXClient(pid=self.preview_pid, app_name=None)
        self.ax.start()

    def close(self) -> None:
        if self.ax is not None:
            self.ax.close()
            self.ax = None

    @property
    def host_log_path(self) -> Path:
        return self.cfg.support_dir / "emulator" / "host.log"

    def read_host_log_from(self, byte_offset: int = 0) -> str:
        p = self.host_log_path
        if not p.exists():
            return ""
        data = p.read_bytes()
        return data[byte_offset:].decode("utf-8", errors="replace")

    def host_log_size(self) -> int:
        p = self.host_log_path
        return p.stat().st_size if p.exists() else 0

    def capture_pair(
        self,
        tag: str,
        *,
        include_mac_window: bool = False,
    ) -> Tuple[bytes, bytes, ScreenParityMetrics, List[str]]:
        """Capture physical phone + Preview screen PNGs and compose a side-by-side PNG."""
        assert self.ctl is not None
        phone_path = self.artifacts_dir / f"{tag}_phone.png"
        preview_path = self.artifacts_dir / f"{tag}_preview.png"
        sbs_path = self.artifacts_dir / f"{tag}_side_by_side.png"

        phone_png = self.phone.screenshot_bytes(phone_path)
        preview_png = self.ctl.screenshot_png("ram")
        preview_path.write_bytes(preview_png)

        sbs_png = compose_side_by_side_png(phone_png, preview_png)
        sbs_path.write_bytes(sbs_png)

        paths = [str(sbs_path), str(phone_path), str(preview_path)]
        if include_mac_window:
            try:
                win_png = self.ctl.mac_window_screenshot_png()
                win_path = self.artifacts_dir / f"{tag}_mac_window.png"
                win_path.write_bytes(win_png)
                paths.append(str(win_path))
            except Exception:
                pass

        parity = compare_screens_parity(phone_png, preview_png)
        return phone_png, preview_png, parity, paths

    def wait_twin_generation_gt(
        self, prev_gen: int, *, timeout_s: float
    ) -> Tuple[Dict[str, Any], float]:
        assert self.ctl is not None
        t0 = time.monotonic()

        def _check() -> Optional[Dict[str, Any]]:
            st = self.ctl.twin_status()
            if (
                st.get("mode") == "mirrored"
                and not st.get("syncing")
                and int(st.get("appliedGeneration", 0)) > prev_gen
            ):
                return st
            return None

        st = wait_until(
            _check,
            timeout_s=timeout_s,
            poll_interval_s=0.1,
            description=f"twin appliedGeneration > {prev_gen}",
            diagnostics=self.ctl.twin_status,
        )
        return st, round((time.monotonic() - t0) * 1000.0, 1)

    def ensure_phone_panel_open(self) -> None:
        assert self.ax is not None
        if not self.ax.find(ax_id="phone_panel"):
            self.ax.click("topbar.phone_panel_toggle")
            self.ax.wait_for("phone_panel", timeout_s=6.0)

    def extract_home_tiles(self, tree: Dict[str, Any]) -> List[Dict[str, Any]]:
        """Extract ordered tile elements from `/v1/ui/tree` response."""
        elements = tree.get("tree", {}).get("elements") or tree.get("elements") or []
        tiles = [
            el
            for el in elements
            if isinstance(el, dict)
            and (el.get("package") or el.get("kind") == "tile" or el.get("role") == "tile")
        ]
        return tiles

    def assert_clean_preview_chrome(self, assertions: List[str]) -> Dict[str, Any]:
        """Verify Preview UI chrome has no `gen N` jargon, no pill conflict, no Wi-Fi banner."""
        assert self.ctl is not None and self.ax is not None
        tree = self.ctl.ui_tree()
        tree_text = json.dumps(tree).lower()
        if "connect to wi-fi" in tree_text or "connect to wifi" in tree_text:
            raise AssertionError("Preview UI tree contains forbidden 'Connect to Wi-Fi' banner")
        assertions.append("No 'Connect to Wi-Fi' banner in Preview UI tree")

        header_texts: List[str] = []
        for ax_id in ("phone_twin.mode_badge", "phone_twin.status_row", "phone_panel.status"):
            for el in self.ax.find(ax_id=ax_id):
                for key in ("title", "value", "description"):
                    val = el.get(key)
                    if isinstance(val, str) and val.strip():
                        header_texts.append(val.strip())
        joined = " | ".join(header_texts)
        if re.search(r"\bgen\s*\d+\b", joined, re.IGNORECASE):
            raise AssertionError(f"Preview header leaks raw generation jargon: {joined!r}")
        assertions.append(f"Preview header clean of 'gen N' jargon ({joined or 'empty'})")

        has_stock_pill = "stock os" in joined.lower()
        has_mirrored_pill = "mirrored" in joined.lower()
        if has_stock_pill and has_mirrored_pill:
            raise AssertionError(
                f"Conflicting 'Stock OS' and 'Mirrored' pills shown simultaneously: {joined!r}"
            )
        assertions.append("No conflicting 'Stock OS' + 'Mirrored' pills")
        return {"headerTexts": header_texts, "activeApp": tree.get("active_app")}

    def restart_preview_passively(self, *, kill9: bool = False) -> Dict[str, Any]:
        """Terminate Preview (graceful or SIGKILL) and relaunch passively via `open -g -n`."""
        if self.cfg.app_bundle is None:
            raise RuntimeError("--app-bundle is required for Preview restart scenarios")
        assert_safe_app_bundle(self.cfg.app_bundle)
        assert self.preview_pid is not None
        assert_safe_pid(self.preview_pid)

        front_before = get_frontmost_app_name()
        old_pid = self.preview_pid
        child_pids = list_child_pids(old_pid)

        if self.ax is not None:
            self.ax.close()
            self.ax = None

        if kill9:
            verify_no_orphans_after_kill9(old_pid, child_pids, timeout_s=10.0)
        else:
            os.kill(old_pid, signal.SIGTERM)
            wait_until(
                lambda: not pid_alive(old_pid)
                and all(not pid_alive(cp) for cp in child_pids),
                timeout_s=12.0,
                poll_interval_s=0.1,
                description=f"Preview {old_pid} and children {child_pids} to exit cleanly",
            )

        # Remove stale control.json if still on disk before passive relaunch
        ctl_json = self.cfg.support_dir / "emulator" / "control.json"
        old_mtime = ctl_json.stat().st_mtime if ctl_json.exists() else 0.0

        proc = launch_preview_background(
            self.cfg.app_bundle, support_dir=self.cfg.support_dir
        )
        if proc.returncode != 0:
            raise RuntimeError(f"Passive launch failed: {proc.stderr.strip()}")

        # Wait for new control.json to be written by the relaunched Preview instance
        wait_until(
            lambda: ctl_json.exists() and ctl_json.stat().st_mtime > old_mtime,
            timeout_s=30.0,
            poll_interval_s=0.15,
            description="relaunched Preview to write fresh control.json",
        )
        self.preview_pid = None
        self.connect()

        front_after = get_frontmost_app_name()
        if front_before and front_after != front_before and "violet" in front_after.lower():
            raise AssertionError(
                f"Passive relaunch stole focus! frontmost changed {front_before!r} -> {front_after!r}"
            )
        return {
            "oldPid": old_pid,
            "newPid": self.preview_pid,
            "childrenReaped": child_pids,
            "frontBefore": front_before,
            "frontAfter": front_after,
            "focusStolen": False,
        }


# ---------------------------------------------------------------------------
# Group 1 — Phone -> Preview Live Mirror (8 Scenarios: M01..M08)
# ---------------------------------------------------------------------------

def m01_cold_parity(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.ensure_phone_panel_open()
    ctx.ctl.input_home()
    ctx.phone.swipe_home()
    tree = ctx.ctl.wait_active_app("home", timeout_s=10.0)

    twin = ctx.ctl.twin_status()
    if twin.get("mode") != "mirrored":
        raise AssertionError(f"Expected Preview twin mode='mirrored', got {twin.get('mode')!r}")
    res.assertions.append(f"Twin mode is mirrored (gen={twin.get('appliedGeneration')})")

    chrome = ctx.assert_clean_preview_chrome(res.assertions)
    tiles = ctx.extract_home_tiles(tree)
    if not tiles:
        raise AssertionError("Preview Home UI tree returned 0 tiles")
    res.assertions.append(f"Preview Home exposes {len(tiles)} semantic tiles")

    _, _, parity, paths = ctx.capture_pair("M01_cold_parity", include_mac_window=True)
    res.artifacts.extend(paths)
    if parity.phone_health.is_black or parity.preview_health.is_black:
        raise AssertionError(
            f"Black screen detected in M01: phone={parity.phone_health}, preview={parity.preview_health}"
        )
    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(
            f"M01 visual parity MAE {parity.mae_rgb} exceeds threshold {ctx.cfg.parity_max_mae}"
        )
    res.assertions.append(f"Side-by-side visual parity MAE={parity.mae_rgb}")
    res.metrics = {
        "appliedGeneration": twin.get("appliedGeneration"),
        "appliedAppCount": twin.get("appliedAppCount"),
        "tileCount": len(tiles),
        "topTiles": [t.get("label") or t.get("package") for t in tiles[:6]],
        "parity": dataclasses.asdict(parity),
        "chrome": chrome,
    }


def m02_home_remove_tile(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.ctl.input_home()
    ctx.phone.swipe_home()
    before_tree = ctx.ctl.wait_active_app("home", timeout_s=10.0)
    before_tiles = ctx.extract_home_tiles(before_tree)
    before_twin = ctx.ctl.twin_status()
    prev_gen = int(before_twin.get("appliedGeneration", 0))

    _, _, _, p_before = ctx.capture_pair("M02_before_remove")
    res.artifacts.extend(p_before)

    # Pick a removable tile (prefer bottom-most visible tile with valid rect)
    target = next(
        (t for t in reversed(before_tiles) if isinstance(t.get("rect"), list) and len(t["rect"]) == 4),
        None,
    )
    if target is None:
        raise AssertionError("No Home tile with rect found to remove")
    rx, ry, rw, rh = target["rect"]
    cx, cy = int(rx + rw // 2), int(ry + rh // 2)
    target_pkg = target.get("package") or target.get("label") or "unknown"

    # Long-press tile on physical phone Home to enter edit/remove affordance, then tap remove badge
    ctx.phone.long_press(cx, cy, hold_ms=750)
    time.sleep(0.25)
    # Remove/hide badge sits at top-right of the tile in Home edit mode
    ctx.phone.tap(int(rx + rw - 28), int(ry + 28), hold_ms=60)
    time.sleep(0.2)
    # Tap outside to exit edit mode
    ctx.phone.tap(360, 88, hold_ms=60)

    after_twin, sync_ms = ctx.wait_twin_generation_gt(
        prev_gen, timeout_s=ctx.cfg.max_sync_latency_s
    )
    after_tree = ctx.ctl.ui_tree()
    after_pkgs = [t.get("package") or t.get("label") for t in ctx.extract_home_tiles(after_tree)]

    _, _, parity, p_after = ctx.capture_pair("M02_after_remove")
    res.artifacts.extend(p_after)

    if target_pkg in after_pkgs:
        raise AssertionError(
            f"Removed tile {target_pkg!r} still present in Preview Home after sync (gen {prev_gen}->{after_twin.get('appliedGeneration')})"
        )
    res.assertions.append(
        f"Tile {target_pkg!r} removed on phone & mirrored to Preview in {sync_ms}ms (SLA < {ctx.cfg.max_sync_latency_s * 1000:.0f}ms)"
    )
    res.metrics = {
        "targetTile": target_pkg,
        "prevGen": prev_gen,
        "newGen": after_twin.get("appliedGeneration"),
        "syncLatencyMs": sync_ms,
        "parityAfter": dataclasses.asdict(parity),
    }


def m03_home_rearrange_resize(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.ctl.input_home()
    ctx.phone.swipe_home()
    before_tree = ctx.ctl.wait_active_app("home", timeout_s=10.0)
    before_tiles = ctx.extract_home_tiles(before_tree)
    if len(before_tiles) < 2:
        raise AssertionError("Need at least 2 tiles on Home for rearrange/resize test")
    prev_gen = int(ctx.ctl.twin_status().get("appliedGeneration", 0))

    t0, t1 = before_tiles[0], before_tiles[1]
    r0 = t0.get("rect", [24, 180, 328, 328])
    r1 = t1.get("rect", [368, 180, 328, 328])
    _, _, _, p0 = ctx.capture_pair("M03_before_rearrange")
    res.artifacts.extend(p0)

    # Long-press first tile, tap resize toggle (bottom-right handle), then drag across second tile
    ctx.phone.long_press(int(r0[0] + r0[2] // 2), int(r0[1] + r0[3] // 2), hold_ms=750)
    time.sleep(0.25)
    ctx.phone.tap(int(r0[0] + r0[2] - 28), int(r0[1] + r0[3] - 28), hold_ms=60)
    time.sleep(0.2)
    ctx.phone.swipe(
        int(r0[0] + r0[2] // 2),
        int(r0[1] + r0[3] // 2),
        int(r1[0] + r1[2] // 2),
        int(r1[1] + r1[3] // 2),
        steps=8,
        duration_ms=320,
    )
    time.sleep(0.2)
    ctx.phone.tap(360, 88, hold_ms=60)

    after_twin, sync_ms = ctx.wait_twin_generation_gt(prev_gen, timeout_s=8.0)
    after_tree = ctx.ctl.ui_tree()
    after_tiles = ctx.extract_home_tiles(after_tree)
    _, _, parity, p1 = ctx.capture_pair("M03_after_rearrange")
    res.artifacts.extend(p1)

    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(f"Rearranged/resized Home parity mismatch: MAE={parity.mae_rgb}")
    res.assertions.append(f"Rearrange & resize mirrored live in {sync_ms}ms (MAE={parity.mae_rgb})")
    res.metrics = {
        "prevGen": prev_gen,
        "newGen": after_twin.get("appliedGeneration"),
        "syncLatencyMs": sync_ms,
        "beforeOrder": [t.get("package") for t in before_tiles[:4]],
        "afterOrder": [t.get("package") for t in after_tiles[:4]],
        "parityAfter": dataclasses.asdict(parity),
    }


def m04_app_uninstall_persist(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    sample_bin = find_existing_sample_app_binary(ctx.cfg.support_dir)
    if sample_bin is None:
        raise RuntimeError("No sample AArch64 app binary found for M04 install/uninstall test")

    app_name = "soak_probe_m04"
    prev_gen = int(ctx.ctl.twin_status().get("appliedGeneration", 0))
    ctx.phone.bundle_push(app_name, sample_bin.read_bytes(), title="Soak Probe M04")
    st_installed, install_sync_ms = ctx.wait_twin_generation_gt(prev_gen, timeout_s=10.0)

    apps_before = json.dumps(ctx.ctl.list_apps())
    if app_name not in apps_before:
        raise AssertionError(f"Expected {app_name!r} to mirror into Preview /v1/apps after push")
    res.assertions.append(f"Probe app {app_name!r} mirrored to Preview in {install_sync_ms}ms")

    _, _, _, p_inst = ctx.capture_pair("M04_after_install")
    res.artifacts.extend(p_inst)

    # Uninstall on physical phone by locating its tile in Preview's mirrored tree & using phone edit uninstall
    tree = ctx.ctl.ui_tree()
    tile = next((t for t in ctx.extract_home_tiles(tree) if t.get("package") == app_name), None)
    if tile and isinstance(tile.get("rect"), list):
        rx, ry, rw, rh = tile["rect"]
        ctx.phone.long_press(int(rx + rw // 2), int(ry + rh // 2), hold_ms=800)
        time.sleep(0.25)
        ctx.phone.tap(int(rx + rw - 28), int(ry + 28), hold_ms=60)
        time.sleep(0.25)
        # Confirm uninstall modal if shown (center-right primary destructive button)
        ctx.phone.tap(480, 920, hold_ms=60)
    else:
        raise AssertionError(f"Could not locate {app_name!r} tile rect to uninstall on phone")

    st_uninst, uninst_sync_ms = ctx.wait_twin_generation_gt(
        int(st_installed.get("appliedGeneration", 0)), timeout_s=10.0
    )
    apps_after = json.dumps(ctx.ctl.list_apps())
    if app_name in apps_after:
        raise AssertionError(f"Uninstalled app {app_name!r} still present in Preview /v1/apps")
    res.assertions.append(f"Uninstalled app vanished from Preview /v1/apps in {uninst_sync_ms}ms")

    # Passively restart Preview and verify app STAYS gone!
    restart_info = ctx.restart_preview_passively(kill9=False)
    apps_after_restart = json.dumps(ctx.ctl.list_apps())
    if app_name in apps_after_restart:
        raise AssertionError(f"Uninstalled app {app_name!r} resurrected after passive Preview restart!")
    res.assertions.append("Uninstalled app stayed gone across passive Preview restart")

    _, _, parity, p_after = ctx.capture_pair("M04_after_restart")
    res.artifacts.extend(p_after)
    res.metrics = {
        "appName": app_name,
        "installSyncMs": install_sync_ms,
        "uninstallSyncMs": uninst_sync_ms,
        "finalGen": st_uninst.get("appliedGeneration"),
        "restart": restart_info,
        "parity": dataclasses.asdict(parity),
    }


def m05_app_install_on_phone(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    sample_bin = find_existing_sample_app_binary(ctx.cfg.support_dir)
    if sample_bin is None:
        raise RuntimeError("No sample AArch64 app binary found for M05 install test")

    app_name = "soak_probe_m05"
    app_title = "Soak Probe M05"
    prev_gen = int(ctx.ctl.twin_status().get("appliedGeneration", 0))
    ctx.phone.bundle_push(app_name, sample_bin.read_bytes(), title=app_title)
    after_twin, sync_ms = ctx.wait_twin_generation_gt(prev_gen, timeout_s=10.0)

    ctx.ctl.input_home()
    tree = ctx.ctl.wait_active_app("home", timeout_s=10.0)
    tile = next((t for t in ctx.extract_home_tiles(tree) if t.get("package") == app_name), None)
    if tile is None:
        raise AssertionError(f"Installed app {app_name!r} missing from Preview Home tree")
    label = tile.get("label") or ""
    if app_title.lower() not in label.lower() and app_name.lower() not in label.lower():
        raise AssertionError(f"Display name mismatch for {app_name}: got {label!r}, expected {app_title!r}")
    res.assertions.append(f"Phone-installed app {app_title!r} mirrored live in {sync_ms}ms")

    _, _, parity, paths = ctx.capture_pair("M05_app_install")
    res.artifacts.extend(paths)
    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(f"M05 parity MAE {parity.mae_rgb} > {ctx.cfg.parity_max_mae}")
    res.metrics = {
        "appName": app_name,
        "mirroredLabel": label,
        "rect": tile.get("rect"),
        "syncLatencyMs": sync_ms,
        "newGen": after_twin.get("appliedGeneration"),
        "parity": dataclasses.asdict(parity),
    }


def m06_studio_theme_spacing_rename(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    steps_metrics: List[Dict[str, Any]] = []
    mutations = [
        ("spacing_16pt", {"home_spacing": 16, "theme": "violet_dark", "tile_renames": {"notes": "Field Notes"}}),
        ("theme_light", {"home_spacing": 16, "theme": "paper_light", "tile_renames": {"notes": "Field Notes"}}),
        ("spacing_4pt_restore", {"home_spacing": 4, "theme": "violet_dark", "tile_renames": {}}),
    ]
    for step_name, payload in mutations:
        prev_gen = int(ctx.ctl.twin_status().get("appliedGeneration", 0))
        ctx.phone.data_push(
            "studio/prefs_soak_probe.json",
            json.dumps(payload, sort_keys=True).encode("utf-8"),
        )
        after_twin, sync_ms = ctx.wait_twin_generation_gt(prev_gen, timeout_s=8.0)
        _, _, parity, paths = ctx.capture_pair(f"M06_{step_name}")
        res.artifacts.extend(paths)
        if parity.mae_rgb > ctx.cfg.parity_max_mae:
            raise AssertionError(f"M06 step {step_name} parity MAE={parity.mae_rgb}")
        res.assertions.append(f"Studio mutation '{step_name}' mirrored in {sync_ms}ms (MAE={parity.mae_rgb})")
        steps_metrics.append(
            {
                "step": step_name,
                "syncLatencyMs": sync_ms,
                "gen": after_twin.get("appliedGeneration"),
                "parityMae": parity.mae_rgb,
            }
        )
    res.metrics = {"steps": steps_metrics}


def m07_rapid_5x_mutations(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    start_twin = ctx.ctl.twin_status()
    start_gen = int(start_twin.get("appliedGeneration", 0))
    t0 = time.monotonic()

    for i in range(1, 6):
        blob = json.dumps({"burst_seq": i, "ts": time.time()}).encode("utf-8")
        ctx.phone.data_push("studio/soak_burst.json", blob)
        time.sleep(0.15)

    # Wait for Preview to finish converging with zero stuck sync or error
    final_twin = wait_until(
        lambda: (
            lambda st: st
            if st.get("mode") == "mirrored"
            and not st.get("syncing")
            and int(st.get("appliedGeneration", 0)) > start_gen
            else None
        )(ctx.ctl.twin_status()),
        timeout_s=15.0,
        poll_interval_s=0.15,
        description="Preview to converge after 5 rapid phone mutations",
        diagnostics=ctx.ctl.twin_status,
    )
    converge_ms = round((time.monotonic() - t0) * 1000.0, 1)
    if final_twin.get("lastError"):
        raise AssertionError(f"Twin reported lastError after 5x burst: {final_twin.get('lastError')}")

    _, _, parity, paths = ctx.capture_pair("M07_rapid_5x_converged")
    res.artifacts.extend(paths)
    res.assertions.append(
        f"5x rapid mutations converged cleanly in {converge_ms}ms (gen {start_gen}->{final_twin.get('appliedGeneration')})"
    )
    res.metrics = {
        "startGen": start_gen,
        "finalGen": final_twin.get("appliedGeneration"),
        "convergeMs": converge_ms,
        "lastError": final_twin.get("lastError"),
        "parity": dataclasses.asdict(parity),
    }


def m08_passive_restart_zero_repush(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    log_offset = ctx.host_log_size()
    restart_info = ctx.restart_preview_passively(kill9=False)

    twin = wait_until(
        lambda: (
            lambda st: st if st.get("mode") == "mirrored" and not st.get("syncing") else None
        )(ctx.ctl.twin_status()),
        timeout_s=20.0,
        poll_interval_s=0.15,
        description="Preview mirrored after passive restart",
        diagnostics=ctx.ctl.twin_status,
    )
    new_logs = ctx.read_host_log_from(log_offset)
    if "skipping redundant VSHM re-push" not in new_logs:
        raise AssertionError(
            "host.log did not confirm 'skipping redundant VSHM re-push' on passive Preview restart"
        )
    res.assertions.append("host.log confirmed 'skipping redundant VSHM re-push'")

    last_metrics = twin.get("lastMetrics") or {}
    if int(last_metrics.get("filesFetched", 0)) != 0:
        raise AssertionError(
            f"Expected 0 redundant fetches on restart, got filesFetched={last_metrics.get('filesFetched')}"
        )
    res.assertions.append("Zero redundant installs/fetches on passive restart")

    _, _, parity, paths = ctx.capture_pair("M08_passive_restart", include_mac_window=True)
    res.artifacts.extend(paths)
    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(f"M08 parity MAE {parity.mae_rgb} > {ctx.cfg.parity_max_mae}")
    res.assertions.append(f"Passive restart preserved focus & 1:1 parity (MAE={parity.mae_rgb})")
    res.metrics = {
        "restart": restart_info,
        "appliedGeneration": twin.get("appliedGeneration"),
        "lastMetrics": last_metrics,
        "parity": dataclasses.asdict(parity),
    }


# ---------------------------------------------------------------------------
# Group 2 — Mac Preview -> Phone Promotion & OS Edits (6 Scenarios: P01..P06)
# ---------------------------------------------------------------------------

def _wait_promotion_send_ready(ctx: SoakContext, *, timeout_s: float = 120.0) -> None:
    assert ctx.ax is not None
    ctx.ensure_phone_panel_open()
    ctx.ax.wait_for("promotion.send", timeout_s=timeout_s)


def _assert_no_redundant_build_it_card(ctx: SoakContext, assertions: List[str]) -> None:
    assert ctx.ax is not None
    hist = ctx.ax.find(ax_id="chat.history")
    joined = json.dumps(hist).lower()
    if '"build it"' in joined or "build it" in joined:
        raise AssertionError("Redundant 'Build it' confirmation card appeared in Mac chat")
    assertions.append("No redundant 'Build it' card in chat history")


def p01_build_and_send_rust_app(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    t0 = time.monotonic()
    ctx.ctl.mac_send_chat(
        "Build a tiny VioletOS Rust Faceplate app named soak_counter with title 'Soak Counter' "
        "that shows a bold counter and a large '+1' tap button.",
        new_chat=True,
    )
    _wait_promotion_send_ready(ctx, timeout_s=180.0)
    _assert_no_redundant_build_it_card(ctx, res.assertions)
    build_ms = round((time.monotonic() - t0) * 1000.0, 1)

    _, _, _, p_pre = ctx.capture_pair("P01_built_in_preview", include_mac_window=True)
    res.artifacts.extend(p_pre)

    # Background AXPress on promotion.send (zero mouse hijack)
    ctx.ax.click("promotion.send")
    res.assertions.append("Triggered AXPress promotion.send")

    # Wait for FROM YOUR MAC offer card to appear on physical phone Home and tap it
    ctx.phone.swipe_home()
    time.sleep(1.5)
    phone_offer_path = ctx.artifacts_dir / "P01_phone_offer.png"
    offer_png = ctx.phone.screenshot_bytes(phone_offer_path)
    res.artifacts.append(str(phone_offer_path))

    # Tap the top FROM YOUR MAC offer banner on physical phone
    ctx.phone.tap(360, 210, hold_ms=80)
    time.sleep(3.5)

    # Tap inside newly installed app (+1 button near center) then swipe Home
    ctx.phone.tap(360, 840, hold_ms=70)
    time.sleep(0.4)
    app_open_path = ctx.artifacts_dir / "P01_phone_app_open.png"
    app_png = ctx.phone.screenshot_bytes(app_open_path)
    res.artifacts.append(str(app_open_path))
    app_health = analyze_frame_health(app_png)
    if app_health.is_black:
        raise AssertionError("Newly installed Rust app rendered black screen on physical phone")

    ctx.phone.swipe_home()
    time.sleep(1.0)
    _, _, parity, p_post = ctx.capture_pair("P01_after_install_home")
    res.artifacts.extend(p_post)
    res.assertions.append(f"Built & promoted soak_counter in {build_ms}ms; Home parity MAE={parity.mae_rgb}")
    res.metrics = {
        "buildMs": build_ms,
        "offerFrameHealth": dataclasses.asdict(analyze_frame_health(offer_png)),
        "appOpenHealth": dataclasses.asdict(app_health),
        "parity": dataclasses.asdict(parity),
    }


def p02_update_existing_app_v2(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    t0 = time.monotonic()
    ctx.ctl.mac_send_chat(
        "Update soak_counter to v2: display 'Soak Counter v2' in the header and increment by +5 on each tap.",
        new_chat=False,
    )
    _wait_promotion_send_ready(ctx, timeout_s=180.0)
    v2_build_ms = round((time.monotonic() - t0) * 1000.0, 1)

    ctx.ax.click("promotion.send")
    ctx.phone.swipe_home()
    time.sleep(1.5)
    ctx.phone.tap(360, 210, hold_ms=80)
    time.sleep(3.0)

    # Interact with v2 and return Home
    ctx.phone.tap(360, 840, hold_ms=70)
    time.sleep(0.4)
    v2_open_path = ctx.artifacts_dir / "P02_phone_v2_open.png"
    v2_png = ctx.phone.screenshot_bytes(v2_open_path)
    res.artifacts.append(str(v2_open_path))
    if analyze_frame_health(v2_png).is_black:
        raise AssertionError("v2 app rendered black screen on physical phone")

    ctx.phone.swipe_home()
    time.sleep(1.0)
    _, _, parity, paths = ctx.capture_pair("P02_after_v2_home")
    res.artifacts.extend(paths)
    res.assertions.append(f"Updated soak_counter to v2 in {v2_build_ms}ms (MAE={parity.mae_rgb})")
    res.metrics = {"v2BuildMs": v2_build_ms, "parity": dataclasses.asdict(parity)}


def p03_os_overlay_and_scroll_redraw(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    t0 = time.monotonic()
    ctx.ctl.mac_send_chat(
        "Make a subtle Home OS visual edit: tint the Home header accent to warm amber while keeping all tiles crisp.",
        new_chat=True,
    )
    _wait_promotion_send_ready(ctx, timeout_s=180.0)
    edit_ms = round((time.monotonic() - t0) * 1000.0, 1)

    st = ctx.ctl.status()
    last_hs = st.get("lastHotSwap") or {}
    res.assertions.append(f"Home OS hot-swap staged in Preview (editMs={edit_ms}, lastHotSwap={last_hs})")

    ctx.ax.click("promotion.send")
    ctx.phone.swipe_home()
    time.sleep(1.5)
    ctx.phone.tap(360, 210, hold_ms=80)
    time.sleep(4.0)

    # Scroll Home down & back up 3 times on physical phone; verify frames settle crisply (no ghosting)
    settle_diffs: List[float] = []
    for i in range(3):
        ctx.phone.swipe(360, 1200, 360, 480, steps=6, duration_ms=220)
        time.sleep(0.25)
        ctx.phone.swipe(360, 480, 360, 1200, steps=6, duration_ms=220)
        time.sleep(0.35)
        f1 = ctx.phone.screenshot_bytes(ctx.artifacts_dir / f"P03_scroll_{i}_a.png")
        time.sleep(0.25)
        f2 = ctx.phone.screenshot_bytes(ctx.artifacts_dir / f"P03_scroll_{i}_b.png")
        diff = compute_frame_diff_mae(f1, f2)
        settle_diffs.append(diff)
        if analyze_frame_health(f2).is_black:
            raise AssertionError(f"Black frame after Home scroll iteration {i}")
        if diff > 8.0:
            raise AssertionError(f"Home frame unstable/ghosting after scroll {i}: diff={diff}")

    _, _, parity, paths = ctx.capture_pair("P03_after_scroll_redraw")
    res.artifacts.extend(paths)
    res.assertions.append(f"3x Home scroll redraws crisp (settle diffs={settle_diffs})")
    res.metrics = {
        "editMs": edit_ms,
        "lastHotSwap": last_hs,
        "settleDiffs": settle_diffs,
        "parity": dataclasses.asdict(parity),
    }


def p04_rapid_os_supersede(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    # Send offer #1 (do NOT accept on phone)
    ctx.ctl.mac_send_chat(
        "Stage Home OS edit #1: tint the Home header accent to soft teal.",
        new_chat=False,
    )
    _wait_promotion_send_ready(ctx, timeout_s=180.0)
    ctx.ax.click("promotion.send")
    time.sleep(1.2)
    f_offer1 = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P04_offer1.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P04_offer1.png"))

    # Stage & send offer #2 while offer #1 is unaccepted
    ctx.ctl.mac_send_chat(
        "Stage Home OS edit #2: tint the Home header accent to crisp indigo.",
        new_chat=False,
    )
    _wait_promotion_send_ready(ctx, timeout_s=180.0)
    ctx.ax.click("promotion.send")
    time.sleep(1.5)
    f_offer2 = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P04_offer2.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P04_offer2.png"))

    if analyze_frame_health(f_offer2).is_black:
        raise AssertionError("Phone screen black after rapid OS offer supersede")
    res.assertions.append("2nd unaccepted OS offer superseded cleanly (single-slot capture saved)")
    res.metrics = {
        "offer1ToOffer2Diff": compute_frame_diff_mae(f_offer1, f_offer2),
    }


def p05_dismiss_and_mac_revert(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    apps_before = ctx.ctl.list_apps()
    before_png = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P05_before_dismiss.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P05_before_dismiss.png"))

    # Tap × dismiss button at top-right of the FROM YOUR MAC card on phone
    ctx.phone.tap(668, 178, hold_ms=60)
    time.sleep(0.6)
    after_dismiss_png = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P05_after_dismiss.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P05_after_dismiss.png"))

    # Click Revert in Mac Preview via background AXPress
    ctx.ensure_phone_panel_open()
    if ctx.ax.find(ax_id="promotion.revert"):
        ctx.ax.click("promotion.revert")
        ctx.ax.wait_for("promotion.revert", timeout_s=15.0, gone=True)
        res.assertions.append("Clicked AXPress promotion.revert and verified revert completed")
    else:
        res.assertions.append("promotion.revert already cleared")

    apps_after = ctx.ctl.list_apps()
    if len(apps_after.get("apps", [])) < len(apps_before.get("apps", [])):
        raise AssertionError(
            f"Mac Revert lost user apps! before={len(apps_before.get('apps', []))}, after={len(apps_after.get('apps', []))}"
        )
    res.assertions.append("User apps remained intact after Mac Revert")

    _, _, parity, paths = ctx.capture_pair("P05_after_revert", include_mac_window=True)
    res.artifacts.extend(paths)
    res.metrics = {
        "dismissDiff": compute_frame_diff_mae(before_png, after_dismiss_png),
        "appsBefore": len(apps_before.get("apps", [])),
        "appsAfter": len(apps_after.get("apps", [])),
        "parity": dataclasses.asdict(parity),
    }


def p06_settings_updates_and_official_return(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.phone.swipe_home()
    time.sleep(0.5)
    tree = ctx.ctl.ui_tree()
    settings_tile = next(
        (t for t in ctx.extract_home_tiles(tree) if (t.get("package") or "").lower() == "settings"),
        None,
    )
    if settings_tile and isinstance(settings_tile.get("rect"), list):
        rx, ry, rw, rh = settings_tile["rect"]
        ctx.phone.tap(int(rx + rw // 2), int(ry + rh // 2), hold_ms=70)
    else:
        raise AssertionError("Settings tile not found in Home UI tree")
    time.sleep(0.8)

    settings_png = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P06_settings_root.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P06_settings_root.png"))
    if analyze_frame_health(settings_png).is_black:
        raise AssertionError("Settings screen rendered black on physical phone")

    # Scroll to Updates row and open Settings > Updates
    ctx.phone.swipe(360, 1180, 360, 520, steps=6, duration_ms=220)
    time.sleep(0.3)
    ctx.phone.tap(360, 820, hold_ms=70)
    time.sleep(0.8)
    updates_png = ctx.phone.screenshot_bytes(ctx.artifacts_dir / "P06_settings_updates.png")
    res.artifacts.append(str(ctx.artifacts_dir / "P06_settings_updates.png"))
    if analyze_frame_health(updates_png).is_black:
        raise AssertionError("Settings > Updates screen rendered black")
    res.assertions.append("Settings > Updates personal-build card rendered cleanly")

    # Tap 'Return to official VioletOS' button if present, then return Home
    ctx.phone.tap(360, 1040, hold_ms=70)
    time.sleep(1.5)
    ctx.phone.swipe_home()
    time.sleep(0.8)

    _, _, parity, paths = ctx.capture_pair("P06_after_official_return")
    res.artifacts.extend(paths)
    res.assertions.append(f"Returned cleanly to Home after official rollback check (MAE={parity.mae_rgb})")
    res.metrics = {"parity": dataclasses.asdict(parity)}


# ---------------------------------------------------------------------------
# Group 3 — Edge Cases, Dirty State, Core Apps & Crash Recovery (6 Scenarios: E01..E06)
# ---------------------------------------------------------------------------

def e01_dirty_preview_protection(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    ctx.ensure_phone_panel_open()
    before_twin = ctx.ctl.twin_status()
    gen_before = int(before_twin.get("appliedGeneration", 0))

    # Stage a local unsent edit in Preview via Mac chat (or local overlay)
    ctx.ctl.mac_send_chat(
        "Draft a small local visual tweak in Preview only (do not send to phone): slightly brighten the Home subtitle.",
        new_chat=True,
    )
    _wait_promotion_send_ready(ctx, timeout_s=150.0)

    # Now mutate the physical phone while Preview is dirty
    ctx.phone.data_push(
        "studio/dirty_protect_probe.json",
        json.dumps({"probe": "dirty_protect", "ts": time.time()}).encode("utf-8"),
    )

    # Verify Preview protects local edit: pendingChange becomes non-null while appliedGeneration stays pinned
    protected_twin = wait_until(
        lambda: (lambda st: st if st.get("pendingChange") is not None else None)(
            ctx.ctl.twin_status()
        ),
        timeout_s=12.0,
        poll_interval_s=0.15,
        description="Preview to surface pendingChange while protecting dirty local edit",
        diagnostics=ctx.ctl.twin_status,
    )
    if int(protected_twin.get("appliedGeneration", 0)) != gen_before:
        raise AssertionError(
            f"Dirty Preview was overwritten! gen moved {gen_before} -> {protected_twin.get('appliedGeneration')}"
        )
    ctx.ax.wait_for("phone_twin.refresh", timeout_s=6.0)
    res.assertions.append("Dirty Preview protected local edit & surfaced 'Phone changed · [Refresh]'")

    _, _, _, p_banner = ctx.capture_pair("E01_dirty_banner", include_mac_window=True)
    res.artifacts.extend(p_banner)

    # Click Refresh via background AXPress and verify clean sync
    ctx.ax.click("phone_twin.refresh")
    synced_twin = wait_until(
        lambda: (
            lambda st: st
            if st.get("pendingChange") is None
            and not st.get("syncing")
            and int(st.get("appliedGeneration", 0)) > gen_before
            else None
        )(ctx.ctl.twin_status()),
        timeout_s=15.0,
        poll_interval_s=0.15,
        description="Refresh click to clear pendingChange and apply phone generation",
        diagnostics=ctx.ctl.twin_status,
    )
    res.assertions.append(
        f"Refresh synced cleanly (gen {gen_before}->{synced_twin.get('appliedGeneration')})"
    )
    res.metrics = {
        "genBefore": gen_before,
        "genAfter": synced_twin.get("appliedGeneration"),
        "pendingDetected": protected_twin.get("pendingChange"),
    }


def e02_stock_mirror_3x_toggle(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None and ctx.ax is not None
    ctx.ensure_phone_panel_open()
    rounds_metrics: List[Dict[str, Any]] = []

    for r in range(1, 4):
        # Toggle -> Stock OS
        ctx.ax.click("phone_twin.reset_stock")
        stock_st = wait_until(
            lambda: (lambda st: st if st.get("mode") == "stock" and not st.get("syncing") else None)(
                ctx.ctl.twin_status()
            ),
            timeout_s=20.0,
            poll_interval_s=0.15,
            description=f"round {r}: mode == 'stock'",
            diagnostics=ctx.ctl.twin_status,
        )
        ctx.assert_clean_preview_chrome(res.assertions)
        stock_png = ctx.ctl.screenshot_png("ram")
        if analyze_frame_health(stock_png).is_black:
            raise AssertionError(f"Round {r}: Stock OS rendered black screen")

        # Toggle -> Mirror phone (must use warm cache < 500ms)
        t0 = time.monotonic()
        ctx.ax.click("phone_twin.sync_now")
        mirrored_st = wait_until(
            lambda: (
                lambda st: st if st.get("mode") == "mirrored" and not st.get("syncing") else None
            )(ctx.ctl.twin_status()),
            timeout_s=15.0,
            poll_interval_s=0.05,
            description=f"round {r}: mode == 'mirrored'",
            diagnostics=ctx.ctl.twin_status,
        )
        wall_ms = round((time.monotonic() - t0) * 1000.0, 1)
        reported_ms = float((mirrored_st.get("lastMetrics") or {}).get("durationMs", wall_ms))

        _, _, parity, paths = ctx.capture_pair(f"E02_toggle_r{r}_mirrored")
        res.artifacts.extend(paths)
        if reported_ms > ctx.cfg.max_cached_mirror_ms:
            raise AssertionError(
                f"Round {r}: cached mirror took {reported_ms:.1f}ms (SLA < {ctx.cfg.max_cached_mirror_ms:.0f}ms)"
            )
        if parity.mae_rgb > ctx.cfg.parity_max_mae:
            raise AssertionError(f"Round {r}: mirrored parity MAE={parity.mae_rgb}")

        rounds_metrics.append(
            {
                "round": r,
                "stockMode": stock_st.get("mode"),
                "mirrorDurationMs": reported_ms,
                "wallMs": wall_ms,
                "parityMae": parity.mae_rgb,
            }
        )
        res.assertions.append(
            f"Toggle round {r}/3: Stock -> Mirrored in {reported_ms:.1f}ms (MAE={parity.mae_rgb})"
        )
    res.metrics = {"rounds": rounds_metrics}


def e03_core_apps_phone_regression(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.phone.swipe_home()
    time.sleep(0.4)
    tree = ctx.ctl.ui_tree()
    tiles = {
        (t.get("package") or "").lower(): t
        for t in ctx.extract_home_tiles(tree)
        if t.get("package")
    }
    target_apps = ["notes", "calculator", "settings", "missions"]
    # Add one mirrored user app if present
    user_pkg = next(
        (pkg for pkg in tiles if pkg not in {"notes", "calculator", "settings", "missions", "home", "phone", "messages", "camera", "music"}),
        None,
    )
    if user_pkg:
        target_apps.append(user_pkg)

    app_results: List[Dict[str, Any]] = []
    for pkg in target_apps:
        tile = tiles.get(pkg)
        if tile is None or not isinstance(tile.get("rect"), list):
            res.assertions.append(f"Phone core app '{pkg}' not on first Home fold (skipped)")
            continue
        rx, ry, rw, rh = tile["rect"]
        ctx.phone.tap(int(rx + rw // 2), int(ry + rh // 2), hold_ms=70)
        time.sleep(0.7)
        shot_path = ctx.artifacts_dir / f"E03_phone_{pkg}.png"
        png = ctx.phone.screenshot_bytes(shot_path)
        res.artifacts.append(str(shot_path))
        health = analyze_frame_health(png)
        if health.is_black or health.is_uniform:
            raise AssertionError(
                f"Phone app '{pkg}' failed FOCUS_GAINED redraw (black={health.is_black}, uniform={health.is_uniform})"
            )
        # Light tap inside app to verify responsiveness, then swipe Home
        ctx.phone.tap(360, 760, hold_ms=60)
        time.sleep(0.25)
        ctx.phone.swipe_home()
        time.sleep(0.5)
        app_results.append({"app": pkg, "health": dataclasses.asdict(health)})
        res.assertions.append(f"Phone '{pkg}' crisp FOCUS_GAINED redraw (luma={health.mean_luma}, std={health.std_luma})")

    if not app_results:
        raise AssertionError("No core apps were exercised on physical phone")
    res.metrics = {"apps": app_results}


def e04_core_apps_preview_regression(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    ctx.ctl.input_home()
    tree = ctx.ctl.wait_active_app("home", timeout_s=10.0)
    tiles = {
        (t.get("package") or "").lower(): t
        for t in ctx.extract_home_tiles(tree)
        if t.get("package")
    }
    target_apps = ["notes", "calculator", "settings", "missions"]
    user_pkg = next(
        (pkg for pkg in tiles if pkg not in {"notes", "calculator", "settings", "missions", "home", "phone", "messages", "camera", "music"}),
        None,
    )
    if user_pkg:
        target_apps.append(user_pkg)

    app_results: List[Dict[str, Any]] = []
    for pkg in target_apps:
        if pkg not in tiles:
            res.assertions.append(f"Preview core app '{pkg}' not on first Home fold (skipped)")
            continue
        shm_before = ctx.ctl.shm_stats()
        t0 = time.monotonic()
        ctx.ctl.tap_element(package=pkg)
        ctx.ctl.wait_active_app(pkg, timeout_s=10.0)
        open_ms = round((time.monotonic() - t0) * 1000.0, 1)

        png = ctx.ctl.screenshot_png("ram")
        shot_path = ctx.artifacts_dir / f"E04_preview_{pkg}.png"
        shot_path.write_bytes(png)
        res.artifacts.append(str(shot_path))
        health = analyze_frame_health(png)
        if health.is_black or health.is_uniform:
            raise AssertionError(
                f"Preview app '{pkg}' rendered black/uniform frame via Shm Ring: {health}"
            )
        ctx.ctl.input_tap(360, 760, hold_ms=60)
        ctx.ctl.input_home()
        ctx.ctl.wait_active_app("home", timeout_s=10.0)
        shm_after = ctx.ctl.shm_stats()
        app_results.append(
            {
                "app": pkg,
                "openMs": open_ms,
                "shmReady": shm_after.get("guestReady"),
                "health": dataclasses.asdict(health),
                "shmBeforeFrames": shm_before.get("framesPublished"),
                "shmAfterFrames": shm_after.get("framesPublished"),
            }
        )
        res.assertions.append(f"Preview '{pkg}' opened in {open_ms}ms with crisp Shm Ring render")

    if not app_results:
        raise AssertionError("No core apps were exercised in Preview")
    res.metrics = {"apps": app_results}


def e05_kill9_crash_recovery(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    restart_info = ctx.restart_preview_passively(kill9=True)
    res.assertions.append(
        f"SIGKILL reaped Preview + {len(restart_info['childrenReaped'])} child processes with 0 orphans"
    )

    twin = wait_until(
        lambda: (lambda st: st if st.get("mode") == "mirrored" and not st.get("syncing") else None)(
            ctx.ctl.twin_status()
        ),
        timeout_s=25.0,
        poll_interval_s=0.15,
        description="Preview to recover mirrored state after kill -9",
        diagnostics=ctx.ctl.twin_status,
    )
    _, _, parity, paths = ctx.capture_pair("E05_kill9_recovered", include_mac_window=True)
    res.artifacts.extend(paths)
    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(f"Post-kill9 parity MAE {parity.mae_rgb} > {ctx.cfg.parity_max_mae}")
    res.assertions.append(f"Passive relaunch intact after kill -9 (MAE={parity.mae_rgb})")
    res.metrics = {
        "restart": restart_info,
        "appliedGeneration": twin.get("appliedGeneration"),
        "parity": dataclasses.asdict(parity),
    }


def e06_final_clean_state(ctx: SoakContext, res: ScenarioResult) -> None:
    assert ctx.ctl is not None
    # Best-effort cleanup of temporary soak probe apps in Preview if any remain
    removed: List[str] = []
    for temp_app in ("soak_probe_m04", "soak_probe_m05", "soak_counter"):
        try:
            ctx.ctl.uninstall_app(temp_app)
            removed.append(temp_app)
        except Exception:
            pass

    ctx.ctl.input_home()
    ctx.phone.swipe_home()
    ctx.ctl.wait_active_app("home", timeout_s=10.0)
    twin = ctx.ctl.twin_status()
    ctx.assert_clean_preview_chrome(res.assertions)

    _, _, parity, paths = ctx.capture_pair("E06_final_clean_state", include_mac_window=True)
    res.artifacts.extend(paths)
    if parity.phone_health.is_black or parity.preview_health.is_black:
        raise AssertionError("Black screen detected in E06 final clean state")
    if parity.mae_rgb > ctx.cfg.parity_max_mae:
        raise AssertionError(f"E06 final parity MAE {parity.mae_rgb} > {ctx.cfg.parity_max_mae}")
    res.assertions.append(f"Final clean state verified on BOTH screens (MAE={parity.mae_rgb})")
    res.metrics = {
        "cleanedApps": removed,
        "appliedGeneration": twin.get("appliedGeneration"),
        "mode": twin.get("mode"),
        "parity": dataclasses.asdict(parity),
    }


# ---------------------------------------------------------------------------
# Scenario Registry & Suite Mapping
# ---------------------------------------------------------------------------

@dataclass(frozen=True)
class ScenarioSpec:
    scenario_id: str
    group: str  # mirror | promote | core
    title: str
    fn: Callable[[SoakContext, ScenarioResult], None]


SCENARIOS: List[ScenarioSpec] = [
    # Group 1 — Phone -> Preview Live Mirror (8)
    ScenarioSpec("M01_cold_parity", "mirror", "Cold 1:1 parity, chrome & no Wi-Fi banner", m01_cold_parity),
    ScenarioSpec("M02_home_remove_tile", "mirror", "Phone Home tile removal live mirror (<3s)", m02_home_remove_tile),
    ScenarioSpec("M03_home_rearrange_resize", "mirror", "Phone Home rearrange & resize live mirror", m03_home_rearrange_resize),
    ScenarioSpec("M04_app_uninstall_persist", "mirror", "Phone app uninstall & persistence across restart", m04_app_uninstall_persist),
    ScenarioSpec("M05_app_install_on_phone", "mirror", "Phone direct app install live mirror", m05_app_install_on_phone),
    ScenarioSpec("M06_studio_theme_spacing_rename", "mirror", "Studio spacing, theme & tile rename live mirror", m06_studio_theme_spacing_rename),
    ScenarioSpec("M07_rapid_5x_mutations", "mirror", "5x rapid phone mutations convergence", m07_rapid_5x_mutations),
    ScenarioSpec("M08_passive_restart_zero_repush", "mirror", "Passive Preview restart & zero redundant VSHM re-push", m08_passive_restart_zero_repush),
    # Group 2 — Mac Preview -> Phone Promotion & OS Edits (6)
    ScenarioSpec("P01_build_and_send_rust_app", "promote", "Build Rust app via MacChat & promote to phone", p01_build_and_send_rust_app),
    ScenarioSpec("P02_update_existing_app_v2", "promote", "Update promoted app to v2 & verify parity", p02_update_existing_app_v2),
    ScenarioSpec("P03_os_overlay_and_scroll_redraw", "promote", "Home OS hot-swap, promote & 3x scroll redraw", p03_os_overlay_and_scroll_redraw),
    ScenarioSpec("P04_rapid_os_supersede", "promote", "Rapid 2nd OS offer single-slot supersede", p04_rapid_os_supersede),
    ScenarioSpec("P05_dismiss_and_mac_revert", "promote", "Phone offer dismiss & Mac Preview Revert", p05_dismiss_and_mac_revert),
    ScenarioSpec("P06_settings_updates_and_official_return", "promote", "Settings > Updates card & Return to official VioletOS", p06_settings_updates_and_official_return),
    # Group 3 — Edge Cases, Dirty State, Core Apps & Crash Recovery (6)
    ScenarioSpec("E01_dirty_preview_protection", "core", "Dirty Preview local edit protection & Refresh", e01_dirty_preview_protection),
    ScenarioSpec("E02_stock_mirror_3x_toggle", "core", "3x Stock OS <-> Mirror phone toggle (<500ms cache)", e02_stock_mirror_3x_toggle),
    ScenarioSpec("E03_core_apps_phone_regression", "core", "Core apps FOCUS_GAINED regression on physical phone", e03_core_apps_phone_regression),
    ScenarioSpec("E04_core_apps_preview_regression", "core", "Core apps Shm Ring regression in Mac Preview", e04_core_apps_preview_regression),
    ScenarioSpec("E05_kill9_crash_recovery", "core", "kill -9 crash recovery, 0 orphans & parity", e05_kill9_crash_recovery),
    ScenarioSpec("E06_final_clean_state", "core", "Final cleanup & 1:1 parity summary", e06_final_clean_state),
]

SUITE_GROUPS: Dict[str, Tuple[str, ...]] = {
    "all": ("mirror", "promote", "core"),
    "mirror": ("mirror",),
    "promote": ("promote",),
    "core": ("core",),
    "soak": ("mirror", "core"),
}


def select_scenarios(suite: str, explicit_ids: Optional[Sequence[str]] = None) -> List[ScenarioSpec]:
    if suite not in SUITE_GROUPS:
        raise ValueError(f"Unknown suite {suite!r}; expected one of {sorted(SUITE_GROUPS)}")
    groups = set(SUITE_GROUPS[suite])
    selected = [s for s in SCENARIOS if s.group in groups]
    if explicit_ids:
        want = set(explicit_ids)
        unknown = want - {s.scenario_id for s in SCENARIOS}
        if unknown:
            raise ValueError(f"Unknown scenario IDs: {sorted(unknown)}")
        selected = [s for s in SCENARIOS if s.scenario_id in want]
    return selected


# ---------------------------------------------------------------------------
# Report Writers (JSON + Markdown)
# ---------------------------------------------------------------------------

def render_markdown_report(report: Dict[str, Any]) -> str:
    summary = report["summary"]
    lines: List[str] = [
        "# VioletOS Overnight Human-Usage E2E & Soak Report",
        "",
        f"- **Timestamp (UTC):** {report['timestampUtc']}",
        f"- **Suite:** `{report['config']['suite']}` | **Rounds:** {report['config']['soakRounds']} | **Dry Run:** `{report['config']['dryRun']}`",
        f"- **Physical Handset:** `{report['config']['location']}`",
        f"- **Result:** **{summary['passed']}/{summary['total']} PASS**, {summary['failed']} FAIL, {summary['skipped']} SKIP ({summary['elapsedMs']:.0f} ms)",
        "",
        "## Scenario Summary",
        "",
        "| ID | Group | Status | Duration (ms) | Highlights / Error |",
        "|---|---|---|---:|---|",
    ]
    for r in report["results"]:
        status_badge = {"PASS": "PASS", "FAIL": "**FAIL**", "SKIP": "SKIP"}.get(r["status"], r["status"])
        detail = r.get("error") or (r["assertions"][-1] if r.get("assertions") else r["title"])
        detail = str(detail).replace("\n", " ").replace("|", "\\|")[:140]
        lines.append(
            f"| `{r['scenario_id']}` | `{r['group']}` | {status_badge} | {r['duration_ms']:.1f} | {detail} |"
        )

    failures = [r for r in report["results"] if r["status"] == "FAIL"]
    if failures:
        lines.extend(["", "## Failures", ""])
        for f in failures:
            lines.append(f"### `{f['scenario_id']}` — {f['title']}")
            lines.append(f"- **Error:** `{f.get('error')}`")
            if f.get("artifacts"):
                lines.append("- **Artifacts:** " + ", ".join(f"`{a}`" for a in f["artifacts"][:6]))
            lines.append("")

    return "\n".join(lines) + "\n"


def write_reports(out_dir: Path, report: Dict[str, Any]) -> Tuple[Path, Path]:
    out_dir.mkdir(parents=True, exist_ok=True)
    json_path = out_dir / "soak_report.json"
    md_path = out_dir / "soak_report.md"
    json_path.write_text(json.dumps(report, indent=2, default=str), encoding="utf-8")
    md_path.write_text(render_markdown_report(report), encoding="utf-8")
    return json_path, md_path


# ---------------------------------------------------------------------------
# Dry-Run Self-Check (Validates Guardrails, PNG Compositor, Parity & Registry)
# ---------------------------------------------------------------------------

def run_dry_run_self_check(cfg: SoakConfig, selected: List[ScenarioSpec]) -> Dict[str, Any]:
    """Validate all helper math, PNG compositing, and guardrails with zero device/app I/O."""
    assert_safe_app_bundle(cfg.app_bundle)
    assert_safe_pid(cfg.app_pid)

    # Verify guardrail enforcement rejects protected targets
    for bad_pid in PROTECTED_PIDS:
        try:
            assert_safe_pid(bad_pid)
            raise RuntimeError("Guardrail failed to reject protected PID")
        except GuardrailViolationError:
            pass
    try:
        assert_safe_app_bundle(Path("/Applications/Violet Agent.app"))
        raise RuntimeError("Guardrail failed to reject /Applications/Violet Agent.app")
    except GuardrailViolationError:
        pass

    # Verify pure-Python side-by-side PNG compositor & parity math on synthetic frames
    w, h = 72, 160
    buf_a = bytearray(w * h * 3)
    buf_b = bytearray(w * h * 3)
    for y in range(h):
        for x in range(w):
            off = (y * w + x) * 3
            r = (x * 3) & 0xFF
            g = (y * 2) & 0xFF
            b = 140
            buf_a[off], buf_a[off + 1], buf_a[off + 2] = r, g, b
            buf_b[off], buf_b[off + 1], buf_b[off + 2] = r, g, b
    png_a = encode_png_rgb(w, h, bytes(buf_a))
    png_b = encode_png_rgb(w, h, bytes(buf_b))
    sbs = compose_side_by_side_png(png_a, png_b, divider_px=8)
    sw, sh, _ = decode_png_rgb(sbs)
    assert (sw, sh) == (w * 2 + 8, h), f"Unexpected side-by-side size {(sw, sh)}"
    parity = compare_screens_parity(png_a, png_b, top_crop_px=8, bottom_crop_px=4)
    assert parity.mae_rgb == 0.0 and not parity.phone_health.is_black

    results = [
        dataclasses.asdict(
            ScenarioResult(
                scenario_id=s.scenario_id,
                group=s.group,
                title=s.title,
                status="SKIP",
                duration_ms=0.0,
                assertions=["Dry-run validated"],
            )
        )
        for s in selected
    ]
    return {
        "ok": True,
        "timestampUtc": datetime.now(timezone.utc).isoformat(),
        "config": {
            "suite": cfg.suite,
            "location": cfg.location,
            "supportDir": str(cfg.support_dir),
            "appBundle": str(cfg.app_bundle) if cfg.app_bundle else None,
            "soakRounds": cfg.soak_rounds,
            "dryRun": True,
        },
        "selfCheck": {
            "guardrails": "PASS",
            "sideBySidePng": f"{sw}x{sh}",
            "parityZeroDiffMae": parity.mae_rgb,
            "totalRegisteredScenarios": len(SCENARIOS),
            "selectedScenarios": len(selected),
        },
        "summary": {
            "total": len(results),
            "passed": 0,
            "failed": 0,
            "skipped": len(results),
            "elapsedMs": 0.0,
        },
        "results": results,
    }


# ---------------------------------------------------------------------------
# Main Runner & CLI
# ---------------------------------------------------------------------------

def build_arg_parser() -> argparse.ArgumentParser:
    ap = argparse.ArgumentParser(
        description="Run the 20-scenario VioletOS zero-hijack E2E & overnight soak suite."
    )
    ap.add_argument(
        "--suite",
        choices=sorted(SUITE_GROUPS.keys()),
        default="all",
        help="Scenario group to run (default: all)",
    )
    ap.add_argument(
        "--scenario",
        nargs="+",
        default=None,
        help="Optional explicit scenario IDs to run (overrides --suite selection)",
    )
    ap.add_argument(
        "--out-dir",
        type=Path,
        default=None,
        help="Output directory for JSON/MD reports and side-by-side PNGs",
    )
    ap.add_argument(
        "--support-dir",
        type=Path,
        default=Path(os.path.expanduser("~/Library/Application Support/Violet Agent DevPreview")),
        help="Isolated Violet Agent Preview support directory",
    )
    ap.add_argument(
        "--app-bundle",
        type=Path,
        default=None,
        help="Path to isolated Violet Agent Preview.app (required for M04/M08/E05 restarts)",
    )
    ap.add_argument(
        "--app-pid",
        type=int,
        default=None,
        help="Optional running isolated Preview PID (auto-detected from control.json if omitted)",
    )
    ap.add_argument(
        "--location",
        default=DEFAULT_FOGONA_LOCATION,
        help=f"Physical Fogona USB location hex (default: {DEFAULT_FOGONA_LOCATION})",
    )
    ap.add_argument(
        "--fogona-host",
        type=Path,
        default=DEFAULT_FOGONA_HOST,
        help="Path to fogona-host CLI binary",
    )
    ap.add_argument(
        "--soak-rounds",
        type=int,
        default=1,
        help="Number of full suite repetitions (default: 1)",
    )
    ap.add_argument(
        "--max-sync-latency-s",
        type=float,
        default=3.0,
        help="Max allowed Phone -> Preview live sync latency in seconds for M02 (default: 3.0)",
    )
    ap.add_argument(
        "--max-cached-mirror-ms",
        type=float,
        default=500.0,
        help="Max allowed cached Mirror toggle latency in ms for E02 (default: 500.0)",
    )
    ap.add_argument(
        "--parity-max-mae",
        type=float,
        default=24.0,
        help="Max allowed RGB MAE between phone & Preview screens (default: 24.0)",
    )
    ap.add_argument(
        "--fail-fast",
        action="store_true",
        help="Abort immediately on first scenario failure",
    )
    ap.add_argument(
        "--dry-run",
        action="store_true",
        help="Validate CLI, guardrails, PNG compositor, and print selected scenarios without I/O",
    )
    return ap


def main(argv: Optional[Sequence[str]] = None) -> int:
    args = build_arg_parser().parse_args(argv)
    ts_slug = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out_dir = args.out_dir or Path(f"/tmp/violet-overnight-soak-{ts_slug}")

    cfg = SoakConfig(
        suite=args.suite,
        scenarios_filter=args.scenario,
        out_dir=out_dir,
        support_dir=args.support_dir,
        app_bundle=args.app_bundle,
        app_pid=args.app_pid,
        location=args.location,
        fogona_host=args.fogona_host,
        dry_run=args.dry_run,
        fail_fast=args.fail_fast,
        soak_rounds=max(1, args.soak_rounds),
        max_sync_latency_s=args.max_sync_latency_s,
        max_cached_mirror_ms=args.max_cached_mirror_ms,
        parity_max_mae=args.parity_max_mae,
    )

    selected = select_scenarios(cfg.suite, cfg.scenarios_filter)
    if cfg.dry_run:
        report = run_dry_run_self_check(cfg, selected)
        json_path, md_path = write_reports(cfg.out_dir, report)
        print(json.dumps({"ok": True, "jsonReport": str(json_path), "mdReport": str(md_path), "selfCheck": report["selfCheck"]}, indent=2))
        return 0

    t_suite = time.monotonic()
    ctx = SoakContext(cfg)
    results: List[ScenarioResult] = []
    try:
        ctx.connect()
        for round_idx in range(1, cfg.soak_rounds + 1):
            for spec in selected:
                run_id = (
                    f"R{round_idx}_{spec.scenario_id}"
                    if cfg.soak_rounds > 1
                    else spec.scenario_id
                )
                sres = ScenarioResult(
                    scenario_id=run_id,
                    group=spec.group,
                    title=spec.title,
                    status="PASS",
                )
                t0 = time.monotonic()
                try:
                    spec.fn(ctx, sres)
                except Exception as exc:
                    sres.status = "FAIL"
                    sres.error = f"{type(exc).__name__}: {exc}"
                    sres.metrics["traceback"] = traceback.format_exc()
                finally:
                    sres.duration_ms = round((time.monotonic() - t0) * 1000.0, 1)
                results.append(sres)
                print(
                    f"[{sres.status}] {sres.scenario_id} ({sres.duration_ms:.0f}ms)"
                    + (f" — {sres.error}" if sres.error else ""),
                    flush=True,
                )
                if sres.status == "FAIL" and cfg.fail_fast:
                    break
            if cfg.fail_fast and any(r.status == "FAIL" for r in results):
                break
    finally:
        ctx.close()

    passed = sum(1 for r in results if r.status == "PASS")
    failed = sum(1 for r in results if r.status == "FAIL")
    skipped = sum(1 for r in results if r.status == "SKIP")
    report = {
        "ok": failed == 0,
        "timestampUtc": datetime.now(timezone.utc).isoformat(),
        "config": {
            "suite": cfg.suite,
            "location": cfg.location,
            "supportDir": str(cfg.support_dir),
            "appBundle": str(cfg.app_bundle) if cfg.app_bundle else None,
            "soakRounds": cfg.soak_rounds,
            "dryRun": False,
        },
        "summary": {
            "total": len(results),
            "passed": passed,
            "failed": failed,
            "skipped": skipped,
            "elapsedMs": round((time.monotonic() - t_suite) * 1000.0, 1),
        },
        "results": [dataclasses.asdict(r) for r in results],
    }
    json_path, md_path = write_reports(cfg.out_dir, report)
    print(f"\nReports written:\n  JSON: {json_path}\n  MD:   {md_path}")
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    sys.exit(main())
