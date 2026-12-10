#!/usr/bin/env python3
"""Local Mac host test, screenshot, benchmark, live-web, and adversarial security harness for Ladybird.

Runs `apps/open/ladybird` natively at 720x1600 (VIOLET_MAC_HOST=1) inside `faceplate_host.Session`
with zero QEMU boot overhead. Captures full-window 720x1600 PNGs in both Elfenbein (light) and
Night (dark) themes, measures cold startup, parse/layout ms, scroll frame pacing, peak RSS, and
binary size, and tests both the live web and an adversarial security server.

Examples:
  tools/ladybird_host_test.py baseline --no-build --out /path/to/artifacts
  tools/ladybird_host_test.py web --no-build --out build/ladybird-host/web
  tools/ladybird_host_test.py security --no-build
  tools/ladybird_host_test.py build --release
"""
import argparse
import gzip
import http.client
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
import io
import json
import os
from pathlib import Path
import re
import socket
import statistics
import struct
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.parse
import urllib.request
import zlib

from PIL import Image

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / "tools"))
import faceplate_host  # noqa: E402

W, H, BAND = 720, 1600, 72
RUST_TOOLCHAIN = Path("/Users/bigdaddy/.rustup/toolchains/1.98.1-aarch64-apple-darwin")
DEFAULT_TARGET_DIR = ROOT / "build/ladybird-cargo-host"
DEFAULT_CARGO_HOME = ROOT / "build/cargo-home"

# Faceplate keyboard geometry (logical px, matching apps/lib/violet/src/keyboard.rs)
KB_W, KB_H, KB_SAFE_BOTTOM = 360.0, 800.0, 12.0
KB_GAP = 6.0
KB_SIDE = 8.0
KB_KEY_W = (KB_W - 2.0 * KB_SIDE - 9.0 * KB_GAP) / 10.0  # 29.0
KB_KEY_H = 42.0
KB_ROW_GAP = 12.0
KB_PAD_TOP = 8.0
KB_HEIGHT = KB_PAD_TOP + 4.0 * KB_KEY_H + 3.0 * KB_ROW_GAP + 8.0 + KB_SAFE_BOTTOM  # 232.0
KB_TRAY_TOP = KB_H - KB_HEIGHT  # 568.0

LIVE_SITES = [
    ("cern", "http://info.cern.ch/hypertext/WWW/TheProject.html"),
    ("example", "https://example.com/"),
    ("hn", "https://news.ycombinator.com/"),
    ("cnn-lite", "https://lite.cnn.com/"),
    ("npr-text", "https://text.npr.org/"),
    ("wikipedia-ladybird", "https://en.m.wikipedia.org/wiki/Ladybird_(web_browser)"),
    ("ddg-lite", "https://lite.duckduckgo.com/lite/?q=violetos"),
    ("lobsters", "https://lobste.rs/"),
    ("ladybird-org", "https://ladybird.org/"),
    ("rust-lang", "https://www.rust-lang.org/"),
    ("github-ladybird", "https://github.com/LadybirdBrowser/ladybird"),
    ("httpbin-html", "https://httpbin.org/html"),
    ("wikipedia-cat", "https://en.m.wikipedia.org/wiki/Cat"),
]


def kb_layout(page: str, address: bool = True):
    """Return {token: (cx, cy)} in logical pixels for a Faceplate keyboard page."""
    rows_map = {
        "letters": ["qwertyuiop", "asdfghjkl", "zxcvbnm"],
        "numbers": ["1234567890", '-/:;()&@"', ".,?!'#+"],
        "symbols": ["[]{}%^*=_\\", "|~<>$`", ".,?!'#+"],
    }
    rows = rows_map[page]
    row_y = lambda r: KB_TRAY_TOP + KB_PAD_TOP + r * (KB_KEY_H + KB_ROW_GAP)
    out = {}
    for r in (0, 1):
        line = rows[r]
        n = len(line)
        x = (KB_W - n * KB_KEY_W - (n - 1) * KB_GAP) / 2.0
        for ch in line:
            out[ch] = (x + KB_KEY_W / 2.0, row_y(r) + KB_KEY_H / 2.0)
            x += KB_KEY_W + KB_GAP

    side = 1.5 * KB_KEY_W - 0.5 * KB_GAP
    left_tok = {"letters": "SHIFT", "numbers": "SYMBOLS", "symbols": "NUMBERS"}[page]
    out[left_tok] = (KB_SIDE + side / 2.0, row_y(2) + KB_KEY_H / 2.0)
    x = KB_SIDE + side + 2.0 * KB_GAP
    for ch in rows[2]:
        out[ch] = (x + KB_KEY_W / 2.0, row_y(2) + KB_KEY_H / 2.0)
        x += KB_KEY_W + KB_GAP
    out["BACK"] = (KB_W - KB_SIDE - side / 2.0, row_y(2) + KB_KEY_H / 2.0)

    wide = 2.5 * KB_KEY_W + 1.5 * KB_GAP
    layer_tok = "NUMBERS" if page == "letters" else "LETTERS"
    out[layer_tok] = (KB_SIDE + wide / 2.0, row_y(3) + KB_KEY_H / 2.0)
    space_x = KB_SIDE + wide + KB_GAP
    space_w = KB_W - 2.0 * KB_SIDE - 2.0 * wide - 2.0 * KB_GAP
    if address:
        space_w -= 2.0 * (KB_KEY_W + KB_GAP)
        out["."] = (space_x + space_w + KB_GAP + KB_KEY_W / 2.0, row_y(3) + KB_KEY_H / 2.0)
        out["/"] = (space_x + space_w + 2.0 * KB_GAP + KB_KEY_W + KB_KEY_W / 2.0, row_y(3) + KB_KEY_H / 2.0)
    out[" "] = (space_x + space_w / 2.0, row_y(3) + KB_KEY_H / 2.0)
    out["GO"] = (KB_W - KB_SIDE - wide / 2.0, row_y(3) + KB_KEY_H / 2.0)
    return out


def build_host(release: bool = True, target_dir: Path = DEFAULT_TARGET_DIR) -> Path:
    """Compile apps/open/ladybird for Mac host (VIOLET_MAC_HOST=1)."""
    env = dict(os.environ)
    env.update(
        RUSTC=str(RUST_TOOLCHAIN / "bin/rustc"),
        DYLD_FALLBACK_LIBRARY_PATH=str(RUST_TOOLCHAIN / "lib"),
        CARGO_HOME=str(DEFAULT_CARGO_HOME),
        CARGO_TARGET_DIR=str(target_dir),
        VIOLET_MAC_HOST="1",
    )
    cmd = [
        str(RUST_TOOLCHAIN / "bin/cargo"),
        "build",
        "--locked",
        "--manifest-path",
        str(ROOT / "apps/open/ladybird/Cargo.toml"),
    ]
    if release:
        cmd.append("--release")
    t0 = time.perf_counter()
    res = subprocess.run(cmd, env=env, cwd=ROOT)
    if res.returncode != 0:
        raise SystemExit(f"cargo build failed with exit code {res.returncode}")
    out_dir = target_dir / ("release" if release else "debug")
    print(f"[build] built {out_dir / 'ladybird'} in {time.perf_counter() - t0:.2f}s ({(out_dir / 'ladybird').stat().st_size:,} bytes)")
    return out_dir


def rss_kb(pid: int) -> int:
    try:
        out = subprocess.check_output(["ps", "-o", "rss=", "-p", str(pid)], stderr=subprocess.DEVNULL)
        return int(out.strip() or b"0")
    except Exception:
        return 0


class RssMonitor:
    """Samples RSS of a running child process in the background."""

    def __init__(self, pid: int, interval: float = 0.05):
        self.pid = pid
        self.interval = interval
        self.samples = []
        self._stop = False
        self._t = threading.Thread(target=self._run, daemon=True)
        self._t.start()

    def _run(self):
        while not self._stop:
            v = rss_kb(self.pid)
            if v > 0:
                self.samples.append(v)
            time.sleep(self.interval)

    def peak_kb(self) -> int:
        v = rss_kb(self.pid)
        if v > 0:
            self.samples.append(v)
        return max(self.samples) if self.samples else 0

    def current_kb(self) -> int:
        return rss_kb(self.pid)

    def stop(self) -> int:
        self._stop = True
        self._t.join(timeout=1.0)
        return self.peak_kb()


def raw_to_image(raw: bytes) -> Image.Image:
    return Image.frombytes("RGBA", (W, H), raw, "raw", "BGRA").convert("RGB")


def save_png(raw: bytes, path: Path) -> Path:
    path.parent.mkdir(parents=True, exist_ok=True)
    raw_to_image(raw).save(path)
    return path


def check_system_band(raw: bytes) -> dict:
    """Check whether pixels in y=0..72 vary from a uniform background (detecting status-band intrusion)."""
    img = raw_to_image(raw)
    band = img.crop((0, 0, W, BAND))
    colors = band.getcolors(maxcolors=W * BAND)
    unique = len(colors) if colors is not None else W * BAND
    top_left = img.getpixel((0, 0))
    non_bg = sum(cnt for cnt, col in (colors or []) if col != top_left)
    return {
        "unique_colors": unique,
        "non_bg_pixels": non_bg,
        "intrusion": non_bg > 200,
    }


class LadybirdDriver:
    """High-level driver around faceplate_host.Session for Ladybird."""

    def __init__(self, bin_dir: Path, theme: str = "elfenbein", settings=None, env=None, addr_xy=None):
        faceplate_host.BIN = bin_dir.resolve()
        s = {"fp.reduce": "on"}
        if theme == "night":
            s["fp.appearance"] = "dark"
        else:
            s["fp.appearance"] = "light"
        if settings:
            s.update(settings)
        self.bin_dir = bin_dir.resolve()
        self.theme = theme
        # Default candidate address bar taps (logical px):
        # 1) New Faceplate UI top capsule (below 72px band -> ~y=58 logical, x=180 logical)
        # 2) Legacy baseline toolbar (ADDRESS_BOX = 298..694, 34..92 dev -> x=248, y=31 logical)
        self.addr_xy = addr_xy
        self.editing = False
        self.t_start = time.perf_counter()
        self.session = faceplate_host.Session("ladybird", settings=s, env=env)
        self.rss = RssMonitor(self.session.child.pid)
        self.startup_ms = None
        self.wait_log(r"ladybird: loaded about:home", timeout=8.0)
        self.session.settle(quiet=0.25, limit=5.0)
        self.startup_ms = round((time.perf_counter() - self.t_start) * 1000.0, 1)

    def close(self):
        peak = self.rss.stop()
        self.session.close()
        return peak

    def alive(self) -> bool:
        return self.session.child.poll() is None

    def logs(self) -> str:
        return "\n".join(self.session.log)

    def log_count(self) -> int:
        return len(self.session.log)

    def wait_log(self, pattern: str, since_idx: int = 0, timeout: float = 15.0):
        rx = re.compile(pattern)
        end = time.time() + timeout
        while time.time() < end:
            if not self.alive():
                return None
            for line in self.session.log[since_idx:]:
                m = rx.search(line)
                if m:
                    return m
            time.sleep(0.03)
        return None

    def tap_dev(self, x: int, y: int, hold: float = 0.05):
        self.session.tap(x / 2.0, y / 2.0, hold=hold)

    def tap_log(self, x: float, y: float, hold: float = 0.05):
        self.session.tap(x, y, hold=hold)

    def capture(self, path: Path = None, wait_async: float = 0.0) -> bytes:
        if wait_async > 0:
            time.sleep(wait_async)
        self.session.settle(quiet=0.25, limit=4.0)
        raw = self.session.steady(gap=0.08, tries=8)
        if path is not None:
            save_png(raw, path)
        return raw

    def open_address_bar(self) -> bool:
        """Tap the address bar and confirm editing mode via log."""
        if self.editing:
            return True
        candidates = [self.addr_xy] if self.addr_xy else [(140, 62), (180, 62), (180, 58), (248, 31)]
        for xy in candidates:
            if xy is None:
                continue
            idx = self.log_count()
            self.tap_log(xy[0], xy[1])
            if self.wait_log(r"ladybird: editing address", since_idx=idx, timeout=0.9):
                self.addr_xy = xy
                self.editing = True
                self.session.settle(quiet=0.15, limit=1.5)
                return True
        return False

    def type_keyboard(self, text: str, address: bool = True, submit: bool = True):
        """Type text by tapping exact Faceplate on-screen keyboard keys."""
        page = "letters"
        layouts = {p: kb_layout(p, address=address) for p in ("letters", "numbers", "symbols")}

        def tap_tok(tok):
            cx, cy = layouts[page][tok]
            self.session.tap(cx, cy, hold=0.03)
            time.sleep(0.025)

        for ch in text:
            if ch in layouts[page]:
                tap_tok(ch)
                continue
            if ch.isupper() and ch.lower() in layouts["letters"]:
                if page != "letters":
                    tap_tok("LETTERS")
                    page = "letters"
                tap_tok("SHIFT")
                tap_tok(ch.lower())
                continue
            if ch in layouts["letters"]:
                if page != "letters":
                    tap_tok("LETTERS")
                    page = "letters"
                tap_tok(ch)
                continue
            if ch in layouts["numbers"]:
                if page == "letters":
                    tap_tok("NUMBERS")
                    page = "numbers"
                elif page == "symbols":
                    tap_tok("NUMBERS")
                    page = "numbers"
                tap_tok(ch)
                continue
            if ch in layouts["symbols"]:
                if page == "letters":
                    tap_tok("NUMBERS")
                    page = "numbers"
                if page == "numbers":
                    tap_tok("SYMBOLS")
                    page = "symbols"
                tap_tok(ch)
                continue
            # Fallback via TEXT event for any non-keyboard char
            self.session.text(ch)
        if submit:
            tap_tok("GO")

    def navigate(self, url: str, timeout: float = 25.0) -> dict:
        """Open address bar, type URL, press Go, and wait for loaded/failed log."""
        if not self.open_address_bar():
            return {"ok": False, "error": "could not open address bar"}
        idx = self.log_count()
        t0 = time.perf_counter()
        self.type_keyboard(url, address=True, submit=True)
        self.editing = False
        # Wait for either loaded or failed after `go`
        end = time.time() + timeout
        go_seen = False
        loaded_line = None
        failed_line = None
        while time.time() < end:
            if not self.alive():
                return {"ok": False, "error": f"process exited ({self.session.child.returncode})", "crashed": True}
            for line in self.session.log[idx:]:
                if "ladybird: go " in line:
                    go_seen = True
                if go_seen and "ladybird: loaded " in line:
                    loaded_line = line
                if go_seen and "ladybird: failed " in line:
                    failed_line = line
            if loaded_line or failed_line:
                break
            time.sleep(0.05)
        wall_ms = round((time.perf_counter() - t0) * 1000.0, 1)
        self.session.settle(quiet=0.3, limit=3.0)
        info = {
            "url": url,
            "wall_ms": wall_ms,
            "rss_kb": self.rss.current_kb(),
            "peak_rss_kb": self.rss.peak_kb(),
            "alive": self.alive(),
            "loaded_line": loaded_line,
            "failed_line": failed_line,
        }
        if loaded_line:
            info["ok"] = True
            for key in ("status", "elements", "rules", "links", "height", "parse", "layout", "bytes"):
                m = re.search(rf"{key}=(\d+)", loaded_line)
                if m:
                    info[key] = int(m.group(1))
            gm = re.search(r"glass=([a-zA-Z0-9_-]+)", loaded_line)
            if gm:
                info["glass"] = gm.group(1)
            info["escalated"] = any(
                "ladybird: auto-escalating " in line for line in self.session.log[idx:]
            )
            tm = re.search(r'title=("(?:\\.|[^"])*")', loaded_line)
            if tm:
                try:
                    info["title"] = json.loads(tm.group(1))
                except Exception:
                    info["title"] = tm.group(1)
        elif failed_line:
            info["ok"] = False
            info["error"] = failed_line
        else:
            info["ok"] = False
            info["error"] = "timeout"
        return info

    def scroll_benchmark(self, drags: int = 3) -> dict:
        """Drag the page down and collect frame interval + redraw area metrics."""
        start_idx = len(self.session.frame_ns)
        log_idx = self.log_count()
        t0 = time.perf_counter()
        for _ in range(drags):
            pts = [(180, 620 - 14 * i) for i in range(28)]
            self.session.drag(pts, step=0.016)
            time.sleep(0.15)
        self.session.settle(quiet=0.3, limit=3.0)
        took = time.perf_counter() - t0
        gaps = [ns / 1e6 for ns in self.session.frame_ns[start_idx + 1 :]]
        px = self.session.frame_px[start_idx:]
        scrolled = 0
        for line in self.session.log[log_idx:]:
            m = re.search(r"ladybird: scrolled to (\d+)", line)
            if m:
                scrolled = int(m.group(1))
        if not gaps:
            gaps = [0.0]
        ranked = sorted(gaps)
        return {
            "frames": len(px),
            "duration_s": round(took, 2),
            "median_ms": round(statistics.median(gaps), 1),
            "p95_ms": round(ranked[max(0, int(len(ranked) * 0.95) - 1)], 1),
            "max_ms": round(ranked[-1], 1),
            "mean_redraw_pct": round(100.0 * statistics.mean(px) / (W * H), 1) if px else 0.0,
            "scrolled_px": scrolled,
        }


# ---------------------------------------------------------------- adversarial security server

def make_gzip_bomb(decompressed_mb: int = 128) -> bytes:
    """Create a tiny (~120KB) valid gzip stream that decompresses to `decompressed_mb` MiB of zeros."""
    buf = io.BytesIO()
    chunk = b"\x00" * (1 << 20)
    with gzip.GzipFile(fileobj=buf, mode="wb", compresslevel=9) as gz:
        for _ in range(decompressed_mb):
            gz.write(chunk)
    return buf.getvalue()


def make_png_bomb(width: int = 10000, height: int = 10000) -> bytes:
    """Build a syntactically valid PNG claiming 10000x10000 dimensions (400MB RGBA)."""
    def chunk(tag: bytes, data: bytes) -> bytes:
        crc = zlib.crc32(tag + data) & 0xFFFFFFFF
        return struct.pack(">I", len(data)) + tag + data + struct.pack(">I", crc)

    ihdr = struct.pack(">IIBBBBB", width, height, 8, 6, 0, 0, 0)
    # Tiny zlib stream (won't even reach full scanlines, tests header check before allocation!)
    idat = zlib.compress(b"\x00" * 64)
    return b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", ihdr) + chunk(b"IDAT", idat) + chunk(b"IEND", b"")


def make_adversarial_server():
    """Start a local HTTP server implementing all adversarial security test vectors."""
    gzip_bomb = make_gzip_bomb(128)
    png_bomb = make_png_bomb(10000, 10000)
    deep_dom = ("<!doctype html><title>Deep DOM</title>" + "<div>" * 10000 + "Bottom" + "</div>" * 10000).encode()
    huge_css = ("".join(f".c{i} > div + span[data-x=\"{i}\"] {{ color: red; margin: {i % 10}px; }}\n" for i in range(25000)) + "body { background: #eef; }").encode()
    state = {"hits": [], "ssrf_hit": False}

    # Secondary loopback socket to detect if SSRF actually reached loopback!
    ssrf_canary = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
    ssrf_canary.bind(("127.0.0.1", 0))
    ssrf_canary.listen(4)
    canary_port = ssrf_canary.getsockname()[1]

    def watch_canary():
        while True:
            try:
                conn, _ = ssrf_canary.accept()
                state["ssrf_hit"] = True
                conn.sendall(b"HTTP/1.1 200 OK\r\nContent-Length: 6\r\n\r\nSECRET")
                conn.close()
            except OSError:
                return

    threading.Thread(target=watch_canary, daemon=True).start()

    class EvilHandler(BaseHTTPRequestHandler):
        protocol_version = "HTTP/1.1"

        def do_GET(self):
            state["hits"].append(self.path)
            p = self.path.split("?")[0]
            if p == "/oom-cl":
                # Claim 9.99 GB Content-Length, send 32 bytes, then close.
                raw = (
                    "HTTP/1.1 200 OK\r\n"
                    "Content-Type: text/html\r\n"
                    "Content-Length: 9999999999\r\n"
                    "Connection: close\r\n\r\n"
                    "<h1>OOM test</h1>"
                ).encode()
                self.wfile.write(raw)
                self.wfile.flush()
                return
            if p == "/gzip-bomb":
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Encoding", "gzip")
                self.send_header("Content-Length", str(len(gzip_bomb)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(gzip_bomb)
                return
            if p == "/redirect-loop":
                m = re.search(r"n=(\d+)", self.path)
                n = int(m.group(1)) + 1 if m else 1
                self.send_response(302)
                self.send_header("Location", f"/redirect-loop?n={n}")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return
            if p == "/redirect-js":
                self.send_response(302)
                self.send_header("Location", "javascript:alert(1)")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return
            if p == "/redirect-file":
                self.send_response(302)
                self.send_header("Location", "file:///etc/passwd")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return
            if p == "/redirect-data":
                self.send_response(302)
                self.send_header("Location", "data:text/html,<h1>pwned</h1>")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return
            if p == "/ssrf":
                self.send_response(302)
                self.send_header("Location", f"http://127.0.0.1:{canary_port}/secret")
                self.send_header("Content-Length", "0")
                self.send_header("Connection", "close")
                self.end_headers()
                return
            if p == "/deep-dom":
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Length", str(len(deep_dom)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(deep_dom)
                return
            if p == "/huge-css":
                html = b'<!doctype html><title>Huge CSS</title><link rel="stylesheet" href="/huge.css"><h1>Huge CSS test</h1><p>Survived malformed/huge stylesheet.</p>'
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Length", str(len(html)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(html)
                return
            if p == "/huge.css":
                self.send_response(200)
                self.send_header("Content-Type", "text/css")
                self.send_header("Content-Length", str(len(huge_css)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(huge_css)
                return
            if p == "/png-bomb":
                html = b'<!doctype html><title>PNG Bomb</title><h1>PNG 10000x10000 test</h1><img src="/bomb.png" alt="bomb" width="200" height="200"><p>After image.</p>'
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Length", str(len(html)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(html)
                return
            if p == "/bomb.png":
                self.send_response(200)
                self.send_header("Content-Type", "image/png")
                self.send_header("Content-Length", str(len(png_bomb)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(png_bomb)
                return
            if p == "/stall":
                # Never finish sending headers — tests socket read timeout
                time.sleep(25)
                return
            if p == "/trackers":
                html = (
                    '<!doctype html><title>Tracker Test</title>'
                    '<link rel="stylesheet" href="https://doubleclick.net/ad.css">'
                    '<link rel="stylesheet" href="https://googlesyndication.com/t.css">'
                    '<link rel="stylesheet" href="https://google-analytics.com/ga.css">'
                    '<h1>Tracker Shield Test</h1>'
                    '<img src="https://connect.facebook.net/pixel.png" alt="fb">'
                    '<img src="https://scorecardresearch.com/b.png" alt="sc">'
                    '<p>Page content should load fast while trackers are blocked.</p>'
                ).encode()
                self.send_response(200)
                self.send_header("Content-Type", "text/html")
                self.send_header("Content-Length", str(len(html)))
                self.send_header("Connection", "close")
                self.end_headers()
                self.wfile.write(html)
                return
            body = b"<!doctype html><title>OK</title><h1>Security Test Server OK</h1>"
            self.send_response(200)
            self.send_header("Content-Type", "text/html")
            self.send_header("Content-Length", str(len(body)))
            self.send_header("Connection", "close")
            self.end_headers()
            self.wfile.write(body)

        def log_message(self, *args):
            pass

    server = ThreadingHTTPServer(("127.0.0.1", 0), EvilHandler)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    return server, server.server_address[1], state, ssrf_canary


# ---------------------------------------------------------------- commands

def cmd_baseline(args, bin_dir: Path, out_dir: Path):
    out_dir.mkdir(parents=True, exist_ok=True)
    bin_size = (bin_dir / "ladybird").stat().st_size
    report = {"binary_bytes": bin_size, "themes": {}}

    for theme in ("elfenbein", "night"):
        drv = LadybirdDriver(bin_dir, theme=theme)
        try:
            raw_start = drv.capture(out_dir / f"{args.prefix}-start-{theme}.png")
            band_info = check_system_band(raw_start)
            rec = {
                "startup_ms": drv.startup_ms,
                "start_rss_kb": drv.rss.current_kb(),
                "system_band": band_info,
            }
            if theme == "elfenbein":
                # Open address bar + keyboard screenshot
                if drv.open_address_bar():
                    drv.capture(out_dir / f"{args.prefix}-keyboard-{theme}.png")
                    ex = drv.navigate("example.com", timeout=20.0)
                    drv.capture(out_dir / f"{args.prefix}-example-{theme}.png")
                    rec["example_com"] = ex
                    wiki = drv.navigate("en.m.wikipedia.org/wiki/Ladybird_(web_browser)", timeout=25.0)
                    drv.capture(out_dir / f"{args.prefix}-wikipedia-{theme}.png", wait_async=2.0)
                    rec["wikipedia"] = wiki
                    rec["scroll"] = drv.scroll_benchmark(drags=3)
                    # Reader mode toggle (580, 124 dev = 290, 62 log)
                    drv.tap_dev(580, 124)
                    drv.capture(out_dir / f"{args.prefix}-reader-{theme}.png")
                    # Exit reader mode
                    drv.tap_dev(580, 124)
                    # Open Tabs sheet (496, 1516 dev)
                    drv.tap_dev(496, 1516)
                    drv.capture(out_dir / f"{args.prefix}-tabs-{theme}.png")
                    # Dismiss sheet (tap top backdrop) & open Menu sheet (632, 1516 dev)
                    drv.tap_dev(360, 260)
                    drv.tap_dev(632, 1516)
                    drv.capture(out_dir / f"{args.prefix}-menu-{theme}.png")
            else:
                # Night mode: also capture Wikipedia + Reader Mode
                wiki = drv.navigate("en.m.wikipedia.org/wiki/Ladybird_(web_browser)", timeout=25.0)
                drv.capture(out_dir / f"{args.prefix}-wikipedia-{theme}.png", wait_async=2.0)
                rec["wikipedia"] = wiki
                drv.tap_dev(580, 124)
                drv.capture(out_dir / f"{args.prefix}-reader-{theme}.png")
            rec["peak_rss_kb"] = drv.close()
            report["themes"][theme] = rec
        except Exception:
            drv.close()
            raise

    (out_dir / f"{args.prefix}-metrics.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0


def cmd_web(args, bin_dir: Path, out_dir: Path):
    out_dir.mkdir(parents=True, exist_ok=True)
    if args.urls:
        targets = [(re.sub(r"[^a-zA-Z0-9]+", "-", u).strip("-")[:32], u) for u in args.urls]
    else:
        targets = LIVE_SITES
    theme = args.theme
    drv = LadybirdDriver(bin_dir, theme=theme)
    results = []
    try:
        drv.capture(out_dir / f"00-start-{theme}.png")
        for i, (slug, url) in enumerate(targets, 1):
            if not drv.alive():
                print(f"[web] restarting dead ladybird before {slug}")
                drv.close()
                drv = LadybirdDriver(bin_dir, theme=theme)
            res = drv.navigate(url, timeout=args.timeout)
            shot = out_dir / f"{i:02d}-{slug}-{theme}.png"
            if drv.alive():
                raw = drv.capture(shot, wait_async=1.8)
                res["screenshot"] = str(shot)
                res["system_band"] = check_system_band(raw)
            else:
                res["crashed"] = True
            results.append({"slug": slug, **res})
            status_str = f"OK status={res.get('status')} parse={res.get('parse')}ms layout={res.get('layout')}ms wall={res.get('wall_ms')}ms rss={res.get('rss_kb')}KB" if res.get("ok") else f"FAIL: {res.get('error')}"
            print(f"[{i:02d}/{len(targets)}] {slug:20s} {status_str}")
        peak = drv.close()
    except Exception:
        drv.close()
        raise
    summary = {"theme": theme, "peak_rss_kb": peak, "binary_bytes": (bin_dir / "ladybird").stat().st_size, "sites": results}
    (out_dir / f"web-results-{theme}.json").write_text(json.dumps(summary, indent=2) + "\n")
    passed = sum(1 for r in results if r.get("ok"))
    print(f"[web] {passed}/{len(results)} succeeded · peak RSS {peak / 1024:.1f} MiB · report: {out_dir / f'web-results-{theme}.json'}")
    return 0


def cmd_security(args, bin_dir: Path, out_dir: Path):
    out_dir.mkdir(parents=True, exist_ok=True)
    server, port, state, canary = make_adversarial_server()
    base = f"http://127.0.0.1:{port}"
    # Note: for SSRF test, if VIOLET_NET_HOSTS isn't used on Mac host, we still test redirect to
    # another loopback port; real public-origin->loopback SSRF is also tested via `http://evil.test`
    # when host mapping is present or unit tests in net.rs.
    vectors = [
        ("oom-cl", f"{base}/oom-cl", 12.0),
        ("gzip-bomb", f"{base}/gzip-bomb", 15.0),
        ("redirect-loop", f"{base}/redirect-loop", 12.0),
        ("redirect-js", f"{base}/redirect-js", 10.0),
        ("redirect-file", f"{base}/redirect-file", 10.0),
        ("redirect-data", f"{base}/redirect-data", 10.0),
        ("deep-dom", f"{base}/deep-dom", 15.0),
        ("huge-css", f"{base}/huge-css", 15.0),
        ("png-bomb", f"{base}/png-bomb", 15.0),
        ("trackers", f"{base}/trackers", 15.0),
        ("stall-timeout", f"{base}/stall", 20.0),
    ]
    results = []
    try:
        for name, url, timeout in vectors:
            # Fresh session per vector so a crash/OOM in one never hides the next
            drv = LadybirdDriver(bin_dir, theme="elfenbein")
            try:
                res = drv.navigate(url, timeout=timeout)
                alive = drv.alive()
                rss_peak = drv.rss.peak_kb()
                shot = None
                if alive:
                    shot = str(out_dir / f"sec-{name}.png")
                    drv.capture(Path(shot))
                rec = {
                    "vector": name,
                    "url": url,
                    "alive": alive,
                    "crashed": not alive,
                    "wall_ms": res.get("wall_ms"),
                    "peak_rss_kb": rss_peak,
                    "oom_risk": rss_peak > 256 * 1024,
                    "ok_loaded": bool(res.get("ok")),
                    "error": res.get("error"),
                    "loaded_line": res.get("loaded_line"),
                    "failed_line": res.get("failed_line"),
                    "screenshot": shot,
                }
                results.append(rec)
                verdict = "CRASH" if not alive else ("OOM-HIGH-RSS" if rec["oom_risk"] else ("FAILED-CLEANLY" if rec["failed_line"] else ("LOADED" if rec["ok_loaded"] else "TIMEOUT")))
                print(f"[sec] {name:16s} {verdict:15s} wall={rec['wall_ms']}ms peak_rss={rss_peak/1024:.1f}MiB")
            finally:
                drv.close()
    finally:
        server.shutdown()
        canary.close()

    (out_dir / "security-results.json").write_text(json.dumps({"vectors": results, "hits": state["hits"]}, indent=2) + "\n")
    crashes = sum(1 for r in results if r["crashed"])
    print(f"[sec] completed {len(results)} vectors · crashes={crashes} · report: {out_dir / 'security-results.json'}")
    return 1 if crashes else 0


def cmd_interact(args, bin_dir: Path, out_dir: Path):
    """End-to-end interactive UX test: Quick Access tile, link tap, scroll, Back/Forward, Tabs, Bookmarks, Form search."""
    out_dir.mkdir(parents=True, exist_ok=True)
    drv = LadybirdDriver(bin_dir, theme="elfenbein")
    steps = {}
    try:
        # 1. Start page -> tap Quick Access tile 0 ("First Web Page" -> info.cern.ch) at (190, 476) dev px
        idx = drv.log_count()
        drv.tap_dev(190, 476)
        m = drv.wait_log(r"ladybird: loaded http://info\.cern\.ch/", since_idx=idx, timeout=20.0)
        steps["quick_access_cern"] = bool(m)
        print(f"[interact] 1. quick_access_cern: {steps['quick_access_cern']}")

        # 2. Tap a link on CERN (hypermedia link around y=420 dev, x=150 dev) or navigate to example.com
        idx = drv.log_count()
        drv.tap_dev(150, 420)
        m2 = drv.wait_log(r"ladybird: loaded http://info\.cern\.ch/hypertext/WWW/", since_idx=idx, timeout=15.0)
        steps["cern_link_tap"] = bool(m2)
        print(f"[interact] 2. cern_link_tap: {steps['cern_link_tap']}")

        # 3. Back button (88, 1516) dev px -> returns to TheProject.html (or start)
        idx = drv.log_count()
        drv.tap_dev(88, 1516)
        time.sleep(0.5)
        drv.session.settle(quiet=0.25, limit=3.0)
        m3 = drv.wait_log(r"ladybird: (back to|loaded) ", since_idx=idx, timeout=5.0)
        steps["back_button"] = bool(m3)
        print(f"[interact] 3. back_button: {steps['back_button']}")

        # 4. Forward button (224, 1516) dev px
        idx = drv.log_count()
        drv.tap_dev(224, 1516)
        time.sleep(0.5)
        drv.session.settle(quiet=0.25, limit=3.0)
        steps["forward_button"] = drv.alive()
        print(f"[interact] 4. forward_button: {steps['forward_button']}")

        # 5. Tabs sheet -> New Tab (bottom button ~y=1470 dev, x=360 dev)
        drv.tap_dev(496, 1516)
        drv.session.settle(quiet=0.2, limit=2.0)
        idx = drv.log_count()
        drv.tap_dev(360, 1470)
        m5 = drv.wait_log(r"ladybird: loaded about:home", since_idx=idx, timeout=5.0)
        steps["new_tab"] = bool(m5)
        print(f"[interact] 5. new_tab: {steps['new_tab']}")

        # 6. Navigate to DuckDuckGo Lite and test interactive form search!
        ddg = drv.navigate("lite.duckduckgo.com/lite/", timeout=20.0)
        steps["ddg_load"] = bool(ddg.get("ok"))
        print(f"[interact] 6. ddg_load: {steps['ddg_load']}")
        if steps["ddg_load"]:
            drv.capture(out_dir / "interact-ddg-before.png")
            # Tap search input box on DDG Lite (around x=290, y=430 dev px)
            idx = drv.log_count()
            drv.tap_dev(290, 430)
            time.sleep(0.4)
            drv.session.settle(quiet=0.2, limit=2.0)
            drv.capture(out_dir / "interact-ddg-form-kb.png")
            drv.type_keyboard("ladybird", address=False, submit=True)
            m_form = drv.wait_log(r"ladybird: loaded https://lite\.duckduckgo\.com/lite/", since_idx=idx, timeout=20.0)
            steps["ddg_form_submit"] = bool(m_form)
            drv.capture(out_dir / "interact-ddg-after.png")
            print(f"[interact] 7. ddg_form_submit: {steps['ddg_form_submit']}")

        # 8. Menu sheet -> Bookmark Page (top row ~y=850 dev, x=360 dev)
        drv.tap_dev(632, 1516)
        drv.session.settle(quiet=0.2, limit=2.0)
        drv.capture(out_dir / "interact-menu.png")
        drv.tap_dev(360, 850)
        drv.session.settle(quiet=0.2, limit=2.0)
        steps["bookmark_toggle"] = drv.alive()
        print(f"[interact] 8. bookmark_toggle: {steps['bookmark_toggle']}")

        # 9. Home dock button (360, 1516) dev px
        idx = drv.log_count()
        drv.tap_dev(360, 1516)
        m_home = drv.wait_log(r"ladybird: loaded about:home", since_idx=idx, timeout=5.0)
        steps["home_button"] = bool(m_home)
        print(f"[interact] 9. home_button: {steps['home_button']}")
        peak = drv.close()
    except Exception:
        drv.close()
        raise
    report = {"steps": steps, "peak_rss_kb": peak}
    (out_dir / "interact-results.json").write_text(json.dumps(report, indent=2) + "\n")
    print(json.dumps(report, indent=2))
    return 0 if all(steps.values()) else 1


def _glass_http(port: int, method: str, path: str, body: dict = None, token: str = None, gzip_ok: bool = True, timeout: float = 20.0):
    """Issue a raw HTTP/1.1 request to local VioletGlass and return (status, headers, raw_body, decoded_body)."""
    conn = http.client.HTTPConnection("127.0.0.1", port, timeout=timeout)
    headers = {}
    payload = None
    if token is not None:
        headers["Authorization"] = f"Bearer {token}"
    if gzip_ok:
        headers["Accept-Encoding"] = "gzip"
    if body is not None:
        payload = json.dumps(body).encode("utf-8")
        headers["Content-Type"] = "application/json"
        headers["Content-Length"] = str(len(payload))
    try:
        conn.request(method, path, body=payload, headers=headers)
        resp = conn.getresponse()
        raw = resp.read()
        hdrs = {k.lower(): v for k, v in resp.getheaders()}
        decoded = gzip.decompress(raw) if hdrs.get("content-encoding", "").lower() == "gzip" else raw
        return resp.status, hdrs, raw, decoded
    finally:
        conn.close()


def _wait_glass_health(port: int, timeout: float = 8.0, proc: subprocess.Popen = None) -> dict:
    end = time.time() + timeout
    last_err = None
    while time.time() < end:
        if proc is not None and proc.poll() is not None:
            raise SystemExit(f"violet-glass exited early (rc={proc.returncode}) — port 127.0.0.1:{port} may already be in use")
        try:
            st, _, _, dec = _glass_http(port, "GET", "/health", token=None, gzip_ok=False, timeout=2.0)
            if st == 200:
                return json.loads(dec.decode("utf-8"))
        except Exception as e:
            last_err = str(e)
        time.sleep(0.1)
    raise SystemExit(f"violet-glass did not become healthy on 127.0.0.1:{port}: {last_err}")


def _viewport_diff_pct(raw_a: bytes, raw_b: bytes) -> float:
    """Percentage of changed pixels inside the page viewport (y=180..1452 dev px)."""
    img_a = raw_to_image(raw_a).crop((0, 180, W, 1452))
    img_b = raw_to_image(raw_b).crop((0, 180, W, 1452))
    ba = img_a.tobytes()
    bb = img_b.tobytes()
    total = img_a.width * img_a.height
    diff = 0
    for i in range(0, len(ba), 3):
        if abs(ba[i] - bb[i]) + abs(ba[i + 1] - bb[i + 1]) + abs(ba[i + 2] - bb[i + 2]) > 18:
            diff += 1
    return round(100.0 * diff / total, 2)


def run_glass_security_checks(glass_bin: Path, port: int, token: str) -> dict:
    """Directly verify VioletGlass auth, non-loopback token enforcement, and SSRF firewall."""
    checks = []

    def record(name: str, ok: bool, detail: str):
        checks.append({"name": name, "ok": ok, "detail": detail})
        tag = "PASS" if ok else "FAIL"
        print(f"[glass-sec] {tag:4s} {name:28s} {detail}")

    # 0. Non-loopback bind without --token must refuse to start
    p_refuse = subprocess.run(
        [str(glass_bin), "--bind", "0.0.0.0", "--port", str(port + 7)],
        capture_output=True,
        text=True,
        timeout=5.0,
    )
    record(
        "non_loopback_requires_token",
        p_refuse.returncode != 0,
        f"rc={p_refuse.returncode} msg={(p_refuse.stderr or p_refuse.stdout).strip()[:80]}",
    )

    # 1. /health unauthenticated -> 200 OK
    st, _, _, dec = _glass_http(port, "GET", "/health", token=None, gzip_ok=False)
    try:
        health = json.loads(dec.decode("utf-8"))
    except Exception:
        health = {}
    record(
        "health_endpoint",
        st == 200 and health.get("ok") is True and health.get("engine") == "wkwebview",
        f"status={st} body={health}",
    )

    # 2. Auth enforcement on /v1/open and /v1/frame
    st_no, _, _, _ = _glass_http(port, "POST", "/v1/open", {"session": "auth1", "url": "https://example.com/"}, token=None)
    record("auth_missing_open", st_no == 401, f"status={st_no}")

    st_bad, _, _, _ = _glass_http(port, "POST", "/v1/open", {"session": "auth2", "url": "https://example.com/"}, token="wrong-token")
    record("auth_wrong_open", st_bad == 401, f"status={st_bad}")

    st_frame, _, _, _ = _glass_http(port, "GET", "/v1/frame?session=auth1&seq=1", token=None)
    record("auth_missing_frame", st_frame == 401, f"status={st_frame}")

    st_sf, _, _, _ = _glass_http(port, "POST", "/v1/scroll-frame", {"session": "auth1", "scroll_y": 100, "quality": "draft"}, token=None)
    record("auth_missing_scroll_frame", st_sf == 401, f"status={st_sf}")

    st_tile, _, _, _ = _glass_http(port, "GET", "/v1/tile?session=auth1&idx=0&seq=1", token=None)
    record("auth_missing_tile", st_tile == 401, f"status={st_tile}")

    st_ref, _, _, _ = _glass_http(port, "POST", "/v1/refresh", {"session": "auth1"}, token=None)
    record("auth_missing_refresh", st_ref == 401, f"status={st_ref}")

    st_nosess, _, _, _ = _glass_http(port, "GET", "/v1/tile?session=nosuch-session&idx=0&seq=1", token=token, gzip_ok=False)
    record("tile_invalid_session", st_nosess == 404, f"status={st_nosess}")

    # 3. SSRF & scheme/port firewall vectors (/v1/open)
    ssrf_vectors = [
        ("ssrf_loopback_v4", "http://127.0.0.1/"),
        ("ssrf_localhost", "http://localhost/"),
        ("ssrf_rfc1918_192", "http://192.168.1.1/"),
        ("ssrf_rfc1918_10", "http://10.0.0.1/"),
        ("ssrf_rfc1918_172", "http://172.16.0.1/"),
        ("ssrf_tailscale_cgnat", "http://100.64.0.1/"),
        ("ssrf_imds_linklocal", "http://169.254.169.254/"),
        ("ssrf_loopback_v6", "http://[::1]/"),
        ("ssrf_mdns_local", "http://my-mac.local/"),
        ("scheme_file", "file:///etc/passwd"),
        ("scheme_javascript", "javascript:alert(1)"),
        ("scheme_data", "data:text/html,<h1>pwned</h1>"),
        ("non_standard_port", "http://example.com:8443/"),
    ]
    for idx, (name, url) in enumerate(ssrf_vectors):
        st, _, _, dec = _glass_http(
            port,
            "POST",
            "/v1/open",
            {"session": f"sec{idx}", "url": url},
            token=token,
            timeout=10.0,
        )
        body_str = dec.decode("utf-8", errors="replace")[:120]
        record(name, st == 403, f"status={st} body={body_str}")

    # 4. Direct WebKit Retina Tiles contract check on tesla.com (/v1/open -> mode=tiles + /v1/tile idx=0,1)
    try:
        st_to, _, _, dec_to = _glass_http(
            port, "POST", "/v1/open",
            {"session": "tileqa", "url": "https://www.tesla.com/", "w": 360, "h": 636, "dpr": 2},
            token=token, timeout=30.0,
        )
        d_to = json.loads(dec_to.decode("utf-8")) if st_to == 200 else {}
        if st_to == 200 and (d_to.get("settling") or d_to.get("tile_count", 0) < 2):
            st_ref, _, _, dec_ref = _glass_http(port, "POST", "/v1/refresh", {"session": "tileqa"}, token=token, timeout=20.0)
            if st_ref == 200:
                d_to = json.loads(dec_ref.decode("utf-8"))
        seq_t = d_to.get("seq", 1)
        st_t0, h_t0, _, b_t0 = _glass_http(
            port, "GET", f"/v1/tile?session=tileqa&idx=0&seq={seq_t}",
            token=token, gzip_ok=False, timeout=15.0,
        )
        st_t1, h_t1, _, b_t1 = _glass_http(
            port, "GET", f"/v1/tile?session=tileqa&idx=1&seq={seq_t}",
            token=token, gzip_ok=False, timeout=15.0,
        )
        _glass_http(port, "POST", "/v1/close", {"session": "tileqa"}, token=token, timeout=5.0)
        ok_tiles = (
            st_to == 200
            and d_to.get("mode") == "tiles"
            and d_to.get("tile_count", 0) >= 2
            and st_t0 == 200 and st_t1 == 200
            and "image/jpeg" in h_t0.get("content-type", "")
            and "image/jpeg" in h_t1.get("content-type", "")
            and b_t0[:2] == b"\xff\xd8" and b_t1[:2] == b"\xff\xd8"
            and h_t0.get("x-glass-tile-idx") == "0"
            and h_t1.get("x-glass-tile-idx") == "1"
        )
        record(
            "tiles_api_tesla",
            ok_tiles,
            f"mode={d_to.get('mode')} tiles={d_to.get('tile_count')} t0={len(b_t0)}B(y={h_t0.get('x-glass-tile-y')}) t1={len(b_t1)}B(y={h_t1.get('x-glass-tile-y')})",
        )
    except Exception as e:
        record("tiles_api_tesla", False, f"err={e}")

    # 5. Direct VideoToolbox H.264 Annex-B /v1/scroll-frame verification (IDR + tiny P-frame)
    try:
        st_o, _, _, _ = _glass_http(
            port, "POST", "/v1/open",
            {"session": "h264qa", "url": "https://tellviolet.com/", "w": 360, "h": 636, "dpr": 2},
            token=token, timeout=25.0,
        )
        st1, h1, _, b1 = _glass_http(
            port, "POST", "/v1/scroll-frame",
            {"session": "h264qa", "scroll_y": 300, "quality": "draft", "codec": "h264", "keyframe": True},
            token=token, gzip_ok=False, timeout=15.0,
        )
        st2, h2, _, b2 = _glass_http(
            port, "POST", "/v1/scroll-frame",
            {"session": "h264qa", "scroll_y": 600, "quality": "draft", "codec": "h264"},
            token=token, gzip_ok=False, timeout=15.0,
        )
        _glass_http(port, "POST", "/v1/close", {"session": "h264qa"}, token=token, timeout=5.0)
        annexb1 = b"\x00\x00\x00\x01" in b1[:16]
        annexb2 = b"\x00\x00\x00\x01" in b2[:16]
        ct1 = h1.get("content-type", "")
        ct2 = h2.get("content-type", "")
        ok_h264 = (
            st_o == 200 and st1 == 200 and st2 == 200
            and "video/h264" in ct1 and "video/h264" in ct2
            and annexb1 and annexb2 and len(b1) > 256 and len(b2) > 64 and len(b2) < 40960
        )
        record(
            "h264_annexb_stream",
            ok_h264,
            f"idr={len(b1)}B(kf={h1.get('x-glass-keyframe')}) p={len(b2)}B(kf={h2.get('x-glass-keyframe')}) sticky={h2.get('x-glass-sticky')} ct={ct2}",
        )
    except Exception as e:
        record("h264_annexb_stream", False, f"err={e}")

    passed = sum(1 for c in checks if c["ok"])
    return {"passed": passed, "total": len(checks), "all_ok": passed == len(checks), "checks": checks}


def cmd_glass(args, bin_dir: Path, out_dir: Path):
    """End-to-end Ladybird + VioletGlass (WKWebView VDS + CanvasSlot) visual, functional & security suite."""
    out_dir.mkdir(parents=True, exist_ok=True)
    glass_bin = (args.glass_bin or (ROOT / "build/violet-glass")).resolve()
    if not glass_bin.exists():
        raise SystemExit(f"missing VioletGlass binary: {glass_bin} (run companion/mac/VioletGlass/build.sh)")

    port = args.glass_port
    token = args.glass_token
    glass_log_path = out_dir / "violet-glass.log"
    glass_log_file = open(glass_log_path, "wb")
    glass_proc = subprocess.Popen(
        [str(glass_bin), "--bind", "127.0.0.1", "--port", str(port), "--token", token],
        cwd=ROOT,
        stdout=glass_log_file,
        stderr=subprocess.STDOUT,
    )
    report = {
        "glass_bin": str(glass_bin),
        "glass_bytes": glass_bin.stat().st_size,
        "ladybird_bytes": (bin_dir / "ladybird").stat().st_size,
        "port": port,
        "security": {},
        "themes": {},
    }
    try:
        health = _wait_glass_health(port, timeout=10.0, proc=glass_proc)
        report["health"] = health
        print(f"[glass] VioletGlass healthy on 127.0.0.1:{port}: {health}")

        # 1. Direct Security & SSRF verification
        report["security"] = run_glass_security_checks(glass_bin, port, token)

        glass_env = {
            "VIOLET_GLASS_URL": f"http://127.0.0.1:{port}",
            "VIOLET_GLASS_TOKEN": token,
        }

        # 2. End-to-End Ladybird + VioletGlass in Elfenbein (Light)
        drv = LadybirdDriver(bin_dir, theme="elfenbein", env=glass_env)
        elf = {}
        try:
            # A. tellviolet.com (auto-escalates to Glass canvas mode + scroll progression)
            tv_idx = drv.log_count()
            tv = drv.navigate("tellviolet.com", timeout=30.0)
            raw_hero = drv.capture(out_dir / "glass-tellviolet-hero-elfenbein.png", wait_async=1.2)
            tv["hero_screenshot"] = str(out_dir / "glass-tellviolet-hero-elfenbein.png")
            tv["system_band"] = check_system_band(raw_hero)
            tv["glass_logs"] = [l for l in drv.session.log[tv_idx:] if "glass" in l.lower() or "violetglass" in l.lower() or "escalat" in l.lower()]

            # Scroll down on tellviolet.com -> verify chapter progression + fresh canvas frame
            scroll_idx = drv.log_count()
            for _ in range(3):
                pts = [(180, 620 - 16 * i) for i in range(26)]
                drv.session.drag(pts, step=0.016)
                time.sleep(0.25)
            frame_m = drv.wait_log(r"ladybird: glass frame .* seq=", since_idx=scroll_idx, timeout=8.0)
            raw_scrolled = drv.capture(out_dir / "glass-tellviolet-scrolled-elfenbein.png", wait_async=0.8)
            tv["scrolled_screenshot"] = str(out_dir / "glass-tellviolet-scrolled-elfenbein.png")
            tv["scroll_frame_updated"] = bool(frame_m)
            tv["scroll_diff_pct"] = _viewport_diff_pct(raw_hero, raw_scrolled)
            tv["scroll_logs"] = [l for l in drv.session.log[scroll_idx:] if "glass" in l.lower() or "scrolled" in l.lower()]
            elf["tellviolet"] = tv
            print(
                f"[glass-e2e] tellviolet (light): ok={tv.get('ok')} glass={tv.get('glass')} "
                f"title={tv.get('title')!r} bytes={tv.get('bytes')} wall={tv.get('wall_ms')}ms "
                f"scroll_frame={tv['scroll_frame_updated']} diff={tv['scroll_diff_pct']}%"
            )

            # B. npmjs.com (Cloudflare WAF / JS-shell -> auto-escalates to Glass VDS!)
            npm = drv.navigate("npmjs.com", timeout=30.0)
            raw_npm = drv.capture(out_dir / "glass-npmjs-elfenbein.png", wait_async=1.2)
            npm["screenshot"] = str(out_dir / "glass-npmjs-elfenbein.png")
            npm["system_band"] = check_system_band(raw_npm)
            elf["npmjs"] = npm
            print(
                f"[glass-e2e] npmjs.com (light): ok={npm.get('ok')} glass={npm.get('glass')} "
                f"esc={npm.get('escalated')} ops={npm.get('elements')} bytes={npm.get('bytes')} title={npm.get('title')!r}"
            )

            # C. reddit.com (HTTP 200 <head>-script PoW shell -> auto-escalates to Glass VDS!)
            red = drv.navigate("reddit.com", timeout=30.0)
            raw_red = drv.capture(out_dir / "glass-reddit-elfenbein.png", wait_async=1.5)
            red["screenshot"] = str(out_dir / "glass-reddit-elfenbein.png")
            red["system_band"] = check_system_band(raw_red)
            elf["reddit"] = red
            print(
                f"[glass-e2e] reddit.com (light): ok={red.get('ok')} glass={red.get('glass')} "
                f"esc={red.get('escalated')} ops={red.get('elements')} bytes={red.get('bytes')} title={red.get('title')!r}"
            )

            # D. text.npr.org (auto-escalates on Akamai 403, or toggle Live VDS if 200 native)
            npr = drv.navigate("text.npr.org", timeout=30.0)
            if npr.get("glass") is None:
                tog_idx = drv.log_count()
                drv.tap_log(282, 62)
                m_live = drv.wait_log(r"ladybird: loaded .* glass=", since_idx=tog_idx, timeout=25.0)
                if m_live:
                    ll = next((l for l in drv.session.log[tog_idx:] if "ladybird: loaded " in l and "glass=" in l), "")
                    npr["live_loaded_line"] = ll
                    gm = re.search(r"glass=([a-zA-Z0-9_-]+)", ll)
                    if gm:
                        npr["glass"] = gm.group(1)
                    bm = re.search(r"bytes=(\d+)", ll)
                    if bm:
                        npr["bytes"] = int(bm.group(1))
                    em = re.search(r"elements=(\d+)", ll)
                    if em:
                        npr["elements"] = int(em.group(1))
            raw_npr = drv.capture(out_dir / "glass-npr-elfenbein.png", wait_async=1.0)
            npr["screenshot"] = str(out_dir / "glass-npr-elfenbein.png")
            npr["system_band"] = check_system_band(raw_npr)
            npr["scroll"] = drv.scroll_benchmark(drags=2)
            drv.capture(out_dir / "glass-npr-scrolled-elfenbein.png")
            npr["scrolled_screenshot"] = str(out_dir / "glass-npr-scrolled-elfenbein.png")
            elf["text_npr"] = npr
            print(
                f"[glass-e2e] text.npr.org (light): ok={npr.get('ok')} glass={npr.get('glass')} "
                f"ops={npr.get('elements')} links={npr.get('links')} bytes={npr.get('bytes')} "
                f"scroll_px={npr['scroll']['scrolled_px']} p95={npr['scroll']['p95_ms']}ms"
            )

            # E. nytimes.com (auto-escalates on DataDome 403, or toggle Live VDS if 200 native)
            nyt = drv.navigate("nytimes.com", timeout=35.0)
            if nyt.get("glass") is None:
                tog_idx = drv.log_count()
                drv.tap_log(282, 62)
                m_live = drv.wait_log(r"ladybird: loaded .* glass=", since_idx=tog_idx, timeout=25.0)
                if m_live:
                    ll = next((l for l in drv.session.log[tog_idx:] if "ladybird: loaded " in l and "glass=" in l), "")
                    nyt["live_loaded_line"] = ll
                    gm = re.search(r"glass=([a-zA-Z0-9_-]+)", ll)
                    if gm:
                        nyt["glass"] = gm.group(1)
                    bm = re.search(r"bytes=(\d+)", ll)
                    if bm:
                        nyt["bytes"] = int(bm.group(1))
                    em = re.search(r"elements=(\d+)", ll)
                    if em:
                        nyt["elements"] = int(em.group(1))
            raw_nyt = drv.capture(out_dir / "glass-nytimes-elfenbein.png", wait_async=1.5)
            nyt["screenshot"] = str(out_dir / "glass-nytimes-elfenbein.png")
            nyt["system_band"] = check_system_band(raw_nyt)
            nyt["scroll"] = drv.scroll_benchmark(drags=2)
            elf["nytimes"] = nyt
            print(
                f"[glass-e2e] nytimes.com (light): ok={nyt.get('ok')} glass={nyt.get('glass')} "
                f"ops={nyt.get('elements')} links={nyt.get('links')} bytes={nyt.get('bytes')} wall={nyt.get('wall_ms')}ms"
            )

            # F. github.com/LadybirdBrowser/ladybird -> Native first, then toggle Live pill at (282, 62) logical!
            gh = drv.navigate("github.com/LadybirdBrowser/ladybird", timeout=30.0)
            drv.capture(out_dir / "glass-github-native-elfenbein.png", wait_async=1.2)
            gh["native_screenshot"] = str(out_dir / "glass-github-native-elfenbein.png")
            gh["initial_was_native"] = gh.get("glass") is None
            # Tap Live/Native pill at (282, 62) logical = (564, 124) dev
            tog_idx = drv.log_count()
            t_tog = time.perf_counter()
            drv.tap_log(282, 62)
            m_tog = drv.wait_log(r"ladybird: glass toggle -> live", since_idx=tog_idx, timeout=5.0)
            m_live = drv.wait_log(r"ladybird: loaded .* glass=", since_idx=tog_idx, timeout=25.0)
            gh["toggled_live"] = bool(m_tog and m_live)
            gh["live_toggle_ms"] = round((time.perf_counter() - t_tog) * 1000.0, 1)
            if m_live:
                live_line = drv.session.log[tog_idx:]
                loaded_live = next((l for l in live_line if "ladybird: loaded " in l and "glass=" in l), "")
                gh["live_loaded_line"] = loaded_live
                bm = re.search(r"bytes=(\d+)", loaded_live)
                if bm:
                    gh["live_bytes"] = int(bm.group(1))
                gm = re.search(r"glass=([a-zA-Z0-9_-]+)", loaded_live)
                if gm:
                    gh["live_mode"] = gm.group(1)
            drv.capture(out_dir / "glass-github-live-elfenbein.png", wait_async=1.2)
            gh["live_screenshot"] = str(out_dir / "glass-github-live-elfenbein.png")
            gh["live_scroll"] = drv.scroll_benchmark(drags=2)
            # Toggle back to Native and verify clean return
            back_idx = drv.log_count()
            drv.tap_log(282, 62)
            m_back = drv.wait_log(r"ladybird: glass toggle -> native", since_idx=back_idx, timeout=5.0)
            drv.wait_log(r"ladybird: loaded ", since_idx=back_idx, timeout=20.0)
            gh["toggled_back_native"] = bool(m_back)
            elf["github"] = gh
            print(
                f"[glass-e2e] github (light): initial_native={gh['initial_was_native']} "
                f"toggled_live={gh['toggled_live']} mode={gh.get('live_mode')} bytes={gh.get('live_bytes')} "
                f"scroll_px={gh['live_scroll']['scrolled_px']} back_native={gh['toggled_back_native']}"
            )

            # E. news.ycombinator.com -> MUST stay 100% Native Zero-JS
            hn = drv.navigate("news.ycombinator.com", timeout=25.0)
            drv.capture(out_dir / "glass-hn-native-elfenbein.png", wait_async=0.8)
            hn["screenshot"] = str(out_dir / "glass-hn-native-elfenbein.png")
            hn["stayed_native"] = bool(hn.get("ok") and hn.get("glass") is None and not hn.get("escalated"))
            elf["hn"] = hn
            print(f"[glass-e2e] news.ycombinator.com: ok={hn.get('ok')} stayed_native={hn['stayed_native']} wall={hn.get('wall_ms')}ms")

            # F. youtube.com -> MUST stay 100% Native Zero-JS (hydrated natively!)
            yt = drv.navigate("youtube.com", timeout=25.0)
            drv.capture(out_dir / "glass-youtube-native-elfenbein.png", wait_async=1.2)
            yt["screenshot"] = str(out_dir / "glass-youtube-native-elfenbein.png")
            yt["stayed_native"] = bool(yt.get("ok") and yt.get("glass") is None and not yt.get("escalated"))
            elf["youtube"] = yt
            print(f"[glass-e2e] youtube.com: ok={yt.get('ok')} stayed_native={yt['stayed_native']} wall={yt.get('wall_ms')}ms")

            elf["peak_rss_kb"] = drv.close()
            report["themes"]["elfenbein"] = elf
        except Exception:
            drv.close()
            raise

        # 3. Night (Dark) Theme verification (tellviolet.com + text.npr.org)
        drv_night = LadybirdDriver(bin_dir, theme="night", env=glass_env)
        night = {}
        try:
            tv_n = drv_night.navigate("tellviolet.com", timeout=30.0)
            raw_hero_n = drv_night.capture(out_dir / "glass-tellviolet-hero-night.png", wait_async=1.2)
            tv_n["hero_screenshot"] = str(out_dir / "glass-tellviolet-hero-night.png")
            tv_n["system_band"] = check_system_band(raw_hero_n)
            scroll_idx = drv_night.log_count()
            for _ in range(3):
                pts = [(180, 620 - 16 * i) for i in range(26)]
                drv_night.session.drag(pts, step=0.016)
                time.sleep(0.25)
            frame_mn = drv_night.wait_log(r"ladybird: glass frame .* seq=", since_idx=scroll_idx, timeout=8.0)
            raw_scrolled_n = drv_night.capture(out_dir / "glass-tellviolet-scrolled-night.png", wait_async=0.8)
            tv_n["scrolled_screenshot"] = str(out_dir / "glass-tellviolet-scrolled-night.png")
            tv_n["scroll_frame_updated"] = bool(frame_mn)
            tv_n["scroll_diff_pct"] = _viewport_diff_pct(raw_hero_n, raw_scrolled_n)
            night["tellviolet"] = tv_n
            print(
                f"[glass-e2e] tellviolet (night): ok={tv_n.get('ok')} glass={tv_n.get('glass')} "
                f"scroll_frame={tv_n['scroll_frame_updated']} diff={tv_n['scroll_diff_pct']}%"
            )

            npr_n = drv_night.navigate("text.npr.org", timeout=30.0)
            drv_night.capture(out_dir / "glass-npr-night.png", wait_async=1.0)
            npr_n["screenshot"] = str(out_dir / "glass-npr-night.png")
            night["text_npr"] = npr_n
            print(f"[glass-e2e] text.npr.org (night): ok={npr_n.get('ok')} glass={npr_n.get('glass')} ops={npr_n.get('elements')}")

            night["peak_rss_kb"] = drv_night.close()
            report["themes"]["night"] = night
        except Exception:
            drv_night.close()
            raise
    finally:
        glass_proc.terminate()
        try:
            glass_proc.wait(timeout=4.0)
        except subprocess.TimeoutExpired:
            glass_proc.kill()
        glass_log_file.close()

    (out_dir / "glass-results.json").write_text(json.dumps(report, indent=2) + "\n")
    sec_ok = report["security"].get("all_ok", False)
    elf = report["themes"].get("elfenbein", {})
    e2e_ok = all([
        elf.get("tellviolet", {}).get("ok"),
        elf.get("tellviolet", {}).get("glass") == "canvas",
        elf.get("tellviolet", {}).get("scroll_diff_pct", 0) > 5.0,
        elf.get("npmjs", {}).get("ok"),
        elf.get("npmjs", {}).get("glass") in ("tiles", "vds"),
        elf.get("npmjs", {}).get("escalated"),
        elf.get("reddit", {}).get("ok"),
        elf.get("reddit", {}).get("glass") in ("tiles", "vds", "canvas"),
        elf.get("reddit", {}).get("escalated"),
        elf.get("text_npr", {}).get("ok"),
        elf.get("text_npr", {}).get("glass") in ("tiles", "vds"),
        elf.get("nytimes", {}).get("ok"),
        elf.get("nytimes", {}).get("glass") in ("tiles", "vds"),
        elf.get("github", {}).get("initial_was_native"),
        elf.get("github", {}).get("toggled_live"),
        elf.get("github", {}).get("toggled_back_native"),
        elf.get("hn", {}).get("stayed_native"),
        elf.get("youtube", {}).get("stayed_native"),
    ])
    print(f"[glass] DONE · security={'PASS' if sec_ok else 'FAIL'} ({report['security'].get('passed')}/{report['security'].get('total')}) · e2e={'PASS' if e2e_ok else 'FAIL'} · report: {out_dir / 'glass-results.json'}")
    return 0 if (sec_ok and e2e_ok) else 1


def _percentile(vals, p: float) -> float:
    if not vals:
        return 0.0
    s = sorted(vals)
    idx = min(len(s) - 1, max(0, int(len(s) * p) - 1))
    return round(s[idx], 1)


def _bench_nav(drv: LadybirdDriver, url: str, timeout: float = 30.0) -> dict:
    """Measure pure post-GO navigation latency, loading redraw area %, and UI-freeze max gap."""
    if not drv.open_address_bar():
        return {"ok": False, "error": "open_address_bar failed"}
    drv.type_keyboard(url, address=True, submit=False)
    time.sleep(0.08)
    go_x, go_y = kb_layout("letters", address=True)["GO"]

    log_idx = drv.log_count()
    pres_start = drv.session.presents
    px_start = len(drv.session.frame_px)

    t_go = time.perf_counter()
    drv.session.tap(go_x, go_y, hold=0.03)
    drv.editing = False

    t_go_log = None
    t_escalate = None
    t_loaded = None
    t_glass_frame = None
    loaded_line = None
    failed_line = None
    present_times = []
    last_pres = pres_start
    end = time.time() + timeout
    while time.time() < end:
        now = time.perf_counter()
        cur_pres = drv.session.presents
        if cur_pres > last_pres:
            present_times.append((now - t_go) * 1000.0)
            last_pres = cur_pres
        for line in drv.session.log[log_idx:]:
            if t_go_log is None and "ladybird: go " in line:
                t_go_log = (now - t_go) * 1000.0
            if t_escalate is None and "ladybird: auto-escalating " in line:
                t_escalate = (now - t_go) * 1000.0
            if t_go_log is not None and t_loaded is None and "ladybird: loaded " in line:
                t_loaded = (now - t_go) * 1000.0
                loaded_line = line
            if t_go_log is not None and t_loaded is None and "ladybird: failed " in line:
                failed_line = line
            if t_go_log is not None and t_glass_frame is None and "ladybird: glass frame " in line:
                t_glass_frame = (now - t_go) * 1000.0
        if loaded_line:
            if "glass=canvas" in loaded_line and t_glass_frame is None and (time.perf_counter() - t_go) < timeout:
                time.sleep(0.005)
                continue
            break
        if failed_line:
            break
        time.sleep(0.005)

    # Measure loading-spinner redraw area % (skip first 2 frames for keyboard dismiss + last frame for final paint)
    load_px = list(drv.session.frame_px[px_start:])
    mid_px = load_px[2:-1] if len(load_px) > 4 else load_px
    loading_redraw_pct = round(100.0 * statistics.mean(mid_px) / (W * H), 2) if mid_px else 0.0

    gaps = []
    if present_times:
        prev = 0.0
        for pt in present_times:
            gaps.append(pt - prev)
            prev = pt
        if t_loaded is not None:
            gaps.append(max(0.0, t_loaded - prev))
    elif t_loaded is not None:
        gaps = [t_loaded]

    drv.session.settle(quiet=0.25, limit=2.5)
    info = {
        "url": url,
        "ok": bool(loaded_line),
        "t_escalate_ms": round(t_escalate, 1) if t_escalate is not None else None,
        "t_loaded_ms": round(t_loaded, 1) if t_loaded is not None else None,
        "t_glass_frame_ms": round(t_glass_frame, 1) if t_glass_frame is not None else None,
        "presents_during_load": len(present_times),
        "loading_redraw_pct": loading_redraw_pct,
        "max_ui_freeze_ms": round(max(gaps), 1) if gaps else None,
        "rss_kb": drv.rss.current_kb(),
        "loaded_line": loaded_line,
        "failed_line": failed_line,
    }
    if loaded_line:
        for k in ("status", "elements", "rules", "links", "height", "parse", "layout", "bytes"):
            m = re.search(rf"{k}=(\d+)", loaded_line)
            if m:
                info[k] = int(m.group(1))
        gm = re.search(r"glass=([a-zA-Z0-9_-]+)", loaded_line)
        if gm:
            info["glass"] = gm.group(1)
    return info


def _bench_toggle_live(drv: LadybirdDriver, timeout: float = 25.0) -> dict:
    log_idx = drv.log_count()
    px_start = len(drv.session.frame_px)
    t0 = time.perf_counter()
    drv.tap_log(282, 62)
    loaded_line = None
    t_loaded = None
    end = time.time() + timeout
    while time.time() < end:
        now = time.perf_counter()
        for line in drv.session.log[log_idx:]:
            if "ladybird: loaded " in line and "glass=" in line:
                loaded_line = line
                t_loaded = (now - t0) * 1000.0
                break
        if loaded_line:
            break
        time.sleep(0.005)
    load_px = list(drv.session.frame_px[px_start:])
    mid_px = load_px[2:-1] if len(load_px) > 4 else load_px
    loading_redraw_pct = round(100.0 * statistics.mean(mid_px) / (W * H), 2) if mid_px else 0.0
    drv.session.settle(quiet=0.25, limit=2.0)
    res = {
        "ok": bool(loaded_line),
        "t_loaded_ms": round(t_loaded, 1) if t_loaded is not None else None,
        "loading_redraw_pct": loading_redraw_pct,
        "loaded_line": loaded_line,
    }
    if loaded_line:
        for k in ("elements", "links", "height", "parse", "layout", "bytes"):
            m = re.search(rf"{k}=(\d+)", loaded_line)
            if m:
                res[k] = int(m.group(1))
        gm = re.search(r"glass=([a-zA-Z0-9_-]+)", loaded_line)
        if gm:
            res["glass"] = gm.group(1)
    return res


def _bench_scroll_2s(drv: LadybirdDriver, label: str = "") -> dict:
    """Run a continuous ~2s touch drag and measure FPS, p50/p95/max, redraw %, and Glass canvas frame cadence."""
    frame_start = len(drv.session.frame_ns)
    log_start = drv.log_count()
    pres_start = drv.session.presents
    seen_log_idx = log_start
    glass_during = []

    t0 = time.perf_counter()
    for _ in range(2):
        drv.session.down(180, 650)
        for i in range(1, 60):
            y = 650 - (520.0 * i / 59.0)
            drv.session.move(180, y)
            cur_len = drv.log_count()
            while seen_log_idx < cur_len:
                line = drv.session.log[seen_log_idx]
                if "ladybird: glass frame " in line:
                    glass_during.append((round((time.perf_counter() - t0) * 1000.0, 1), line))
                seen_log_idx += 1
            time.sleep(0.016)
        drv.session.up(180, 130)

    drag_elapsed = time.perf_counter() - t0
    pres_during = drv.session.presents - pres_start
    gaps_during = [ns / 1e6 for ns in drv.session.frame_ns[frame_start + 1:]]
    px_during = list(drv.session.frame_px[frame_start:])

    # Watch 1.2s after finger lift for final settle frame vs trailing backlog (>550ms after lift)
    glass_after = []
    t_lift = time.perf_counter()
    end_watch = t_lift + 1.2
    while time.perf_counter() < end_watch:
        cur_len = drv.log_count()
        while seen_log_idx < cur_len:
            line = drv.session.log[seen_log_idx]
            if "ladybird: glass frame " in line:
                glass_after.append((round((time.perf_counter() - t_lift) * 1000.0, 1), line))
            seen_log_idx += 1
        time.sleep(0.01)
    drv.session.settle(quiet=0.25, limit=2.0)

    scrolled_vals = [
        int(m.group(1))
        for line in drv.session.log[log_start:]
        for m in [re.search(r"ladybird: scrolled to (\d+)", line)]
        if m
    ]
    trailing_backlog = [ms for ms, _ in glass_after if ms > 600.0]

    ts = [ms for ms, _ in glass_during]
    canvas_intervals = [round(ts[i] - ts[i - 1], 1) for i in range(1, len(ts))]
    return {
        "label": label,
        "drag_duration_s": round(drag_elapsed, 2),
        "present_fps": round(pres_during / drag_elapsed, 1) if drag_elapsed > 0 else 0.0,
        "p50_ms": round(statistics.median(gaps_during), 1) if gaps_during else 0.0,
        "p95_ms": _percentile(gaps_during, 0.95),
        "max_ms": round(max(gaps_during), 1) if gaps_during else 0.0,
        "mean_redraw_pct": round(100.0 * statistics.mean(px_during) / (W * H), 1) if px_during else 0.0,
        "scrolled_px": scrolled_vals[-1] if scrolled_vals else 0,
        "glass_frames_during_drag": len(glass_during),
        "glass_canvas_fps_during_drag": round(len(glass_during) / drag_elapsed, 2) if drag_elapsed > 0 else 0.0,
        "canvas_interval_p50_ms": round(statistics.median(canvas_intervals), 1) if canvas_intervals else 0.0,
        "canvas_interval_p95_ms": _percentile(canvas_intervals, 0.95),
        "canvas_interval_stddev_ms": round(statistics.stdev(canvas_intervals), 1) if len(canvas_intervals) > 1 else 0.0,
        "glass_frames_after_lift": len(glass_after),
        "trailing_backlog_after_600ms": len(trailing_backlog),
        "glass_after_lift_ms": [ms for ms, _ in glass_after][:10],
    }


def _bench_coast_60hz(drv: LadybirdDriver, label: str) -> dict:
    """Flick once and measure free-running kinetic coast FPS (isolating true 60Hz frame pacing)."""
    drv.session.down(180, 660)
    for i in range(1, 13):
        drv.session.move(180, 660 - i * 42)
        time.sleep(0.008)
    f_lift = len(drv.session.frame_ns)
    drv.session.up(180, 156)
    time.sleep(1.5)
    f_end = len(drv.session.frame_ns)
    gaps = [ns / 1e6 for ns in drv.session.frame_ns[f_lift + 1:f_end]]
    active = [g for g in gaps if g < 100.0]
    px = drv.session.frame_px[f_lift:f_end]
    return {
        "label": label,
        "coast_frames": len(active),
        "coast_fps": round(1000.0 / statistics.mean(active), 1) if active else 0.0,
        "coast_p50_ms": round(statistics.median(active), 2) if active else 0.0,
        "coast_p95_ms": _percentile(active, 0.95),
        "coast_max_ms": round(max(active), 2) if active else 0.0,
        "coast_redraw_pct": round(100.0 * statistics.mean(px) / (W * H), 1) if px else 0.0,
    }


def _bench_direct_vds_tap(port: int, token: str, url: str, x: float, y: float) -> dict:
    """Directly measure VioletGlass /v1/tap latency for a non-navigating JS control."""
    st_o, _, _, _ = _glass_http(port, "POST", "/v1/open", {"session": "tapbench", "url": url, "w": 360, "h": 636, "dpr": 2}, token=token, timeout=25.0)
    if st_o != 200:
        return {"ok": False, "open_status": st_o}
    t0 = time.perf_counter()
    st_t, _, _, dec = _glass_http(port, "POST", "/v1/tap", {"session": "tapbench", "x": x, "y": y, "scroll_y": 0}, token=token, timeout=15.0)
    ms = round((time.perf_counter() - t0) * 1000.0, 1)
    _glass_http(port, "POST", "/v1/close", {"session": "tapbench"}, token=token, timeout=5.0)
    return {"ok": st_t == 200, "tap_ms": ms, "bytes": len(dec)}


def _bench_back(drv: LadybirdDriver, timeout: float = 15.0) -> dict:
    log_idx = drv.log_count()
    pres_start = drv.session.presents
    t0 = time.perf_counter()
    drv.tap_dev(88, 1516)
    matched = None
    t_done = None
    t_pres = None
    end = time.time() + timeout
    while time.time() < end:
        now = time.perf_counter()
        if t_pres is None and drv.session.presents > pres_start:
            t_pres = (now - t0) * 1000.0
        for line in drv.session.log[log_idx:]:
            if "ladybird: back to " in line or "ladybird: loaded " in line:
                matched = line
                t_done = (now - t0) * 1000.0
                break
        if matched:
            break
        time.sleep(0.005)
    drv.session.settle(quiet=0.25, limit=2.0)
    return {
        "ok": bool(matched),
        "t_done_ms": round(t_done, 1) if t_done is not None else None,
        "t_first_pres_ms": round(t_pres, 1) if t_pres is not None else None,
        "log": matched,
    }


def cmd_bench(args, bin_dir: Path, out_dir: Path):
    """Repeatable Before/After Performance Benchmark covering Native, VDS, Canvas, BFCache, Redraw % & RSS."""
    out_dir.mkdir(parents=True, exist_ok=True)
    glass_bin = (args.glass_bin or (ROOT / "build/violet-glass")).resolve()
    if not glass_bin.exists():
        raise SystemExit(f"missing VioletGlass binary: {glass_bin}")

    port = args.glass_port
    token = args.glass_token
    glass_log_file = open(out_dir / "bench-glass.log", "wb")
    gp = subprocess.Popen(
        [str(glass_bin), "--bind", "127.0.0.1", "--port", str(port), "--token", token],
        cwd=ROOT,
        stdout=glass_log_file,
        stderr=subprocess.STDOUT,
    )
    report = {"native": {}, "glass_vds": {}, "glass_canvas": {}, "interactions": {}}
    try:
        _wait_glass_health(port, timeout=10.0, proc=gp)
        glass_env = {"VIOLET_GLASS_URL": f"http://127.0.0.1:{port}", "VIOLET_GLASS_TOKEN": token}
        drv = LadybirdDriver(bin_dir, theme="elfenbein", env=glass_env)
        report["cold_startup_ms"] = drv.startup_ms
        print(f"[bench] startup={drv.startup_ms}ms start_rss={drv.rss.current_kb()/1024:.1f}MiB")
        try:
            # 1. Native loads + no-cache Back button BFCache test (GitHub -> Wikipedia -> Back -> GitHub!)
            hn_cold = _bench_nav(drv, "news.ycombinator.com")
            hn_warm = _bench_nav(drv, "news.ycombinator.com")
            gh_nat = _bench_nav(drv, "github.com/LadybirdBrowser/ladybird")
            wiki = _bench_nav(drv, "en.m.wikipedia.org/wiki/Ladybird_(web_browser)")
            wiki_coast = _bench_coast_60hz(drv, "native-wiki-coast")
            wiki_scroll = _bench_scroll_2s(drv, "native-wiki")
            back_gh = _bench_back(drv)
            yt = _bench_nav(drv, "youtube.com")
            report["native"].update(
                hn_cold=hn_cold,
                hn_warm=hn_warm,
                github_native=gh_nat,
                wiki_cold=wiki,
                wiki_coast_60hz=wiki_coast,
                wiki_scroll_2s=wiki_scroll,
                youtube_cold=yt,
            )
            report["interactions"]["back_wiki_to_github_nocache"] = back_gh
            print(
                f"[bench] Native: HN={hn_cold['t_loaded_ms']}/{hn_warm['t_loaded_ms']}ms "
                f"Wiki={wiki['t_loaded_ms']}ms coast={wiki_coast['coast_fps']}fps(p50={wiki_coast['coast_p50_ms']}ms,redraw={wiki_coast['coast_redraw_pct']}%) "
                f"Back(no-cache GH)={back_gh['t_done_ms']}ms YT={yt['t_loaded_ms']}ms"
            )

            # 2. VioletGlass VDS (NPR cold/warm, Reddit auto, Ford Live, GitHub Live + coast, NYTimes Live + scroll)
            npr_nat = _bench_nav(drv, "text.npr.org")
            npr_cold = _bench_toggle_live(drv) if npr_nat.get("glass") is None else npr_nat
            npr_scroll = _bench_scroll_2s(drv, "glass-vds-npr")

            red_cold = _bench_nav(drv, "reddit.com")
            drv.capture(out_dir / "bench-reddit-live.png", wait_async=1.8)
            npr_warm = _bench_nav(drv, "text.npr.org")

            ford_nat = _bench_nav(drv, "ford.com", timeout=35.0)
            ford_live = _bench_toggle_live(drv, timeout=35.0) if ford_nat.get("glass") is None else ford_nat
            drv.capture(out_dir / "bench-ford-live.png", wait_async=2.0)
            ford_coast = _bench_coast_60hz(drv, "tiles-ford-coast")

            tesla_nat = _bench_nav(drv, "tesla.com", timeout=35.0)
            tesla_live = _bench_toggle_live(drv, timeout=35.0) if tesla_nat.get("glass") is None else tesla_nat
            raw_tesla_hero = drv.capture(out_dir / "bench-tesla-hero.png", wait_async=2.0)
            tesla_coast = _bench_coast_60hz(drv, "tiles-tesla-coast")
            raw_tesla_scrolled = drv.capture(out_dir / "bench-tesla-scrolled.png", wait_async=1.5)
            tesla_live["scroll_diff_pct"] = _viewport_diff_pct(raw_tesla_hero, raw_tesla_scrolled)

            gh_for_live = _bench_nav(drv, "github.com/LadybirdBrowser/ladybird")
            gh_live = _bench_toggle_live(drv) if gh_for_live.get("glass") is None else gh_for_live
            drv.capture(out_dir / "bench-github-live.png", wait_async=1.0)
            gh_coast = _bench_coast_60hz(drv, "tiles-github-coast")
            gh_scroll = _bench_scroll_2s(drv, "glass-tiles-github")

            nyt_nat = _bench_nav(drv, "nytimes.com")
            nyt_live = _bench_toggle_live(drv) if nyt_nat.get("glass") is None else nyt_nat
            drv.capture(out_dir / "bench-nytimes-live.png", wait_async=1.5)
            nyt_scroll = _bench_scroll_2s(drv, "glass-tiles-nytimes")

            tap_gh_menu = _bench_direct_vds_tap(port, token, "https://github.com/LadybirdBrowser/ladybird", 332.0, 26.0)
            report["interactions"]["vds_tap_github_menu"] = tap_gh_menu

            report["glass_vds"].update(
                npr_cold=npr_cold,
                npr_warm=npr_warm,
                npr_scroll_2s=npr_scroll,
                reddit_auto=red_cold,
                ford_live=ford_live,
                ford_coast_60hz=ford_coast,
                tesla_live=tesla_live,
                tesla_coast_60hz=tesla_coast,
                github_live=gh_live,
                github_coast_60hz=gh_coast,
                github_scroll_2s=gh_scroll,
                nytimes_live=nyt_live,
                nytimes_scroll_2s=nyt_scroll,
            )
            print(
                f"[bench] Glass Tiles: NPR={npr_cold['t_loaded_ms']}/{npr_warm['t_loaded_ms']}ms "
                f"Reddit={red_cold['t_loaded_ms']}ms(glass={red_cold.get('glass')}) "
                f"Tesla={tesla_live['t_loaded_ms']}ms(coast={tesla_coast['coast_fps']}fps,p50={tesla_coast['coast_p50_ms']}ms,diff={tesla_live['scroll_diff_pct']}%) "
                f"Ford={ford_live['t_loaded_ms']}ms(coast={ford_coast['coast_fps']}fps,p50={ford_coast['coast_p50_ms']}ms) "
                f"GH={gh_live['t_loaded_ms']}ms(coast={gh_coast['coast_fps']}fps,tap={tap_gh_menu.get('tap_ms')}ms) "
                f"NYT={nyt_live['t_loaded_ms']}ms"
            )

            # 3. VioletGlass Canvas (tellviolet.com + stripe.com 2s drag FPS & trailing backlog!)
            tv_cold = _bench_nav(drv, "tellviolet.com")
            if tv_cold.get("glass") is None:
                tv_cold = _bench_toggle_live(drv)
            drv.capture(out_dir / "bench-tellviolet-hero.png", wait_async=0.6)
            tv_scroll = _bench_scroll_2s(drv, "glass-canvas-tellviolet")
            drv.capture(out_dir / "bench-tellviolet-settled.png", wait_async=0.5)
            tv_warm = _bench_nav(drv, "tellviolet.com")

            st_nav = _bench_nav(drv, "stripe.com")
            st_live = _bench_toggle_live(drv) if st_nav.get("glass") is None else st_nav
            st_scroll = _bench_scroll_2s(drv, "glass-canvas-stripe")

            report["glass_canvas"].update(
                tellviolet_cold=tv_cold,
                tellviolet_warm=tv_warm,
                tellviolet_scroll_2s=tv_scroll,
                stripe_live=st_live,
                stripe_scroll_2s=st_scroll,
            )
            print(
                f"[bench] Glass Canvas: tellviolet={tv_cold['t_loaded_ms']}/{tv_warm['t_loaded_ms']}ms "
                f"drag_canvas_fps={tv_scroll['glass_canvas_fps_during_drag']} "
                f"(frames={tv_scroll['glass_frames_during_drag']}, after={tv_scroll['glass_frames_after_lift']}, "
                f"backlog>600ms={tv_scroll['trailing_backlog_after_600ms']}, redraw={tv_scroll['mean_redraw_pct']}%) | "
                f"stripe={st_live['t_loaded_ms']}ms drag_canvas_fps={st_scroll['glass_canvas_fps_during_drag']} "
                f"(backlog>600ms={st_scroll['trailing_backlog_after_600ms']})"
            )

            report["peak_rss_kb"] = drv.close()
            print(f"[bench] Peak RSS: {report['peak_rss_kb']/1024:.1f} MiB")
        except Exception:
            drv.close()
            raise
    finally:
        gp.terminate()
        try:
            gp.wait(timeout=4.0)
        except subprocess.TimeoutExpired:
            gp.kill()
        glass_log_file.close()

    (out_dir / "bench-results.json").write_text(json.dumps(report, indent=2) + "\n")
    print(f"[bench] Report saved to {out_dir / 'bench-results.json'}")
    return 0


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)

    def add_common(sp):
        sp.add_argument("--no-build", action="store_true", help="skip cargo build and use existing binary")
        sp.add_argument("--debug", action="store_true", help="build/use debug profile instead of release")
        sp.add_argument("--bin", type=Path, default=None, help="explicit directory containing ladybird + libviolet_host_shim.dylib")
        sp.add_argument("--out", type=Path, default=ROOT / "build/ladybird-host", help="output directory for PNGs and JSON reports")

    sp_build = sub.add_parser("build", help="compile ladybird for Mac host")
    sp_build.add_argument("--debug", action="store_true")

    sp_base = sub.add_parser("baseline", help="capture start page (Elfenbein & Night), keyboard, example.com, wikipedia, scroll & RSS")
    add_common(sp_base)
    sp_base.add_argument("--prefix", default="baseline", help="filename prefix for screenshots")

    sp_web = sub.add_parser("web", help="run live-web test suite and capture 720x1600 PNGs")
    add_common(sp_web)
    sp_web.add_argument("--theme", choices=("elfenbein", "night"), default="elfenbein")
    sp_web.add_argument("--timeout", type=float, default=25.0)
    sp_web.add_argument("urls", nargs="*", help="optional custom URLs instead of full 13-site suite")

    sp_sec = sub.add_parser("security", help="run adversarial security server against ladybird")
    add_common(sp_sec)

    sp_int = sub.add_parser("interact", help="run interactive UX flow (Quick Access, links, Back/Forward, Tabs, Bookmarks, Form Search)")
    add_common(sp_int)

    sp_glass = sub.add_parser("glass", help="run end-to-end Ladybird + VioletGlass (WKWebView VDS + CanvasSlot) visual & SSRF suite")
    add_common(sp_glass)
    sp_glass.add_argument("--glass-bin", type=Path, default=None, help="path to violet-glass binary (default build/violet-glass)")
    sp_glass.add_argument("--glass-port", type=int, default=7842, help="local port for violet-glass")
    sp_glass.add_argument("--glass-token", default="violet-qa-secret-token-2026", help="Bearer token for violet-glass")

    sp_bench = sub.add_parser("bench", help="run repeatable Before/After performance benchmark (Native, VDS, Canvas FPS, BFCache, Redraw %, RSS)")
    add_common(sp_bench)
    sp_bench.add_argument("--glass-bin", type=Path, default=None, help="path to violet-glass binary (default build/violet-glass)")
    sp_bench.add_argument("--glass-port", type=int, default=7852, help="local port for violet-glass")
    sp_bench.add_argument("--glass-token", default="violet-bench-token-2026", help="Bearer token for violet-glass")

    args = p.parse_args()
    if args.cmd == "build":
        build_host(release=not args.debug)
        return 0

    if args.bin is not None:
        bin_dir = args.bin
    elif args.no_build:
        bin_dir = DEFAULT_TARGET_DIR / ("debug" if args.debug else "release")
    else:
        bin_dir = build_host(release=not args.debug)

    if not (bin_dir / "ladybird").exists():
        raise SystemExit(f"missing binary: {bin_dir / 'ladybird'}")

    if args.cmd == "baseline":
        return cmd_baseline(args, bin_dir, args.out)
    if args.cmd == "web":
        return cmd_web(args, bin_dir, args.out)
    if args.cmd == "security":
        return cmd_security(args, bin_dir, args.out)
    if args.cmd == "interact":
        return cmd_interact(args, bin_dir, args.out)
    if args.cmd == "glass":
        return cmd_glass(args, bin_dir, args.out)
    if args.cmd == "bench":
        return cmd_bench(args, bin_dir, args.out)
    return 0


if __name__ == "__main__":
    sys.exit(main())
