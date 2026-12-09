#!/usr/bin/env python3
"""Run a Faceplate application on this Mac, touch it, and keep its picture.

The applications are built for the host (VIOLET_MAC_HOST=1) and draw into a
720 x 1600 BGRA file inside a session folder; this script is the other end of
that session: the screen file, the touch events and the answers of
/dev/violet/sys, with the shared settings ("get" and "set") kept in memory.
It needs no emulator.

  tools/faceplate_host.py SCENE [SCENE ...]      draw the scenes, compare each with the handoff
  tools/faceplate_host.py --all                  every scene; one that fails is noted and the run goes on
  tools/faceplate_host.py --list

Pictures and measurements go to build/faceplate-host/. The top 72 rows are the
system band, which Display draws on the handset; they are left out of every
comparison.

  FACEPLATE_HOST_BIN   where the host build is (default build/open-cargo-host/release)
  FACEPLATE_HOST_OUT   where pictures and measurements.json go (default build/faceplate-host)

A scene whose picture the reference no longer has (withdrawn in a later round) is skipped
with a note. A picture is kept only after the application has presented and two reads of
the screen a moment apart are the same, so a frame still being drawn is never measured.
Beside exact equality each scene has a second figure: pixels within two levels of the
reference on every channel (a scrim rounded one level the other way is not a difference
anyone can see).
"""
import argparse
import json
import mmap
import os
from pathlib import Path
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time

ROOT = Path(__file__).resolve().parents[1]
W, H, BAND = 720, 1600, 72
# (absolute: an application is started from its session's own folder, so a path given relative
# to where the tool was run from would not be found)
BIN = Path(os.environ.get("FACEPLATE_HOST_BIN") or ROOT / "build/open-cargo-host/release").resolve()
OUT = Path(os.environ.get("FACEPLATE_HOST_OUT") or ROOT / "build/faceplate-host").resolve()
TOUCH_DOWN, TOUCH_MOVE, TOUCH_UP, LIFECYCLE, TEXT = 1, 2, 3, 7, 8
# How far a channel may be from the reference's and still count in `near_pixels_pct`.
NEAR = 2
# Reference pictures known to be wrong (the scene's own words say one thing, the picture
# shows another): their scores say nothing about the handset. Re-shoot them on the design side.
REFERENCE_DEFECTS = {
    "store-games": "the picture's own 'about' says one kind, Games, but it shows the Top tab and a ranked list",
    "owner-store-mix-games": "the browser scrolled the switch into view by moving the whole application 52 up (div.os-app at y -52, the key at the foot at 673 for 725): the phone shows the same page with everything 52 lower",
}


def reference_dir():
    # The pictures tools/faceplate_sync.py pinned last (build/faceplate-reference-current),
    # else a copy of the handoff at the round that is being built (for example
    # `git archive <commit> handoff/screens | tar -x -C build/faceplate-reference-0.19`)
    # comes before the design's working folder, whose pictures change as the design goes on.
    here = os.environ.get("FACEPLATE")
    for candidate in ([Path(here)] if here else []) + [ROOT / "build/faceplate-reference-current", ROOT / "build/faceplate-reference-e268069", ROOT / "build/faceplate-reference-0.19b", ROOT / "build/faceplate-reference-0.19", ROOT / "build/faceplate-reference-0.17", ROOT / "build/faceplate-reference-0.16", ROOT.parent / "faceplate", Path.home() / "Desktop/CLAUDE CODE/faceplate"]:
        if (candidate / "handoff/screens/index.json").exists():
            return candidate
    raise SystemExit("Set FACEPLATE to the faceplate repository")


class Session:
    """One application in front of an in-memory handset."""

    # every session not yet closed: a scene that fails half-way is cleaned up by the runner
    live = []

    def __init__(self, app, settings=None, data=None, catalog=None, env=None, files=None, answers=None):
        self.dir = Path(tempfile.mkdtemp(prefix="fph-", dir="/tmp"))
        self.child = None
        Session.live.append(self)
        self.data = Path(data) if data else self.dir / "store"
        (self.data / "data").mkdir(parents=True, exist_ok=True)
        # files the application finds in its /data when it starts: {name: text}
        for name, text in (files or {}).items():
            (self.data / "data" / name).write_text(text)
        (self.dir / "apps").mkdir()
        (self.dir / "tmp").mkdir()
        self.settings = dict(settings or {})
        # what /dev/violet/sys answers to a line beyond the fixed answers (a scene's own radio, its consents)
        self.answers = dict(answers or {})
        # what one application leaves for another in /tmp (a request to open, a draft for the
        # agent) is not part of a session: an earlier run must not reach into this one
        for left in ("/tmp/.faceplate-ask", "/tmp/.faceplate-open", "/tmp/.faceplate-suggestion", "/tmp/.faceplate-suggestion.dismiss"):
            Path(left).unlink(missing_ok=True)
        self.log = []
        self.opened = []
        self.presents = 0
        self.frame_ns = []
        self.frame_px = []
        self.catalog = catalog
        if catalog:
            (self.dir / "apps/.home").write_text("".join(f"{n}\t{t}\n" for n, t in catalog))
            for name, _ in catalog:
                (self.dir / "apps" / name).write_text("")
        fb = self.dir / "screen.bgra"
        with open(fb, "wb") as f:
            f.truncate(W * H * 4)
        self.fbfile = open(fb, "r+b")
        self.fb = mmap.mmap(self.fbfile.fileno(), W * H * 4)
        self.listen = {}
        for name in ("present", "events", "sys"):
            s = socket.socket(socket.AF_UNIX, socket.SOCK_STREAM)
            s.bind(str(self.dir / f"{name}.sock"))
            s.listen(4)
            self.listen[name] = s
        self.events = None
        self.alive = True
        for name, serve in (("present", self._present), ("events", self._events), ("sys", self._sys)):
            threading.Thread(target=self._accept, args=(name, serve), daemon=True).start()
        environment = dict(os.environ, VIOLET_HOST_SESSION=str(self.dir), VIOLET_HOST_DATA=str(self.data),
                           VIOLET_HOST_APP=app, DYLD_LIBRARY_PATH=str(BIN), **(env or {}))
        binary = {"notes": "faceplate-notes"}.get(app, app)
        self.child = subprocess.Popen([str(BIN / binary)], cwd=self.dir, env=environment,
                                      stdout=subprocess.PIPE, stderr=subprocess.STDOUT)
        threading.Thread(target=self._drain, daemon=True).start()
        deadline = time.time() + 8
        while self.events is None and time.time() < deadline:
            time.sleep(.01)
            if self.child.poll() is not None:
                break
        if self.events is None:
            time.sleep(.2)
            said = " | ".join(self.log[-4:])
            self.close()
            raise SystemExit(f"{app} did not start: " + said)
        self.focus()

    def _drain(self):
        for line in self.child.stdout:
            self.log.append(line.decode(errors="replace").rstrip())

    def _accept(self, name, serve):
        while self.alive:
            try:
                conn, _ = self.listen[name].accept()
            except OSError:
                return
            threading.Thread(target=serve, args=(conn,), daemon=True).start()

    def _present(self, conn):
        last = time.perf_counter_ns()
        while True:
            data = conn.recv(16, socket.MSG_WAITALL)
            if len(data) < 16:
                return
            now = time.perf_counter_ns()
            self.frame_ns.append(now - last)
            _, _, w, h = struct.unpack("<4I", data)
            self.frame_px.append(w * h)
            last = now
            self.presents += 1

    def _events(self, conn):
        self.events = conn
        while conn.recv(64):
            pass

    def _sys(self, conn):
        def exact(n):
            data = b""
            while len(data) < n:
                part = conn.recv(n - len(data))
                if not part:
                    raise EOFError
                data += part
            return data
        try:
            while True:
                size = struct.unpack("<I", exact(4))[0]
                line = exact(size).decode(errors="replace").strip()
                answer = self.answer(line).encode()
                conn.sendall(struct.pack("<I", len(answer)) + answer)
        except (EOFError, OSError):
            return

    def answer(self, line):
        words = line.split()
        if not words:
            return "error\n"
        if words[0] == "get" and len(words) == 2:
            return self.settings.get(words[1], "") + "\n"
        if words[0] == "set" and len(words) == 3:
            # The runtime's own limits (runtime/open/device.rs).
            if len(words[1]) > 24 or len(words[2]) > 64:
                return "error\n"
            self.settings[words[1]] = words[2]
            return "ok\n"
        if words[0] == "open":
            self.opened.append(words[1])
            return "ok\n"
        if words[0] == "log":
            self.log.append(line[4:])
            return "ok\n"
        fixed = {
            "time": "synced=1 age=0", "status": "listening=0 battery=91 wifi=up volume=12 headphones=0",
            "power": "battery=91 charge=discharging", "brightness": "66", "running": "",
            "wifi": "state=idle connected=1 ssid=53747564696f hosting=0 last=- keys=8 td=0",
            "notifications": "", "passcode": "set=0", "shield": "", "installed": "", "memory": "",
            "power accel": "x=0 y=0 z=980", "frames": "",
        }
        return self.answers.get(line, fixed.get(line, "ok")) + "\n"

    def send(self, kind, x=0, y=0, value=0, code=0):
        self.events.sendall(struct.pack("<QHHiii", 0, kind, code, int(x), int(y), int(value)))

    def focus(self):
        self.send(LIFECYCLE, value=1)

    def down(self, x, y):
        """Logical pixels, as in the handoff."""
        self.send(TOUCH_DOWN, x * 2, y * 2)

    def move(self, x, y):
        self.send(TOUCH_MOVE, x * 2, y * 2)

    def up(self, x, y):
        self.send(TOUCH_UP, x * 2, y * 2)

    def tap(self, x, y, hold=.06):
        self.down(x, y)
        time.sleep(hold)
        self.up(x, y)

    def drag(self, points, step=.016, hold=0.0, lift=True):
        (x, y), rest = points[0], points[1:]
        self.down(x, y)
        time.sleep(hold or step)
        for x, y in rest:
            self.move(x, y)
            time.sleep(step)
        if lift:
            self.up(x, y)

    def text(self, value):
        for ch in value:
            self.send(TEXT, value=ord(ch))
            time.sleep(.03)

    def settle(self, quiet=.35, limit=6.0):
        """Wait until the application has presented at least once and then nothing has been
        presented for `quiet` seconds."""
        end = time.time() + limit
        while self.presents == 0 and time.time() < end:
            time.sleep(.02)
        seen, since = self.presents, time.time()
        while time.time() < end:
            time.sleep(.02)
            if self.presents != seen:
                seen, since = self.presents, time.time()
            elif time.time() - since >= quiet:
                return
        return

    def wait(self, seconds):
        time.sleep(seconds)

    def picture(self):
        return bytes(self.fb[:])

    def steady(self, gap=.12, tries=12):
        """The screen once it holds still: two reads `gap` apart that are the same, with no
        present between them. The application draws straight into the shared screen, so a
        read taken while it is drawing would keep half a frame."""
        last, seen = self.picture(), self.presents
        for _ in range(tries):
            time.sleep(gap)
            now = self.picture()
            if now == last and self.presents == seen:
                return now
            last, seen = now, self.presents
        return last

    def close(self):
        if self not in Session.live:
            return
        Session.live.remove(self)
        self.alive = False
        if self.child:
            self.child.kill()
            self.child.wait()
        # (a session whose start failed half-way has only some of these)
        for s in getattr(self, "listen", {}).values():
            s.close()
        for f in (getattr(self, "fb", None), getattr(self, "fbfile", None)):
            if f:
                f.close()
        shutil.rmtree(self.dir, ignore_errors=True)


# ---------------------------------------------------------------- comparison

def compare(scene, raw, reference, out, picture=None):
    """Measure a native picture against the handoff: flat colours, the edges of boxes,
    and where text and pictures stand. Returns a record and writes the pair."""
    from PIL import Image, ImageChops, ImageDraw
    native = Image.frombytes("RGBA", (W, H), raw, "raw", "BGRA").convert("RGB")
    picture = picture or scene
    ref = Image.open(reference / f"{picture}.png").convert("RGB")
    info = json.loads((reference / f"{picture}.json").read_text())
    below = (0, BAND, W, H)
    difference = ImageChops.difference(ref.crop(below), native.crop(below))
    # (as every earlier run measured it, so the figures stay comparable: the difference seen
    # as one grey, in which one level of blue alone rounds away)
    diff = difference.convert("L").point(lambda v: 255 if v else 0)
    same = diff.histogram()[0] * 100 / ((H - BAND) * W)
    # and within NEAR levels on every channel: the largest of the three channels' differences
    r_, g_, b_ = difference.split()
    widest = ImageChops.lighter(ImageChops.lighter(r_, g_), b_)
    near = sum(widest.histogram()[:NEAR + 1]) * 100 / ((H - BAND) * W)
    npx, rpx = native.load(), ref.load()

    def rgb(text):
        import re
        m = re.fullmatch(r"rgb\((\d+), (\d+), (\d+)\)", text or "")
        return tuple(int(v) for v in m.groups()) if m else None

    faults = []
    edges = edge_total = flats = flat_total = 0
    for part in info["parts"]:
        if part["kind"] != "box" or part.get("opacity", 1) != 1:
            continue
        fill = rgb(part.get("fill"))
        if not fill:
            continue
        l, t, r, b = (round(v * 2) for v in (part["x"], part["y"], part["x"] + part["w"], part["y"] + part["h"]))
        if b <= BAND:
            continue
        mx, my = (l + r) // 2, (t + b) // 2
        for x, y, dx, dy in ((l, my, 1, 0), (r - 1, my, -1, 0), (mx, t, 0, 1), (mx, b - 1, 0, -1)):
            if not (3 <= x < W - 3 and BAND + 3 <= y < H - 3):
                continue
            at = lambda image, o: image[x + dx * o, y + dy * o]
            outside = at(rpx, -2)
            if outside == fill or at(rpx, -1) != outside or at(rpx, 0) != fill or at(rpx, 1) != fill:
                continue
            edge_total += 1
            ok = any(at(npx, s - 1) == outside and at(npx, s) == fill for s in (-1, 0, 1))
            edges += ok
            if not ok:
                faults.append(f"edge {part.get('part', '')} at {x},{y}: reference {outside}->{fill}, native {at(npx, -1)}->{at(npx, 0)}")
        # flat colour: every point of a coarse grid inside the box where the reference shows the fill
        for gx in range(l + 6, r - 5, max(8, (r - l) // 12)):
            for gy in range(max(t + 6, BAND), b - 5, max(8, (b - t) // 12)):
                if 0 <= gx < W and 0 <= gy < H and rpx[gx, gy] == fill:
                    flat_total += 1
                    if npx[gx, gy] == fill:
                        flats += 1
                    elif len(faults) < 60:
                        faults.append(f"colour {part.get('part', '')} at {gx},{gy}: reference {fill}, native {npx[gx, gy]}")

    def ink(image, box):
        crop = image.crop(box)
        colours = crop.getcolors(1 << 20)
        ground = max(colours)[1]
        far = ImageChops.difference(crop, Image.new("RGB", crop.size, ground)).convert("L")
        peak = far.getextrema()[1]
        if peak < 24:
            return None
        return far.point(lambda v: 255 if v > peak * .45 else 0).getbbox()

    placed = place_total = 0
    offsets = []
    for part in info["parts"]:
        if part["kind"] not in ("text", "icon", "dots") or part.get("opacity", 1) < .99:
            continue
        box = tuple(max(0, round(v * 2)) for v in (part["x"] - 2, part["y"] - 2, part["x"] + part["w"] + 2, part["y"] + part["h"] + 2))
        box = (box[0], max(box[1], BAND), min(box[2], W), min(box[3], H))
        if box[3] - box[1] < 4 or box[2] - box[0] < 4:
            continue
        a, n = ink(ref, box), ink(native, box)
        if a is None:
            continue
        place_total += 1
        name = part.get("text") or part.get("name")
        if n is None:
            faults.append(f"{part['kind']} “{name}” missing at {box[0]},{box[1]}")
            continue
        slack = 2 if part["kind"] == "text" else 1
        wide = max(slack, round((a[2] - a[0]) * .02) + slack)
        off = (n[0] - a[0], n[1] - a[1], n[2] - a[2], n[3] - a[3])
        offsets.append((part["kind"], part.get("size"), name, off))
        if abs(off[0]) <= slack and abs(off[1]) <= slack and abs(off[3]) <= slack and abs(off[2]) <= wide:
            placed += 1
        else:
            faults.append(f"{part['kind']} “{name}” off by left {off[0]} top {off[1]} right {off[2]} bottom {off[3]} device px")

    pair = Image.new("RGB", (W * 3 + 40, H), "white")
    pair.paste(ref, (0, 0))
    pair.paste(native, (W + 20, 0))
    marks = Image.new("RGB", (W, H), (255, 255, 255))
    marks.paste(Image.new("RGB", (W, H - BAND), (200, 30, 30)), (0, BAND), diff)
    pair.paste(marks, (2 * W + 40, 0))
    ImageDraw.Draw(pair).rectangle((W + 20, 0, 2 * W + 19, BAND - 1), outline=(120, 120, 120))
    out.mkdir(parents=True, exist_ok=True)
    native.save(out / f"{scene}-native.png")
    pair.save(out / f"{scene}-pair.png")
    record = dict(equal_pixels_pct=round(same, 2), near_pixels_pct=round(near, 2), edges=f"{edges}/{edge_total}", flat_colours=f"{flats}/{flat_total}",
                  placed=f"{placed}/{place_total}", faults=faults)
    if scene in REFERENCE_DEFECTS:
        record["reference_defect"] = REFERENCE_DEFECTS[scene]
    if os.environ.get("FACEPLATE_OFFSETS"):
        for kind, size, name, off in offsets:
            print(f"      {kind} {size or ''} “{str(name)[:28]}” left {off[0]:+d} top {off[1]:+d} right {off[2]:+d} bottom {off[3]:+d}")
    return record


def index(results):
    """One page with every pair that has been drawn and its numbers: build/faceplate-host/index.html."""
    from html import escape
    rows = []
    for scene in sorted(results):
        r = results[scene]
        if "equal_pixels_pct" not in r or not (OUT / f"{scene}-pair.png").exists():
            continue
        near = f' ({r["near_pixels_pct"]} % within {NEAR} levels)' if "near_pixels_pct" in r else ""
        defect = f'<br>The reference picture is wrong: {escape(r["reference_defect"])}' if r.get("reference_defect") else ""
        rows.append(f'<figure><a href="{escape(scene)}-pair.png"><img loading="lazy" src="{escape(scene)}-pair.png" alt="{escape(scene)}: reference, handset, differing pixels"></a>'
                    f'<figcaption><b>{escape(scene)}</b><br>{r["equal_pixels_pct"]} % equal pixels{near} · edges {r["edges"]} · flat colours {r["flat_colours"]} · placed {r["placed"]}'
                    f'{"<br>" + str(len(r["faults"])) + " differences listed in measurements.json" if r["faults"] else ""}{defect}</figcaption></figure>')
    (OUT / "index.html").write_text("""<!doctype html><html lang="en"><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Faceplate on VioletOS: reference and handset</title>
<style>body{margin:2rem;background:#e0dfd8;color:#1f1d1c;font:15px/1.4 system-ui,sans-serif}h1{font-weight:400}
main{display:grid;grid-template-columns:repeat(auto-fit,minmax(min(100%,420px),1fr));gap:1rem}figure{margin:0;padding:1rem;background:#f3f2ed;border-radius:8px}
img{display:block;width:100%;height:auto}figcaption{margin-top:.75rem}p{max-width:70ch}</style>
<h1>Faceplate on VioletOS</h1>
<p>Each picture is three screens side by side: the reference (handoff/screens), the handset's own drawing code run on the Mac
(tools/faceplate_host.py), and in red every pixel that differs. The top band (72 rows) is the system's and is not compared.
Edges: measured box edges that land within one device pixel. Flat colours: sample points inside boxes whose colour is equal.
Placed: text runs, icons and dot pictures whose drawn extent starts and ends where the reference's does.</p><main>"""
        + "\n".join(rows) + "</main></html>\n")


# ---------------------------------------------------------------- how much is drawn, and how often

def measure():
    """Drive a few movements and report what the application presented: how many frames,
    how far apart, and how much of the screen each one redrew. On the Mac the time between
    frames is the host's pacing (60 a second), not the handset's drawing time: what carries
    over to the handset is how much is redrawn, and how often."""
    import statistics
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import faceplate_scenes as scenes_file

    def run(label, app, settings, move, seconds=None):
        session = Session(app, settings=settings, catalog=scenes_file.CATALOG)
        try:
            session.settle()
            session.wait(.3)
            start = len(session.frame_ns)
            began = time.time()
            move(session)
            if seconds:
                session.wait(seconds)
            else:
                session.settle(quiet=.25)
            took = time.time() - began
            gaps = [ns / 1e6 for ns in session.frame_ns[start + 1:]]
            px = session.frame_px[start:]
        finally:
            session.close()
        if not px:
            print(f"{label}: nothing presented in {took:.1f} s")
            return
        gaps = gaps or [0]
        ranked = sorted(gaps)
        print(f"{label}: {len(px)} frames in {took:.1f} s · between frames median {statistics.median(gaps):.1f} ms, "
              f"95th {ranked[int(len(ranked) * .95) - 1]:.1f} ms, longest {ranked[-1]:.1f} ms · "
              f"redrawn per frame mean {100 * statistics.mean(px) / (W * H):.1f} %, most {100 * max(px) / (W * H):.1f} % of the screen")

    still = {"fp.reduce": "on"}
    run("Home at rest, icons moving (6 s)", "home", {}, lambda s: None, seconds=6)
    run("Home at rest, reduced motion (6 s)", "home", still, lambda s: None, seconds=6)
    run("Home, a tile pressed and let go beside it", "home", still, lambda s: (s.down(95, 300), s.wait(.2), s.move(95, 300), s.up(300, 700)))
    run("Home, pulled down for search and let go", "home", still, lambda s: s.drag([(180, 300 + 6 * i) for i in range(24)]))
    run("Home, pulled a little and let go (springs back)", "home", still, lambda s: s.drag([(180, 300 + 2 * i) for i in range(12)]))
    run("Home, scrolled (index layout)", "home", {**still, "fp.home": "index"}, lambda s: s.drag([(180, 600 - 10 * i) for i in range(30)]))
    run("Settings, the list scrolled", "settings", still, lambda s: s.drag([(180, 600 - 8 * i) for i in range(30)]))
    run("Settings, a page opened", "settings", still, lambda s: s.tap(180, 582))
    return 0


# ---------------------------------------------------------------- scenes

def scenes():
    """The scenes of tools/faceplate_scenes.py and of every tools/faceplate_scenes_*.py beside it."""
    import importlib
    here = Path(__file__).resolve().parent
    sys.path.insert(0, str(here))
    table = {}
    for file in sorted(here.glob("faceplate_scenes*.py")):
        module = importlib.import_module(file.stem)
        table.update(module.SCENES)
        # a scene the handoff has no picture of under its own name is measured on the one named
        REFERENCE_OF.update(getattr(module, "REFERENCE", {}))
    return table


# scene -> the handoff picture it is measured on, when that is not its own name
REFERENCE_OF = {}


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("scene", nargs="*")
    parser.add_argument("--list", action="store_true")
    parser.add_argument("--all", action="store_true")
    parser.add_argument("--measure", action="store_true", help="drive a few movements and report frames and redrawn area")
    parser.add_argument("--faults", type=int, default=12, help="how many faults to print per scene")
    args = parser.parse_args()
    if args.measure:
        return measure()
    table = scenes()
    if args.list:
        print("\n".join(table))
        return 0
    reference = reference_dir() / "handoff/screens"
    wanted = list(table) if args.all else args.scene
    unknown = [name for name in wanted if name not in table]
    if unknown:
        raise SystemExit(f"no such scene: {', '.join(unknown)} (see --list)")
    results_file = OUT / "measurements.json"
    results = json.loads(results_file.read_text()) if results_file.exists() else {}
    OUT.mkdir(parents=True, exist_ok=True)
    skipped, failed = [], []
    for name in wanted:
        # a picture withdrawn by a later round of the design: nothing to measure against
        picture = REFERENCE_OF.get(name, name)
        if not (reference / f"{picture}.png").exists() or not (reference / f"{picture}.json").exists():
            print(f"{name}: skipped, the reference has no picture of it (withdrawn)")
            results.pop(name, None)
            skipped.append(name)
            continue
        make = table[name]
        session = None
        try:
            session = make(Session)
            session.settle()
            raw = session.steady()
        except (Exception, SystemExit) as e:
            # one scene that cannot be drawn does not stop the others
            print(f"{name}: failed, {type(e).__name__}: {e}")
            if session:
                for line in session.log[-4:]:
                    print("   ", line)
            results[name] = dict(failed=f"{type(e).__name__}: {e}")
            failed.append(name)
            continue
        finally:
            if session:
                session.close()
            for left in list(Session.live):
                left.close()
        record = compare(name, raw, reference, OUT, picture)
        results[name] = record
        print(f"{name}: {record['equal_pixels_pct']}% equal ({record['near_pixels_pct']}% within {NEAR}) · edges {record['edges']} · colours {record['flat_colours']} · placed {record['placed']}"
              + (" · REFERENCE DEFECT" if "reference_defect" in record else ""))
        for fault in record["faults"][:args.faults]:
            print("   ", fault)
        if len(record["faults"]) > args.faults:
            print(f"    … {len(record['faults']) - args.faults} more")
        # kept after every scene, so a run that is stopped still leaves what it measured
        results_file.write_text(json.dumps(results, indent=1) + "\n")
    results_file.write_text(json.dumps(results, indent=1) + "\n")
    index(results)
    if skipped:
        print(f"skipped {len(skipped)} withdrawn: {', '.join(skipped)}")
    if failed:
        print(f"failed {len(failed)}: {', '.join(failed)}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
