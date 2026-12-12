#!/usr/bin/env python3
"""Reproducible end-to-end benchmark & chaos suite for VioletOS live RAM hot-swap (VHSP).

Measures against a live Violet Agent Preview / bundled QEMU AArch64 emulator:
1. before : Legacy build-app + initfs/patch + full QEMU reboot -> healthy Home frame.
2. after  : VHSP RAM hot-swap binary-to-pixel latency (N >= 10), visual screenshot diff,
            and persistence across reboot after async initfs.cpio sync completes.
3. edit   : Full inner-loop source edit -> incremental build-app -> VHSP -> visible pixel diff.
4. crash  : Non-PIE ET_EXEC preflight rejection + pre-first-frame crash + probation crash +
            hang watchdog rollback recovery latency + persistence revert check.

Examples:
    python3 benchmarks/hotswap_bench.py --support-dir /tmp/violet-bench --suite after --runs 10
    python3 benchmarks/hotswap_bench.py --launch-app "/Applications/Violet Agent Preview.app" --suite all
"""
from __future__ import annotations

import argparse
import base64
import hashlib
import http.client
import json
import math
import os
from pathlib import Path
import shutil
import socket
import statistics
import struct
import subprocess
import sys
import tempfile
import time
import urllib.parse
import zlib

REPO = Path(__file__).resolve().parents[1]
TOOLS_DIR = REPO / "tools"
if str(TOOLS_DIR) not in sys.path:
    sys.path.insert(0, str(TOOLS_DIR))

HOME_BENTO_RS = REPO / "apps/open/home/src/bento.rs"
CHASSIS_TARGET = "canvas.fill(canvas.clip(), fp::g().chassis);"

DEFAULT_WAIT_SECONDS = 60.0


class UnixHTTPConnection(http.client.HTTPConnection):
    def __init__(self, socket_path: str, timeout: float = 120.0):
        super().__init__("localhost", timeout=timeout)
        self.socket_path = socket_path

    def connect(self) -> None:
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.settimeout(self.timeout)
        sock.connect(self.socket_path)
        self.sock = sock


def resolve_support_dir(args: argparse.Namespace) -> Path:
    if args.support_dir:
        return Path(args.support_dir).expanduser().resolve()
    env_sup = os.environ.get("VIOLET_AGENT_SUPPORT_DIR")
    if env_sup:
        return Path(env_sup).expanduser().resolve()
    profile = args.profile if args.profile is not None else os.environ.get("VIOLET_AGENT_PROFILE", "DevPreview")
    folder = f"Violet Agent {profile}" if profile else "Violet Agent"
    return Path.home() / "Library/Application Support" / folder


def resolve_socket(args: argparse.Namespace) -> Path:
    if args.socket:
        return Path(args.socket).expanduser().resolve()
    support_dir = resolve_support_dir(args)
    ctl_json = support_dir / "emulator/control.json"
    if ctl_json.is_file():
        meta = json.loads(ctl_json.read_text(encoding="utf-8"))
        if meta.get("socketPath"):
            return Path(meta["socketPath"])
    fallback = support_dir / "emulator/control.sock"
    if fallback.exists():
        return fallback
    raise SystemExit(
        f"Control socket not found under {support_dir}. Start Violet Agent with --emulator or pass --launch-app / --socket."
    )


def ctl_raw(sock_path: Path, method: str, path: str, body_obj: dict | None = None, timeout: float = 120.0) -> tuple[int, bytes]:
    conn = UnixHTTPConnection(str(sock_path), timeout=timeout)
    headers: dict[str, str] = {"Host": "localhost"}
    body: bytes | None = None
    if body_obj is not None:
        body = json.dumps(body_obj).encode("utf-8")
        headers["Content-Type"] = "application/json"
        headers["Content-Length"] = str(len(body))
    try:
        conn.request(method, path, body=body, headers=headers)
        resp = conn.getresponse()
        return resp.status, resp.read()
    finally:
        conn.close()


def ctl_json(sock_path: Path, method: str, path: str, body_obj: dict | None = None, timeout: float = 120.0) -> tuple[int, dict]:
    status, raw = ctl_raw(sock_path, method, path, body_obj, timeout=timeout)
    text = raw.decode("utf-8", errors="replace").strip()
    try:
        obj = json.loads(text) if text else {}
    except ValueError:
        obj = {"raw": text}
    return status, obj


def require_ok(status: int, obj: dict, context: str) -> dict:
    if status >= 400 or obj.get("ok") is False:
        raise RuntimeError(f"{context} failed (HTTP {status}): {json.dumps(obj)}")
    return obj


def _paeth(a: int, b: int, c: int) -> int:
    p = a + b - c
    pa = abs(p - a)
    pb = abs(p - b)
    pc = abs(p - c)
    if pa <= pb and pa <= pc:
        return a
    if pb <= pc:
        return b
    return c


def decode_png(raw: bytes) -> tuple[int, int, bytes]:
    """Decode an 8-bit RGB/RGBA/Grayscale PNG into raw RGBA bytes using Python stdlib only."""
    if not raw.startswith(b"\x89PNG\r\n\x1a\n"):
        raise ValueError("Not a PNG stream")
    pos = 8
    width = height = 0
    bit_depth = color_type = 0
    idat = bytearray()
    while pos + 8 <= len(raw):
        length, ctype = struct.unpack_from(">I4s", raw, pos)
        pos += 8
        chunk = raw[pos : pos + length]
        pos += length + 4  # skip CRC
        if ctype == b"IHDR":
            width, height, bit_depth, color_type, comp, flt, interlace = struct.unpack_from(">IIBBBBB", chunk, 0)
            if bit_depth != 8 or comp != 0 or flt != 0 or interlace != 0:
                raise ValueError(f"Unsupported PNG IHDR: depth={bit_depth} type={color_type} interlace={interlace}")
        elif ctype == b"IDAT":
            idat.extend(chunk)
        elif ctype == b"IEND":
            break
    bpp_map = {0: 1, 2: 3, 4: 2, 6: 4}
    if color_type not in bpp_map or width <= 0 or height <= 0:
        raise ValueError(f"Unsupported PNG format: {width}x{height} color_type={color_type}")
    bpp = bpp_map[color_type]
    stride = width * bpp
    decomp = zlib.decompress(bytes(idat))
    expected = (stride + 1) * height
    if len(decomp) < expected:
        raise ValueError(f"Truncated PNG IDAT: got {len(decomp)} expected {expected}")

    out = bytearray(width * height * 4)
    prev = bytes(stride)
    idx = 0
    for y in range(height):
        ftype = decomp[idx]
        idx += 1
        row = bytearray(decomp[idx : idx + stride])
        idx += stride
        if ftype == 1:
            for x in range(bpp, stride):
                row[x] = (row[x] + row[x - bpp]) & 0xFF
        elif ftype == 2:
            for x in range(stride):
                row[x] = (row[x] + prev[x]) & 0xFF
        elif ftype == 3:
            for x in range(stride):
                left = row[x - bpp] if x >= bpp else 0
                row[x] = (row[x] + ((left + prev[x]) >> 1)) & 0xFF
        elif ftype == 4:
            for x in range(stride):
                left = row[x - bpp] if x >= bpp else 0
                up = prev[x]
                ul = prev[x - bpp] if x >= bpp else 0
                row[x] = (row[x] + _paeth(left, up, ul)) & 0xFF
        elif ftype != 0:
            raise ValueError(f"Unsupported PNG filter {ftype}")
        prev = bytes(row)
        dst_off = y * width * 4
        if bpp == 4:
            out[dst_off : dst_off + width * 4] = row
        elif bpp == 3:
            for x in range(width):
                s = x * 3
                d = dst_off + x * 4
                out[d : d + 4] = bytes((row[s], row[s + 1], row[s + 2], 255))
        elif bpp == 1:
            for x in range(width):
                g = row[x]
                d = dst_off + x * 4
                out[d : d + 4] = bytes((g, g, g, 255))
        elif bpp == 2:
            for x in range(width):
                g, a = row[x * 2], row[x * 2 + 1]
                d = dst_off + x * 4
                out[d : d + 4] = bytes((g, g, g, a))
    return width, height, bytes(out)


def fetch_frame(sock_path: Path, source: str = "ram") -> tuple[int, int, bytes, str]:
    status, raw = ctl_raw(sock_path, "GET", f"/v1/screenshot?source={urllib.parse.quote(source)}&format=png", timeout=30.0)
    if status >= 400:
        raise RuntimeError(f"screenshot failed ({status}): {raw.decode('utf-8', 'replace')}")
    w, h, rgba = decode_png(raw)
    digest = hashlib.sha256(rgba).hexdigest()
    return w, h, rgba, digest


def count_changed_pixels(a_rgba: bytes, b_rgba: bytes, y_start: int = 80) -> tuple[int, int]:
    """Return (changed_pixels, total_pixels_compared) below the top status band (y >= y_start)."""
    if len(a_rgba) != len(b_rgba):
        raise ValueError(f"Frame size mismatch: {len(a_rgba)} vs {len(b_rgba)}")
    stride = 720 * 4
    off = min(len(a_rgba), y_start * stride)
    changed = 0
    total = (len(a_rgba) - off) // 4
    for i in range(off, len(a_rgba), 4):
        if a_rgba[i : i + 3] != b_rgba[i : i + 3]:
            changed += 1
    return changed, total


def summarize(values: list[float]) -> dict[str, float]:
    if not values:
        return {"count": 0}
    s = sorted(values)
    n = len(s)
    p50 = statistics.median(s)
    p95_idx = min(n - 1, max(0, math.ceil(0.95 * n) - 1))
    return {
        "count": n,
        "min": round(s[0], 2),
        "p50": round(p50, 2),
        "p95": round(s[p95_idx], 2),
        "max": round(s[-1], 2),
        "mean": round(statistics.mean(s), 2),
    }


def wait_for_vhsp_ready(sock_path: Path, timeout_s: float = DEFAULT_WAIT_SECONDS) -> dict:
    deadline = time.monotonic() + timeout_s
    last: dict = {}
    while time.monotonic() < deadline:
        try:
            st_code, obj = ctl_json(sock_path, "GET", "/v1/status", timeout=10.0)
            if st_code == 200:
                last = obj
                if obj.get("vhspReady") or (obj.get("hotswap") or {}).get("ready"):
                    return obj
        except Exception:
            pass
        time.sleep(0.15)
    raise TimeoutError(f"Timed out waiting for vhspReady after {timeout_s}s; last status: {json.dumps(last)}")


def wait_for_boot_healthy(sock_path: Path, timeout_s: float = DEFAULT_WAIT_SECONDS) -> dict:
    deadline = time.monotonic() + timeout_s
    last: dict = {}
    while time.monotonic() < deadline:
        try:
            st_code, obj = ctl_json(sock_path, "GET", "/v1/status", timeout=10.0)
            if st_code == 200:
                last = obj
                running = bool(obj.get("running"))
                frames = int(obj.get("compositorFrames") or (obj.get("compositor") or {}).get("frames") or 0)
                display_alive = bool(obj.get("displayAlive")) or (bool(obj.get("ramAttached")) and frames > 2)
                if running and display_alive and frames > 2 and (obj.get("vhspReady") or (obj.get("hotswap") or {}).get("ready")):
                    return obj
        except Exception:
            pass
        time.sleep(0.1)
    raise TimeoutError(f"Timed out waiting for healthy boot after {timeout_s}s; last status: {json.dumps(last)}")


def wait_for_persisted(sock_path: Path, app_name: str, expected_gen_or_ts: str | None = None, timeout_s: float = 15.0) -> dict:
    deadline = time.monotonic() + timeout_s
    last: dict = {}
    while time.monotonic() < deadline:
        st_code, obj = ctl_json(sock_path, "GET", "/v1/status", timeout=10.0)
        if st_code == 200:
            last = (obj.get("hotswap") or {}).get("last") or {}
            name_val = last.get("appName") or last.get("name")
            if name_val == app_name and last.get("persisted") is True:
                if expected_gen_or_ts is None or last.get("timestamp") == expected_gen_or_ts:
                    return last
        time.sleep(0.05)
    raise TimeoutError(f"Timed out waiting for async initfs persistence for {app_name}; last={json.dumps(last)}")


def build_builtin_app(name: str, cargo_target_dir: Path | None = None, offline: bool = True) -> tuple[Path, float]:
    cmd = [sys.executable, str(TOOLS_DIR / "violet_emu.py"), "build-app", name]
    if cargo_target_dir is not None:
        cmd.extend(["--cargo-target-dir", str(cargo_target_dir)])
    if offline:
        cmd.append("--offline")
    t0 = time.monotonic()
    proc = subprocess.run(cmd, cwd=REPO, stdout=subprocess.PIPE, stderr=subprocess.PIPE, text=True)
    elapsed_ms = (time.monotonic() - t0) * 1000.0
    if proc.returncode != 0:
        raise RuntimeError(f"build-app {name} failed:\n{proc.stdout}\n{proc.stderr}")
    lines = [ln for ln in proc.stdout.strip().splitlines() if ln.strip()]
    meta = json.loads(lines[-1])
    if not meta.get("ok"):
        raise RuntimeError(f"build-app {name} reported failure: {meta}")
    return Path(meta["path"]), elapsed_ms


def build_c_test_pie(src_code: str, out_bin: Path) -> Path:
    """Compile a minimal standalone AArch64 static PIE C test binary using NDK + musl."""
    os.environ["VIOLET_ARCH"] = "aarch64"
    os.environ.pop("VIOLET_OPEN_PIE", None)
    import build_initfs
    import elf_check
    import violet_emu

    env = violet_emu._configured_build_env("aarch64-unknown-linux-musl")
    os.environ.update(env)
    clang, flags, link, tail = build_initfs.c_toolchain("aarch64")

    src_dir = out_bin.parent / f"{out_bin.name}-src"
    src_dir.mkdir(parents=True, exist_ok=True)
    c_file = src_dir / "main.c"
    c_file.write_text(src_code, encoding="utf-8")
    out_bin.parent.mkdir(parents=True, exist_ok=True)

    run_env = dict(os.environ, PATH=f"{Path(clang).parent}:{os.environ.get('PATH', '')}")
    subprocess.run(
        [str(clang), *(str(x) for x in flags), "-O2", *(str(x) for x in link), str(c_file), *(str(x) for x in tail), "-o", str(out_bin)],
        env=run_env,
        check=True,
    )
    data = out_bin.read_bytes()
    elf_check.check({f"apps/{out_bin.name}": data}, fixed_ok=set(), allow_fixed=False, arch="aarch64")
    return out_bin


def build_non_pie_et_exec_elf(out_bin: Path) -> Path:
    """Create a tiny valid-looking AArch64 ET_EXEC ELF64 (e_type=2) matching system service format."""
    e_ident = b"\x7fELF" + bytes([2, 1, 1, 0]) + b"\x00" * 8
    ehdr = struct.pack("<16sHHIQQQIHHHHHH", e_ident, 2, 183, 1, 0x100000, 64, 0, 0, 64, 56, 1, 64, 0, 0)
    phdr = struct.pack("<IIQQQQQQ", 1, 5, 0x1000, 0x100000, 0x100000, 4, 4, 0x1000)
    payload = bytearray(0x1004)
    payload[0 : len(ehdr)] = ehdr
    payload[64 : 64 + len(phdr)] = phdr
    payload[0x1000 : 0x1004] = b"\xc0\x03\x5f\xd6"  # ret
    out_bin.parent.mkdir(parents=True, exist_ok=True)
    out_bin.write_bytes(payload)
    return out_bin


def with_patched_home_chassis(tag_hex: str, fn):
    original = HOME_BENTO_RS.read_text(encoding="utf-8")
    if CHASSIS_TARGET not in original:
        raise RuntimeError(f"Expected anchor line not found in {HOME_BENTO_RS}")
    patched = original.replace(
        CHASSIS_TARGET,
        f"canvas.fill(canvas.clip(), fp::g().chassis ^ {tag_hex});",
        1,
    )
    try:
        HOME_BENTO_RS.write_text(patched, encoding="utf-8")
        return fn()
    finally:
        HOME_BENTO_RS.write_text(original, encoding="utf-8")


def prepare_home_variants(offline: bool, scratch: Path) -> tuple[Path, Path, Path]:
    var_a = scratch / "home_variant_a"
    var_b = scratch / "home_variant_b"
    clean_copy = scratch / "home_clean"
    if not (var_a.is_file() and var_b.is_file() and clean_copy.is_file()):
        built_a, _ = with_patched_home_chassis("0x0018_0000", lambda: build_builtin_app("home", offline=offline))
        shutil.copy2(built_a, var_a)
        built_b, _ = with_patched_home_chassis("0x0000_0018", lambda: build_builtin_app("home", offline=offline))
        shutil.copy2(built_b, var_b)
        clean_elf, _ = build_builtin_app("home", offline=offline)
        shutil.copy2(clean_elf, clean_copy)
    return var_a, var_b, clean_copy


def sample_rgb(rgba: bytes, width: int, x: int, y: int) -> tuple[int, int, int]:
    off = (y * width + x) * 4
    return (rgba[off], rgba[off + 1], rgba[off + 2])


def run_before_suite(sock_path: Path, app_name: str, runs: int, offline: bool, scratch: Path) -> dict:
    """Measure legacy patch initfs.cpio + QEMU reboot -> updated Home pixels visible on screen."""
    wait_for_vhsp_ready(sock_path)
    var_a, var_b, clean_copy = prepare_home_variants(offline, scratch)

    # Probe exact rendered chassis margin pixels for Variant A vs Variant B once.
    st_pa, r_pa = ctl_json(sock_path, "POST", "/v1/apps/hotswap", {"name": "home", "binaryPath": str(var_a), "launch": True, "persist": False}, timeout=30.0)
    require_ok(st_pa, r_pa, "before probe var_a")
    w_a, _, rgba_a, _ = fetch_frame(sock_path, "ram")
    rgb_a = sample_rgb(rgba_a, w_a, 8, 220)

    st_pb, r_pb = ctl_json(sock_path, "POST", "/v1/apps/hotswap", {"name": "home", "binaryPath": str(var_b), "launch": True, "persist": False}, timeout=30.0)
    require_ok(st_pb, r_pb, "before probe var_b")
    w_b, _, rgba_b, _ = fetch_frame(sock_path, "ram")
    rgb_b = sample_rgb(rgba_b, w_b, 8, 220)
    if rgb_a == rgb_b:
        raise RuntimeError(f"Expected distinct variant chassis pixels at (8,220), got {rgb_a}")

    # Start Before baseline cleanly on Variant A.
    st_p0, r_p0 = ctl_json(sock_path, "POST", "/v1/apps/hotswap", {"name": "home", "binaryPath": str(var_a), "launch": True, "persist": True}, timeout=30.0)
    require_ok(st_p0, r_p0, "before prime var_a")
    wait_for_persisted(sock_path, "home", r_p0.get("timestamp"), timeout_s=20.0)
    _, _, prev_rgba, _ = fetch_frame(sock_path, "ram")

    patch_reboot_to_pixel_ms: list[float] = []
    for idx in range(runs):
        target_elf = var_b if idx % 2 == 0 else var_a
        expected_rgb = rgb_b if idx % 2 == 0 else rgb_a
        t0 = time.monotonic()
        st, resp = ctl_json(
            sock_path,
            "POST",
            "/v1/os/initfs/patch",
            {
                "base": "active",
                "set": [{"path": f"apps/{app_name}", "sourcePath": str(target_elf), "mode": 0o100755}],
                "reboot": True,
            },
            timeout=120.0,
        )
        require_ok(st, resp, f"before patch+reboot #{idx + 1}")
        wait_for_boot_healthy(sock_path, timeout_s=90.0)
        # Wait until updated Home pixels actually render on screen after reboot.
        deadline = time.monotonic() + 20.0
        matched = False
        cur_rgba = b""
        while time.monotonic() < deadline:
            cw, _, cur_rgba, _ = fetch_frame(sock_path, "ram")
            got = sample_rgb(cur_rgba, cw, 8, 220)
            if all(abs(got[c] - expected_rgb[c]) <= 2 for c in range(3)):
                changed, _ = count_changed_pixels(prev_rgba, cur_rgba)
                if changed >= 80000:
                    matched = True
                    break
            time.sleep(0.05)
        if not matched:
            raise RuntimeError(f"Before patch+reboot #{idx + 1} did not reach expected Home variant pixels")
        dr_ms = (time.monotonic() - t0) * 1000.0
        prev_rgba = cur_rgba
        patch_reboot_to_pixel_ms.append(dr_ms)

    # Restore clean home build before later suites.
    st_r, resp_r = ctl_json(
        sock_path,
        "POST",
        "/v1/apps/hotswap",
        {"name": "home", "binaryPath": str(clean_copy), "launch": True, "persist": True},
        timeout=30.0,
    )
    require_ok(st_r, resp_r, "before restore clean home")
    wait_for_persisted(sock_path, "home", resp_r.get("timestamp"), timeout_s=20.0)

    return {
        "suite": "before_legacy_patch_reboot",
        "runs": runs,
        "patch_and_reboot_to_pixel_ms": summarize(patch_reboot_to_pixel_ms),
        "total_ms": summarize(patch_reboot_to_pixel_ms),
        "elf_bytes": clean_copy.stat().st_size,
    }


def run_after_suite(sock_path: Path, runs: int, offline: bool, scratch: Path) -> dict:
    wait_for_vhsp_ready(sock_path)
    var_a, var_b, clean_copy = prepare_home_variants(offline, scratch)

    # Ensure starting state is Variant A so alternating swaps always change pixels!
    st0, r0 = ctl_json(
        sock_path,
        "POST",
        "/v1/apps/hotswap",
        {"name": "home", "binaryPath": str(var_a), "launch": True, "persist": False},
        timeout=30.0,
    )
    require_ok(st0, r0, "prime variant A")
    _, _, prev_rgba, _ = fetch_frame(sock_path, "ram")

    host_ms: list[float] = []
    guest_swap_ms: list[float] = []
    guest_ff_ms: list[float] = []
    wall_ms: list[float] = []
    pixel_diffs: list[int] = []
    last_resp: dict = {}

    for idx in range(runs):
        target_elf = var_b if idx % 2 == 0 else var_a
        persist = idx == runs - 1
        t0 = time.monotonic()
        st, resp = ctl_json(
            sock_path,
            "POST",
            "/v1/apps/hotswap",
            {"name": "home", "binaryPath": str(target_elf), "launch": True, "persist": persist},
            timeout=30.0,
        )
        c_ms = (time.monotonic() - t0) * 1000.0
        require_ok(st, resp, f"hotswap run #{idx + 1}")
        if resp.get("method") != "hotswap" or resp.get("rebooted") is not False or resp.get("rolledBack") is not False:
            raise RuntimeError(f"Unexpected hotswap response on run #{idx + 1}: {resp}")
        _, _, cur_rgba, _ = fetch_frame(sock_path, "ram")
        changed, total = count_changed_pixels(prev_rgba, cur_rgba)
        if changed == 0:
            raise RuntimeError(f"Run #{idx + 1} reported success but framebuffer pixels did not change")
        prev_rgba = cur_rgba
        pixel_diffs.append(changed)
        wall_ms.append(c_ms)
        host_ms.append(float(resp.get("hostMs", 0.0)))
        guest_swap_ms.append(float(resp.get("guestSwapMs", 0.0)))
        guest_ff_ms.append(float(resp.get("guestFirstFrameMs", 0.0)))
        last_resp = resp

    # Verify async background initfs.cpio persistence survives a subsequent cold reboot.
    t_p0 = time.monotonic()
    persisted_rec = wait_for_persisted(sock_path, "home", last_resp.get("timestamp"), timeout_s=20.0)
    persist_sync_ms = (time.monotonic() - t_p0) * 1000.0
    _, _, pre_reboot_rgba, _ = fetch_frame(sock_path, "ram")

    st_rb, rb_resp = ctl_json(sock_path, "POST", "/v1/reboot", {}, timeout=90.0)
    require_ok(st_rb, rb_resp, "reboot persistence verification")
    wait_for_boot_healthy(sock_path, timeout_s=90.0)
    # Wait for post-reboot Home first frame to settle on the framebuffer (comparing Variant B before vs after reboot).
    post_diff = -1
    post_rgba = b""
    rb_deadline = time.monotonic() + 12.0
    while time.monotonic() < rb_deadline:
        _, _, post_rgba, _ = fetch_frame(sock_path, "ram")
        post_diff, rb_total = count_changed_pixels(pre_reboot_rgba, post_rgba)
        if post_diff <= int(rb_total * 0.05):
            break
        time.sleep(0.15)
    if post_diff > int(len(pre_reboot_rgba) // 4 * 0.05):
        raise RuntimeError(
            f"Post-reboot framebuffer did not preserve persisted Home variant ({post_diff} pixels differed)"
        )

    # Restore clean home build at end and reset override back to stock if desired by rolling back or re-swapping clean.
    st_clean, r_clean = ctl_json(
        sock_path,
        "POST",
        "/v1/apps/hotswap",
        {"name": "home", "binaryPath": str(clean_copy), "launch": True, "persist": True},
        timeout=30.0,
    )
    require_ok(st_clean, r_clean, "restore clean home")
    wait_for_persisted(sock_path, "home", r_clean.get("timestamp"), timeout_s=20.0)

    return {
        "suite": "after_vhsp_ram_hotswap",
        "runs": runs,
        "elf_bytes": clean_copy.stat().st_size,
        "client_total_ms": summarize(wall_ms),
        "host_ms": summarize(host_ms),
        "guest_swap_ms": summarize(guest_swap_ms),
        "guest_first_frame_ms": summarize(guest_ff_ms),
        "changed_pixels_min": min(pixel_diffs),
        "changed_pixels_max": max(pixel_diffs),
        "async_initfs_sync_wait_ms": round(persist_sync_ms, 2),
        "persisted_record": persisted_rec,
        "post_reboot_same_variant_diff_pixels": post_diff,
    }


def run_edit_to_pixel_suite(sock_path: Path, runs: int, offline: bool) -> dict:
    wait_for_vhsp_ready(sock_path)
    _, _, prev_rgba, _ = fetch_frame(sock_path, "ram")
    build_ms_list: list[float] = []
    hotswap_ms_list: list[float] = []
    verify_ms_list: list[float] = []
    total_ms_list: list[float] = []
    pixel_diffs: list[int] = []

    try:
        for idx in range(runs):
            tag = f"0x00{(idx % 7) + 1:02x}_00{((idx * 3) % 7) + 1:02x}"
            t_total0 = time.monotonic()
            elf_path, b_ms = with_patched_home_chassis(tag, lambda: build_builtin_app("home", offline=offline))
            t_hs0 = time.monotonic()
            st, resp = ctl_json(
                sock_path,
                "POST",
                "/v1/apps/hotswap",
                {"name": "home", "binaryPath": str(elf_path), "launch": True, "persist": False},
                timeout=30.0,
            )
            hs_ms = (time.monotonic() - t_hs0) * 1000.0
            require_ok(st, resp, f"edit-to-pixel hotswap #{idx + 1}")
            t_px0 = time.monotonic()
            _, _, cur_rgba, _ = fetch_frame(sock_path, "ram")
            changed, _ = count_changed_pixels(prev_rgba, cur_rgba)
            px_ms = (time.monotonic() - t_px0) * 1000.0
            total_ms = (time.monotonic() - t_total0) * 1000.0
            if changed == 0:
                raise RuntimeError(f"Edit-to-pixel run #{idx + 1} produced 0 changed pixels")
            prev_rgba = cur_rgba
            build_ms_list.append(b_ms)
            hotswap_ms_list.append(hs_ms)
            verify_ms_list.append(px_ms)
            total_ms_list.append(total_ms)
            pixel_diffs.append(changed)
    finally:
        # Rebuild pristine home binary cleanly and swap it back.
        clean_elf, _ = build_builtin_app("home", offline=offline)
        st, resp = ctl_json(
            sock_path,
            "POST",
            "/v1/apps/hotswap",
            {"name": "home", "binaryPath": str(clean_elf), "launch": True, "persist": True},
            timeout=30.0,
        )
        require_ok(st, resp, "restore clean home after edit suite")

    return {
        "suite": "after_edit_to_pixel_inner_loop",
        "runs": runs,
        "incremental_build_ms": summarize(build_ms_list),
        "hotswap_ms": summarize(hotswap_ms_list),
        "pixel_verify_ms": summarize(verify_ms_list),
        "total_edit_to_pixel_ms": summarize(total_ms_list),
        "changed_pixels_min": min(pixel_diffs),
    }


def run_crash_rollback_suite(sock_path: Path, runs: int, scratch: Path) -> dict:
    wait_for_vhsp_ready(sock_path)
    # 1. Verify non-PIE ET_EXEC rejection before touching guest.
    et_exec = build_non_pie_et_exec_elf(scratch / "bad_et_exec.elf")
    st_pre, obj_pre = ctl_json(sock_path, "GET", "/v1/status")
    require_ok(st_pre, obj_pre, "pre-chaos status")
    pre_rb_seq = int(((obj_pre.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)

    st_bad, resp_bad = ctl_json(
        sock_path,
        "POST",
        "/v1/apps/hotswap",
        {"name": "home", "binaryPath": str(et_exec), "launch": True, "persist": False},
    )
    if st_bad < 400:
        raise RuntimeError(f"Expected 4xx rejection for ET_EXEC ELF, got HTTP {st_bad}: {resp_bad}")
    _, obj_after_bad = ctl_json(sock_path, "GET", "/v1/status")
    after_bad_rb = int(((obj_after_bad.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)
    if after_bad_rb != pre_rb_seq:
        raise RuntimeError(f"ET_EXEC preflight failure disturbed guest rollbackSeq ({pre_rb_seq} -> {after_bad_rb})")

    # 2. Pre-first-frame crash C binary (_exit before any Screen write).
    crash_pre_elf = build_c_test_pie(
        """
        #include <unistd.h>
        int main(void) { _exit(42); }
        """,
        scratch / "crash_pre_present",
    )
    # 3. Post-cutover probation crash C binary (draws 1 distinct frame then SIGSEGV after 60 ms).
    crash_probation_elf = build_c_test_pie(
        """
        #include <fcntl.h>
        #include <stdint.h>
        #include <sys/ioctl.h>
        #include <sys/mman.h>
        #include <unistd.h>
        int main(void) {
            int fd = open("/dev/violet/screen", O_RDWR);
            if (fd >= 0) {
                uint32_t info[6] = {0};
                if (ioctl(fd, 0x5601, info) == 0 && info[5] > 0) {
                    uint32_t *pix = mmap(0, info[5], PROT_READ | PROT_WRITE, MAP_SHARED, fd, 0);
                    if (pix != MAP_FAILED) {
                        uint32_t n = info[0] * info[1];
                        for (uint32_t i = 0; i < n; i++) pix[i] = 0xFF22AA33u;
                        uint32_t rect[6] = {0, 0, info[0], info[1], 0, 0};
                        (void)write(fd, rect, sizeof(rect));
                    }
                }
            }
            usleep(60000);
            *(volatile int *)0 = 1;
            return 1;
        }
        """,
        scratch / "crash_probation",
    )
    # 4. Hang watchdog C binary (opens screen but never calls present()).
    hang_elf = build_c_test_pie(
        """
        #include <unistd.h>
        int main(void) {
            for (;;) pause();
        }
        """,
        scratch / "hang_pre_present",
    )

    pre_crash_ms: list[float] = []
    probation_recover_ms: list[float] = []
    hang_recover_ms: list[float] = []

    _, _, baseline_rgba, _ = fetch_frame(sock_path, "ram")

    for idx in range(runs):
        # Case A: Pre-first-present crash -> zero flash rollback, live Home remains intact.
        _, st_a = ctl_json(sock_path, "GET", "/v1/status")
        rb0 = int(((st_a.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)
        t0 = time.monotonic()
        _, resp_a = ctl_json(
            sock_path,
            "POST",
            "/v1/apps/hotswap",
            {"name": "home", "binaryPath": str(crash_pre_elf), "launch": True, "persist": False},
            timeout=15.0,
        )
        t_rb0 = (time.monotonic() - t0) * 1000.0
        rb1 = int(resp_a.get("rollbackSeq") or 0)
        if not (resp_a.get("rolledBack") or rb1 > rb0):
            raise RuntimeError(f"Pre-present crash run #{idx + 1} did not roll back: {resp_a}")
        pre_crash_ms.append(t_rb0)
        _, _, cur_rgba, _ = fetch_frame(sock_path, "ram")
        diff_a, total_a = count_changed_pixels(baseline_rgba, cur_rgba)
        if diff_a > int(total_a * 0.2):
            raise RuntimeError(f"Pre-present crash altered live Home framebuffer unexpectedly ({diff_a}/{total_a} px)")

        # Case B: Probation crash (with persist=True to verify background initfs revert too!)
        _, st_b = ctl_json(sock_path, "GET", "/v1/status")
        rb_b0 = int(((st_b.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)
        t1 = time.monotonic()
        st_pb, resp_pb = ctl_json(
            sock_path,
            "POST",
            "/v1/apps/hotswap",
            {"name": "home", "binaryPath": str(crash_probation_elf), "launch": True, "persist": True},
            timeout=15.0,
        )
        require_ok(st_pb, resp_pb, f"probation crash initial swap #{idx + 1}")
        deadline = time.monotonic() + 10.0
        recovered = False
        while time.monotonic() < deadline:
            _, st_now = ctl_json(sock_path, "GET", "/v1/status")
            rb_now = int(((st_now.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)
            last_hs = (st_now.get("hotswap") or {}).get("last") or {}
            if rb_now > rb_b0 and (last_hs.get("rolledBack") is True or "rollback" in (st_now.get("hotswap", {}).get("notice") or "").lower()):
                recovered = True
                break
            time.sleep(0.02)
        if not recovered:
            raise RuntimeError(f"Probation crash run #{idx + 1} did not trigger rollback within 10s")
        # Wait briefly for restored stock Home to re-render instead of the green test screen.
        screen_deadline = time.monotonic() + 5.0
        while time.monotonic() < screen_deadline:
            _, _, rec_rgba, _ = fetch_frame(sock_path, "ram")
            # Sample center pixel: test frame is solid 0xFF22AA33 (R=0x22, G=0xAA, B=0x33).
            mid_off = (800 * 720 + 360) * 4
            r_px, g_px, b_px = rec_rgba[mid_off], rec_rgba[mid_off + 1], rec_rgba[mid_off + 2]
            if not (abs(r_px - 0x22) <= 2 and abs(g_px - 0xAA) <= 2 and abs(b_px - 0x33) <= 2):
                break
            time.sleep(0.05)
        probation_recover_ms.append((time.monotonic() - t1) * 1000.0)
        # Ensure tap still reaches Home after recovery.
        st_tap, tap_resp = ctl_json(sock_path, "POST", "/v1/input/home", {})
        require_ok(st_tap, tap_resp, "post-probation-rollback home key")

    # Case C: Hang watchdog (>= 1 run or up to min(runs, 3) since each waits ~2.5s watchdog).
    hang_runs = max(1, min(runs, 3))
    for idx in range(hang_runs):
        _, st_h = ctl_json(sock_path, "GET", "/v1/status")
        rb_h0 = int(((st_h.get("hotswap") or {}).get("state") or {}).get("rollbackSeq") or 0)
        t2 = time.monotonic()
        _, resp_h = ctl_json(
            sock_path,
            "POST",
            "/v1/apps/hotswap",
            {"name": "home", "binaryPath": str(hang_elf), "launch": True, "persist": False},
            timeout=15.0,
        )
        dt_h = (time.monotonic() - t2) * 1000.0
        rb_h1 = int(resp_h.get("rollbackSeq") or 0)
        if not (resp_h.get("rolledBack") or rb_h1 > rb_h0):
            raise RuntimeError(f"Hang watchdog run #{idx + 1} did not roll back: {resp_h}")
        hang_recover_ms.append(dt_h)

    return {
        "suite": "crash_and_hang_rollback",
        "runs": runs,
        "et_exec_rejected_status": st_bad,
        "et_exec_error": resp_bad.get("error"),
        "pre_present_rollback_ms": summarize(pre_crash_ms),
        "probation_crash_recovery_ms": summarize(probation_recover_ms),
        "hang_watchdog_runs": hang_runs,
        "hang_watchdog_recovery_ms": summarize(hang_recover_ms),
    }


def launch_app_isolated(app_path: Path, support_dir: Path) -> subprocess.Popen[str]:
    exe = app_path / "Contents/MacOS" / app_path.stem
    if not exe.is_file():
        exe = next((app_path / "Contents/MacOS").iterdir())
    cmd = [str(exe), "--emulator", "--support-dir", str(support_dir)]
    env = dict(os.environ, VIOLET_REPO=str(REPO))
    return subprocess.Popen(cmd, stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, env=env)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--suite", default="all", choices=("all", "before", "after", "edit", "crash", "smoke"))
    parser.add_argument("--runs", type=int, default=10, help="Iterations for timing suites (default 10)")
    parser.add_argument("--before-runs", type=int, default=None, help="Override iteration count for legacy before suite")
    parser.add_argument("--crash-runs", type=int, default=5, help="Iterations for crash/hang rollback suite (default 5)")
    parser.add_argument("--support-dir", help="Isolated Violet Agent support dir")
    parser.add_argument("--profile", default=None, help="Violet Agent profile name")
    parser.add_argument("--socket", help="Explicit control.sock path")
    parser.add_argument("--launch-app", help="Optional path to Violet Agent Preview.app to launch & stop automatically")
    parser.add_argument("--no-offline", action="store_true", help="Do not pass --offline to build-app")
    parser.add_argument("--json-out", help="Write full JSON benchmark report to this file")
    parser.add_argument("--keep-running", action="store_true", help="Keep launched app alive when done")
    args = parser.parse_args(argv)

    offline = not args.no_offline
    before_runs = args.before_runs if args.before_runs is not None else args.runs
    scratch = Path(tempfile.mkdtemp(prefix="violet-hotswap-bench-", dir="/private/tmp")).resolve()
    launched_proc: subprocess.Popen[str] | None = None
    sock_path: Path | None = None
    try:
        if args.launch_app:
            sup = Path(args.support_dir).expanduser().resolve() if args.support_dir else (scratch / "support")
            sup.mkdir(parents=True, exist_ok=True)
            args.support_dir = str(sup)
            launched_proc = launch_app_isolated(Path(args.launch_app).expanduser().resolve(), sup)
            deadline = time.monotonic() + 90.0
            while time.monotonic() < deadline:
                if launched_proc.poll() is not None:
                    out = launched_proc.stdout.read() if launched_proc.stdout else ""
                    raise RuntimeError(f"Launched app exited prematurely ({launched_proc.returncode}):\n{out}")
                try:
                    sock_path = resolve_socket(args)
                    break
                except SystemExit:
                    time.sleep(0.25)
            if sock_path is None:
                raise TimeoutError("Timed out waiting for control.sock from launched app")
            wait_for_boot_healthy(sock_path, timeout_s=90.0)
        else:
            sock_path = resolve_socket(args)
            wait_for_vhsp_ready(sock_path, timeout_s=30.0)

        results: dict[str, object] = {
            "repo": str(REPO),
            "support_dir": args.support_dir,
            "socket": str(sock_path),
            "timestamp": time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
            "suites": {},
        }
        suites_to_run = ["before", "after", "edit", "crash"] if args.suite == "all" else (["after", "crash"] if args.suite == "smoke" else [args.suite])

        clean_elf, _ = build_builtin_app("home", offline=offline)

        if "before" in suites_to_run:
            results["suites"]["before"] = run_before_suite(sock_path, "home", before_runs, offline=offline, scratch=scratch)
        if "after" in suites_to_run:
            n = 2 if args.suite == "smoke" else args.runs
            results["suites"]["after"] = run_after_suite(sock_path, n, offline=offline, scratch=scratch)
        if "edit" in suites_to_run:
            results["suites"]["edit"] = run_edit_to_pixel_suite(sock_path, args.runs, offline=offline)
        if "crash" in suites_to_run:
            n = 1 if args.suite == "smoke" else args.crash_runs
            results["suites"]["crash"] = run_crash_rollback_suite(sock_path, n, scratch=scratch)
        if "after" in suites_to_run:
            n = 2 if args.suite == "smoke" else args.runs
            arcade_elf, _ = build_builtin_app("arcade", offline=offline)
            a_swap_ms: list[float] = []
            a_ff_ms: list[float] = []
            a_host_ms: list[float] = []
            for idx in range(n):
                st_a, r_a = ctl_json(
                    sock_path,
                    "POST",
                    "/v1/apps/hotswap",
                    {"name": "arcade", "binaryPath": str(arcade_elf), "launch": True, "persist": False},
                    timeout=30.0,
                )
                require_ok(st_a, r_a, f"after arcade #{idx + 1}")
                a_swap_ms.append(float(r_a.get("guestSwapMs", 0.0)))
                a_ff_ms.append(float(r_a.get("guestFirstFrameMs", 0.0)))
                a_host_ms.append(float(r_a.get("hostMs", 0.0)))
            ctl_json(sock_path, "POST", "/v1/apps/rollback", {"name": "arcade", "toStock": True}, timeout=20.0)
            ctl_json(sock_path, "POST", "/v1/input/home", {}, timeout=10.0)
            results["suites"]["after_arcade"] = {
                "suite": "after_vhsp_ram_hotswap_arcade",
                "runs": n,
                "elf_bytes": arcade_elf.stat().st_size,
                "guest_swap_ms": summarize(a_swap_ms),
                "guest_first_frame_ms": summarize(a_ff_ms),
                "host_ms": summarize(a_host_ms),
            }

        text = json.dumps(results, indent=2)
        print(text)
        if args.json_out:
            out_p = Path(args.json_out).expanduser().resolve()
            out_p.parent.mkdir(parents=True, exist_ok=True)
            out_p.write_text(text + "\n", encoding="utf-8")
        return 0
    finally:
        if launched_proc is not None and not args.keep_running:
            if sock_path is not None and sock_path.exists():
                try:
                    ctl_json(sock_path, "POST", "/v1/stop", {}, timeout=10.0)
                except Exception:
                    pass
            launched_proc.terminate()
            try:
                launched_proc.wait(timeout=5.0)
            except subprocess.TimeoutExpired:
                launched_proc.kill()
        shutil.rmtree(scratch, ignore_errors=True)


if __name__ == "__main__":
    raise SystemExit(main())
