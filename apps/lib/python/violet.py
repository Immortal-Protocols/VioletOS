"""violet: the VioletOS phone for Python apps (screen, touch, text, sound, saved state).

A Python app is one file starting with `#!/bin/python3`, installed into /apps
like any program. The phone runs it with CPython 3.12 (an installed package:
/bin/python3 and /lib, which also holds this module and its font atlas).

    import violet
    from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT

    s = violet.Screen()
    s.fill(BACKGROUND)
    s.header("Counter")                      # "< Home" and the title, as in every app
    s.button(60, 400, 600, 160, "Tap me")
    s.show()
    for e in violet.events():
        if e.down and e.inside(60, 400, 600, 160):
            ...

Text comes from the same Go fonts as the Rust apps, baked at sizes 24, 32, 40,
48, 64, 88 and 120 px (the nearest is used). Regular 28 px uses Studio's Inter
when available. Text is blended against `bg`
(default: the color of the last full-screen fill), so pass bg= when drawing on
a panel or button of another color.

On a Mac (no /dev/violet), or with VIOLET_FAKE=1, the screen is an in-memory
buffer and events() plays VIOLET_FAKE_EVENTS ("x,y;x,y;..." taps) then ends
the app, so `./build NAME` can run it once before installing.
"""
import json
import mmap
import os
import struct
import sys
import time
from bisect import bisect_left, bisect_right

W, H = 720, 1600


def rgb(r, g, b):
    return 0xFF000000 | (r << 16) | (g << 8) | b


BACKGROUND = rgb(0x14, 0x0E, 0x1E)
PANEL = rgb(0x2A, 0x20, 0x3C)
INK = rgb(0xEE, 0xEA, 0xF8)
MUTED = rgb(0xA8, 0x9C, 0xC4)
ACCENT = rgb(0xE6, 0x8C, 0xC8)
GREEN = rgb(0x45, 0xC4, 0x8F)
RED = rgb(0xF0, 0x60, 0x60)
BLACK = rgb(0, 0, 0)
WHITE = rgb(0xFF, 0xFF, 0xFF)

#: Where every app's "< Home" button is: x, y, width, height (below the
#: 72 px band; apps/lib/violet/src/lib.rs HOME_BOX).
HOME_BOX = (28, 84, 160, 58)

FAKE = (os.environ.get("VIOLET_FAKE") == "1" or not os.path.exists("/dev/violet/screen")) and not os.environ.get("VIOLET_HOST_SESSION")
_HOST_SESSION = os.environ.get("VIOLET_HOST_SESSION") or ""
_EVENT = struct.Struct("<QHHiii")
_PRESENT = struct.Struct("<6I")
_HOST_PRESENT = struct.Struct("<4I")
_present_sock = None
_sys_sock = None


def _px(color):
    return struct.pack("<I", color & 0xFFFFFFFF)


# ---- Fonts ----

class _Face:
    __slots__ = ("size", "bold", "ascent", "descent", "glyphs", "cache")

    def __init__(self, size, bold, ascent, descent):
        self.size, self.bold, self.ascent, self.descent = size, bold, ascent, descent
        self.glyphs = {}
        self.cache = {}


_faces = None
_atlas = b""
_emoji = None


def _load_emoji():
    global _emoji
    if _emoji is not None:
        return _emoji
    paths = ("/etc/fonts/emoji/emoji.bin", os.path.join(os.path.dirname(__file__), "../violet/fonts/emoji/emoji.bin"))
    for path in paths:
        try:
            with open(path, "rb") as f:
                data = f.read()
            magic, count, glyphs, size = struct.unpack_from("<4sHHI", data)
            if magic != b"VEM1":
                continue
            lookup, at = {}, 12
            for _ in range(count):
                glyph, _, n, label, words = struct.unpack_from("<HBBHH", data, at)
                at += 8
                lookup[data[at:at+n].decode()] = glyph
                at += n + label + words
            if at != 12 + size:
                continue
            offsets = struct.unpack_from("<" + "I" * (glyphs + 1), data, at)
            images = memoryview(data)[at + 4 * (glyphs + 1):]
            if offsets[-1] != len(images):
                continue
            _emoji = lookup, max(map(len, lookup)), offsets, images
            return _emoji
        except (OSError, UnicodeError, ValueError, struct.error):
            pass
    _emoji = {}, 0, (), b""
    return _emoji


def _emoji_units(text):
    i = 0
    while i < len(text):
        ch = text[i]
        cp = ord(ch)
        possible = (0x2300 <= cp <= 0x27ff or 0x2b00 <= cp <= 0x2bff or
                    0x1f000 <= cp <= 0x1faff or text[i+1:i+2] in ("\ufe0f", "\u200d", "\u20e3"))
        if possible:
            lookup, longest, _, _ = _load_emoji()
            for end in range(min(len(text), i + longest), i, -1):
                glyph = lookup.get(text[i:end])
                if glyph is not None and text[end:end+1] != "\ufe0e":
                    yield glyph
                    i = end
                    break
            else:
                glyph = None
            if glyph is not None:
                continue
        i += 1
        if ch not in ("\ufe0e", "\ufe0f", "\u200d") and not 0xe0020 <= cp <= 0xe007f:
            yield ch


def _load_faces():
    global _faces, _atlas
    if _faces is not None:
        return _faces
    _faces = []
    path = os.path.join(os.path.dirname(os.path.abspath(__file__)), "violet_font.bin")
    try:
        with open(path, "rb") as f:
            data = f.read()
    except OSError:
        return _faces
    if data[:4] != b"VFNT":
        return _faces
    (count,) = struct.unpack_from("<H", data, 4)
    at = 6
    entries = []
    for _ in range(count):
        weight, _, size, ascent, descent, n = struct.unpack_from("<BBHhhH", data, at)
        at += 10
        face = _Face(size, weight == 1, ascent, descent)
        for _ in range(n):
            cp, adv, xmin, ymin, w, h, off = struct.unpack_from("<IfhhHHI", data, at)
            at += 20
            face.glyphs[chr(cp)] = (adv, xmin, ymin, w, h, off)
        entries.append(face)
    _atlas = memoryview(data)[at:]
    _faces = entries
    return _faces


def _face(size, bold):
    faces = [f for f in _load_faces() if f.bold == bold and (f.size != 28 or size == 28)]
    if not faces:
        return None
    return min(faces, key=lambda f: abs(f.size - size))


def _blend_table(fg, bg):
    fr, fgg, fb = (fg >> 16) & 255, (fg >> 8) & 255, fg & 255
    br, bgg, bb = (bg >> 16) & 255, (bg >> 8) & 255, bg & 255
    return [bytes((bb + (fb - bb) * a // 255, bgg + (fgg - bgg) * a // 255, br + (fr - br) * a // 255, 255))
            for a in range(256)]


def text_width(s, size=40, bold=False):
    """The width in pixels of s at this size."""
    f = _face(size, bold)
    if f is None:
        return int(len(s) * size * 0.55)
    unknown = f.glyphs.get("?")
    return int(round(sum(f.size if isinstance(c, int) else (f.glyphs.get(c) or unknown)[0]
                         for c in _emoji_units(str(s)))))


# ---- The screen ----

class Screen:
    """The 720 x 1600 screen. Draw, then show() what changed."""

    def __init__(self):
        self.w, self.h = W, H
        self.bg = BACKGROUND
        self._header = False
        if FAKE:
            self._fd = None
            self.fb = bytearray(W * H * 4)
        elif _HOST_SESSION:
            import socket
            self._fd = os.open(os.path.join(_HOST_SESSION, "screen.bgra"), os.O_RDWR)
            self.fb = mmap.mmap(self._fd, W * H * 4)
            global _present_sock
            _present_sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            _present_sock.connect(os.path.join(_HOST_SESSION, "present.sock"))
        else:
            self._fd = os.open("/dev/violet/screen", os.O_RDWR)
            self.fb = mmap.mmap(self._fd, W * H * 4)
        global _screen
        _screen = self

    # Shapes
    def fill(self, color):
        """Paint the whole screen; text drawn later blends against this color."""
        self.bg = color
        self.fb[:] = _px(color) * (W * H)

    def rect(self, x, y, w, h, color, radius=0):
        """A rectangle, with rounded corners when radius > 0."""
        x, y, w, h = int(x), int(y), int(w), int(h)
        px = _px(color)
        radius = max(0, min(int(radius), w // 2, h // 2))
        fb = self.fb
        for yy in range(max(0, y), min(H, y + h)):
            inset = 0
            if radius:
                dy = min(yy - y, y + h - 1 - yy)
                if dy < radius:
                    d = radius - dy - 0.5
                    inset = int(round(radius - (radius * radius - d * d) ** 0.5))
            x0, x1 = max(0, x + inset), min(W, x + w - inset)
            if x1 > x0:
                at = (yy * W + x0) * 4
                fb[at:at + (x1 - x0) * 4] = px * (x1 - x0)

    def circle(self, cx, cy, r, color):
        """A filled circle."""
        px = _px(color)
        fb = self.fb
        cx, cy, r = float(cx), float(cy), float(r)
        for yy in range(max(0, int(cy - r)), min(H, int(cy + r) + 1)):
            dy = yy + 0.5 - cy
            if abs(dy) > r:
                continue
            half = (r * r - dy * dy) ** 0.5
            x0, x1 = max(0, int(round(cx - half))), min(W, int(round(cx + half)))
            if x1 > x0:
                at = (yy * W + x0) * 4
                fb[at:at + (x1 - x0) * 4] = px * (x1 - x0)

    def line(self, x0, y0, x1, y1, color, width=4):
        """A straight line `width` pixels wide."""
        steps = int(max(abs(x1 - x0), abs(y1 - y0), 1))
        half = width / 2
        for i in range(0, steps + 1, max(1, int(half))):
            t = i / steps
            x, y = x0 + (x1 - x0) * t, y0 + (y1 - y0) * t
            self.rect(x - half, y - half, width, width, color)

    def pixels(self, x, y, w, h, data):
        """Copy raw pixels (w*h*4 bytes, 0xAARRGGBB little-endian) to x, y."""
        for row in range(h):
            yy = y + row
            if 0 <= yy < H:
                at = (yy * W + x) * 4
                self.fb[at:at + w * 4] = data[row * w * 4:(row + 1) * w * 4]

    # Text
    def text(self, x, y, s, size=40, color=INK, bold=False, bg=None):
        """Draw s with its top-left at x, y. Returns the width drawn."""
        f = _face(size, bold)
        if f is None:
            return text_width(s, size, bold)
        bg = self.bg if bg is None else bg
        key = (color, bg)
        rows_for = f.cache.get(key)
        if rows_for is None:
            rows_for = f.cache[key] = {}
        table = None
        unknown = f.glyphs.get("?")
        pen = float(x)
        base = int(y) + f.ascent
        fb = self.fb
        for ch in _emoji_units(str(s)):
            if isinstance(ch, int):
                _, _, offsets, images = _load_emoji()
                record = images[offsets[ch]:offsets[ch+1]]
                n = 1 + 3 * record[0]
                gx, gy = int(round(pen)), base - (f.size * 11 // 12)
                for i, color_index in enumerate(record[n:]):
                    if color_index:
                        at = 1 + 3 * (color_index - 1)
                        color = rgb(*record[at:at+3])
                        col, row = i % 12, i // 12
                        x0, y0 = col * f.size // 12, row * f.size // 12
                        self.rect(gx + x0, gy + y0, (col+1) * f.size // 12 - x0,
                                  (row+1) * f.size // 12 - y0, color)
                pen += f.size
                continue
            g = f.glyphs.get(ch) or unknown
            if g is None:
                continue
            adv, xmin, ymin, w, h, off = g
            if w and h:
                rows = rows_for.get(ch)
                if rows is None:
                    if table is None:
                        table = _blend_table(color, bg)
                    cov = _atlas[off:off + w * h]
                    rows = [b"".join([table[a] for a in cov[r * w:(r + 1) * w]]) for r in range(h)]
                    rows_for[ch] = rows
                gx = int(round(pen + xmin))
                gy = base - ymin - h
                c0, c1 = max(0, -gx), min(w, W - gx)
                if c1 > c0:
                    for r in range(h):
                        yy = gy + r
                        if 0 <= yy < H:
                            at = (yy * W + gx + c0) * 4
                            fb[at:at + (c1 - c0) * 4] = rows[r][c0 * 4:c1 * 4]
            pen += adv
        return int(round(pen - x))

    def text_center(self, x, y, w, s, size=40, color=INK, bold=False, bg=None):
        """Draw s centred in the span x .. x + w, top at y."""
        return self.text(x + (w - text_width(s, size, bold)) // 2, y, s, size, color, bold, bg)

    def line_height(self, size=40, bold=False):
        f = _face(size, bold)
        return (f.ascent - f.descent) if f else int(size * 1.2)

    # Widgets
    def button(self, x, y, w, h, label, bg=PANEL, ink=INK, size=40, bold=True):
        """A rounded button with a centred label."""
        self.rect(x, y, w, h, bg, radius=min(22, h // 2))
        lh = self.line_height(size, bold)
        self.text_center(x, y + (h - lh) // 2, w, label, size, ink, bold, bg)

    def header(self, title):
        """The "< Home" button and the title, as every VioletOS app draws them.
        Taps on the Home button then go home by themselves."""
        x, y, w, h = HOME_BOX
        self.button(x, y, w, h, "‹ Home", PANEL, INK, size=24, bold=False)
        self.text(40, 214 - (_face(48, True).ascent if _face(48, True) else 40), title, 48, INK, True)
        self._header = True

    # Showing
    def show(self, y=0, h=H):
        """Put rows y .. y + h on the panel (all of them by default)."""
        if self._fd is not None:
            y, h = max(0, int(y)), int(min(H - max(0, int(y)), h))
            if _HOST_SESSION and _present_sock is not None:
                _present_sock.sendall(_HOST_PRESENT.pack(0, y, W, h))
            else:
                os.write(self._fd, _PRESENT.pack(0, y, W, h, 0, 0))

    def save_ppm(self, path):
        """The screen as a PPM image (used by ./build's check on the Mac)."""
        out = bytearray(b"P6\n%d %d\n255\n" % (W, H))
        fb = bytes(self.fb)
        rgbx = bytearray(W * H * 3)
        rgbx[0::3] = fb[2::4]
        rgbx[1::3] = fb[1::4]
        rgbx[2::3] = fb[0::4]
        with open(path, "wb") as f:
            f.write(out + rgbx)


_screen = None


# ---- Events ----

class Event:
    """Touch, key (pressed or released), text, edit action or lifecycle event."""
    __slots__ = ("kind", "x", "y", "code", "value", "t_us", "pressed")

    def __init__(self, kind, x=0, y=0, code=0, value=0, t_us=0, pressed=False):
        self.kind, self.x, self.y, self.code, self.value = kind, x, y, code, value
        self.t_us, self.pressed = t_us, pressed

    down = property(lambda self: self.kind == "down")
    up = property(lambda self: self.kind == "up")
    move = property(lambda self: self.kind == "move")
    focus = property(lambda self: self.kind == "focus")

    def inside(self, x, y, w, h):
        return x <= self.x < x + w and y <= self.y < y + h

    def __repr__(self):
        return f"Event({self.kind}, {self.x}, {self.y})"


_KINDS = {1: "down", 2: "move", 3: "up", 4: "key", 5: "key", 8: "text", 13: "edit"}


def _decode(raw):
    t_us, kind, code, x, y, value = _EVENT.unpack(raw)
    if kind == 7:
        # 4: memory is low, free caches (runtime/open/abi.rs LIFECYCLE_LOW_MEMORY).
        # An unknown value is "other", never "focus" (which means draw again).
        return Event({1: "focus", 2: "blur", 3: "quit", 4: "lowmemory", 5: "appschanged"}.get(value, "other"), value=value)
    return Event(_KINDS.get(kind, "other"), x, y, code, value, t_us, kind == 4)


_swallow = False


def _home_tap(e):
    """A press on the header's Home button (and the lift that ends it)."""
    global _swallow
    if _swallow and e.kind in ("move", "up"):
        _swallow = e.kind != "up"
        return True
    _swallow = _screen is not None and _screen._header and e.down and e.inside(*HOME_BOX)
    return _swallow


def events(timeout=None):
    """Touch and lifecycle events, forever. With a timeout (seconds), None is
    yielded whenever that long passes with no event, for clocks and animations.
    A callable can return the next timeout or None to sleep until another event.
    Taps on the header's Home button go home without being yielded."""
    if FAKE:
        yield from _fake_events(timeout)
        return
    if _HOST_SESSION:
        import select, socket
        sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
        sock.connect(os.path.join(_HOST_SESSION, "events.sock"))
        p = select.poll()
        p.register(sock.fileno(), select.POLLIN)
        while True:
            wait = timeout() if callable(timeout) else timeout
            if wait is not None and not p.poll(int(wait * 1000)):
                yield None
                continue
            raw = b""
            while len(raw) < _EVENT.size:
                chunk = sock.recv(_EVENT.size - len(raw))
                if not chunk:
                    return
                raw += chunk
            e = _decode(raw)
            if e.kind == "quit":
                return
            if _home_tap(e):
                if e.down:
                    home()
                continue
            yield e
    fd = os.open("/dev/violet/events", os.O_RDONLY)
    import select
    p = select.poll()
    p.register(fd, select.POLLIN)
    while True:
        wait = timeout() if callable(timeout) else timeout
        if wait is not None and not p.poll(int(wait * 1000)):
            yield None
            continue
        raw = os.read(fd, _EVENT.size)
        if len(raw) < _EVENT.size:
            continue
        e = _decode(raw)
        if e.kind == "quit":
            return
        if _home_tap(e):
            if e.down:
                home()
            continue
        yield e


def _fake_events(timeout):
    yield Event("focus", value=1)
    spec = os.environ.get("VIOLET_FAKE_EVENTS", "")
    for pair in filter(None, spec.split(";")):
        x, y = (int(v) for v in pair.split(","))
        for kind in ("down", "up"):
            e = Event(kind, x, y)
            if not _home_tap(e):
                yield e
        if timeout is not None:
            yield None
    if timeout is not None:
        for _ in range(3):
            yield None
    out = os.environ.get("VIOLET_FAKE_SCREEN")
    if out and _screen is not None:
        _screen.save_ppm(out)


# ---- The system ----

def sys_command(line):
    """One command to /dev/violet/sys; returns its answer."""
    if FAKE:
        return ""
    if _HOST_SESSION:
        import socket
        global _sys_sock
        if _sys_sock is None:
            _sys_sock = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            _sys_sock.connect(os.path.join(_HOST_SESSION, "sys.sock"))
        data = line.encode()
        _sys_sock.sendall(struct.pack("<I", len(data)) + data)
        hdr = b""
        while len(hdr) < 4:
            chunk = _sys_sock.recv(4 - len(hdr))
            if not chunk:
                return ""
            hdr += chunk
        (rlen,) = struct.unpack("<I", hdr)
        body = b""
        while len(body) < rlen:
            chunk = _sys_sock.recv(rlen - len(body))
            if not chunk:
                break
            body += chunk
        return body.decode(errors="replace").strip()
    fd = os.open("/dev/violet/sys", os.O_RDWR)
    try:
        os.write(fd, (line + "\n").encode())
        return os.read(fd, 4096).decode(errors="replace").strip()
    finally:
        os.close(fd)


def home():
    """Back to the Home screen."""
    sys_command("home")


def ask(cap, timeout=120):
    """Ask the user for 'net', 'mic', 'camera', 'bluetooth' or 'install-apps' (the app must declare it
    in manifest.txt and be on screen), waiting for the answer; True if allowed.
    Call it before the first socket or open of the device: until the user
    answers, those fail with PermissionError rather than wait."""
    if FAKE:
        return True
    import time
    end = time.monotonic() + timeout
    while True:
        said = sys_command("consent " + cap)
        if said != "pending" or time.monotonic() > end:
            return said == "allow"
        time.sleep(0.2)


# ---- Text editing ----

# Codes in /dev/violet/events, shared by the system menu and HID shortcuts.
SELECT_ALL, COPY, COPY_ALL, CUT, PASTE, UNDO = range(1, 7)
_CLIP_LIMIT = 16 * 1024
_HOLD_US = 430_000


def _clipboard(write=None):
    """One atomic operation. Only the runtime can authorize it, once per action.

    This is a binary device. sys_command would strip spaces, split lines and
    expose the payload to command handling. No host or app-local fallback.
    """
    if FAKE or _HOST_SESSION:
        return None
    try:
        if write is not None:
            if not 0 < len(write) <= _CLIP_LIMIT:
                return None
            data = write.encode("utf-8")
            if len(data) > _CLIP_LIMIT:
                return None
        fd = os.open("/dev/violet/clipboard", os.O_RDONLY if write is None else os.O_WRONLY)
        try:
            if write is None:
                return os.read(fd, _CLIP_LIMIT).decode("utf-8") or None
            return os.write(fd, data) == len(data)
        finally:
            os.close(fd)
    except (OSError, UnicodeError):
        return None


# Unicode 18 grapheme properties from unicode-segmentation 1.14.0
# (src/tables.rs, grapheme_cat_table and is_incb_linker). Inclusive
# hex ranges, with LV/LVT Hangul syllables computed below. Kept here
# because the Agent also distributes violet.py as a standalone file.
# Copyright (c) 2015 The Rust Project Developers
#
# Permission is hereby granted, free of charge, to any
# person obtaining a copy of this software and associated
# documentation files (the "Software"), to deal in the
# Software without restriction, including without
# limitation the rights to use, copy, modify, merge,
# publish, distribute, sublicense, and/or sell copies of
# the Software, and to permit persons to whom the Software
# is furnished to do so, subject to the following
# conditions:
#
# The above copyright notice and this permission notice
# shall be included in all copies or substantial portions
# of the Software.
#
# THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF
# ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED
# TO THE WARRANTIES OF MERCHANTABILITY, FITNESS FOR A
# PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT
# SHALL THE AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY
# CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION
# OF CONTRACT, TORT OR OTHERWISE, ARISING FROM, OUT OF OR
# IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER
# DEALINGS IN THE SOFTWARE.
_GRAPHEME_RANGES = {
    "Control": """
        0-9 b-c e-1f 7f-9f ad 61c 180e 200b 200e-200f 2028-202e 2060-206f feff fff0-fffb 13430-1343f
        1bca0-1bca3 1d173-1d17a e0000-e001f e0080-e00ff e01f0-e0fff""",
    "LF": """
        a""",
    "CR": """
        d""",
    "Extended_Pictographic": """
        a9 ae 203c 2049 2122 2139 2194-2199 21a9-21aa 231a-231b 2328 23cf 23e9-23f3 23f8-23fa 24c2
        25aa-25ab 25b6 25c0 25fb-25fe 2600-2604 260e 2611 2614-2615 2618 261d 2620 2622-2623 2626 262a
        262e-262f 2638-263a 2640 2642 2648-2653 265f-2660 2663 2665-2666 2668 267b 267e-267f 2692-2697
        2699 269b-269c 26a0-26a1 26a7 26aa-26ab 26b0-26b1 26bd-26be 26c4-26c5 26c8 26ce-26cf 26d1
        26d3-26d4 26e9-26ea 26f0-26f5 26f7-26fa 26fd 2702 2705 2708-270d 270f 2712 2714 2716 271d 2721
        2728 2733-2734 2744 2747 274c 274e 2753-2755 2757 2763-2764 2795-2797 27a1 27b0 27bf 2934-2935
        2b05-2b07 2b1b-2b1c 2b50 2b55 3030 303d 3297 3299 1f004 1f02c-1f02f 1f094-1f09f 1f0af-1f0b0
        1f0c0 1f0cf-1f0d0 1f0f6-1f0ff 1f170-1f171 1f17e-1f17f 1f18e 1f191-1f19a 1f1af-1f1e5 1f201-1f20f
        1f21a 1f22f 1f232-1f23a 1f23c-1f23f 1f249-1f25f 1f266-1f321 1f324-1f393 1f396-1f397 1f399-1f39b
        1f39e-1f3f0 1f3f3-1f3f5 1f3f7-1f3fa 1f400-1f4fd 1f4ff-1f53d 1f549-1f54e 1f550-1f567 1f56f-1f570
        1f573-1f57a 1f587 1f58a-1f58d 1f590 1f595-1f596 1f5a4-1f5a5 1f5a8 1f5b1-1f5b2 1f5bc 1f5c2-1f5c4
        1f5d1-1f5d3 1f5dc-1f5de 1f5e1 1f5e3 1f5e8 1f5ef 1f5f3 1f5fa-1f64f 1f680-1f6c5 1f6cb-1f6d2
        1f6d5-1f6e5 1f6e9 1f6eb-1f6f0 1f6f3-1f6ff 1f7dc-1f7f0 1f80c-1f80f 1f848-1f84f 1f85a-1f85f
        1f888-1f88f 1f8ae-1f8af 1f8bc-1f8bf 1f8c2-1f8cf 1f8d9-1f8ff 1f90c-1f93a 1f93c-1f945 1f947-1f9ff
        1fa58-1fa5f 1fa6e-1faff 1fc00-1fffd""",
    "Extend": """
        300-36f 483-489 591-5bd 5bf 5c1-5c2 5c4-5c5 5c7-5c9 610-61a 64b-65f 670 6d6-6dc 6df-6e4 6e7-6e8
        6ea-6ed 711 730-74a 7a6-7b0 7eb-7f3 7fd 816-819 81b-823 825-827 829-82d 859-85b 897-89f 8ca-8e1
        8e3-902 93a 93c 941-948 94d 951-957 962-963 981 9bc 9be 9c1-9c4 9cd 9d7 9e2-9e3 9fe a01-a02 a3c
        a41-a42 a47-a48 a4b-a4d a51 a70-a71 a75 a81-a82 abc ac1-ac5 ac7-ac8 acd ae2-ae3 afa-aff b01 b3c
        b3e-b3f b41-b44 b4d b53-b57 b62-b63 b82 bbe bc0 bcd bd7 c00 c04 c3c c3e-c40 c46-c48 c4a-c4d
        c55-c56 c62-c63 c81 cbc cbf-cc0 cc2 cc6-cc8 cca-ccd cd5-cd6 ce2-ce3 d00-d01 d3b-d3c d3e d41-d44
        d4d d57 d62-d63 d81 dca dcf dd2-dd4 dd6 ddf e31 e34-e3a e47-e4e eb1 eb4-ebc ec8-ece f18-f19 f35
        f37 f39 f71-f7e f80-f84 f86-f87 f8d-f97 f99-fbc fc6 102d-1030 1032-1037 1039-103a 103d-103e
        1058-1059 105e-1060 1071-1074 1082 1085-1086 108d 109d 135d-135f 1712-1715 1732-1734 1752-1753
        1772-1773 17b4-17b5 17b7-17bd 17c6 17c9-17d3 17dd 180b-180d 180f 1885-1886 18a9 1920-1922
        1927-1928 1932 1939-193b 1a17-1a18 1a1b 1a56 1a58-1a5e 1a60 1a62 1a65-1a6c 1a73-1a7c 1a7f
        1ab0-1af0 1b00-1b03 1b34-1b3d 1b42-1b44 1b6b-1b73 1b80-1b81 1ba2-1ba5 1ba8-1bad 1be6 1be8-1be9
        1bed 1bef-1bf3 1c2c-1c33 1c36-1c37 1cd0-1cd2 1cd4-1ce0 1ce2-1ce8 1ced 1cf4 1cf8-1cf9 1dc0-1dff
        200c 20d0-20f0 2cef-2cf1 2d7f 2de0-2dff 302a-302f 3099-309a a66f-a672 a674-a67d a69e-a69f
        a6f0-a6f1 a802 a806 a80b a825-a826 a82c a8c4-a8c5 a8e0-a8f1 a8ff a926-a92d a947-a951 a953
        a980-a982 a9b3 a9b6-a9b9 a9bc-a9bd a9c0 a9e5 aa29-aa2e aa31-aa32 aa35-aa36 aa43 aa4c aa7c aab0
        aab2-aab4 aab7-aab8 aabe-aabf aac1 aaec-aaed aaf6 abe5 abe8 abed fb1e fe00-fe0f fe20-fe2f
        ff9e-ff9f 101fd 102e0 10376-1037a 10a01-10a03 10a05-10a06 10a0c-10a0f 10a38-10a3a 10a3f
        10ae5-10ae6 10d24-10d27 10d69-10d6d 10eab-10eac 10ecb-10ecf 10ef0-10eff 10f46-10f50 10f82-10f85
        11001 11038-11046 11070 11073-11074 1107f-11081 110b3-110b6 110b9-110ba 110c2 11100-11102
        11127-1112b 1112d-11134 11173 11180-11181 111b6-111be 111c0 111c9-111cc 111cf 1122f-11231
        11234-11237 1123e 11241 112df 112e3-112ea 11300-11301 1133b-1133c 1133e 11340 1134d 11357
        11366-1136c 11370-11374 113b8 113bb-113c0 113c2 113c5 113c7-113c9 113ce-113d0 113d2 113e1-113e2
        11438-1143f 11442-11444 11446 1145e 114b0 114b3-114b8 114ba 114bd 114bf-114c0 114c2-114c3 115af
        115b2-115b5 115bc-115bd 115bf-115c0 115dc-115dd 11633-1163a 1163d 1163f-11640 116ab 116ad
        116b0-116b7 1171d 1171f 11722-11725 11727-1172b 1182f-11837 11839-1183a 11930 1193b-1193e 11943
        119d4-119d7 119da-119db 119e0 11a01-11a0a 11a33-11a38 11a3b-11a3e 11a47 11a51-11a56 11a59-11a5b
        11a8a-11a96 11a98-11a99 11b60 11b62-11b64 11b66 11c30-11c36 11c38-11c3d 11c3f 11c92-11ca7
        11caa-11cb0 11cb2-11cb3 11cb5-11cb6 11d31-11d36 11d3a 11d3c-11d3d 11d3f-11d45 11d47 11d90-11d91
        11d95 11d97 11df0 11ef3-11ef4 11f00-11f01 11f36-11f3a 11f40-11f42 11f5a 13440 13447-13455
        1611e-16129 1612d-1612f 16af0-16af4 16b30-16b36 16f4f 16f8f-16f92 16fe4 16ff0-16ff1 1bc9d-1bc9e
        1cf00-1cf2d 1cf30-1cf46 1d127-1d128 1d165-1d169 1d16d-1d172 1d17b-1d182 1d185-1d18b 1d1aa-1d1ad
        1d242-1d244 1d250-1d252 1d25b-1d25c 1d25f 1d280-1d281 1da00-1da36 1da3b-1da6c 1da75 1da84
        1da9b-1da9f 1daa1-1daaf 1e000-1e006 1e008-1e018 1e01b-1e021 1e023-1e024 1e026-1e02a 1e08f
        1e130-1e136 1e2ae 1e2ec-1e2ef 1e4ec-1e4ef 1e5ee-1e5ef 1e6e3 1e6e6 1e6ee-1e6ef 1e6f5 1e8d0-1e8d6
        1e944-1e94a 1f3fb-1f3ff e0020-e007f e0100-e01ef""",
    "Prepend": """
        600-605 6dd 70f 890-891 8e2 d4e 110bd 110cd 111c2-111c3 113d1 1193f 11941 11a84-11a89 11d46
        11f02""",
    "SpacingMark": """
        903 93b 93e-940 949-94c 94e-94f 982-983 9bf-9c0 9c7-9c8 9cb-9cc a03 a3e-a40 a83 abe-ac0 ac9
        acb-acc b02-b03 b40 b47-b48 b4b-b4c bbf bc1-bc2 bc6-bc8 bca-bcc c01-c03 c41-c44 c82-c83 cbe cc1
        cc3-cc4 cf3 d02-d03 d3f-d40 d46-d48 d4a-d4c d82-d83 dd0-dd1 dd8-dde df2-df3 e33 eb3 f3e-f3f f7f
        1031 103b-103c 1056-1057 1084 17b6 17be-17c5 17c7-17c8 1923-1926 1929-192b 1930-1931 1933-1938
        1a19-1a1a 1a55 1a57 1a6d-1a72 1b04 1b3e-1b41 1b82 1ba1 1ba6-1ba7 1be7 1bea-1bec 1bee 1c24-1c2b
        1c34-1c35 1ce1 1cf7 a823-a824 a827 a880-a881 a8b4-a8c3 a952 a983 a9b4-a9b5 a9ba-a9bb a9be-a9bf
        aa2f-aa30 aa33-aa34 aa4d aaeb aaee-aaef aaf5 abe3-abe4 abe6-abe7 abe9-abea abec 11000 11002
        11082 110b0-110b2 110b7-110b8 1112c 11145-11146 11182 111b3-111b5 111bf 111ce 1122c-1122e
        11232-11233 112e0-112e2 11302-11303 1133f 11341-11344 11347-11348 1134b-1134c 11362-11363
        113b9-113ba 113ca 113cc-113cd 11435-11437 11440-11441 11445 114b1-114b2 114b9 114bb-114bc 114be
        114c1 115b0-115b1 115b8-115bb 115be 11630-11632 1163b-1163c 1163e 116ac 116ae-116af 1171e 11726
        1182c-1182e 11838 11931-11935 11937-11938 11940 11942 119d1-119d3 119dc-119df 119e4 11a39
        11a57-11a58 11a97 11b61 11b65 11b67 11c2f 11c3e 11ca9 11cb1 11cb4 11d8a-11d8e 11d93-11d94 11d96
        11ef5-11ef6 11f03 11f34-11f35 11f3e-11f3f 1612a-1612c 16f51-16f87""",
    "InCB_Consonant": """
        915-939 958-95f 978-97f 995-9a8 9aa-9b0 9b2 9b6-9b9 9dc-9dd 9df 9f0-9f1 a95-aa8 aaa-ab0 ab2-ab3
        ab5-ab9 af9 b15-b28 b2a-b30 b32-b33 b35-b39 b5c-b5d b5f b71 c15-c28 c2a-c39 c58-c5a d15-d3a
        1000-102a 103f 1050-1055 105a-105d 1061 1065-1066 106e-1070 1075-1081 108e 1780-17b3 1a20-1a54
        1b0b-1b0c 1b13-1b33 1b45-1b4c 1b83-1ba0 1bae-1baf 1bbb-1bbd a989-a98b a98f-a9b2 a9e0-a9e4
        a9e7-a9ef a9fa-a9fe aa60-aa6f aa71-aa73 aa7a aa7e-aa7f aae0-aaea abc0-abda 10a00 10a10-10a13
        10a15-10a17 10a19-10a35 11103-11126 11144 11147 11380-11389 1138b 1138e 11390-113b5 11900-11906
        11909 1190c-11913 11915-11916 11918-1192f 11a00 11a0b-11a32 11a50 11a5c-11a83 11b0a 11df1
        11f04-11f10 11f12-11f33""",
    "L": """
        1100-115f a960-a97c""",
    "V": """
        1160-11a7 d7b0-d7c6 16d63 16d67-16d6a""",
    "T": """
        11a8-11ff d7cb-d7fb""",
    "ZWJ": """
        200d""",
    "Regional_Indicator": """
        1f1e6-1f1ff""",
}
_LINKERS = frozenset((0x94d, 0x9cd, 0xacd, 0xb4d, 0xc4d, 0xd4d, 0x1039, 0x17d2, 0x1a60, 0x1b44,
                      0x1bab, 0x1cf5, 0x1cf6, 0xa9c0, 0xaaf6, 0x10a3f, 0x11133,
                      0x113d0, 0x1193e, 0x11a3a, 0x11a47, 0x11a99, 0x11f42))


def _grapheme_table():
    rows = []
    for name, ranges in _GRAPHEME_RANGES.items():
        for item in ranges.split():
            lo, _, hi = item.partition("-")
            rows.append((int(lo, 16), int(hi or lo, 16), name))
    return tuple(zip(*sorted(rows)))


_GRAPHEME_STARTS, _GRAPHEME_ENDS, _GRAPHEME_NAMES = _grapheme_table()


def _grapheme_class(cp):
    if 32 <= cp < 127:
        return "Other"
    if 0xac00 <= cp <= 0xd7a3:
        return "LVT" if (cp - 0xac00) % 28 else "LV"
    i = bisect_right(_GRAPHEME_STARTS, cp) - 1
    return _GRAPHEME_NAMES[i] if cp <= _GRAPHEME_ENDS[i] else "Other"


def _grapheme_stops(text):
    """Extended grapheme boundaries in original Python indices (UAX #29)."""
    if text.isascii() and "\r\n" not in text:
        return range(len(text) + 1)
    stops = [0]
    previous = None
    linked = pictograph = joined = False
    regional = 0
    controls = ("Control", "LF", "CR")
    for i, ch in enumerate(text):
        cp = ord(ch)
        current = _grapheme_class(cp)
        if previous == "CR" and current == "LF":
            split = False
        elif previous in controls or current in controls:
            split = True
        else:
            split = not (
                (previous == "L" and current in ("L", "V", "LV", "LVT"))
                or (previous in ("LV", "V") and current in ("V", "T"))
                or (previous in ("LVT", "T") and current == "T")
                or current in ("Extend", "ZWJ", "SpacingMark")
                or previous == "Prepend"
                or (linked and current == "InCB_Consonant")
                or (joined and current == "Extended_Pictographic")
                or (regional % 2 and current == "Regional_Indicator")
            )
        if i and split:
            stops.append(i)
        # GB9c, GB11 and GB12/13 need more than the immediately preceding pair.
        if cp in _LINKERS:
            linked = True
        elif current not in ("Extend", "ZWJ") or cp == 0x200c:
            linked = False
        joined = pictograph and current == "ZWJ"
        if current != "Extend":
            pictograph = current == "Extended_Pictographic"
        regional = regional + 1 if current == "Regional_Indicator" else 0
        previous = current
    stops.append(len(text))
    return stops


class TextEditor:
    """A Studio text field with a caret and Python string selection indices.

    Keep one editor per field. Pass events (including idle ticks, focus and
    blur) to handle, then redraw when it returns True. Only the focused editor
    handles keys. Runtime draws the menu above or below the visible selection.
    Use read_only=True for selectable labels, password=True for secrets.
    """

    def __init__(self, text="", *, read_only=False, password=False, focused=False, height=160):
        self.read_only, self.password = read_only, password
        self.height = max(120, height)
        self.focused = focused
        self._resume = False
        self._menu = False
        self._hold = None
        self.text = text

    @property
    def text(self):
        return self._text

    @text.setter
    def text(self, value):
        self._dismiss()
        self._text = value
        self._stops = _grapheme_stops(value)
        self._history = []
        self._top = 0
        self._anchor = self._caret = 0 if self.read_only else len(value)

    @property
    def caret(self):
        return self._caret

    @property
    def selection(self):
        return min(self._anchor, self._caret), max(self._anchor, self._caret)

    def select(self, start, end=None):
        """Snap a caret left and expand a nonempty range to whole graphemes."""
        self._dismiss()
        start = min(len(self.text), max(0, start))
        end = start if end is None else min(len(self.text), max(0, end))
        lo, hi = sorted((start, end))
        stops = self._stops
        a = stops[bisect_right(stops, lo) - 1]
        b = a if lo == hi else stops[bisect_left(stops, hi)]
        self._anchor, self._caret = (a, b) if start <= end else (b, a)

    def insert(self, text):
        """Use for an app's own keyboard. A paste is also one undoable edit."""
        return self._replace(*self.selection, text)

    def _replace(self, a, b, text):
        if self.read_only:
            return False
        if not text and a == b:
            return False
        if not self.password:
            self._history.append((self.text, self._anchor, self._caret))
            del self._history[:-16]
        self._text = self.text[:a] + text + self.text[b:]
        # Insertion or deletion can join clusters on opposite sides of the edit.
        self._stops = _grapheme_stops(self.text)
        self.select(self._stops[bisect_left(self._stops, a + len(text))])
        return True

    def undo(self):
        if self.read_only or self.password or not self._history:
            return False
        self._dismiss()
        self._text, self._anchor, self._caret = self._history.pop()
        self._stops = _grapheme_stops(self.text)
        return True

    def _actions(self):
        a, b = self.selection
        if self.text:
            if (a, b) != (0, len(self.text)):
                yield SELECT_ALL
            if not self.password:
                yield COPY_ALL
                if a < b:
                    yield COPY
                    if not self.read_only:
                        yield CUT
        if not self.read_only:
            yield PASTE
            if self._history and not self.password:
                yield UNDO

    def _edit(self, action, box):
        if action not in self._actions():
            return False
        if action == SELECT_ALL:
            self.select(0, len(self.text))
            self._show_menu(box)
            return True
        if action == UNDO:
            return self.undo()
        if action == PASTE:
            value = _clipboard()
            return bool(value) and self.insert(value)
        a, b = self.selection
        if not _clipboard(self.text if action == COPY_ALL else self.text[a:b]):
            return False
        return self.insert("") if action == CUT else True

    def _dismiss(self):
        self._hold = None
        if self._menu:
            self._menu = False
            sys_command("edit 0")

    def _show_menu(self, box):
        # The system decides whether Paste appears. No preflight read.
        mask = sum(1 << action for action in self._actions() if action not in (COPY_ALL, UNDO))
        spans = [span for _, _, _, span in self._lines(box) if span]
        if mask and spans:
            x0, y0, x1, y1 = zip(*spans)
            self._menu = sys_command(f"edit {mask} {min(x0)} {min(y0)} {max(x1)} {max(y1)}") == "ok"

    @staticmethod
    def _advance(f, cluster):
        if not f:
            return len(cluster) * 28 * 0.55
        return sum(f.size if isinstance(ch, int) else (f.glyphs.get(ch) or f.glyphs["?"])[0]
                   for ch in _emoji_units(cluster))

    def _lines(self, box):
        """Use cluster indices for layout and original string indices for editing."""
        from unicodedata import normalize
        x, y, w, h = box
        left, room = x + 32, max(1, w - 64)
        f = _face(28, False)
        starts, width = [0], 0.0
        parts = []
        stops = self._stops
        for i in range(len(stops) - 1):
            # Compose only for display. Clipboard and undo retain the input bytes.
            cluster = "•" if self.password else normalize("NFC", self.text[stops[i]:stops[i + 1]])
            if cluster in ("\r", "\n", "\r\n"):
                parts.append("")
                starts.append(i + 1)
                width = 0.0
                continue
            parts.append(cluster)
            advance = self._advance(f, cluster)
            if width + advance > room and i > starts[-1]:
                starts.append(i)
                width = 0.0
            width += advance
        count = max(1, (h - 32) // 40)
        active = bisect_right(starts, bisect_left(stops, self.caret)) - 1
        self._top = max(0, min(self._top, active, len(starts) - count), active - count + 1)
        top = y + (h - min(count, len(starts)) * 40) // 2
        a, b = (bisect_left(stops, pos) for pos in self.selection)
        for row in range(self._top, min(len(starts), self._top + count)):
            start = starts[row]
            stop = starts[row + 1] if row + 1 < len(starts) else len(parts)
            line = parts[start:stop]
            if line and not line[-1]:
                line.pop()  # a hard break belongs to the row but has no ink
            span = None
            if (a == b and row == active) or (a < stop and start < b):
                l = left + text_width("".join(line[:max(0, a - start)]), 28)
                r = left + text_width("".join(line[:b - start]), 28)
                span = (l, top, max(l + 3, r), top + 40)
            yield start, line, (left, top), span
            top += 40

    def draw(self, screen, box):
        """Draw into (x, y, width, height) in screen pixels, at least 120 high."""
        tile, chosen = rgb(240, 240, 240), rgb(199, 199, 199)
        screen.rect(*box, tile, radius=46)
        a, b = (bisect_left(self._stops, pos) for pos in self.selection)
        for start, line, (x, y), span in self._lines(box):
            top = y + (40 - screen.line_height(28)) // 2
            if self.focused and span and a != b:
                l, _, r, _ = span
                screen.rect(l, y, r - l, 40, chosen, radius=3)
                i, j = max(0, a - start), b - start
                screen.text(x, top, "".join(line[:i]), 28, BLACK, bg=tile)
                screen.text(l, top, "".join(line[i:j]), 28, BLACK, bg=chosen)
                screen.text(r, top, "".join(line[j:]), 28, BLACK, bg=tile)
            else:
                screen.text(x, top, "".join(line), 28, BLACK, bg=tile)
                if self.focused and span and not self.read_only:
                    screen.rect(span[0], y - 4, 3, 48, BLACK)

    def _hit(self, box, x, y):
        start, line, (left, _), _ = min(self._lines(box), key=lambda row: abs(row[2][1] + 20 - y))
        f = _face(28, False)
        for i, cluster in enumerate(line):
            advance = self._advance(f, cluster)
            if x < left + advance / 2:
                return self._stops[start + i]
            left += advance
        return self._stops[start + len(line)]

    def _long_press(self, at, box):
        a, b = self.selection
        if not (a <= at < b):
            stops = self._stops
            first = last = bisect_left(stops, at)
            if not self.password and not self.text[at:at + 1].isspace():
                while first and not self.text[stops[first - 1]].isspace():
                    first -= 1
                while last + 1 < len(stops) and not self.text[stops[last]].isspace():
                    last += 1
            self.select(stops[first], stops[last])
        self._show_menu(box)

    def timeout(self):
        """Pass as events(timeout=editor.timeout) to wake once for a hold."""
        if self._hold:
            return max(0, (self._hold[2] + _HOLD_US - time.monotonic_ns() // 1000) / 1_000_000)

    def handle(self, event, box):
        """Feed every event to each visible field, including hold timeouts."""
        if event and event.focus:
            self.focused = self.focused or self._resume
            self._resume = False
            return True
        if event and (event.kind in ("blur", "quit") or (event.down and not event.inside(*box))):
            redraw = self.focused
            self._resume = event.kind == "blur" and self.focused
            self.focused = False
            self._dismiss()
            return redraw
        if event and event.down:
            self._dismiss()
            self.focused = True
            self._hold = (event.x, event.y, event.t_us or time.monotonic_ns() // 1000)
            return True
        if not self.focused:
            return False
        if self._hold and (event is None or event.move or event.up):
            x, y, down = self._hold
            now = (event and event.t_us) or time.monotonic_ns() // 1000
            if event and (event.x - x) ** 2 + (event.y - y) ** 2 > 18 ** 2:
                self._hold = None
            elif now - down >= _HOLD_US:
                self._hold = None
                self._long_press(self._hit(box, x, y), box)
                return True
            elif event and event.up:
                self.select(self._hit(box, x, y))
                return True
        if event is None:
            return False
        if event.kind == "edit":
            self._menu = False
            self._hold = None
            return self._edit(event.code, box)
        if event.kind == "text" and 32 <= event.value <= 0x10FFFF and not 0xD800 <= event.value <= 0xDFFF:
            return self.insert(chr(event.value))
        if event.kind == "key" and event.pressed and not self.read_only:
            if event.code == 0x128:  # HID Enter
                return self.insert("\n")
            a, b = self.selection
            stops = self._stops
            if event.code in (0x150, 0x14F):  # HID Left, Right
                right = event.code == 0x14F
                if a != b:
                    self.select(b if right else a)
                else:
                    i = bisect_left(stops, a)
                    self.select(stops[min(i + 1, len(stops) - 1) if right else max(0, i - 1)])
                return True
            if event.code in (0x12A, 0x14C):  # HID Backspace, Delete
                if a == b:
                    i = bisect_left(stops, a)
                    if event.code == 0x12A and i:
                        a = stops[i - 1]
                    elif event.code == 0x14C and i + 1 < len(stops):
                        b = stops[i + 1]
                return self._replace(a, b, "")
        return False


# ---- The paired Agent's model ----

class AgentError(Exception):
    """A request to the Agent's model failed. `code`: 'unavailable' (no model
    on the Mac, or no Agent), 'offline' (the phone is not connected to the
    Mac), 'busy', 'denied' (the user said no to `llm`), 'too_large',
    'invalid', 'timeout' or 'failed'."""

    def __init__(self, code, message):
        super().__init__(message)
        self.code = code
        self.message = message


def _agent_open():
    """A connection to the Agent (/dev/violet/agent: the runtime connects the
    app to the Agent and tells it the app's name). Tests replace this."""
    if FAKE or _HOST_SESSION:
        raise AgentError("unavailable", "The Agent's model is only on the phone.")
    try:
        return os.open("/dev/violet/agent", os.O_RDWR)
    except PermissionError:
        raise AgentError("denied", "This app may not use the Agent's model (manifest 'caps: llm', and the user's yes).")
    except FileNotFoundError:
        raise AgentError("unavailable", "This phone has no Agent model service.")
    except ConnectionRefusedError:
        raise AgentError("unavailable", "The Agent is not running.")


def _write_all(fd, data):
    while data:
        n = os.write(fd, data)
        data = data[n:]


def _read_exact(fd, n):
    out = b""
    while len(out) < n:
        part = os.read(fd, n - len(out))
        if not part:
            raise AgentError("offline", "The Agent closed the connection.")
        out += part
    return out


def _image(img):
    """(type, width, height, bytes) for one image: JPEG or PNG bytes, or a
    (width, height, rgb_bytes) tuple of 8-bit RGB (the Agent scales it down)."""
    if isinstance(img, tuple):
        w, h, data = img
        data = bytes(data)
        if len(data) != w * h * 3:
            raise ValueError("an RGB image needs width * height * 3 bytes")
        return ("rgb", w, h, data)
    data = bytes(img)
    if data[:3] == b"\xff\xd8\xff":
        return ("jpeg", 0, 0, data)
    if data[:8] == b"\x89PNG\r\n\x1a\n":
        return ("png", 0, 0, data)
    raise ValueError("an image must be JPEG or PNG bytes, or (width, height, rgb_bytes)")


def llm(prompt, system=None, images=None, schema=None, max_tokens=None, on_status=None):
    """Ask the paired Mac's model (the one Violet Agent builds apps with).
    Needs `caps: llm` in manifest.txt; call violet.ask("llm") first.

    prompt: the question. system: extra instructions for this app's requests.
    images: JPEG/PNG bytes or (width, height, rgb_bytes) tuples, at most 4;
    keep them small, they travel to the Mac. schema: a JSON Schema (a dict);
    the answer is then the parsed JSON value matching it, else the text.
    on_status(message) hears progress. Raises AgentError.

        meal = violet.llm("2 eggs and toast with butter", schema={
            "type": "object", "required": ["kcal", "protein_g", "carbs_g", "fat_g"],
            "properties": {k: {"type": "number"} for k in ("kcal", "protein_g", "carbs_g", "fat_g")}})
    """
    pics = [_image(i) for i in (images or [])]
    header = {"prompt": prompt or ""}
    if system:
        header["system"] = system
    if schema is not None:
        header["schema"] = schema
    if max_tokens:
        header["max_tokens"] = int(max_tokens)
    header["images"] = [{"type": t, "width": w, "height": h, "bytes": len(d)} for t, w, h, d in pics]
    fd = _agent_open()
    try:
        body = json.dumps(header).encode()
        out = struct.pack("<I", len(body)) + body
        for _, _, _, d in pics:
            out += struct.pack("<I", len(d)) + d
        _write_all(fd, out)
        while True:
            (n,) = struct.unpack("<I", _read_exact(fd, 4))
            msg = json.loads(_read_exact(fd, n))
            t = msg.get("t")
            if t == "done":
                return msg.get("json", msg.get("text", "")) if schema is not None else msg.get("text", "")
            if t == "error":
                raise AgentError(msg.get("code", "failed"), msg.get("message", "The Agent could not answer."))
            if t == "status" and on_status:
                on_status(msg.get("message", ""))
    finally:
        os.close(fd)


def _data_dir():
    if FAKE:
        d = os.environ.get("VIOLET_FAKE_DATA") or os.path.join(os.environ.get("TMPDIR", "/tmp"), "violet-data")
        os.makedirs(d, exist_ok=True)
        return d
    if _HOST_SESSION:
        root = os.environ.get("VIOLET_HOST_DATA") or _HOST_SESSION
        d = os.path.join(root, "data")
        os.makedirs(d, exist_ok=True)
        return d
    return "/data"


def _app():
    """This app's name: NAME of /apps/NAME (or /apps/NAME/main.py)."""
    parts = os.path.abspath(sys.argv[0] if sys.argv and sys.argv[0] else "/").split("/")
    return parts[2] if len(parts) > 2 and parts[1] == "apps" else ""


def _file(name):
    """The file in /data for save(name): an app may keep files only under its
    own name (/data/APP or /data/APP.something), so other names get the
    app's name in front. Names in /data are kept up to 16 characters, so a
    longer one becomes APP. and a hash of the key (never a cut-off name,
    which two keys could share or another app could own)."""
    app = _app()
    if FAKE or not app:
        return name[:16]
    if name == app and len(app) <= 16:
        return app
    key = name[len(app) + 1:] if name.startswith(app + ".") else name
    full = app + "." + key
    if len(full) <= 16:
        return full
    room = 16 - len(app) - 1
    if room < 3:
        raise ValueError("violet: app name %r is too long to keep files (at most 12 characters)" % app)
    h = 0xcbf29ce484222325
    for b in key.encode():
        h = ((h ^ b) * 0x100000001b3) & 0xffffffffffffffff
    return app + "." + ("%016x" % h)[:room]


def save(name, value):
    """Keep a small JSON value across restarts (/data/APP.NAME, up to 4 KiB)."""
    with open(os.path.join(_data_dir(), _file(name)), "w") as f:
        json.dump(value, f, separators=(",", ":"))


def load(name, default=None):
    """What save(name, ...) kept, or default."""
    try:
        with open(os.path.join(_data_dir(), _file(name))) as f:
            return json.load(f)
    except (OSError, ValueError):
        return default


_audio = None


def play(pcm):
    """Queue 48 kHz stereo 16-bit PCM (bytes) on the speaker."""
    global _audio
    if FAKE:
        return
    if _audio is None:
        try:
            _audio = os.open("/dev/violet/audio", os.O_WRONLY)
        except PermissionError:
            # The app's manifest does not ask for audio-out: no sound, no crash.
            print("violet: no sound (add 'caps: audio-out' to manifest.txt)", flush=True)
            _audio = -1
    if _audio < 0:
        return
    sent = 0
    while sent < len(pcm):
        sent += os.write(_audio, pcm[sent:sent + 16384])


def beep(freq=880, ms=120, volume=0.3):
    """A short tone."""
    import math
    n = 48000 * ms // 1000
    amp = int(32767 * max(0.0, min(1.0, volume)))
    fade = max(1, min(n // 4, 480))
    frames = bytearray()
    step = 2 * math.pi * freq / 48000
    for i in range(n):
        env = min(1.0, i / fade, (n - i) / fade)
        s = int(amp * env * math.sin(step * i))
        frames += struct.pack("<hh", s, s)
    play(bytes(frames))


def log(*args):
    """A line in the phone's log (USB: moto-package open-log)."""
    print(*args, flush=True)


def https_request(method, url, body=b"", content_type="application/octet-stream"):
    """Return (HTTP status, body bytes). Requires the app's network permission.

    DNS, connection and certificate verification failures raise OSError. HTTP
    error responses still carry their status and body. Pass bytes for body.
    """
    if not ask("net"):
        raise PermissionError("network access denied")
    try:
        from _violet_https import request
    except ImportError as error:
        raise OSError("this Python runtime has no Violet HTTPS module") from error
    return request(method, url, content_type, body)


# ---- Crash-safe alternating journal ----

class Journal:
    """Crash-safe persistent state using alternating a/b slots with monotonic sequence numbers.

    A truncated or corrupted write to the active slot falls back to the last valid slot.
    """

    def __init__(self, key, default):
        self.key = key
        self._default = default
        self._slot_a = key[:10] + "_a"
        self._slot_b = key[:10] + "_b"
        self._seq = 0
        self._next_slot = 0
        self.data = self.load()

    def _copy(self, val):
        return json.loads(json.dumps(val))

    def load(self):
        best_seq = -1
        best_val = None
        best_idx = -1
        for idx, slot in enumerate((self._slot_a, self._slot_b)):
            rec = load(slot, None)
            if isinstance(rec, dict) and isinstance(rec.get("seq"), int) and "data" in rec:
                if rec["seq"] > best_seq:
                    best_seq = rec["seq"]
                    best_val = rec["data"]
                    best_idx = idx
        if best_val is not None:
            self._seq = best_seq
            self._next_slot = 1 - best_idx
            self.data = best_val
            return self.data
        self._seq = 0
        self._next_slot = 0
        self.data = self._copy(self._default)
        return self.data

    def save(self, value=None):
        if value is not None:
            self.data = value
        self._seq += 1
        slot = self._slot_b if self._next_slot else self._slot_a
        self._next_slot = 1 - self._next_slot
        save(slot, {"seq": self._seq, "data": self.data})
        return self.data


# ---- Declarative auto-layout UI ----

class _Widget:
    pass


class Label(_Widget):
    def __init__(self, text, size=40, color=None, bold=False, muted=False, center=True):
        self.text = str(text)
        self.size = size
        self.color = MUTED if muted else (INK if color is None else color)
        self.bold = bold
        self.center = center


class BigNumber(_Widget):
    def __init__(self, text, color=INK):
        self.text = str(text)
        self.color = color


class Button(_Widget):
    def __init__(self, label, on_tap=None, primary=False, bg=None, ink=None, height=130, size=40):
        self.label = str(label)
        self.on_tap = on_tap
        self.primary = primary
        self.bg = (ACCENT if primary else PANEL) if bg is None else bg
        self.ink = (BLACK if primary else INK) if ink is None else ink
        self.height = max(120, int(height))
        self.size = size


class Spacer(_Widget):
    def __init__(self, height=24):
        self.height = int(height)


class Canvas(_Widget):
    def __init__(self, height, draw_fn, on_tap=None):
        self.height = int(height)
        self.draw_fn = draw_fn
        self.on_tap = on_tap


class Card(_Widget):
    def __init__(self, *children, bg=PANEL, pad=28, gap=14):
        self.children = [c for c in children if c is not None]
        self.bg = bg
        self.pad = pad
        self.gap = gap


class Row(_Widget):
    def __init__(self, *children, gap=20):
        self.children = [c for c in children if c is not None]
        self.gap = gap


class Column(_Widget):
    def __init__(self, *children, gap=24):
        self.children = [c for c in children if c is not None]
        self.gap = gap


def _fit_size(text, max_w, preferred, bold=True):
    for sz in (preferred, 88, 64, 48, 40, 32, 24):
        if sz <= preferred and text_width(text, sz, bold) <= max_w:
            return sz
    return 24


def _measure(w, avail_w):
    if isinstance(w, Label):
        sz = _fit_size(w.text, avail_w, w.size, w.bold)
        return max(44, int(sz * 1.25))
    if isinstance(w, BigNumber):
        sz = _fit_size(w.text, avail_w, 96, True)
        return max(72, int(sz * 1.2))
    if isinstance(w, (Button, TextEditor)):
        return w.height
    if isinstance(w, Spacer):
        return w.height
    if isinstance(w, Canvas):
        return w.height
    if isinstance(w, Card):
        inner = avail_w - 2 * w.pad
        hs = [_measure(c, inner) for c in w.children]
        return 2 * w.pad + sum(hs) + w.gap * max(0, len(hs) - 1)
    if isinstance(w, Row):
        n = max(1, len(w.children))
        cw = (avail_w - w.gap * (n - 1)) // n
        return max((_measure(c, cw) for c in w.children), default=0)
    if isinstance(w, Column):
        hs = [_measure(c, avail_w) for c in w.children]
        return sum(hs) + w.gap * max(0, len(hs) - 1)
    return 0


def _render_widget(scr, w, x, y, width, bg, hits):
    if isinstance(w, TextEditor):
        w.draw(scr, (x, y, width, w.height))
        hits.append((x, y, width, w.height, w))
        return w.height
    if isinstance(w, Label):
        sz = _fit_size(w.text, width, w.size, w.bold)
        if w.center:
            scr.text_center(x, y, width, w.text, size=sz, color=w.color, bold=w.bold, bg=bg)
        else:
            scr.text(x, y, w.text, size=sz, color=w.color, bold=w.bold, bg=bg)
        return max(44, int(sz * 1.25))
    if isinstance(w, BigNumber):
        sz = _fit_size(w.text, width, 96, True)
        scr.text_center(x, y, width, w.text, size=sz, color=w.color, bold=True, bg=bg)
        return max(72, int(sz * 1.2))
    if isinstance(w, Button):
        sz = _fit_size(w.label, width - 24, w.size, True)
        scr.button(x, y, width, w.height, w.label, bg=w.bg, ink=w.ink, size=sz, bold=True)
        if w.on_tap is not None:
            hits.append((x, y, width, w.height, w.on_tap))
        return w.height
    if isinstance(w, Spacer):
        return w.height
    if isinstance(w, Canvas):
        if w.draw_fn is not None:
            w.draw_fn(scr, x, y, width, w.height)
        if w.on_tap is not None:
            hits.append((x, y, width, w.height, w.on_tap))
        return w.height
    if isinstance(w, Card):
        h = _measure(w, width)
        scr.rect(x, y, width, h, w.bg, radius=28)
        cy = y + w.pad
        inner = width - 2 * w.pad
        for c in w.children:
            cy += _render_widget(scr, c, x + w.pad, cy, inner, w.bg, hits) + w.gap
        return h
    if isinstance(w, Row):
        n = max(1, len(w.children))
        cw = (width - w.gap * (n - 1)) // n
        max_h = 0
        for i, c in enumerate(w.children):
            ch = _render_widget(scr, c, x + i * (cw + w.gap), y, cw, bg, hits)
            if ch > max_h:
                max_h = ch
        return max_h
    if isinstance(w, Column):
        cy = y
        for c in w.children:
            cy += _render_widget(scr, c, x, cy, width, bg, hits) + w.gap
        return max(0, cy - y - (w.gap if w.children else 0))
    return 0


class _UI:
    Label = Label
    TextEditor = TextEditor
    BigNumber = BigNumber
    Button = Button
    Spacer = Spacer
    Canvas = Canvas
    Card = Card
    Row = Row
    Column = Column

    @staticmethod
    def run(title, state, view_fn, tick=None, bg=BACKGROUND):
        """Run a declarative VioletOS Python app with automatic layout, header, and hit-testing."""
        scr = Screen()
        hits = []
        data = state.data if isinstance(state, Journal) else state

        def draw():
            hits.clear()
            scr.fill(bg)
            scr.header(title)
            root = view_fn(data)
            if root is not None:
                _render_widget(scr, root, 40, 260, W - 80, bg, hits)
            scr.show()

        def timeout():
            waits = [cb.timeout() for *_, cb in hits if isinstance(cb, TextEditor)]
            return min((t for t in [tick, *waits] if t is not None), default=None)

        draw()
        for e in events(timeout=timeout):
            redraw = (e is None and tick is not None) or (e and e.focus)
            for *box, cb in hits:
                if isinstance(cb, TextEditor) and cb.handle(e, box):
                    redraw = True
            if e and e.down:
                for hx, hy, hw, hh, cb in hits:
                    if not isinstance(cb, TextEditor) and e.inside(hx, hy, hw, hh):
                        cb()
                        redraw = True
                        break
            if redraw:
                draw()


ui = _UI()
