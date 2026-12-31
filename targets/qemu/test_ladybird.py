"""The Ladybird browser (apps/open/ladybird) end to end in QEMU.

A small web server on the Mac stands in for two sites through the host relay
(VIOLET_NET_HOSTS): info.cern.ch, which the start page links to, and
typed.test. The test drives the app only through the touch screen and reads
its output from the guest's screen and the Open Runtime's log:

  1. A tile on Home opens Ladybird; the start page, parsed by Ladybird's HTML parser, draws.
  2. Tapping the start page's first link loads the "CERN" page over HTTP;
     its <style> sheet and table are applied (checked in the pixels).
  3. Tapping a relative link loads the second page from the right path.
  3b. In an image with the video decoder, a tapped link to an MP4 plays to
     its end: its decoder is a process of its own that gave up its powers
     (runtime/open/confine.rs), and its pictures are on the screen.
     VIOLET_TEST_CLIP names another file to play, for measuring.
  4. Back returns to the first page; dragging scrolls it.
  5. The address bar and on-screen keyboard load a typed URL.
  6. A site without HTTPS, typed without http://, gets an error page and no
     HTTP request until its Open Without Encryption key is tapped.
  7. With the Mac online, example.com loads over HTTPS with a verified certificate.
  8. Home returns to the Home app, and Violet Shield refused the browser nothing.

The test uses Home's layout to put Ladybird on the first tile.
The app archive is used unchanged.

`--arch aarch64` runs it on the AArch64 build of the system
(targets/qemu64/stack.py, `make qemu-image`).
"""

from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import os
import socket
import sys
import threading

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "targets/qemu"))
import home_grid
import run

FIRST = """<!doctype html>
<html><head><title>VioletOS Ladybird test</title>
<link rel=stylesheet href="style.css">
<style>
  body { background: #fffdf4; }
  .banner { background: #cc2266; color: white; padding: 12px; }
  table.grid td { border: 1px solid #ccc; }
  a.next { display: block; background: #00aa55; color: white; padding: 30px; text-decoration: none; }
  .tall { height: 40px; margin: 0 0 40px 0; }
</style></head>
<body>
<h1 class=banner>First page</h1>
<p>Parsed by <b>Ladybird</b> &amp; laid out on VioletOS.</p>
<p class=linked>Styled by a linked style sheet.</p>
<table class=grid><tr><td>1.</td><td>Narrow</td><td>A much wider cell with several words in it</td></tr></table>
<p><a class=next href="second.html?from=first">Go to the second page</a></p>
""" + "".join(f"<p class=tall>Paragraph {i} of the long page.</p>\n" for i in range(40)) + """
<p id=end style="background:#2255cc;color:white">The end of the first page.</p>
</body></html>
"""

SECOND = """<!doctype html><title>Second page</title>
<h1 style="background:#ee8800">Second page</h1><p>Reached by a relative link.</p>
<p><a style="display:block;background:#1188dd;color:white;padding:30px" href="clip.mp4">Play the clip</a></p>"""

LINKED_CSS = ".linked { background: #7744aa; color: white; }"

TYPED = """<!doctype html><title>Typed</title><h1>Typed address</h1>"""

SCRIPT = r'''#!/usr/bin/env python3
import json, mmap, os, re, struct, sys, time
ram = open(sys.argv[1], "r+b")
log = mmap.mmap(ram.fileno(), 0x10000, offset=0x49220000 - 0x40000000)
screen = mmap.mmap(ram.fileno(), 720 * 1600 * 4, offset=0x79450000 - 0x40000000, prot=mmap.PROT_READ)
ONLINE = os.environ["OPEN_ONLINE"] == "1"

def text():
    n = struct.unpack_from("<I", log, 4)[0]
    data = bytes(log[8:4096])
    if n <= len(data):
        return data[:n].decode(errors="replace")
    s = n % len(data)
    return (data[s:] + data[:s]).decode(errors="replace")
seen = ""
def everything():
    global seen
    t = text()
    for k in range(min(len(seen), len(t)), 0, -1):
        if seen.endswith(t[:k]):
            seen += t[k:]
            return seen
    seen += t
    return seen
def fail(why):
    print("ladybird test failed:", why, "\n--- log ---\n" + everything()[-4000:], file=sys.stderr)
    sys.exit(1)
def until(what, check, timeout=10.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.05)
    fail(what)
def touch(x, y):
    os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
def release():
    os.write(1, bytes(6))
def tap(x, y, pause=.35):
    touch(x, y); time.sleep(.15); release(); time.sleep(pause)
def pixel(x, y):
    return struct.unpack_from("<I", screen, (y * 720 + x) * 4)[0] & 0xffffff
def rows_with(color, y0=180, y1=1452, x=None):
    xs = range(0, 720, 8) if x is None else [x]
    return [y for y in range(y0, y1, 2) if any(pixel(px, y) == color for px in xs)]
def count(pattern):
    return len(re.findall(pattern, everything()))
def loaded(url, title):
    return re.search(r"ladybird: loaded " + re.escape(url) + r" status=200 .*title=" + re.escape(json.dumps(title)), everything())

# Address mode of the shared Faceplate keyboard (`OWN` and `keys_for` in apps/lib/violet/src/keyboard.rs).
KB_W, KB_H, KB_SAFE_BOTTOM = 360.0, 800.0, 12.0
KB_GAP, KB_SIDE, KB_KEY_H, KB_ROW_GAP, KB_PAD_TOP, KB_UNDER, KB_SIDE_KEY = 5.35, 6.0, 38.5, 10.0, 46.5, 51.5, 43.4
KB_KEY_W = (KB_W - 2.0 * KB_SIDE - 9.0 * KB_GAP) / 10.0
KB_TRAY_TOP = KB_H - (KB_PAD_TOP + 4.0 * KB_KEY_H + 3.0 * KB_ROW_GAP + KB_UNDER + KB_SAFE_BOTTOM)

def kb_layout(page):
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
            out[ch] = (round((x + KB_KEY_W / 2.0) * 2), round((row_y(r) + KB_KEY_H / 2.0) * 2))
            x += KB_KEY_W + KB_GAP
    side = KB_SIDE_KEY
    out["shift" if page == "letters" else ("symbols" if page == "numbers" else "numbers")] = (
        round((KB_SIDE + side / 2.0) * 2), round((row_y(2) + KB_KEY_H / 2.0) * 2)
    )
    x = KB_SIDE + 1.5 * (KB_KEY_W + KB_GAP)
    for ch in rows[2]:
        out[ch] = (round((x + KB_KEY_W / 2.0) * 2), round((row_y(2) + KB_KEY_H / 2.0) * 2))
        x += KB_KEY_W + KB_GAP
    out["back"] = (round((KB_W - KB_SIDE - side / 2.0) * 2), round((row_y(2) + KB_KEY_H / 2.0) * 2))
    wide = 2.5 * KB_KEY_W + 1.5 * KB_GAP
    out["mode"] = (round((KB_SIDE + wide / 2.0) * 2), round((row_y(3) + KB_KEY_H / 2.0) * 2))
    space_x = KB_SIDE + wide + KB_GAP
    space_w = KB_W - 2.0 * KB_SIDE - 2.0 * wide - 2.0 * KB_GAP - 2.0 * (KB_KEY_W + KB_GAP)
    out[" "] = (round((space_x + space_w / 2.0) * 2), round((row_y(3) + KB_KEY_H / 2.0) * 2))
    out["."] = (round((space_x + space_w + KB_GAP + KB_KEY_W / 2.0) * 2), round((row_y(3) + KB_KEY_H / 2.0) * 2))
    out["/"] = (round((space_x + space_w + 2.0 * KB_GAP + 1.5 * KB_KEY_W) * 2), round((row_y(3) + KB_KEY_H / 2.0) * 2))
    out["go"] = (round((KB_W - KB_SIDE - wide / 2.0) * 2), round((row_y(3) + KB_KEY_H / 2.0) * 2))
    return out

KB_PAGES = {p: kb_layout(p) for p in ("letters", "numbers", "symbols")}

def key(k, page):
    if k not in KB_PAGES[page]:
        fail(f"{k!r} is missing from the {page} address keyboard")
    x, y = KB_PAGES[page][k]
    tap(x, y, .25)

def type_address(text):
    old = everything().count("ladybird: editing address")
    tap(360, 124)
    until("address editing", lambda: everything().count("ladybird: editing address") > old)
    time.sleep(0.35)
    page = "letters"
    for k in text:
        if k in KB_PAGES[page]:
            key(k, page)
            continue
        if k in KB_PAGES["letters"]:
            if page != "letters":
                key("mode", page)
                page = "letters"
            key(k, page)
        elif k in KB_PAGES["numbers"]:
            if page == "letters":
                key("mode", page)
            elif page == "symbols":
                key("numbers", page)
            page = "numbers"
            key(k, page)
        elif k in KB_PAGES["symbols"]:
            if page == "letters":
                key("mode", page)
                page = "numbers"
            if page == "numbers":
                key("symbols", page)
                page = "symbols"
            key(k, page)
        else:
            fail(f"{k!r} cannot be typed on the address keyboard")
    key("go", page)

until("Open Runtime ready", lambda: "[open] ready" in everything(), 180)
time.sleep(3)
until("Home", lambda: "home: ready" in everything(), 180)
# Home shows Ladybird only to who asked for it: its layout, as a paired Mac sends it.
sys.path.insert(0, os.environ["VIOLET_TOOLS"])
import emulator_push
if not emulator_push.push(sys.argv[1], "data/home.layout", json.dumps({"order": ["ladybird"], "asked": ["ladybird"]}).encode()):
    fail("Home's layout was not taken")
# (A tap while Home takes the layout, or starts its other apps, opens nothing.)
for _ in range(12):
    time.sleep(2)
    open_icon("ladybird")
    deadline = time.monotonic() + 8
    while time.monotonic() < deadline and "started /apps/ladybird" not in everything():
        time.sleep(.1)
    if "started /apps/ladybird" in everything():
        break
    cancel_home_open()

# 1. The start page (Faceplate native about:home).
until("start page parsed", lambda: re.search(r"ladybird: loaded about:home status=200 elements=\d+ rules=\d+ links=\d+", everything()), 60)
print("start:", re.search(r"ladybird: starting.*", everything()).group(0), file=sys.stderr)
until("start page drawn", lambda: pixel(360, 124) != 0 and pixel(190, 476) != 0, 20)
time.sleep(0.3)

# 2. Quick Access tile 0 ("First Web Page" -> http://info.cern.ch/hypertext/WWW/TheProject.html).
tap(190, 476)
until("first page", lambda: loaded("http://info.cern.ch/hypertext/WWW/TheProject.html", "VioletOS Ladybird test"), 60)
until("first page drawn", lambda: len(rows_with(0xcc2266)) > 20 and len(rows_with(0x00aa55)) > 20, 20)
if not rows_with(0x7744aa):
    fail("the linked style sheet's background is not on screen")
if pixel(360, 1400) != 0xfffdf4:
    fail(f"page background is {pixel(360, 1400):06x}, not the style sheet's fffdf4")
print("first page:", re.findall(r"ladybird: loaded http://info.*", everything())[-1], file=sys.stderr)

# 3. A relative link.
green = rows_with(0x00aa55)
tap(360, green[len(green) // 2])
until("second page", lambda: loaded("http://info.cern.ch/hypertext/WWW/second.html?from=first", "Second page"), 60)
until("second page drawn", lambda: len(rows_with(0xee8800)) > 20, 20)

# 3b. A video.
until("the clip's link", lambda: len(rows_with(0x1188dd)) > 20, 20)
blue = rows_with(0x1188dd)
tap(110, blue[len(blue) // 2])  # on its words
until("the player", lambda: re.search(r"ladybird: video (start|requested)", everything()), 30)
if "ladybird: video requested" in everything():
    print("video: skipped (this image has no video decoder)", file=sys.stderr)
else:
    until("the video opens", lambda: re.search(r"ladybird: video opened \d+x\d+", everything()), 60)
    if not re.search(r"ladybird \(pid \d+\) is confined", everything()):
        fail("the video decoder did not give up its powers")
    if os.environ["OPEN_CLIP"] == "own":
        green = lambda p: (p >> 8 & 255) > 130 and (p >> 16) < 70 and (p & 255) < 100
        until("its pictures on the screen", lambda: any(green(pixel(x, y)) for y in range(200, 1400, 40) for x in (120, 600)), 60)
    until("the video played to its end", lambda: re.search(r"ladybird: video played (\d+) pictures", everything()), 240)
    print("video:", re.findall(r"ladybird: video (?:opened|played).*", everything()), file=sys.stderr)
# The player closes and the page is where it was.
tap(56, 124)
until("the player closes", lambda: "ladybird: video closed" in everything(), 20)
until("the page behind it", lambda: len(rows_with(0xee8800)) > 20, 20)

# 4. Back (bottom dock Back key at 88, 1516), then scroll by dragging.
before = count(r"ladybird: loaded http://info.cern.ch/hypertext/WWW/TheProject.html ")
tap(88, 1516)
until("back to the first page", lambda: count(r"ladybird: loaded http://info.cern.ch/hypertext/WWW/TheProject.html ") > before, 60)
until("first page drawn again", lambda: len(rows_with(0xcc2266)) > 20, 20)
touch(360, 1360); time.sleep(.2)
for y in range(1320, 300, -60):
    touch(360, y); time.sleep(.05)
time.sleep(.2); release()
until("scrolled", lambda: re.search(r"ladybird: scrolled to (\d+)", everything()), 10)
scrolled = int(re.findall(r"ladybird: scrolled to (\d+)", everything())[-1])
if scrolled < 500:
    fail(f"dragging 1000 pixels scrolled only {scrolled}")
until("banner scrolled away", lambda: len(rows_with(0xcc2266)) == 0, 10)
print(f"scroll: dragged to {scrolled}", file=sys.stderr)

# 5. The address bar and keyboard.
type_address("http://typed.test/form")
until("typed address", lambda: loaded("http://typed.test/form", "Typed"), 60)

# 6. A site that only speaks HTTP: Ladybird asks before it goes there.
type_address("typed.test/plain")
until("HTTPS error page", lambda: "ladybird: failed https://typed.test/plain" in everything(), 60)
time.sleep(1.5)
if loaded("http://typed.test/plain", "Plain"):
    fail("Ladybird went to HTTP without asking")
ground = pixel(8, 1300)
bottom = next((y for y in range(1440, 200, -2) if pixel(60, y) != ground), None)
if bottom is None:
    fail("the error page has no keys")
tap(360, bottom - 40)  # the lowest key: Open Without Encryption
until("HTTP as asked", lambda: loaded("http://typed.test/plain", "Plain"), 30)
print("http:", re.findall(r"ladybird: opening typed.test over HTTP.*", everything())[-1], file=sys.stderr)

# 7. HTTPS on the real web.
if ONLINE:
    type_address("example.com")
    until("example.com over HTTPS", lambda: loaded("https://example.com/", "Example Domain"), 90)
    print("https:", re.findall(r"ladybird: loaded https://example.com.*", everything())[-1], file=sys.stderr)
    # A large real page with linked style sheets. It depends on Wikipedia, so
    # it is reported, not required.
    type_address("en.m.wikipedia.org/wiki/html")
    deadline = time.monotonic() + 120
    while time.monotonic() < deadline and not re.search(r"ladybird: (loaded|failed) https://en(?:\.m)?\.wikipedia\.org/wiki/HTML", everything(), re.I):
        time.sleep(0.2)
    found = re.findall(r"ladybird: (?:loaded|failed) https://en(?:\.m)?\.wikipedia\.org/wiki/HTML.*", everything(), re.I)
    if found:
        print("wikipedia:", found[-1], file=sys.stderr)
    else:
        recent = [line for line in everything().splitlines() if "ladybird:" in line or "open" in line][-12:]
        print("wikipedia: no answer in 120 s; last log lines:\n  " + "\n  ".join(recent), file=sys.stderr)
else:
    print("https: skipped (the Mac is offline)", file=sys.stderr)

# 8. Home: a swipe up from the bottom edge, queued whole as in test_open_apps.py.
def swipe_home():
    contact = lambda y: bytes([9, 360 >> 4, y >> 4, ((360 & 15) << 4) | (y & 15), 1, 1])
    os.write(1, b"".join(contact(y) for y in range(1588, 599, -80)) + bytes(6))
leave_to_home(swipe_home)
pid = re.findall(r"started /apps/ladybird as pid (\d+)", everything())[-1]
refused = re.findall(rf"shield \d+: (?:denied|froze|ended|quarantined).*\bpid {pid}\b.*", everything())
if refused:
    fail(f"the Shield refused the browser: {refused}")
'''


CLIP = Path(os.environ.get("VIOLET_TEST_CLIP") or ROOT / "targets/qemu/fixtures/clip.mp4")


class Site(BaseHTTPRequestHandler):
    pages = {
        "/hypertext/WWW/TheProject.html": FIRST,
        "/hypertext/WWW/second.html?from=first": SECOND,
        "/hypertext/WWW/style.css": LINKED_CSS,
        "/form": TYPED,
        "/plain": "<!doctype html><title>Plain</title><h1>No HTTPS here</h1>",
    }
    requests = []

    def do_GET(self):
        Site.requests.append((self.headers.get("Host"), self.path))
        if self.path.endswith("/clip.mp4"):
            return self.clip()
        body = self.pages.get(self.path)
        if body is None:
            self.send_response(404)
            body = "<title>Not found</title><h1>Not found</h1>"
        else:
            self.send_response(200)
        data = body.encode()
        kind = "text/css" if self.path.endswith(".css") else "text/html; charset=utf-8"
        self.send_header("Content-Type", kind)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def clip(self):
        data = CLIP.read_bytes()
        first, _, last = self.headers.get("Range", "bytes=0-").removeprefix("bytes=").partition("-")
        first, last = int(first), min(int(last or len(data)), len(data) - 1)
        part = data[first:last + 1]
        self.send_response(206)
        self.send_header("Content-Type", "video/mp4")
        self.send_header("Content-Range", f"bytes {first}-{last}/{len(data)}")
        self.send_header("Content-Length", str(len(part)))
        self.end_headers()
        self.wfile.write(part)

    def log_message(self, *args):
        pass


def online():
    try:
        socket.create_connection(("example.com", 443), timeout=5).close()
        return True
    except OSError:
        return False


# AArch64 unless --arch aarch32 (the 32-bit image, make qemu32-image).
ARCH = sys.argv[2] if sys.argv[1:2] == ["--arch"] else "aarch64"
# What boots each architecture's image (tools/run.py boot_devices).
FILES = {"aarch32": ("zImage", "handoff.dtb", "entry.bin", "initfs.cpio"),
         "aarch64": ("qemu64.bin", "qemu64.json", "initfs.cpio")}

with TemporaryDirectory() as tmp:
    viewer = Path(tmp) / "input.py"
    viewer.write_text(SCRIPT)
    viewer.chmod(0o755)
    original = run.IMAGES[ARCH]
    if not (original / "initfs.cpio").exists():
        raise SystemExit("Build the QEMU image first (make " + ("qemu-image)." if ARCH == "aarch64" else "qemu32-image)."))
    server = ThreadingHTTPServer(("127.0.0.1", 0), Site)
    threading.Thread(target=server.serve_forever, daemon=True).start()
    port = server.server_address[1]
    image = Path(tmp) / "image"
    image.mkdir()
    for name in FILES[ARCH]:
        (image / name).symlink_to(original / name)
    os.environ["VIOLET_ARCH"] = ARCH
    if ARCH == "aarch32":
        run.IMAGE = image
    else:
        run.IMAGES[ARCH] = image
    cpio = (original / "initfs.cpio").read_bytes()
    viewer.write_text(home_grid.viewer(SCRIPT, cpio, ["ladybird"] + [n for n in home_grid.apps(cpio) if n != "ladybird"]))
    os.environ.update(
        VIOLET_TOOLS=str(ROOT / "tools"),
        OPEN_ONLINE="1" if online() else "0",
        OPEN_CLIP="other" if os.environ.get("VIOLET_TEST_CLIP") else "own",
        VIOLET_NET_HOSTS=json.dumps({"info.cern.ch": f"127.0.0.1:{port}", "typed.test": f"127.0.0.1:{port}"}),
    )
    status = run.main(str(viewer))
    server.shutdown()
    if status != 0:
        raise SystemExit(f"ladybird test failed (viewer status {status})")
    expected = {("info.cern.ch", "/hypertext/WWW/TheProject.html"), ("info.cern.ch", "/hypertext/WWW/style.css"), ("info.cern.ch", "/hypertext/WWW/second.html?from=first"),
                ("typed.test", "/form"), ("typed.test", "/plain")}
    missing = expected - set(Site.requests)
    if missing:
        raise SystemExit(f"the browser never requested {sorted(missing)}; it asked for {Site.requests}")
    print(("AArch64: " if ARCH == "aarch64" else "") + "Ladybird verified: start page, HTTP links, a linked style sheet, a relative link, back, scrolling, typed address, HTTP only when asked"
          + (", HTTPS" if os.environ["OPEN_ONLINE"] == "1" else ""))
