"""Runs one Violet Python app on the fake screen with a judge in control (play.py starts it).

    python play_driver.py APP.py        # PYTHONPATH holds violet.py, VIOLET_FAKE=1

It replaces violet.Screen with one that also records what is visible (texts,
buttons, rectangles, circles), violet.events with one that asks the judge for
each next action, the clock with a fake one (so timers run without waiting) and
violet.https_request with a fixture. One JSON line goes to the judge whenever
the app asks for its next event: what is on the screen now. The app's own
prints go to stderr.
"""
import json
import os
import random
import runpy
import sys
import time
import traceback
import zlib

_out = os.fdopen(os.dup(1), "w")
os.dup2(2, 1)
_in = os.fdopen(os.dup(0), "r")
sys.stdin = open(os.devnull)

import violet  # noqa: E402

MAX_ITEMS = 1500
TICKS = 30          # at most this many timeout ticks for one "idle"


def send(message):
    _out.write(json.dumps(message, separators=(",", ":")) + "\n")
    _out.flush()


def recv():
    line = _in.readline()
    return json.loads(line) if line.strip() else None


# ---- The clock: starts at a fixed time, moves only when the judge idles or the app sleeps ----

_clock = [1_800_000_000.0]


def _now():
    _clock[0] += 0.001      # so a loop that waits on the clock ends
    return _clock[0]


def _sleep(seconds):
    _clock[0] += max(0.0, float(seconds))


time.time = time.monotonic = time.perf_counter = _now
_localtime, _gmtime, _strftime = time.localtime, time.gmtime, time.strftime
time.localtime = lambda secs=None: _localtime(_now() if secs is None else secs)     # an alarm reads the wall clock
time.gmtime = lambda secs=None: _gmtime(_now() if secs is None else secs)
time.strftime = lambda fmt, t=None: _strftime(fmt, time.localtime() if t is None else t)
time.time_ns = time.monotonic_ns = time.perf_counter_ns = lambda: int(_now() * 1e9)
time.sleep = _sleep
random.seed(int(os.environ.get("VIOLET_PLAY_SEED", "7")))


# ---- The screen: what is visible, kept as [kind, label, x, y, w, h, color] ----

class R:
    items = []
    quiet = 0
    shows = 0
    screen = None
    focused = False
    done = False
    home = False
    urls = []
    beeps = 0
    written = []        # texts drawn since the last show()
    hidden = {}         # how much of each (by its place in `written`) later shapes cover, in pixels
    lost = []           # texts of the frame now on the screen that a later shape painted over: nobody ever saw them


def _add(kind, label, x, y, w, h, color=0):
    if R.quiet or len(R.items) >= MAX_ITEMS:
        return
    R.items.append([kind, label, int(x), int(y), int(w), int(h), int(color) & 0xFFFFFF])
    if kind == "text" and str(label).strip():
        R.written.append(R.items[-1])


def _cover(x, y, w, h):
    """Drop what a new rectangle paints over (items whose centre it covers)."""
    if R.quiet:
        return
    x, y, w, h = int(x), int(y), int(w), int(h)
    for n, i in enumerate(R.written):       # written and painted over before it was ever shown: half of its box or more
        across = min(x + w, i[2] + i[4]) - max(x, i[2])
        down = min(y + h, i[3] + i[5]) - max(y, i[3])
        if across > 0 and down > 0:
            R.hidden[n] = R.hidden.get(n, 0) + across * down        # by one shape or by several (a button on each side)
    R.items[:] = [i for i in R.items if not (x <= i[2] + i[4] / 2 < x + w and y <= i[3] + i[5] / 2 < y + h)]


def _painted():
    """Texts of this frame that later shapes painted over (half of the box or more) and nothing wrote again: a field
    drawn, then drawn once more with a border under the same words, shows them."""
    over = lambda n: R.hidden.get(n, 0) * 2 >= R.written[n][4] * R.written[n][5] > 0
    again = lambda a, b: (a[1] == b[1] and min(a[2] + a[4], b[2] + b[4]) > max(a[2], b[2])
                          and min(a[3] + a[5], b[3] + b[5]) > max(a[3], b[3]))
    out = []
    for n, i in enumerate(R.written):
        if over(n) and i[1] not in out and not any(again(i, later) and not over(m)
                                                   for m, later in enumerate(R.written[n + 1:], n + 1)):
            out.append(i[1])
    return out


class Screen(violet.Screen):
    def __init__(self):
        super().__init__()
        R.screen = self

    def fill(self, color):
        R.items.clear()
        R.written.clear()
        R.hidden.clear()
        return super().fill(color)

    def rect(self, x, y, w, h, color, radius=0):
        _cover(x, y, w, h)
        _add("rect", "", x, y, w, h, color)
        return super().rect(x, y, w, h, color, radius)

    def circle(self, cx, cy, r, color):
        _add("circle", "", cx - r, cy - r, 2 * r, 2 * r, color)
        return super().circle(cx, cy, r, color)

    def line(self, x0, y0, x1, y1, color, width=4):
        _add("line", "", min(x0, x1), min(y0, y1), abs(x1 - x0), abs(y1 - y0), color)
        R.quiet += 1
        try:
            return super().line(x0, y0, x1, y1, color, width)
        finally:
            R.quiet -= 1

    def text(self, x, y, s, size=40, color=violet.INK, bold=False, bg=None):
        _add("text", str(s), x, y, violet.text_width(str(s), size, bold), size, color)
        return super().text(x, y, s, size, color, bold, bg)

    def button(self, x, y, w, h, label, *args, **kwargs):
        _cover(x, y, w, h)
        _add("button", str(label), x, y, w, h)
        R.quiet += 1
        try:
            return super().button(x, y, w, h, label, *args, **kwargs)
        finally:
            R.quiet -= 1

    def show(self, *args, **kwargs):
        R.shows += 1
        R.lost, R.written, R.hidden = _painted(), [], {}
        return super().show(*args, **kwargs)


def observe():
    sig = zlib.crc32(json.dumps(R.items).encode(), zlib.crc32(R.screen.fb) if R.screen is not None else 0)
    return {"sig": f"{sig:08x}", "items": R.items, "shows": R.shows, "home": R.home, "urls": R.urls, "beeps": R.beeps, "lost": R.lost}


def _pixel(x, y):
    if R.screen is None or not (0 <= x < violet.W and 0 <= y < violet.H):
        return 0
    at = (int(y) * violet.W + int(x)) * 4
    b, g, r = R.screen.fb[at], R.screen.fb[at + 1], R.screen.fb[at + 2]
    return (r << 16) | (g << 8) | b


def _touch(kind, x, y):
    """The event, or None when the header's Home button took it."""
    e = violet.Event(kind, int(x), int(y))
    if violet._home_tap(e):
        R.home = True
        return None
    return e


def events(timeout=None):
    if R.done:
        raise SystemExit(0)
    if not R.focused:
        R.focused = True
        yield violet.Event("focus", value=1)
    while True:
        send(observe())
        act = recv()
        if act is None or act["a"] == "quit":
            R.done = True
            return
        if act["a"] == "px":
            send({"px": [_pixel(x, y) for x, y in act["pts"]]})
            continue
        if act["a"] == "idle":
            seconds = float(act["seconds"])
            if timeout is None:
                _clock[0] += seconds
                continue
            ticks = max(1, min(TICKS, round(seconds / max(timeout, 0.001))))
            for _ in range(ticks):
                _clock[0] += seconds / ticks
                yield None
            continue
        pts = act["pts"]
        _clock[0] += 0.05
        for n, (x, y) in enumerate(pts):
            kinds = ("down",) if n == 0 else ("move",)
            if n == len(pts) - 1:
                kinds += ("up",)
            for kind in kinds:
                e = _touch(kind, x, y)
                if e is not None:
                    yield e
        if timeout is not None:
            yield None


# ---- The network: a fixture, never the real one ----

def https_request(method, url, body=b"", content_type="application/octet-stream"):
    R.urls.append(str(url)[:300])
    fixture = json.loads(os.environ.get("VIOLET_PLAY_HTTP") or "null")
    if not fixture:
        raise OSError("offline (the judge's network is off)")
    for part, answer in fixture.get("rules", []):
        if part in str(url):
            return 200, answer.encode()
    return 200, fixture.get("default", "{}").encode()


violet.Screen = Screen
violet.events = events
violet.https_request = https_request


def _sound(*args, **kwargs):
    R.beeps += 1


violet.beep = violet.play = _sound
violet.home = lambda: setattr(R, "home", True)


def main():
    try:
        runpy.run_path(sys.argv[1], run_name="__main__")
        end = {"end": "exit"}
    except SystemExit as e:
        end = {"end": "exit"} if e.code in (None, 0) else {"end": "error", "error": f"the app exited with {e.code!r}"}
    except BaseException:
        end = {"end": "error", "error": traceback.format_exc()[-1500:]}
    end["last"] = observe()
    send(end)


if __name__ == "__main__":
    main()
