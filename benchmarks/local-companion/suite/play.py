"""Play a built Violet Python app on the fake screen, one tap at a time, and see what it shows.

A judge opens a Play on the app's source, taps, drags and lets time pass, and
after each step reads what is visible: every text and button with its box,
rectangles and circles, and pixel colours. Nothing here depends on how the app
names its functions or state. The app runs in a subprocess (play_driver.py),
with no network, writes allowed only in its data directory, and nothing under
/Users readable but itself, violet.py, this suite and its Python.
"""
from __future__ import annotations

import json
import os
import random
import re
import select
import struct
import subprocess
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
DRIVER = HERE / "play_driver.py"
W, H = 720, 1600
STEP_SECONDS = 20
NUMBER = re.compile(r"(?<![\w.])-?\d+(?:\.\d+)?")
WORD = re.compile(r"[^\W\d_]+")
_sandbox_works: bool | None = None


def stem(word: str) -> str:
    """A word without its plural ending, so "glass" and "glasses", "time" and "times", "penny" and "pennies" are one."""
    word = word.lower()
    if word.endswith("ies"):
        word = word[:-3] + "y"
    return word.rstrip("es") or word


def sandbox(data: Path, reads: list[Path]) -> list[str]:
    """The sandbox-exec prefix that keeps an app off the network and out of the disk (empty if it cannot run here).

    The app may write only in its data directory, and of people's files (/Users) read only `reads`."""
    global _sandbox_works
    q = lambda path: json.dumps(str(path))
    policy = ("(version 1)(allow default)(deny network*)"
              f"(deny file-write*)(allow file-write* (subpath {q(data)}))"
              '(deny file-read-data (subpath "/Users"))'
              + "".join(f"(allow file-read-data (subpath {q(path)}))" for path in [data, *reads] if str(path).startswith("/Users/")))
    prefix = ["/usr/bin/sandbox-exec", "-p", policy]
    if _sandbox_works is None:
        try:
            _sandbox_works = subprocess.run(prefix + ["/usr/bin/true"], capture_output=True, timeout=10).returncode == 0
        except (OSError, subprocess.SubprocessError):
            _sandbox_works = False
    return prefix if _sandbox_works else []


def source_of(path: Path) -> tuple[str, str]:
    """(Python source, manifest text) of a program as ./build writes it (the manifest, its length, "VMF1" at the end)."""
    raw = Path(path).read_bytes()
    manifest = ""
    if raw.endswith(b"VMF1") and len(raw) >= 6:
        (n,) = struct.unpack("<H", raw[-6:-4])
        manifest = raw[-6 - n:-6].decode(errors="replace")
        raw = raw[:-6 - n]
    return raw.decode(errors="replace"), manifest


class Play:
    """One run of an app. After every step: items, sig, changed; error is set when the app raised or hung."""

    def __init__(self, main: Path, data: Path, *, violet_dir: Path | None = None,
                 python: str = "/opt/homebrew/bin/python3.12", http: dict | None = None, seed: int = 7):
        data = Path(data).resolve()
        data.mkdir(parents=True, exist_ok=True)
        env = dict(PATH="/opt/homebrew/bin:/usr/bin:/bin", HOME=str(data), TMPDIR=str(data),
                   PYTHONPATH=str(Path(violet_dir or REPO / "apps/lib/python").resolve()), PYTHONDONTWRITEBYTECODE="1",
                   VIOLET_FAKE="1", VIOLET_FAKE_DATA=str(data), VIOLET_PLAY_SEED=str(seed),
                   VIOLET_PLAY_HTTP=json.dumps(http) if http else "")
        self._stderr = tempfile.TemporaryFile()
        main, violet_dir = Path(main).resolve(), Path(violet_dir or REPO / "apps/lib/python").resolve()
        reads = [main.parent, violet_dir, HERE, Path(python).resolve().parents[1]]
        self.proc = subprocess.Popen(sandbox(data, reads) + [python, str(DRIVER), str(main)], cwd=data, env=env,
                                     stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self._stderr)
        self._buffer = b""
        self.items: list[list] = []
        self.sig = ""
        self.changed = False
        self.error: str | None = None
        self.ended = False
        self.hung = False
        self.home = False
        self.urls: list[str] = []
        self.beeps = 0          # sounds the app has made
        self.lost: list[str] = []       # texts the frame on the screen drew and then painted over
        self.shows = 0
        self.steps = 0
        self._quitting = False
        self._read()

    # The pipe
    def _line(self) -> dict | None:
        while b"\n" not in self._buffer:
            if not select.select([self.proc.stdout], [], [], STEP_SECONDS)[0]:
                self.hung = True
                self._stop(f"the app did not come back for its next event within {STEP_SECONDS} s (hung)")
                return None
            chunk = os.read(self.proc.stdout.fileno(), 1 << 16)
            if not chunk:
                self._stop("the app's process died: " + self._tail())
                return None
            self._buffer += chunk
        line, self._buffer = self._buffer.split(b"\n", 1)
        return json.loads(line)

    def _tail(self) -> str:
        self._stderr.seek(0)
        return self._stderr.read().decode(errors="replace")[-600:].strip()

    def _stop(self, error: str | None) -> None:
        self.ended = True
        if error and self.error is None:
            self.error = error
        if self.proc.poll() is None:
            self.proc.kill()
        self.proc.wait()
        self.proc.stdin.close()
        self.proc.stdout.close()

    def _read(self) -> None:
        message = self._line()
        if message is None:
            return
        if "end" in message:
            obs = message["last"]
            error = message.get("error") if message["end"] == "error" else None
            self._stop(error or (None if self._quitting else "the app ended by itself while it was being used"))
        else:
            obs = message
        self.changed = obs["sig"] != self.sig
        self.sig, self.items = obs["sig"], obs["items"]
        self.home, self.urls, self.shows, self.lost = obs["home"], obs["urls"], obs["shows"], obs.get("lost", [])
        self.beeps = obs.get("beeps", 0)

    def _act(self, action: dict) -> bool:
        if self.ended:
            self.changed = False
            return False
        self.steps += 1
        try:
            self.proc.stdin.write((json.dumps(action) + "\n").encode())
            self.proc.stdin.flush()
        except OSError:
            self._stop("the app's process died: " + self._tail())
            return False
        self._read()
        return self.changed

    # Steps; each returns whether the screen changed
    def tap(self, x: float, y: float) -> bool:
        """A finger only reaches the screen: a tap beside it (on a key drawn off the edge) does not happen."""
        if not (0 <= int(x) < W and 0 <= int(y) < H):
            self.changed = False
            return False
        return self._act({"a": "touch", "pts": [[int(x), int(y)]]})

    def drag(self, x0: float, y0: float, x1: float, y1: float, steps: int = 8) -> bool:
        pts = [[min(W - 1, max(0, int(x0 + (x1 - x0) * i / steps))), min(H - 1, max(0, int(y0 + (y1 - y0) * i / steps)))]
               for i in range(steps + 1)]
        return self._act({"a": "touch", "pts": pts})

    def idle(self, seconds: float) -> bool:
        """Let this much time pass on the app's clock (it gets its timeout ticks)."""
        return self._act({"a": "idle", "seconds": seconds})

    def pixels(self, points: list[tuple[float, float]]) -> list[int]:
        """The 0xRRGGBB colour at each point."""
        if self.ended:
            return [0] * len(points)
        self.proc.stdin.write((json.dumps({"a": "px", "pts": [[int(x), int(y)] for x, y in points]}) + "\n").encode())
        self.proc.stdin.flush()
        answer = self._line()
        if answer is None or "px" not in answer:
            return [0] * len(points)
        self._read()
        return answer["px"]

    def close(self) -> None:
        """End the app the way the fake screen does (its event loop finishes); a failure to end cleanly is an error."""
        if not self.ended:
            self._quitting = True
            self._act({"a": "quit"})
            self._stop(None if self.ended else "the app kept asking for events after they ended")
        self._stderr.close()

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        self.close()

    # What is visible
    @property
    def alive(self) -> bool:
        return not self.ended and self.error is None

    def labelled(self) -> list[list]:
        """Texts and buttons that say something, buttons first."""
        said = [i for i in self.items if i[0] in ("button", "text") and i[1].strip()]
        return sorted(said, key=lambda i: i[0] != "button")

    def texts(self) -> list[str]:
        return [i[1].strip() for i in self.items if i[0] in ("button", "text") and i[1].strip()]

    def said(self, pattern: str) -> list[str]:
        return [t for t in self.texts() if re.search(pattern, t, re.I)]

    def find(self, pattern: str, exact: bool = False) -> tuple[int, int] | None:
        """The centre of the first text or button matching the pattern: as its whole label, else (unless exact) any part.
        One whose centre is off the screen is not found: nobody can read or press it."""
        for match in (re.fullmatch,) if exact else (re.fullmatch, re.search):
            for kind, label, x, y, w, h, _ in self.labelled():
                if not (0 <= x + w // 2 < W and 0 <= y + h // 2 < H):
                    continue
                if match(pattern, label.strip(), re.I) and not (label.strip().endswith("Home") and y < 150):
                    return x + w // 2, y + h // 2
        return None

    def tap_text(self, pattern: str, exact: bool = False) -> bool:
        """Tap that text or button; False when nothing matches."""
        at = self.find(pattern, exact)
        if at is None:
            return False
        self.tap(*at)
        return True

    def numbers(self) -> list[float]:
        """Every number on the screen in drawing order, without a keypad's own digit keys."""
        texts = self.texts()
        keys = {t for t in texts if len(t) == 1 and t.isdigit()}
        keypad = len(keys) >= 8
        return [float(n) for t in texts if not (keypad and t in keys) for n in NUMBER.findall(t.replace(",", ""))]

    def counts(self) -> dict[tuple, float]:
        """Every number on the screen by what it belongs to, in drawing order: {(its text with "#" for each number
        and each word cut to its stem, which text of that wording, which number in it): value}. A line added to a
        history, or a text that comes and goes, leaves the other numbers their names (their places in numbers()
        move), and a count keeps its name when its word follows it ("1 glass", "2 glasses")."""
        texts = self.texts()
        keys = {t for t in texts if len(t) == 1 and t.isdigit()}
        keypad = len(keys) >= 8
        out, met = {}, {}
        for t in texts:
            found = NUMBER.findall(t.replace(",", ""))
            if not found or (keypad and t in keys):
                continue
            label = WORD.sub(lambda m: stem(m.group()), NUMBER.sub("#", t.replace(",", "")))
            met[label] = met.get(label, -1) + 1
            for k, n in enumerate(found):
                out[label, met[label], k] = float(n)
        return out

    def boxes(self, least: int = 40) -> list[tuple[int, int, int, int]]:
        """Boxes a finger could aim at: buttons, rectangles and circles of at least this size, smaller than the screen."""
        out = []
        for kind, _, x, y, w, h, _ in self.items:
            if kind in ("button", "rect", "circle") and w >= least and h >= least and w * h < W * H * 0.6 and y >= 150:
                out.append((x, y, w, h))
        return out

    def cells(self, least: int = 4) -> list[tuple[int, int]]:
        """Centres of the largest set of same-sized boxes (a board's cells), by rows; [] if fewer than `least`."""
        groups: dict[tuple[int, int], set] = {}
        for x, y, w, h in self.boxes(30):
            if w <= W // 2 and 0.5 <= w / h <= 2:
                groups.setdefault((round(w / 6), round(h / 6)), set()).add((x + w // 2, y + h // 2))
        best = max(groups.values(), key=len, default=set())
        if len(best) < least:
            return []
        return sorted(best, key=lambda c: (round(c[1] / 20), c[0]))

    def targets(self, lattice: tuple[int, int] = (6, 10)) -> list[tuple[int, int]]:
        """Where to try tapping: every labelled thing and box, then a lattice over the screen below the header."""
        seen, out = set(), []
        home = [i for i in self.items if i[0] == "button" and i[1].endswith("Home") and i[3] < 150]
        for i in self.labelled():
            if i not in home:
                out.append((i[2] + i[4] // 2, i[3] + i[5] // 2))
        out += [(x + w // 2, y + h // 2) for x, y, w, h in self.boxes()]
        cols, rows = lattice
        out += [(int((c + 0.5) * W / cols), int(240 + (r + 0.5) * (H - 260) / rows)) for r in range(rows) for c in range(cols)]
        keep = []
        for x, y in out:
            key = (x // 24, y // 24)
            if key not in seen and 0 <= x < W and 150 <= y < H:
                seen.add(key)
                keep.append((x, y))
        return keep

    def region(self, x: int, y: int) -> tuple:
        """The smallest box under a point (so many taps on one button count once), or the point itself."""
        under = [b for b in self.boxes(20) if b[0] <= x < b[0] + b[2] and b[1] <= y < b[1] + b[3]]
        return min(under, key=lambda b: b[2] * b[3]) if under else (x // 60, y // 60)


def responsive(play: Play, limit: int = 160) -> list[tuple[int, int]]:
    """Tap every target once; the points whose tap changed the screen, one per region."""
    hit: dict[tuple, tuple[int, int]] = {}
    for x, y in play.targets()[:limit]:
        if not play.alive:
            break
        region = play.region(x, y)
        if region not in hit and play.tap(x, y):
            hit[region] = (x, y)
    return list(hit.values())


def monkey(play: Play, taps: int = 60, seed: int = 11) -> None:
    """Seeded random play: taps on what is visible and anywhere, a few drags, a little waiting."""
    rng = random.Random(seed)
    for n in range(taps):
        if not play.alive:
            return
        targets = play.targets((4, 6))
        x, y = rng.choice(targets) if rng.random() < 0.8 else (rng.randrange(W), rng.randrange(150, H))
        if n % 15 == 14:
            x2, y2 = rng.choice(targets)
            play.drag(x, y, x2, y2)
        elif n % 20 == 19:
            play.idle(1.5)
        else:
            play.tap(x, y)
