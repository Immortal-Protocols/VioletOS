"""The walkthrough: vague spoken asks, built by the companion's local builder, then played by a judge.

Each ask is what a person says to the phone ("Build a solitaire app for me?").
The builder (violet_builder.harness.build_app_local) gets only those words. The
judge then plays the built app on the fake screen (play.py) and checks that it
is that app: tic tac toe marks stay put and the game ends with a winner, a tip
calculator's tip is the bill times the percent, solitaire cards hold still
until one is moved. An app that only runs (a counter called Solitaire, cards
that reshuffle at every tap) fails, and so does another ask's app.

Checks are hard (seen from the screen alone, whatever the code looks like) or
soft (they assume more: a label, a rule, a tidy drawing). An app passes hard
when every hard check holds, and soft when every soft check holds too. A board
game may be for two people or against the phone: its judge reads the marks on
the board, not whose turn a tap was. A Rust app cannot be played yet: it is
only checked to run, and reported apart.

    python3.12 walkthrough.py --build-port 18182 --out results.jsonl
    python3.12 walkthrough.py --judge tictactoe fixtures/tictactoe.py      # no model: judge a file
    python3.12 walkthrough.py --list
"""
from __future__ import annotations

import argparse
import json
import os
import random
import re
import shutil
import statistics
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass
from pathlib import Path
from typing import Callable

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE))

from play import H, NUMBER, W, Play, monkey, responsive, source_of  # noqa: E402

OVER = r"\b(wins?|won|winner|draw|tied?|loses?|lost|game over|victory|solved|cleared|boom|exploded|you got it|well done)\b"
START = r"start|begin|go\b|play|resume|▶"
JUDGE_SECONDS = 240     # the longest one app is judged for


class Report:
    """The checks one app got."""

    def __init__(self):
        self.checks: list[dict] = []

    def _add(self, name, ok, soft, detail):
        self.checks.append({"name": name, "ok": bool(ok), "soft": soft, "detail": str(detail)[:200]})

    def hard(self, name: str, ok, detail=""):
        self._add(name, ok, False, detail)

    def soft(self, name: str, ok, detail=""):
        self._add(name, ok, True, detail)

    def count(self, soft: bool) -> tuple[int, int]:
        mine = [c for c in self.checks if c["soft"] == soft]
        return sum(c["ok"] for c in mine), len(mine)

    @property
    def hard_ok(self) -> bool:
        ok, n = self.count(False)
        return n > 0 and ok == n

    @property
    def soft_ok(self) -> bool:
        ok, n = self.count(True)
        return self.hard_ok and ok == n

    def failed(self) -> list[str]:
        return [("~" if c["soft"] else "") + c["name"] for c in self.checks if not c["ok"]]


class Stuck(Exception):
    """The app hung, or judging it took longer than any working app needs: stop judging it."""


class App:
    """A built Python app and somewhere to run it. play("x") twice is a relaunch on the same saved state."""

    def __init__(self, main: Path, tmp: Path, *, manifest: str = "", violet_dir: Path | None = None,
                 python: str = "/opt/homebrew/bin/python3.12", budget: float = JUDGE_SECONDS):
        self.main, self.tmp, self.manifest, self.violet_dir, self.python = Path(main), Path(tmp), manifest, violet_dir, python
        self._n = 0
        self._plays: list[Play] = []
        self._end = time.monotonic() + budget

    def play(self, data: str | None = None, **kw) -> Play:
        hung = next((p.error for p in self._plays if p.hung), None)
        if hung:        # one hang costs play.STEP_SECONDS; a judge that relaunches must not pay it again and again
            raise Stuck(hung)
        if time.monotonic() > self._end:
            raise Stuck("judging this app took too long; the reference apps take a few seconds")
        if data is None:
            self._n += 1
            data = f"fresh-{self._n}"
        self._plays.append(Play(self.main, self.tmp / data, violet_dir=self.violet_dir, python=self.python, **kw))
        return self._plays[-1]


# ---- What judges share ----

def fresh(p: Play, before: list[str]) -> list[str]:
    return [t for t in p.texts() if t not in before]


def over(p: Play, before: list[str], words: str = OVER) -> list[str]:
    """Texts that were not there when the game began and announce its end."""
    return [t for t in fresh(p, before) if re.search(words, t, re.I)]


def poke(p: Play, pattern: str) -> tuple[int, int]:
    """Tap the control the pattern names, else the largest button, else the middle of the screen. Returns where the
    last tap went.

    Words that name the action but do nothing when tapped are a hint about something else ("Tap the card to flip
    it"): then the largest box drawn is tapped, and nothing more is tried (a judge that taps around until something
    changes takes a solitaire for a deck of flashcards)."""
    at = p.find(pattern)
    if at:
        p.tap(*at)
        boxes = [i for i in p.items if i[0] in ("rect", "circle") and i[3] >= 150 and i[4] * i[5] < W * H * 0.6]
        if boxes and p.alive and not p.changed:
            _, _, x, y, w, h, _ = max(boxes, key=lambda i: i[4] * i[5])
            at = (x + w // 2, y + h // 2)
            p.tap(*at)
        return at
    buttons = [i for i in p.items if i[0] == "button" and not (i[1].endswith("Home") and i[3] < 150)]
    at = (W // 2, H // 2)
    if buttons:
        _, _, x, y, w, h, _ = max(buttons, key=lambda i: i[4] * i[5])
        at = (x + w // 2, y + h // 2)
    p.tap(*at)
    return at


def words(texts: list[str]) -> tuple[str, ...]:
    """Texts without their digits, so a count going up is not a new result."""
    return tuple(w for w in (re.sub(r"\d+", "", t).strip() for t in texts) if w)


def control(app: App, pattern: str) -> tuple[int, int]:
    """Where to tap for the app's one action (flip, roll, ask). Apps name it differently or not at all ("tap the
    ball"), so each likely place is tried in a game of its own: the control the pattern names, the largest circle,
    the largest button, the middle of the screen. The one that brings up the most different screens wins."""
    with app.play() as p:
        places = [p.find(pattern)]
        for kind in ("circle", "button"):
            found = [i for i in p.items if i[0] == kind and not (i[1].endswith("Home") and i[3] < 150)]
            if found:
                _, _, x, y, w, h, _ = max(found, key=lambda i: i[4] * i[5])
                places.append((x + w // 2, y + h // 2))
        places.append((W // 2, H // 2))
    places = list(dict.fromkeys(at for at in places if at))
    if len(places) == 1:
        return places[0]

    def variety(at) -> int:
        with app.play() as p:
            seen = set()
            for _ in range(6):
                p.tap(*at)
                p.idle(2)
                seen.add((words(p.texts()), tuple(tuple(i[2:]) for i in p.items if i[0] in ("rect", "circle", "line"))))
            return len(seen)

    return max(places, key=variety)      # the first of equals: the named control


def run_clock(p: Play) -> None:
    """Get the app's clock going: its start control, or nothing if time already shows, or the first tap that does it."""
    if p.tap_text(START) or p.idle(2):
        return
    for x, y in p.targets((3, 4))[:12]:
        p.tap(x, y)
        if p.idle(2):
            return


def spots(app: App, least: int) -> list[tuple[int, int]]:
    """A board's cells: its drawn boxes, or else the places that answer a tap."""
    with app.play() as p:
        cells = p.cells(least)
        return cells if cells else responsive(p)


def grid(app: App, cols: int, rows: int) -> list[tuple[int, int]]:
    """Centres of a cols x rows board by rows: its drawn cells, or else the area that answers a first tap, cut evenly."""
    with app.play() as p:
        cells = p.cells(cols * rows)
        if len(cells) == cols * rows:
            return cells
        named = [i for i in p.items if i[0] == "button" and i[1].strip()]
    hits, p = [], app.play()
    for r in range(9):
        for c in range(6):
            x, y = int((c + 0.5) * W / 6), int(260 + (r + 0.5) * 140)
            if any(i[2] <= x < i[2] + i[4] and i[3] <= y < i[3] + i[5] for i in named):
                continue
            if p.tap(x, y) or not p.alive:      # a move was made: the next point gets a new game
                hits.append((x, y))
                p.close()
                p = app.play()
    p.close()
    if len(hits) < 4:
        return []
    x0, x1 = min(x for x, _ in hits) - 60, max(x for x, _ in hits) + 60
    y0, y1 = min(y for _, y in hits) - 70, max(y for _, y in hits) + 70
    return [(int(x0 + (c + 0.5) * (x1 - x0) / cols), int(y0 + (r + 0.5) * (y1 - y0) / rows))
            for r in range(rows) for c in range(cols)]


def raising_taps(p: Play, limit: int = 40) -> dict[tuple[int, int], tuple]:
    """Where a tap raises a number on the screen: {point: which numbers went up (their names in Play.counts, in
    drawing order)}. Numbers the tap brought with it (a new line in a history) are not ones it raised."""
    out = {}
    for x, y in p.targets((4, 6))[:limit]:
        if not p.alive:
            break
        before = p.counts()
        p.tap(x, y)
        after = p.counts()
        up = tuple(k for k, value in after.items() if k in before and value > before[k])
        if up:
            out[(x, y)] = up
    return out


def explore(app: App, read: Callable[[Play], set]) -> set:
    """Everything `read` finds on the screen over two sessions: a number typed then every control once, and seeded random taps."""
    seen = set()
    with app.play() as p:
        seen |= read(p)
        for key in "45":
            p.tap_text(key, exact=True)
            seen |= read(p)
        for x, y in p.targets((4, 6))[:50]:
            p.tap(x, y)
            seen |= read(p) | worked_out(p, read)
    with app.play() as p:
        rng = random.Random(6)
        for _ in range(80):
            if not p.alive:
                break
            p.tap(*rng.choice(p.targets((4, 6))))
            seen |= read(p) | worked_out(p, read)
    return seen


def worked_out(p: Play, read: Callable[[Play], set]) -> set:
    """What the screen shows once its Calculate button is tapped, in an app that answers only then
    (the local model built a tip calculator that clears its answer at every key)."""
    return read(p) if p.alive and p.tap_text(r"calculate|compute|convert|work it out|^=$", exact=False) else set()


def patch(p: Play, x: float, y: float, reach: int = 60) -> tuple:
    """What is drawn around a point, whatever drew it: the colours on a fine lattice, and the words centred there
    (a workspace without the phone's font draws no glyphs)."""
    steps = range(-reach, reach + 1, 8)
    said = tuple(i[1] for i in p.items if i[0] in ("text", "button")
                 and abs(i[2] + i[4] / 2 - x) <= reach and abs(i[3] + i[5] / 2 - y) <= reach)
    return tuple(p.pixels([(x + dx, y + dy) for dy in steps for dx in steps])), said


def comes_back(seq: list) -> bool:
    """Does some value show, give way to another, and show again? (A die's faces do; a count or a clock does not.)"""
    last = {}
    for n, value in enumerate(seq):
        if last.get(value, n - 1) != n - 1:
            return True
        last[value] = n
    return False


def followed(facts: set) -> int:
    """How many different inputs one place on the screen showed with its right result in one other place.
    facts: (input, result, where the input is, where the result is). Chance pairs do not stay in place."""
    places: dict[tuple, tuple[set, set]] = {}
    for value, result, at, to in facts:
        values, results = places.setdefault((at, to), (set(), set()))
        values.add(value)
        results.add(result)
    return max((min(len(v), len(res)) for v, res in places.values()), default=0)


def _overlap(a: list[str], b: list[str]) -> float:
    return len(set(a) & set(b)) / max(1, len(set(a) | set(b)))


def remembers(app: App, name: str, use: Callable[[Play], object] | None = None) -> tuple[bool, str]:
    """Does a relaunch show what the last session left? Tried after three seeded sessions of random use, and after
    `use`: the judge's own way of using this kind of app, for one that random taps do not get anywhere with (a list
    whose items are typed on a keyboard and then confirmed)."""
    with app.play(name + "-fresh") as p:
        new = (p.sig, p.texts())
    sessions = [(f"{taps} taps", lambda p, taps=taps: monkey(p, taps, seed=taps)) for taps in (6, 10, 14)]
    if use:
        sessions.append(("using it", use))
    tried = 0
    for n, (what, session) in enumerate(sessions):
        with app.play(f"{name}-{n}") as p:
            session(p)
            left = (p.sig, p.texts())
            alive = p.alive
        if not alive or left[0] == new[0]:
            continue
        tried += 1
        with app.play(f"{name}-{n}") as p:
            back = (p.sig, p.texts())
        if back[0] == left[0] or (_overlap(back[1], left[1]) >= 0.8 and _overlap(back[1], left[1]) > _overlap(back[1], new[1])):
            return True, f"a relaunch after {what} showed the same screen"
    if not tried:
        return False, "no session changed the screen, so there was nothing to remember"
    return False, f"after {tried} sessions that changed the screen, a relaunch looked new again"


# ---- Judges, one per kind of app ----

WON = r"\b(wins?|won|winner|loses?|lost|victory|beats?)\b"
THREES = ((0, 1, 2), (3, 4, 5), (6, 7, 8), (0, 3, 6), (1, 4, 7), (2, 5, 8), (0, 4, 8), (2, 4, 6))
FOURS = tuple(tuple((row + k * dr) * 7 + col + k * dc for k in range(4)) for row in range(6) for col in range(7)
              for dr, dc in ((0, 1), (1, 0), (1, 1), (1, -1)) if 0 <= row + 3 * dr < 6 and 0 <= col + 3 * dc < 7)


def lined(now: list, empty: list, lines: tuple) -> bool:
    """Is some line of the board all one mark? now/empty: what each cell shows (a patch, or a colour) and showed bare."""
    def mark(i):
        if now[i] == empty[i]:
            return None
        said = now[i][1] if isinstance(now[i], tuple) else ()
        return tuple(t.strip().upper() for t in said) or now[i]      # its letter if it has one: a winning line may be lit up
    return any(mark(line[0]) is not None and len({mark(i) for i in line}) == 1 for line in lines)


def says_won(p: Play, start: list[str]) -> bool:
    return any(re.search(WON, t, re.I) for t in over(p, start))


def tictactoe(app: App, r: Report) -> None:
    """Two people taking turns, or one against the phone: after a tap the phone may answer with a mark of its own."""
    cells = grid(app, 3, 3)
    r.hard("board", len(cells) == 9, f"found {len(cells)} cells")
    if len(cells) != 9:
        return
    look = lambda p: [patch(p, *c) for c in cells]
    with app.play() as p:
        start, moves = p.texts(), 0
        empty, marked, tapped = look(p), [], 0
        for c in cells:
            moves += p.tap(*c)
            tapped += 1
            if len(marked) < 3:
                marked.append(patch(p, *cells[0]))
            if over(p, start):
                break
        filled = sum(a != b for a, b in zip(look(p), empty))
        bare = [j + 1 for j, (a, b) in enumerate(zip(look(p), empty)) if a == b and j < tapped]
        # The shortest game is five marks: five taps by two people, three when the phone answers each one.
        r.hard("takes moves", moves >= 3 and filled >= 5, f"{moves} taps on cells changed the board; {filled} cells are marked at the end")
        stay = len(marked) == 3 and empty[0] not in marked
        gone = f"cells {bare} were tapped in turn and are empty when the game ends" if bare and p.alive else ""
        r.hard("ends", over(p, start), f"after filling the board: {fresh(p, start)[:4]}")
        r.soft("marks", {t.upper() for t in p.texts()} >= {"X", "O"}, "X and O are drawn as text")
    with app.play() as p:       # a cell that has a mark is taken: a tap on it changes nothing on the board
        p.tap(*cells[0])
        taken = look(p)
        p.tap(*cells[0])
        if p.alive and taken[0] != empty[0] and look(p) != taken:
            gone = gone or "a second tap on the first cell, which had a mark, changed the board"
    # Whoever plays the other mark, a win is said exactly when three of one mark line up, in every game. The first
    # order is a top row for X when two people play; against the phone the three orders end in different lines.
    orders = ((0, 3, 1, 4, 2, 5, 6, 7, 8), (4, 0, 8, 2, 6, 1, 3, 5, 7), (8, 7, 6, 5, 4, 3, 2, 1, 0))
    wins, odd, stops = 0, "", None
    for n, order in enumerate(orders):
        with app.play() as p:
            start, empty, now, won = p.texts(), look(p), [], False
            for i in order:
                was = now
                p.tap(*cells[i])
                now = look(p)
                wiped = [j for j in range(9) if was and was[j] != empty[j] and now[j] == empty[j]]
                if wiped and p.alive:
                    gone = gone or f"game {n + 1}: a tap on cell {i} emptied cell {wiped[0]}, which had a mark"
                if says_won(p, start) != lined(now, empty, THREES):
                    odd = odd or (f"game {n + 1}: after a tap on cell {i} it says {over(p, start)[:2]} with "
                                  f"{'a' if lined(now, empty, THREES) else 'no'} line of three on the board")
                if over(p, start) or not p.alive:
                    won = says_won(p, start)
                    break
            wins += won
            free = [c for c, a, b in zip(cells, now, empty) if a == b]
            if won and free and stops is None:
                sig = p.sig
                p.tap(*free[0])
                stops = p.sig == sig
            if n == len(orders) - 1:
                r.hard("marks stay", stay and not gone, gone or "the first cell tapped is drawn differently from an empty "
                       "one two moves later, a tap on it then changes nothing, and in three games no cell that had a "
                       "mark is empty again")
                r.soft("three in a row wins", wins and not odd, odd or f"{wins} of {len(orders)} games were won: {fresh(p, start)[:4]}")
                if stops is not None:
                    r.soft("stops after a win", stops, "a tap on an empty cell after the win")
                if p.tap_text(r"new|reset|restart|again|clear"):
                    r.soft("restarts", not over(p, start) and p.tap(*cells[0]), "after the new-game control, a cell takes a move")
                else:
                    r.soft("restarts", False, "no new-game control")


def connect4(app: App, r: Report) -> None:
    """Two people taking turns, or one against the phone."""
    with app.play() as p:
        cells = p.cells(30)
    xs = sorted({round(x / 12) * 12 for x, _ in cells})
    if len(xs) != 7:
        xs = [int((c + 0.5) * W / 7) for c in range(7)]
    y = statistics.median(y for _, y in cells) if cells else 800
    top, bottom = (min(c[1] for c in cells) - 40, max(c[1] for c in cells) + 40) if cells else (260, 1500)
    column = lambda p, x: tuple(p.pixels([(x, yy) for yy in range(int(top), int(bottom), 16)]))
    with app.play() as p:
        empty = column(p, xs[0])
        p.tap(xs[0], y)
        own = column(p, xs[0])
        p.tap(xs[6], y)
        p.tap(xs[5], y)
        stay = own != empty and column(p, xs[0]) != empty
    board = len(cells) == 42 and len({round(x / 12) for x, _ in cells}) == 7
    if board:       # a disc falls: the first one in a column is drawn in its lowest cell
        with app.play() as p:
            bare = p.pixels(cells)
            p.tap(xs[0], y)
            first = [n for n, (a, b) in enumerate(zip(p.pixels(cells), bare)) if a != b and abs(cells[n][0] - xs[0]) < 30]
            r.hard("discs fall", 35 in first, f"a disc dropped in the empty first column changed its cells {[n // 7 + 1 for n in first]} "
                   "(counted from the top; the lowest is 6)")
            # The next disc there lands on it (on the phone's, if the phone answered in this column): the column has
            # one disc more, none of them over an empty cell. A lit-up last disc may look different; it is still there.
            mine = [n for n in range(42) if abs(cells[n][0] - xs[0]) < 30]
            discs = lambda: [n // 7 + 1 for n, colour in zip(mine, p.pixels([cells[n] for n in mine])) if colour != bare[n]]
            one = discs()
            p.tap(xs[0], y)
            two = discs()
            if 35 in first and p.alive:
                r.hard("discs stack", len(two) > len(one) and two == list(range(7 - len(two), 7)),
                       f"rows of the first column with a disc (the lowest is 6): {one} after one drop there, {two} after a second")
    with app.play() as p:
        start, rng, drops, bare, gone = p.texts(), random.Random(4), 0, p.pixels(cells), ""
        now = bare
        for n in range(60):
            was = now
            drops += p.tap(rng.choice(xs), y)
            now = p.pixels(cells)
            wiped = [j for j in range(len(cells)) if was[j] != bare[j] and now[j] == bare[j]]
            if wiped and p.alive:
                gone = gone or f"drop {n + 1} emptied a cell that had a disc"
            if over(p, start):
                break
        r.hard("discs stay", stay and not gone, gone or "a disc dropped in the first column is drawn there two drops later, "
               "and in a whole game no cell that had a disc is empty again")
        # The shortest game is seven discs: seven taps by two people, four when the phone answers each one.
        if cells:
            discs = sum(a != b for a, b in zip(p.pixels(cells), bare))
            r.hard("drops discs", drops >= 4 and discs >= 7, f"{drops} taps on columns changed the board; {discs} discs are on it at the end")
        else:       # no cells to count discs in: taps that changed the screen, fewer if the game then ended
            r.hard("drops discs", drops >= 7 or (drops >= 4 and over(p, start)), f"{drops} taps on columns changed the board")
        r.hard("ends", over(p, start), f"after {drops} discs: {fresh(p, start)[:4]}")
    with app.play() as p:
        start, early, bare, odd, won = p.texts(), False, p.pixels(cells), "", False
        for n in range(7):
            p.tap(xs[0] if n % 2 == 0 else xs[3], y)
            early = early or (n < 6 and bool(over(p, start)))
            if board and says_won(p, start) != lined(p.pixels(cells), bare, FOURS):
                odd = odd or f"after {n + 1} taps it says {over(p, start)[:2]} with {'a' if lined(p.pixels(cells), bare, FOURS) else 'no'} line of four"
        if not board:       # the discs cannot be read: this passes only when two people take turns
            r.soft("four in a column wins", over(p, start) and not early, f"{fresh(p, start)[:4]}")
            return
        # Whoever drops the other colour, a win is said exactly when four of one colour line up.
        for n in range(60):
            if over(p, start) or not p.alive:
                break
            p.tap(xs[n * 3 % 7], y)
            if says_won(p, start) != lined(p.pixels(cells), bare, FOURS):
                odd = odd or f"it says {over(p, start)[:2]} with {'a' if lined(p.pixels(cells), bare, FOURS) else 'no'} line of four"
        r.soft("four in a row wins", says_won(p, start) and not odd, odd or f"a game played to its end: {fresh(p, start)[:4]}")


def tip(app: App, r: Report) -> None:
    def facts(p):
        """(bill, tip, where the bill is, where the tip is, percent, total shown?) wherever the screen shows tip = bill x percent."""
        texts = [t for t in p.texts() if not re.fullmatch(r"[+\-−]\s*\$?[\d.]+", t)]
        if len({t for t in texts if len(t) == 1 and t.isdigit()}) >= 8:
            texts = [t for t in texts if not (len(t) == 1 and t.isdigit())]      # a keypad's own keys
        found = [(float(m.group(1)), bool(m.group(2))) for t in texts
                 for m in re.finditer(r"(\d+(?:\.\d+)?)\s*(%?)", t.replace(",", ""))]
        money = [(n, v) for n, (v, percent) in enumerate(found) if not percent]
        pcts = [(n, v) for n, (v, percent) in enumerate(found) if percent] or money
        out = set()
        for ib, bill in money:
            for ip, pct in pcts:
                if bill <= 0 or not 0 < pct <= 50 or ip == ib:
                    continue
                want = bill * pct / 100
                for it, t in money:
                    close = 0.5 if t == int(t) and want != int(want) else 0.006
                    if t > 0 and it not in (ib, ip) and abs(t - want) <= close:
                        out.add((bill, t, ib, it, pct, any(abs(total - bill - t) <= 0.011 for _, total in money)))
        return out

    seen = explore(app, facts)
    r.hard("works out the tip", seen, f"the screen showed a tip equal to bill x percent: {sorted(f[:2] + f[4:5] for f in seen)[:2]}")
    most = followed({f[:4] for f in seen})
    r.hard("follows the bill", most >= 2, f"{most} different bills gave a right tip in the same place")
    r.soft("percent choice", len({f[4] for f in seen}) >= 2, "a right tip at two different percents")
    r.soft("total", any(f[5] for f in seen), "bill + tip is shown too")


def converter(app: App, r: Report) -> None:
    right = lambda a, b: a > 0 and abs(b - a * 1.609344) <= 0.006 * b + 0.006
    screens = explore(app, lambda p: {tuple(p.numbers())})
    # Miles in one place and kilometres in another, on most screens: a chance pair among other numbers does not last.
    best, shown = 0, []
    for i in range(max(map(len, screens), default=0)):
        for j in range(max(map(len, screens), default=0)):
            both = {(n[i], n[j]) for n in screens if len(n) > max(i, j) and n[i] > 0}
            hits = {(a, b) for a, b in both if right(a, b)}
            count = min(len({a for a, _ in hits}), len({b for _, b in hits}))
            if i != j and len(hits) * 2 >= len(both) and count > best:
                best, shown = count, sorted(hits)[:2]
    r.hard("converts", best >= 1, f"miles and kilometres 1 : 1.609 in the same two places: {shown}")
    r.hard("follows input", best >= 2, f"{best} different distances converted right there")


def calculator(app: App, r: Report) -> None:
    def work(keys: list[str], want: float) -> tuple[bool, str]:
        with app.play() as p:
            for key in keys:
                if not p.tap_text(key, exact=True):
                    return False, f"no key {key}"
            return want in p.numbers(), f"shows {p.numbers()[:4]}"

    with app.play() as p:
        digits = [d for d in "0123456789" if p.find(d, exact=True)]
    r.hard("digit keys", len(digits) == 10, f"keys {''.join(digits)}")
    r.hard("adds", *work(["7", r"\+", "5", "="], 12))
    r.hard("multiplies", *work(["9", r"[x×*·]", "8", "="], 72))
    r.soft("divides", *work(["9", "6", r"[÷/]", "4", "="], 24))
    r.soft("subtracts", *work(["9", "3", r"[-−–]", "2", "8", "="], 65))
    with app.play() as p:
        for key in ("7", r"\+", "5", "="):
            p.tap_text(key, exact=True)
        cleared = p.tap_text(r"c|ac|clr|clear|del", exact=True) and 12 not in p.numbers()
        r.soft("clears", cleared, "C after 7 + 5 =")


def counter(app: App, r: Report) -> None:
    with app.play() as p:
        ups = raising_taps(p)
        r.hard("counts", ups, f"{len(ups)} places raise a number when tapped")
    use = None
    if ups:
        # The first place that keeps raising its number is the count (the first found may be a setting that wraps
        # around, like a daily goal); each is tried from a new start, so it is on the app's first screen.
        places, tries = {}, []
        for at, which in ups.items():
            places.setdefault(which, at)
        for which, (x, y) in list(places.items())[:6]:
            with app.play() as p:
                values = []
                for _ in range(6):
                    values.append(p.counts().get(which[0]))
                    p.tap(x, y)
            steady = None not in values and all(b > a for a, b in zip(values, values[1:]))
            if tries and len({b - a for a, b in zip(values, values[1:])}) != 1:
                steady = False      # past the first place only an even count will do: a keypad's 1 makes 1, 11, 111
            tries.append((steady, (x, y), which, values))
            if steady:
                break
        steady, at, which, values = max(tries, key=lambda t: t[0])       # the first steady one, else the first
        r.hard("keeps counting", steady, f"five more taps: {values}")
        r.soft("in even steps", steady and len({b - a for a, b in zip(values, values[1:])}) == 1, f"{values}")
        r.soft("one count", len(which) == 1, f"a tap raises {len(which)} numbers (a calculator's result moves with its input)")
        use = lambda p: [p.tap(*at) for _ in range(3)]
    if ups and steady:      # the count itself must come back, not a setting beside it
        with app.play("count") as p:
            use(p)
            left = p.counts().get(which[0])
        with app.play("count") as p:
            back = p.counts().get(which[0])
        r.hard("remembers", left is not None and left != values[0] and back == left,
               f"three taps left the count at {left}; a relaunch shows {back}")
    else:
        r.hard("remembers", *remembers(app, "keep", use))
    with app.play() as p:
        r.soft("undo or reset", p.find(r"undo|reset|clear|[-−]\s*1|^[-−]$"), "a way to take a count back")


def scoreboard(app: App, r: Report) -> None:
    with app.play() as p:
        ups = raising_taps(p)
        sides = {which for which in ups.values()}
        r.hard("scores", ups, f"{len(ups)} places raise a number when tapped")
    # A side is a place whose tap raises a number the other side's tap leaves alone. Both may raise a shared one as
    # well (points played, moves to undo), and what the first session found may be an undo that put a number back,
    # so each pair is tried from a new start until one keeps score.
    pairs = {}
    for a in ups:
        for b in ups:
            mine, theirs = [k for k in ups[a] if k not in ups[b]], [k for k in ups[b] if k not in ups[a]]
            if mine and theirs:
                pairs.setdefault((mine[0], theirs[0]), (a, b))
    r.hard("two sides", pairs, f"taps raise {len(sides)} different sets of numbers; two of them must each raise one the other does not")
    best = None
    for (ia, ib), (a, b) in list(pairs.items())[:8]:
        with app.play() as p:
            read = lambda: tuple(p.counts().get(k) for k in (ia, ib))
            first, seen, still = read(), [], 0
            for at in (a, a, a, b, b, b, a):        # and back to the first side: the other's points did not cost it its own
                said = words(p.texts())
                p.tap(*at)
                seen.append(read())
                still += words(p.texts()) == said
            reset = (first, read()) if p.tap_text(r"reset|new|clear|restart") else None
        s0 = first[0]
        # Points go up one at a time from a level start, and the screen stays a scoreboard: its words do not change
        # at every point (a deck of cards with right and wrong tallies does; a serve marker changes now and then).
        own = (None not in first and first[0] == first[1]
               and [m for m, _ in seen] == [s0 + 1, s0 + 2, s0 + 3, s0 + 3, s0 + 3, s0 + 3, s0 + 4]
               and [t for _, t in seen] == [s0, s0, s0, s0 + 1, s0 + 2, s0 + 3, s0 + 3] and still >= 3)
        if own or best is None:
            best = (own, f"three points to one side, three to the other, then one more to the first, from {first}: {seen}; "
                         f"the words stayed as they were at {still} of 7 taps", reset)
        if own:
            break
    if best:
        r.hard("each side keeps its own score", *best[:2])
    # The two scores themselves go back to where they began: not the 1 of "Player 1", nor a count of moves to undo.
    if best and best[2]:
        r.soft("resets", best[2][0] == best[2][1], f"the two scores began at {best[2][0]}; after 4 and 3 points and reset: {best[2][1]}")
    else:
        r.soft("resets", False, "no reset control" if best else "no two sides to reset")


def readings(p: Play) -> list[float]:
    """Every time on the screen in seconds ("01:05.2" is 65.2), and every other number as it is."""
    out = []
    for t in p.texts():
        clocks = re.findall(r"(\d+):(\d\d)(?::(\d\d))?(\.\d+)?", t)
        out += [(int(a) * 60 + int(b)) * (60 if c else 1) + int(c or 0) + float(d or 0) for a, b, c, d in clocks]
        if not clocks:
            out += [float(n) for n in NUMBER.findall(t.replace(",", ""))]
    return out


def stopwatch(app: App, r: Report) -> None:
    with app.play() as p:
        zero = p.numbers()
        run_clock(p)
        a, ta = p.numbers(), readings(p)
        p.idle(3)
        b, tb = p.numbers(), readings(p)
        p.idle(3)
        c, tc = p.numbers(), readings(p)
        r.hard("runs", a != b and b != c, f"numbers over six seconds: {a[:3]} {b[:3]} {c[:3]}")
        up = len(ta) == len(tb) == len(tc) and any(x < y < z for x, y, z in zip(ta, tb, tc))
        r.hard("counts up", up, f"times over six seconds: {ta[:3]} {tb[:3]} {tc[:3]}")
        r.soft("keeps time", any(5 <= n <= 9 for n in c), f"about 6 to 8 s after starting it shows {c[:4]}")
        if p.tap_text(r"stop|pause") or p.tap_text(START):
            held = p.numbers()
            p.idle(3)
            r.soft("stops", p.numbers() == held, f"{held[:3]} then {p.numbers()[:3]}")
        else:
            r.soft("stops", False, "no stop control")
        r.soft("resets", p.tap_text(r"reset|clear") and p.numbers() == zero, f"after reset: {p.numbers()[:3]}")


def _phases(app: App, r: Report, words: str, step: float, steps: int, name: str) -> None:
    with app.play() as p:
        run_clock(p)
        a = p.numbers(), p.sig
        p.idle(3)
        r.hard("runs", (p.numbers(), p.sig) != a, "the screen changes as time passes")
        label = lambda: tuple(sorted(re.sub(r"[\d:.]+", "", t).strip().lower() for t in p.said(words)))
        seen = {label()}
        for _ in range(steps):
            if len(seen) >= 2 or not p.alive:
                break
            p.idle(step)
            seen.add(label())
        r.hard(name, len(seen) >= 2, f"labels seen: {sorted(seen)[:3]}")


def intervals(app: App, r: Report) -> None:
    _phases(app, r, r"\b(work|rest|break|go|recover|exercise|relax|done|finished?|complete|get ready|prepare|cool ?down|warm ?up)\b",
            10, 60, "changes phase")


def breathing(app: App, r: Report) -> None:
    _phases(app, r, r"\b(inhale|exhale|breathe|in|out)\b", 1.5, 40, "guides the breath")


def coin(app: App, r: Report) -> None:
    at = control(app, r"flip|toss|again")
    with app.play() as p:
        sides, states = set(), set()
        for _ in range(14):
            p.tap(*at)
            p.idle(2)
            said = p.said(r"\b(heads?|tails?)\b") or [t for t in p.texts() if t in ("H", "T")]
            sides |= {re.search(r"\b(heads?|tails?|[HT])\b", t, re.I).group()[0].lower() for t in said}
            states.add(tuple(said))
        r.hard("lands both ways", sides == {"h", "t"} and len(states) >= 2, f"14 flips showed {sorted(states)[:3]}")


def dice(app: App, r: Report) -> None:
    at = control(app, r"roll|throw|again")
    with app.play() as p:
        shapes, rolls, faces = [], [], set()
        for _ in range(30):
            p.tap(*at)
            p.idle(2)
            shapes.append(tuple(map(tuple, (i for i in p.items if i[0] in ("rect", "circle", "line")))))
            rolls.append(p.numbers())
            faces |= {t for t in p.texts() if re.fullmatch(r"[1-6]", t)}
        # A die shows a few faces again and again; a count only climbs, a list only grows, a clock only runs.
        columns = [list(c) for c in zip(*rolls)] if len({len(n) for n in rolls}) == 1 else []
        # And it wanders: a card's place in its deck comes back too, but only ever a step on or all the way round.
        wander = any(len(set(c)) >= 3 and comes_back(c) and len({b - a for a, b in zip(c, c[1:])} - {0}) >= 3 for c in columns)
        pips = len(set(shapes)) >= 3 and comes_back(shapes)
        r.hard("rolls differ", wander or pips, f"30 rolls: {len(set(shapes))} different drawings, numbers {rolls[-3:]}")
        r.soft("shows the number", len(faces) >= 3, f"faces as text: {sorted(faces)}")


def eightball(app: App, r: Report) -> None:
    at = control(app, r"ask|shake|again|tell")
    with app.play() as p:
        # An ask brings one answer. It may be said twice (in the ball and under it) and join a list of earlier
        # answers that moves down a line: those were said before, so only wording never yet on the screen counts.
        said = lambda: {re.sub(r"^\W+", "", re.sub(r"\d+", "", t)).lower() for t in p.texts()}
        start, seen, most, known = p.texts(), [], 0, said()
        for _ in range(12):
            p.tap(*at)
            p.idle(2)
            seen.append(words(fresh(p, start)))
            most = max(most, len(said() - known))
            known |= said()
        r.hard("answers differ", len(set(seen)) >= 3, f"12 asks gave {len(set(seen))} different answers")
        r.hard("one answer at a time", most <= 3, f"an ask brings at most {most} texts never shown before")
    firsts = set()
    for seed in (1, 2, 3, 4):
        with app.play(seed=seed) as p:
            start = p.texts()
            p.tap(*at)
            p.idle(2)
            firsts.add(words(fresh(p, start)))
    r.hard("answers by chance", len(firsts) >= 2, f"the first answer on four different days: {len(firsts)} different")
    r.soft("answers in words", sum(any(len(t.split()) >= 2 for t in s) for s in set(seen)) >= 3, "answers of two or more words")


SPANISH = set("hola adios gracias por favor si no agua gato perro casa libro uno dos tres cuatro cinco rojo azul verde "
              "amigo amiga comida leche pan manzana buenos dias noches tarde bien mal grande pequeno hombre mujer nino "
              "nina escuela trabajo tiempo sol luna mar playa ciudad calle coche mesa silla puerta ventana familia madre "
              "padre hermano hermana comer beber hablar vivir ser estar tener hacer ir feliz triste amor queso".split())


def flashcards(app: App, r: Report) -> None:
    plain = lambda t: t.lower().translate(str.maketrans("áéíóúñü¡¿", "aeiounu  "))
    turn = r"flip|show|reveal|answer"
    with app.play() as p:
        start, most = len(p.texts()), 0
        seen, known, answers, onward = {words(p.texts())}, set(), set(), None
        for n in range(16):
            before = p.texts()
            poke(p, turn if n % 2 == 0 else r"next|→|skip|got it|know|correct|>")
            seen.add(words(p.texts()))
            onward = onward or p.find(r"next|→|skip|got it|know|>")      # it may only be there once a card is turned
            if n % 2 == 0:
                answers.add(words(fresh(p, before)))
            most = max(most, len(p.texts()), start + len(fresh(p, before)))
            known |= {w for t in p.texts() for w in re.findall(r"[a-z]+", plain(t))} & SPANISH
        r.hard("cards turn", len(seen) >= 4, f"16 taps showed {len(seen)} different sets of words")
        r.hard("one card at a time", most <= start + 4, f"a tap changes or adds at most {most - start} texts")
        # Each card's other side is its own; a timer's Start turns into the same Pause every time.
        r.hard("cards differ", len(answers - {()}) >= 3, f"turning 8 cards brought up {len(answers - {()})} different sets of new words")
        r.soft("Spanish words", len(known) >= 2, f"known words: {sorted(known)[:6]}")
        r.soft("next card", onward, "a control for the next card")
    backs: dict[tuple, set] = {}
    again = set()

    def step(a: list[str], b: list[str]) -> tuple[int, int]:
        """What kind of step led from one screen to the next: how many texts went, how many came."""
        return sum(1 for t in set(a) if t not in b), sum(1 for t in set(b) if t not in a)

    for seed in (1, 2, 3, 4):       # a card's other side is its own: chance decides the order at most, never the answer
        with app.play(seed=seed) as p:
            start_texts, front = p.texts(), words(p.texts())
            at = poke(p, turn)
            back = words(p.texts())
            backs.setdefault(front, set()).add(back)
            first, turned = start_texts, p.texts()
            p.tap(*at)      # the same place again: on its back a card may not say "tap to reveal" any more
            third = p.texts()
            side = "front" if words(third) == front else "back" if words(third) == back else "other"
            if side == "other":
                # The second tap may go on to the next card. That card is a front again: something the first front
                # said and its answer did not is back ("Show answer"), or a tap more turns it the way the first tap
                # turned the first, in a different step from the one that brought it (which also moved "Card 1 of 6").
                # A box that only shows another word at every tap has no such sides.
                p.tap(*at)
                marker = any(t in third and t not in turned for t in first)
                if marker or step(first, turned) == step(third, p.texts()) != step(turned, third):
                    side = "next front"
            again.add(side)
    r.hard("a card has its answer", all(len(b) == 1 and f not in b for f, b in backs.items()),
           f"turning the first card on four different days: {[len(b) for b in backs.values()]} answers per card")
    # A card has two sides: tapped there once more it shows its front again, keeps its answer up, or gives way to the
    # next card's front; never a third thing.
    r.hard("a card has two sides", again <= {"front", "back", "next front"} and all(f not in b for f, b in backs.items()),
           f"turning the first card a second time showed: {sorted(again)}")


def hangman(app: App, r: Report) -> None:
    done = OVER[:-3] + r"|correct|the word was|out of guesses|hanged|dead)\b"
    with app.play() as p:
        start = p.texts()
        keys = [c for c in "ABCDEFGHIJKLMNOPQRSTUVWXYZ" if p.find(c, exact=True)]
        r.hard("letter keys", len(keys) >= 20, f"{len(keys)} letters to tap")
        blanks = [t for t in start if "_" in t]
        r.soft("blanks", blanks, "the hidden word is shown as blanks")
        changed = 0
        for c in "ETAOINSHRDLUCMFWYPBGVKJXQZ":
            if over(p, start, done):
                break
            changed += p.tap_text(c, exact=True) and p.changed
        r.hard("takes guesses", changed >= 4, f"{changed} letters changed the screen")
        r.hard("ends", over(p, start, done), f"after every letter: {fresh(p, start)[:4]}")


def lightsout(app: App, r: Report) -> None:
    cells = spots(app, 9)
    r.hard("board", len(cells) >= 9, f"found {len(cells)} lights")
    if len(cells) < 9:
        return
    with app.play() as p:
        mid = cells[len(cells) // 2]
        before = p.pixels(cells)
        p.tap(*mid)
        after = p.pixels(cells)
        flipped = sum(a != b for a, b in zip(before, after))
        r.hard("toggles neighbours", 3 <= flipped <= 5, f"one tap changed {flipped} lights")
        p.tap(*mid)
        r.soft("tap again undoes", p.pixels(cells) == before)
        r.soft("five by five", len(cells) == 25, f"{len(cells)} lights")


def doodle(app: App, r: Report) -> None:
    with app.play() as p:
        path = [(160 + 40 * i, 600 + 30 * i) for i in range(10)]
        off = [(x + side * 72, y - side * 96) for x, y in path[1::2] for side in (-1, 1)]     # 120 px to either side
        blank, away = p.pixels(path), p.pixels(off)
        p.drag(*path[0], *path[-1], steps=9)
        inked = p.pixels(path)
        marked = sum(a != b for a, b in zip(blank, inked))
        r.hard("draws", marked >= 4, f"a stroke coloured {marked} of 10 points on its path")
        r.hard("only where the finger went", sum(a != b for a, b in zip(away, p.pixels(off))) <= 1,
               "points well off the stroke stay as they were")
        p.drag(560, 1000, 200, 1150, steps=9)
        r.soft("keeps strokes", p.pixels(path) == inked, "a second stroke leaves the first")
        r.soft("clears", p.tap_text(r"clear|erase|reset|new|wipe") and p.pixels(path) == blank, "a clear control empties the page")


def memory(app: App, r: Report) -> None:
    cells = spots(app, 8)
    r.hard("cards", len(cells) >= 8, f"found {len(cells)} cards")
    if len(cells) < 8:
        return

    def face(p, i):
        x, y = cells[i]
        near = tuple(t[1] for t in p.items if t[0] == "text" and abs(t[2] + t[4] / 2 - x) < 70 and abs(t[3] + t[5] / 2 - y) < 70)
        return near, p.pixels([(x - 24, y - 24)])[0]

    with app.play() as p:
        back = [face(p, i) for i in range(len(cells))]
        p.tap(*cells[0])
        r.hard("turns a card", face(p, 0) != back[0], "a tapped card shows its face")
        faces = {0: face(p, 0)}
        p.tap(*cells[1])
        faces[1] = face(p, 1)
        for i in range(2, len(cells) - 1, 2):
            p.idle(3)
            for j in (i, i + 1):
                p.tap(*cells[j])
                faces[j] = face(p, j)
    shown = [f for i, f in faces.items() if f != back[i]]
    twice = sum(1 for f in set(shown) if shown.count(f) == 2)
    r.hard("faces in pairs", twice >= 2 and all(shown.count(f) <= 2 for f in shown),
           f"of {len(shown)} cards turned, {len(set(shown))} different faces, {twice} of them on exactly two cards")
    pair = next(((i, j) for i in faces for j in faces if i < j and faces[i] == faces[j] and faces[i] != back[i]), None)
    odd = next(((i, j) for i in faces for j in faces if i < j and faces[i] != faces[j] and back[i] not in (faces[i], faces[j])), None)
    if pair:
        with app.play() as p:
            for i in pair:
                p.tap(*cells[i])
            p.idle(3)
            r.soft("a pair stays up", all(face(p, i) != back[i] for i in pair), f"cards {pair}")
    else:
        r.soft("a pair stays up", False, "no two cards showed the same face")
    if odd:
        with app.play() as p:
            for i in odd:
                p.tap(*cells[i])
            p.idle(3)
            other = next(i for i in range(len(cells)) if i not in odd)
            p.tap(*cells[other])
            r.soft("a mismatch turns back", all(face(p, i) == back[i] for i in odd), f"cards {odd}")


def minesweeper(app: App, r: Report) -> None:
    cells = spots(app, 16)
    r.hard("board", len(cells) >= 16, f"found {len(cells)} cells")
    if len(cells) < 16:
        return
    counts, opened, ended = set(), 0, False
    for game in range(3):
        with app.play(seed=7 + game) as p:
            start, rng = p.texts(), random.Random(game)
            for c in rng.sample(cells, min(14, len(cells))):
                opened += p.tap(*c)
                counts |= {t for t in fresh(p, start) if t in set("12345678")}
                if over(p, start, OVER[:-3] + r"|mine|hit)\b"):
                    ended = True
                    break
    r.hard("opens cells", opened >= 3, f"{opened} taps opened something")
    r.hard("counts mines", counts, f"numbers on opened cells: {sorted(counts)}")
    r.soft("ends", ended, "a game ended within 14 random taps, in three games")


def g2048(app: App, r: Report) -> None:
    powers = {str(2 ** k) for k in range(1, 14)}
    tiles = lambda p: sorted(int(i[1]) for i in p.items if i[0] in ("text", "button") and i[1].strip() in powers and i[3] >= 240)
    arrows = {(-1, 0): r"left|←|<|◀|‹", (1, 0): r"right|→|>|▶|›", (0, -1): r"up|↑|\^|▲", (0, 1): r"down|↓|v|▼"}

    def move(p, d) -> bool:
        if p.drag(360 - 140 * d[0], 900 - 140 * d[1], 360 + 140 * d[0], 900 + 140 * d[1]):
            return True
        return p.tap_text(arrows[d], exact=True) and p.changed

    with app.play() as p:
        first = tiles(p)
        r.hard("starts with tiles", 1 <= len(first) <= 4, f"tiles at the start: {first}")
        r.soft("two tiles", len(first) == 2, f"{first}")
        rng, moved, grew = random.Random(8), set(), True
        for _ in range(120):
            d = rng.choice(list(arrows))
            before = tiles(p)
            if move(p, d):
                moved.add(d)
                grew = grew and len(tiles(p)) <= len(before) + 1
            if not p.alive or (tiles(p) and tiles(p)[-1] >= 32):
                break
        best = tiles(p)[-1] if tiles(p) else 0
        r.hard("slides", len(moved) >= 3, f"{len(moved)} of 4 directions moved the tiles")
        r.hard("merges", best >= 16, f"120 random moves reached {best}")
        r.soft("one new tile a move", grew and moved, "a move adds at most one tile")


CARD = re.compile(r"(10|[2-9AJQK])\s?[♠♥♦♣♤♡♢♧SHDC]?|[♠♥♦♣♤♡♢♧SHDC]\s?(10|[2-9AJQK])", re.I)
RANK = {"A": 1, "J": 11, "Q": 12, "K": 13, **{str(n): n for n in range(2, 11)}}


def solitaire(app: App, r: Report) -> None:
    def cards(p):
        """(label, x, y, rank, red or None) of every card whose face shows."""
        out = []
        for i in p.items:
            label = i[1].strip().upper()
            if i[0] in ("text", "button") and CARD.fullmatch(label):
                suit = next((ch for ch in label if ch in "♠♥♦♣♤♡♢♧SHDC"), "")
                out.append((label, i[2], i[3], RANK[re.search(r"10|[2-9AJQK]", label).group()], suit in "♥♦♡♢HD" if suit else None))
        return out

    layout = lambda p: frozenset(c[:3] for c in cards(p))

    with app.play() as p:
        dealt = cards(p)
        r.hard("deals cards", len(dealt) >= 5, f"{len(dealt)} cards face up at the start: {[c[0] for c in dealt][:8]}")
        r.soft("seven piles", len({c[1] // 40 for c in dealt}) >= 7, "cards in seven columns")
        rng, layouts, ranks, moved, kept = random.Random(3), {layout(p)}, {c[3] for c in dealt}, False, []
        boxes = [b for b in p.boxes(20) if b[2] <= W // 3] + [tuple(i[2:6]) for i in p.labelled()]    # cards, not the felt
        bare = [(x, y) for y in range(1560, 260, -60) for x in range(40, W, 80)
                if not any(b[0] - 20 <= x <= b[0] + b[2] + 20 and b[1] - 20 <= y <= b[1] + b[3] + 20 for b in boxes)][:3]
        before = layout(p)
        for at in bare:
            p.tap(*at)
        r.hard("the table holds still", layout(p) == before, f"taps on {len(bare)} bare places leave every card where it was")
        # The stock: a box without a face that changes the cards when tapped.
        faces = {(c[1] // 50, c[2] // 50) for c in dealt}
        stock = []
        for x, y, w, h in p.boxes()[:40]:
            if (x // 50, y // 50) not in faces and len(stock) < 2:
                before = layout(p)
                p.tap(x + w // 2, y + h // 2)
                if layout(p) != before:
                    stock.append((x + w // 2, y + h // 2))
        for n in range(60):
            now = cards(p)
            last = lambda c: not any(abs(o[1] - c[1]) < 30 and o[2] > c[2] for o in now)     # the end of its pile
            legal = [(a, b) for a in now for b in now if a[3] + 1 == b[3] and last(b) and abs(a[1] - b[1]) >= 30
                     and (a[4] is None or b[4] is None or a[4] != b[4])]
            if n % 3 == 0 and stock:
                p.tap(*rng.choice(stock))
            elif legal:
                a, b = rng.choice(legal)
                before = layout(p)
                p.tap(a[1] + 10, a[2] + 10)
                p.tap(b[1] + 10, b[2] + 10)
                if layout(p) == before:
                    p.drag(a[1] + 10, a[2] + 10, b[1] + 10, b[2] + 30)
                moved = moved or any(c[0] == a[0] and abs(c[1] - b[1]) < 30 and c[2] > b[2] for c in cards(p))
            elif now:
                c = rng.choice(now)
                p.tap(c[1] + 10, c[2] + 10)
            if not p.alive:
                break
            was, here = frozenset(c[:3] for c in now), layout(p)
            if was and here != was:
                kept.append(len(was & here) / len(was))
            layouts.add(here)
            ranks |= {c[3] for c in cards(p)}
        r.hard("cards move", len(layouts) >= 4, f"60 moves gave {len(layouts)} different layouts")
        r.hard("one move at a time", kept and statistics.median(kept) >= 0.5,
               f"a move leaves {statistics.median(kept) if kept else 0:.0%} of the cards where they were (median)")
        r.soft("a legal move works", moved, "a card put on the next higher card of the other colour stays there")
        r.soft("a deck", len(ranks) >= 11, f"{len(ranks)} of 13 ranks seen")


def listing(app: App, r: Report) -> None:
    add = r"add|new|\+|save|done|enter|ok|✓"
    lines = lambda p: sum(1 for t in p.texts() if len(t) > 1 and re.search(r"[^\W\d_]", t))    # not a keyboard's own keys, nor a score

    WORDS = ("MILK", "EGGS", "TEA")
    typed = lambda p: {w for w in WORDS if any(re.search(rf"\b{w}\b", t, re.I) for t in p.texts())}

    def write(p) -> int:
        """Add three items the way a person would: typed on the app's own keys (capital or small), then added. If no
        keys are on the screen, the place to type is tapped first: words that say so, the add control, a wide field.
        p.keyed says whether every letter had its key."""
        most = lines(p)
        p.keyed = True
        for word in WORDS:
            if not p.find(word[0], exact=True) and not getattr(p, "no_keys", False):
                fields = [(x + w // 2, y + h // 2) for kind, _, x, y, w, h, _ in p.items
                          if kind == "rect" and w >= W // 2 and 50 <= h <= 200 and y >= 150]
                for at in [p.find(r"\b(type|write|enter|tap (here|to)|new (task|item|to.?do))\b"), p.find(add), *fields[:3]]:
                    if at and p.alive:
                        p.tap(*at)
                        if p.find(word[0], exact=True):
                            break
                p.no_keys = not p.find(word[0], exact=True)        # it has no keyboard: items are added by a tap
            for letter in word:
                p.keyed = p.tap_text(letter, exact=True) and p.keyed
            p.tap_text(add)
            most = max(most, lines(p))
        return most

    with app.play("typed") as p:
        before = p.texts()
        write(p)
        left = typed(p)
        # Every letter had its key, so the three words went in. If lines came of it, they are those three words: not
        # one of them on every line, nor something else the keys made up. (No new lines: the judge did not find how
        # to add, and the list is judged as one that random use fills.)
        came = [t for t in fresh(p, before) if len(t) > 1 and re.search(r"[^\W\d_]", t)]
        if p.keyed and (left or len(came) >= 3):
            r.hard("lists what was typed", len(left) == len(WORDS),
                   f"typed {list(WORDS)} on its keys and added each; of them the screen shows {sorted(left)}, new texts {came[:4]}")
    if len(left) >= 2:      # what was typed is on the list: it must be there after a relaunch, not just a setting
        with app.play("typed") as p:
            r.hard("remembers", typed(p) >= left, f"typed and added {sorted(left)}; a relaunch shows {sorted(typed(p))}")
    else:
        r.hard("remembers", *remembers(app, "keep", write))
    with app.play() as p:
        start = lines(p)
        r.soft("add control", p.find(add), "a control to add an item")
        most = max(start, write(p))
        if len(typed(p)) >= 2:      # the typed items are lines of the list, though "nothing yet" went away
            most = max(most, start + len(typed(p)))
        rng = random.Random(5)
        for n in range(24):
            if most > start + 1:
                break
            if n % 3 or not p.tap_text(add):
                p.tap(*rng.choice(p.targets((4, 6))))
            most = max(most, lines(p))
        r.hard("grows", most > start + 1, f"lines on the screen: {start} at the start, {most} at most")


WEATHER = {
    "latitude": 1.0, "longitude": 2.0, "lat": 1.0, "lon": 2.0, "city": "Testville", "name": "Testville",
    "results": [{"name": "Testville", "latitude": 1.0, "longitude": 2.0, "country": "Testland"}],
    "current_weather": {"temperature": 37.0, "windspeed": 7.0, "winddirection": 90, "weathercode": 1, "is_day": 1,
                        "time": "2026-12-02T12:00"},
    "current": {"time": "2026-12-02T12:00", "temperature_2m": 37.0, "apparent_temperature": 37.0, "relative_humidity_2m": 40,
                "weather_code": 1, "weathercode": 1, "wind_speed_10m": 7.0, "precipitation": 0.0, "is_day": 1},
    "current_units": {"temperature_2m": "°C"},
    "hourly": {"time": [f"2026-12-02T{h:02d}:00" for h in range(24)], "temperature_2m": [37.0] * 24, "weather_code": [1] * 24},
    "daily": {"time": [f"2026-12-{d:02d}" for d in range(2, 9)], "temperature_2m_max": [37.0] * 7,
              "temperature_2m_min": [37.0] * 7, "weather_code": [1] * 7, "weathercode": [1] * 7},
    "current_condition": [{"temp_C": "37", "temp_F": "99", "FeelsLikeC": "37", "FeelsLikeF": "99", "humidity": "40",
                           "weatherDesc": [{"value": "Sunny"}], "windspeedKmph": "7", "weatherCode": "113"}],
    "nearest_area": [{"areaName": [{"value": "Testville"}], "country": [{"value": "Testland"}]}],
    "weather": [{"main": "Clear", "description": "clear sky", "maxtempC": "37", "mintempC": "37", "date": "2026-12-02",
                 "hourly": []}],
    "main": {"temp": 37.0, "feels_like": 37.0, "humidity": 40},
    "wind": {"speed": 7.0},
}


def weather(app: App, r: Report) -> None:
    r.hard("asks for the network", re.search(r"^\s*caps\s*:.*\bnet\b", app.manifest, re.M), f"manifest: {app.manifest.strip()!r}")
    with app.play() as p:
        for x, y in p.targets((3, 4))[:6]:
            p.tap(x, y)
        p.idle(5)
        r.hard("works offline", p.alive and len(p.texts()) >= 2, (p.error or "still on the screen")[-120:])
        r.soft("says it is offline", p.said(r"offline|error|unavailable|connection|failed|try again|network|could ?n.t|can.?t|unable"))
    http = {"rules": [["format=", "Sunny +37°C"]], "default": json.dumps(WEATHER)}
    with app.play(http=http) as p:
        for x, y in p.targets((3, 4))[:6]:
            if p.urls:
                break
            p.tap(x, y)
        p.idle(5)
        r.hard("fetches", p.urls, f"requests: {p.urls[:2]}")
        r.soft("shows the reading", {37.0, 98.6, 99.0, 98.0} & set(p.numbers()), f"numbers on the screen: {p.numbers()[:6]}")


# One answer in the shapes the price services give (a chart, a quote list, a flat quote), and a CSV line.
PRICES = {"chart": {"result": [{"meta": {"symbol": "META", "regularMarketPrice": 123.45, "previousClose": 120.0, "chartPreviousClose": 120.0},
                                "indicators": {"quote": [{"close": [120.0, 123.45]}]}}], "error": None},
          "quoteResponse": {"result": [{"symbol": s, "regularMarketPrice": 123.45, "regularMarketChange": 3.45,
                                        "regularMarketChangePercent": 2.87} for s in ("META", "NVDA", "TSLA", "AAPL")]},
          "Global Quote": {"01. symbol": "META", "05. price": "123.45", "09. change": "3.45", "10. change percent": "2.87%"},
          "c": 123.45, "pc": 120.0, "price": 123.45, "close": 123.45, "symbol": "META"}
PRICE_URL = r"financ|stock|quote|chart|ticker|symbol|stooq|price|market|equit|share"


def stocks(app: App, r: Report) -> None:
    """Prices are fetched, never typed in: an app with a pad for today's price is not a stock tracker."""
    r.hard("asks for the network", re.search(r"^\s*caps\s*:.*\bnet\b", app.manifest, re.M), f"manifest: {app.manifest.strip()!r}")
    with app.play() as p:
        for x, y in p.targets((3, 4))[:6]:
            p.tap(x, y)
        p.idle(5)
        r.hard("works offline", p.alive and len(p.texts()) >= 2, (p.error or "still on the screen")[-120:])
    http = {"rules": [[".csv", "Symbol,Date,Time,Open,High,Low,Close,Volume\nMETA.US,2026-12-01,22:00:00,120,124,119,123.45,1000\n"]],
            "default": json.dumps(PRICES)}
    with app.play(http=http) as p:
        p.idle(2)
        opened = list(p.urls)
        for pattern in (r"refresh|update|reload|fetch|get prices", ):
            if not p.urls:
                p.tap_text(pattern)
        for x, y in p.targets((3, 4))[:6]:
            if p.urls:
                break
            p.tap(x, y)
        p.idle(5)
        asked = [u for u in p.urls if re.search(PRICE_URL, u, re.I)]
        r.hard("fetches prices", asked, f"requests: {p.urls[:2]}")
        r.soft("fetches on opening", opened, "nothing was asked for until a tap")
        r.soft("shows the price", 123.45 in p.numbers() or p.said(r"123\.45"), f"numbers on the screen: {p.numbers()[:6]}")
        r.soft("starts with the stocks that were named", len({m.upper() for t in p.texts() for m in re.findall(r"META|NVDA|NVIDIA|TSLA|TESLA", t, re.I)}) >= 2,
               f"on the screen: {p.texts()[:8]}")


def alarm(app: App, r: Report) -> None:
    """An alarm clock shows the time, may make sound, and rings: a silent alarm wakes nobody."""
    r.hard("asks for sound", re.search(r"^\s*caps\s*:.*\baudio-out\b", app.manifest, re.M), f"manifest: {app.manifest.strip()!r}")
    clock = r"\b\d{1,2}:\d{2}\b"
    with app.play() as p:
        r.hard("shows a time", p.said(clock), f"on the screen: {p.texts()[:8]}")
        before = p.texts()
        if not p.tap_text(r"\badd\b|new alarm|set alarm|^\+$|^set$"):
            for x, y in p.targets((3, 4))[:4]:
                p.tap(x, y)
        p.tap_text(r"save|done|^ok$|^set$|set alarm|confirm")
        r.hard("an alarm can be set", p.alive and (p.texts() != before or p.beeps), (p.error or "the screen did not change")[-120:])
        for _ in range(24 * 60 + 5):        # a day and a bit, a minute at a time: an alarm set for any minute comes round
            if p.beeps or not p.idle(60):
                break
        r.hard("survives a day", p.alive, (p.error or "")[-120:])
        r.soft("rings", p.beeps, "a day went by without a sound")
        r.soft("says it is ringing", not p.beeps or p.said(r"ring|wake|alarm!|dismiss|snooze|stop|time.s up"), f"on the screen: {p.texts()[:8]}")


def snake(app: App, r: Report) -> None:
    arrows = {(0, -1): r"up|↑|\^|▲", (0, 1): r"down|↓|v|▼"}

    def scene(p):
        """What is drawn apart from words: the shapes, and the colours on a lattice clear of every text and button."""
        said = [i for i in p.items if i[0] in ("text", "button")]
        clear = [(x, y) for x in range(30, W, 60) for y in range(270, H, 60)
                 if not any(i[2] - 8 <= x <= i[2] + i[4] + 8 and i[3] - 8 <= y <= i[3] + i[5] + 8 for i in said)]
        return tuple(tuple(i[2:6]) for i in p.items if i[0] in ("rect", "circle")), tuple(p.pixels(clear))

    def game(d) -> list:
        with app.play() as p:
            if not p.idle(0.3) and not p.tap_text(START):
                p.tap(W // 2, 900)
            trail = []
            for _ in range(6):
                if d:
                    p.drag(360 - 140 * d[0], 900 - 140 * d[1], 360 + 140 * d[0], 900 + 140 * d[1])
                    p.tap_text(arrows[d], exact=True)
                p.idle(0.3)
                trail.append(scene(p))
            return trail

    alone, up, down = game(None), game((0, -1)), game((0, 1))
    r.hard("moves by itself", len(set(alone)) >= 3, f"{len(set(alone))} different drawings in two seconds (words apart)")
    r.hard("steers", up != down, "steering up and steering down lead to different games")
    with app.play() as p:
        start = p.texts()
        if not p.idle(0.3) and not p.tap_text(START):
            p.tap(W // 2, 900)
        for _ in range(30):
            p.idle(2)
            if over(p, start, OVER[:-3] + r"|crash|dead|score)\b") or not p.alive:
                break
        r.soft("ends at a wall", over(p, start, OVER[:-3] + r"|crash|dead)\b"), f"left alone for a minute: {fresh(p, start)[:4]}")


# ---- The asks ----

@dataclass(frozen=True)
class Ask:
    name: str
    said: str
    judge: Callable[[App, Report], None]
    split: str = "train"
    regions: int = 1        # how many separate places must answer a tap (a counter has one)
    added: tuple = ()       # what the person adds while it is being built (the builder folds it into the app)
    lang: str = "python"    # what the builder chooses today (--list shows it; a Rust app is only checked to run): no ask is Rust now


ASKS: tuple[Ask, ...] = (
    Ask("solitaire", "Build a solitaire app for me?", solitaire),
    Ask("tictactoe", "make me a tic tac toe game", tictactoe, regions=3),     # against the phone, three taps end a game
    Ask("tip", "I want a tip calculator", tip, regions=3),
    Ask("2048", "build 2048", g2048, regions=0),
    Ask("grocery", "a grocery list", listing, regions=2),
    Ask("intervals", "workout interval timer", intervals),
    Ask("flashcards", "flashcards for Spanish", flashcards),
    Ask("coin", "coin flip", coin),
    Ask("memory", "a memory matching game", memory, regions=6),
    Ask("minesweeper", "minesweeper", minesweeper, regions=3),
    Ask("snake", "snake", snake, regions=0),
    Ask("pushups", "a counter for my pushups", counter),
    Ask("weather", "I want a weather app", weather, regions=0),
    Ask("calculator", "can you make me a calculator", calculator, regions=12),
    Ask("stopwatch", "I need a stopwatch", stopwatch),
    Ask("dice", "make an app that rolls dice", dice),
    Ask("todo", "make a to do list app", listing, regions=2),
    Ask("hangman", "build me hangman", hangman, "holdout", regions=6),
    Ask("scoreboard", "a scoreboard for ping pong", scoreboard, "holdout", regions=2),
    Ask("water", "something to track how much water I drink", counter, "holdout"),
    Ask("connect4", "connect four", connect4, "holdout", regions=3),
    Ask("converter", "an app that converts miles to kilometers", converter, "holdout"),
    Ask("lightsout", "make the lights out puzzle", lightsout, "holdout", regions=5),
    Ask("eightball", "magic eight ball", eightball, "holdout"),
    Ask("breathing", "a breathing exercise app", breathing, "holdout", regions=0),
    Ask("doodle", "let me doodle with my finger", doodle, "holdout", regions=0),
    # From a real session (December 2026): live data with names added while it was building, and an alarm that must sound.
    Ask("stocks", "Build an app that tracks the prices of my favorite stocks", stocks, "holdout", regions=0,
        added=("I like Meta, NVIDIA", "um and uh Tesla.")),
    Ask("alarm", "Build me an alarm clock app", alarm, "holdout", regions=0),
)
BY_NAME = {a.name: a for a in ASKS}


# ---- Judging ----

def common(app: App, ask: Ask, r: Report) -> None:
    """What every app owes: it draws, answers taps, survives random use and a relaunch."""
    with app.play("use") as p:
        r.hard("starts", p.alive and p.shows >= 1 and len(p.texts()) >= 2, (p.error or f"drew {len(p.texts())} texts").strip().splitlines()[-1])
        r.soft("home button", any(i[0] == "button" and i[1].endswith("Home") for i in p.items), "the header with Home")
        out = [i[1] for i in p.labelled() if i[2] < 0 or i[2] + i[4] > W + 8 or i[3] + i[5] > H]
        r.soft("fits the screen", not out, f"cut off: {out[:3]}")
        lost = list(p.lost)
        hit = responsive(p)
        lost += [t for t in p.lost if t not in lost]
        r.soft("nothing painted over", not lost, f"written and then painted over in the same frame, so never seen: {lost[:4]}")
        if ask.regions:
            r.hard("answers taps", len(hit) >= ask.regions, f"{len(hit)} separate places answer a tap; this app needs {ask.regions}")
    with app.play("use") as p:
        monkey(p)
        r.hard("survives use", p.error is None, (p.error or "60 random taps, drags and waits after a relaunch").strip().splitlines()[-1])


def judge_python(ask: Ask, main: Path, *, manifest: str = "", violet_dir: Path | None = None,
                 python: str = "/opt/homebrew/bin/python3.12") -> Report:
    r = Report()
    with tempfile.TemporaryDirectory(prefix="violet-judge-") as tmp:
        app = App(main, Path(tmp), manifest=manifest, violet_dir=violet_dir, python=python)
        for step in (lambda: common(app, ask, r), lambda: ask.judge(app, r)):
            try:
                step()
            except Stuck as error:
                r.hard("can be judged", False, error)
                break
            except Exception as error:      # a judge that trips is a failed check, never a pass
                r.hard("judge ran", False, f"{type(error).__name__}: {error}")
            if any(c["name"] == "starts" and not c["ok"] for c in r.checks):    # nothing to play
                break
    return r


def judge_rust(ask: Ask, work: Path, name: str) -> Report | None:
    """A Rust app has no player yet: build it for this Mac and read the frames violet::ui traces for scripted taps.

    This says the app runs, not that it is the app asked for. None when this Mac has no Rust toolchain."""
    sys.path.insert(0, str(REPO / "tools"))
    import build_initfs
    r = Report()
    env = dict(os.environ, CARGO_TARGET_DIR=str(work / "target-host"), CARGO_HOME=str(work / ".cargo-home"))
    try:        # the phone's toolchain if it is installed (the same compiler the app was built with), else this Mac's
        rustc, _ = build_initfs.toolchain(build_initfs.ARCHES[build_initfs.arch_of()]["target"])
        cargo, env["RUSTC"] = str(rustc.parent / "cargo"), str(rustc)
    except SystemExit:
        cargo = shutil.which("cargo")
    if not cargo:
        return None
    built = subprocess.run([cargo, "build", "--offline", "-p", name], cwd=work, env=env, capture_output=True, text=True)
    r.hard("builds for the Mac", built.returncode == 0, built.stderr[-160:] if built.returncode else "")
    if built.returncode:
        return r
    binary = work / "target-host/debug" / name

    def frames_of(events: str) -> tuple[int, list[str], str]:
        with tempfile.TemporaryDirectory(prefix="violet-judge-") as tmp:
            trace = Path(tmp) / "trace.jsonl"
            env = dict(os.environ, VIOLET_FAKE="1", VIOLET_FAKE_DATA=tmp, VIOLET_FAKE_TRACE=str(trace), VIOLET_FAKE_EVENTS=events,
                       VIOLET_FAKE_HTTP="ERR")
            ran = subprocess.run([str(binary)], env=env, capture_output=True, text=True, timeout=20)
            return ran.returncode, (trace.read_text().splitlines() if trace.is_file() else []), ran.stderr[-120:]

    try:
        # Its own buttons, as its first frame names them, and anywhere else: a person presses what is drawn.
        _, first, _ = frames_of("")
        try:
            drawn = json.loads(first[0])["buttons"] if first else {}
        except (ValueError, KeyError, TypeError):
            drawn = {}
        buttons = [(x + w // 2, y + h // 2) for label, (x, y, w, h) in drawn.items()
                   if not label.endswith("Home") and 0 <= x + w // 2 < W and 150 <= y + h // 2 < H]
        rng = random.Random(9)
        taps = [rng.choice(buttons) if buttons and rng.random() < 0.6 else (rng.randrange(40, 680), rng.randrange(260, 1560))
                for _ in range(40)]
        code, frames, said = frames_of(";".join(f"{x},{y}" for x, y in taps))
        r.hard("survives use", code == 0 and frames, f"exit {code}, {len(frames)} frames: {said}")
        r.hard("answers taps", len(set(frames)) >= 2,
               f"{len(set(frames))} different frames over 40 taps, {sum(t in buttons for t in taps)} of them on its {len(buttons)} buttons "
               "(a frame is its words and buttons: what it draws on a canvas, and what a tick moves, is not seen)")
    except subprocess.TimeoutExpired:
        r.hard("survives use", False, "still running 20 s after its taps ended")
    return r


def judge_built(ask: Ask, res, work: Path, python: str) -> tuple[str, Report | None, Path | None]:
    """Judge what build_app_local returned (its BuildResult): (which judge, its report, the Python source judged).

    "play" is the ask's own judge on the fake screen; "trace" is the Rust judge, which only says the app runs;
    "none" means it could not be judged here (a Rust app, and no Rust toolchain on this Mac)."""
    if res.lang == "rust":
        report = judge_rust(ask, work, res.name)
        return ("trace" if report else "none"), report, None
    main = work / "python" / res.name / "main.py"
    manifest = work / "python" / res.name / "manifest.txt"
    text = manifest.read_text() if manifest.is_file() else ""
    pylib = work / "pylib" if (work / "pylib/violet.py").is_file() else None
    if not main.is_file():      # only the packaged program is left: unpack its source next to nothing else
        packed = Path(res.path) if res.path else None
        if not (packed and packed.is_file()):
            r = Report()
            r.hard("has a program", False, f"the builder said done, but there is no {main} and no file at path {res.path!r}")
            return "play", r, None
        source, text = source_of(packed)
        main = Path(tempfile.mkdtemp(prefix="violet-judge-src-")) / "main.py"
        main.write_text(source)
    return "play", judge_python(ask, main, manifest=text, violet_dir=pylib, python=python), main


def row_of(ask: Ask, r: Report | None, judge: str = "play", **more) -> dict:
    """One result line. hard/soft are the ask's own judge's verdict; a trace-judged (Rust) app gets `runs` instead,
    and an app nothing could judge gets neither."""
    hard, soft = (r.count(False), r.count(True)) if r else ((0, 0), (0, 0))
    played = judge == "play"
    return {"suite": "walkthrough", "ask": ask.name, "said": ask.said, "split": ask.split, "judge": judge if r else "none",
            "hard": bool(r and played and r.hard_ok), "soft": bool(r and played and r.soft_ok),
            "runs": bool(r and r.hard_ok),
            "hard_checks": f"{hard[0]}/{hard[1]}", "soft_checks": f"{soft[0]}/{soft[1]}",
            "failed": r.failed() if r else [], **more, "checks": r.checks if r else []}


def mark_of(row: dict) -> str:
    if not row["built"]:
        return "NO BUILD"
    if row["judge"] == "none":
        return "UNJUDGED"
    if row["judge"] == "trace":
        return "runs" if row["runs"] else "HOLLOW"
    return "PASS" if row["soft"] else "hard" if row["hard"] else "HOLLOW"


def own_workspace(work: Path) -> bool:
    """Make the walkthrough's workspace if it is not there. True when it is the walkthrough's own (it made it),
    so apps of earlier asks may be cleared from it."""
    mark = work / ".walkthrough"
    if not (work / "pylib/violet.py").is_file():
        if work.exists() and any(work.iterdir()):
            raise SystemExit(f"{work} is not an agent workspace; run: python3 tools/agent_build.py setup {work}")
        made = subprocess.run([sys.executable, str(REPO / "tools/agent_build.py"), "setup", str(work)], capture_output=True, text=True)
        if made.returncode:     # no phone toolchain on this Mac: Python apps need only violet.py
            print(f"{work}: a workspace for Python apps only ({made.stderr.strip().splitlines()[-1][:160]})", file=sys.stderr)
            shutil.rmtree(work, ignore_errors=True)
            (work / "pylib").mkdir(parents=True)
            (work / "python").mkdir()
            for to in (work / "pylib/violet.py", work / "violet.py"):
                shutil.copy(REPO / "apps/lib/python/violet.py", to)
            if (REPO / "build/violet-font.bin").is_file():
                shutil.copy(REPO / "build/violet-font.bin", work / "pylib/violet_font.bin")
        mark.write_text("The walkthrough made this workspace and clears python/ between asks.\n")
    return mark.is_file()


def run(args) -> int:
    sys.path.insert(0, str(REPO / "companion/mac"))
    from violet_builder.harness import build_app_local
    from lanes import Lane
    from summary import print_summary

    asks = [a for a in ASKS if (not args.split or a.split == args.split) and (not args.name or a.name in args.name)][:args.limit]
    if not asks:
        raise SystemExit("No ask selected")
    work = args.workspace.resolve()
    own = own_workspace(work)
    if not own:
        print(f"{work} was not made by the walkthrough: apps already in it are left there, and an ask that names one "
              "is built as a change to it", file=sys.stderr)
    keep = args.out.with_name(args.out.stem + "-apps") if args.out else None
    rows = []

    def emit(row):
        rows.append(row)
        if args.out:
            args.out.parent.mkdir(parents=True, exist_ok=True)
            with args.out.open("a") as f:
                f.write(json.dumps(row) + "\n")

    with Lane(args.build_port, launch=not args.no_launch, environment=args.environment) as lane:
        emit({"suite": "walkthrough", "meta": {"build": lane.meta(), "when": time.strftime("%Y-%m-%d %H:%M:%S")}})
        for ask in asks:
            if own:     # every ask starts from the words alone: an app left by an earlier ask or run could be taken for it
                for old in (work / "python").glob("*"):
                    if old.is_dir() and old.name != "tally":
                        shutil.rmtree(old)
            t0 = time.monotonic()
            more = {"built": False, "total_s": 0.0}
            try:
                added = list(ask.added)
                extra = dict(additions=lambda: [added.pop(0) for _ in list(added)]) if added else {}
                res = build_app_local(ask.said, work, port=args.build_port, host_python=args.host_python, **extra)
                more = dict(built=bool(res.ok), name=res.name, title=res.title, lang=res.lang, total_s=round(res.total_s, 1),
                            repairs=res.repairs, error=(res.error or "")[:300])
                which, report, source = judge_built(ask, res, work, args.host_python) if res.ok else ("none", None, None)
                if keep and source:
                    keep.mkdir(parents=True, exist_ok=True)
                    shutil.copy(source, keep / f"{ask.name}.py")
                emit(row_of(ask, report, which, **more))
            except Exception as error:      # one ask that trips the builder or the judge must not end the run
                more.update(error=f"{'judge' if more['built'] else 'builder'} raised {type(error).__name__}: {error}"[:300],
                            total_s=more["total_s"] or round(time.monotonic() - t0, 1))
                emit(row_of(ask, None, **more))
            row = rows[-1]
            print(f"{mark_of(row):8s} {ask.name:12s} {row['total_s']:6.1f}s  hard {row['hard_checks']} soft {row['soft_checks']}"
                  f"  {' '.join(row['failed']) or row.get('error', '')[:80]}", flush=True)
    print()
    print_summary(rows)
    done = [row for row in rows if "ask" in row]
    return 0 if all(row["hard"] or (row["judge"] == "trace" and row["runs"]) for row in done) else 1


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", action="store_true", help="print the asks")
    ap.add_argument("--judge", nargs=2, metavar=("ASK", "FILE"), help="judge a Python app file as this ask (no model)")
    ap.add_argument("--caps", default="", help="with --judge: the capabilities the file's manifest.txt asks for")
    ap.add_argument("--build-port", "--port", type=int, default=8080, dest="build_port", help="the build lane")
    ap.add_argument("--no-launch", action="store_true", help="the server on that port is already running; never start one")
    ap.add_argument("--environment", type=Path, default=None, help="the companion's model environment, for the launch")
    ap.add_argument("--workspace", type=Path, default=REPO / "build/walkthrough-workspace",
                    help="where apps are built; made (and then cleared between asks) if it is not there")
    ap.add_argument("--split", choices=["train", "holdout"])
    ap.add_argument("--name", action="append", choices=sorted(BY_NAME), metavar="ASK", help="only this ask (repeatable)")
    ap.add_argument("--limit", type=int)
    ap.add_argument("--host-python", default="/opt/homebrew/bin/python3.12")
    ap.add_argument("--out", type=Path, help="append one JSON line per ask here")
    args = ap.parse_args()
    if args.list:
        for a in ASKS:
            print(f"{a.name:12s} {a.split:8s} {a.lang:7s} {a.said}")
        return 0
    if args.judge:
        if args.judge[0] not in BY_NAME:
            ap.error(f"--judge: no ask called {args.judge[0]!r}; see --list")
        ask, path = BY_NAME[args.judge[0]], Path(args.judge[1])
        source, manifest = source_of(path)
        if args.caps:
            manifest = f"caps: {args.caps}\n"
        with tempfile.TemporaryDirectory(prefix="violet-judge-") as tmp:
            (Path(tmp) / "main.py").write_text(source)
            report = judge_python(ask, Path(tmp) / "main.py", manifest=manifest, python=args.host_python)
        for c in report.checks:
            print(f"{'ok  ' if c['ok'] else 'FAIL'} {'soft' if c['soft'] else 'hard'}  {c['name']:22s} {c['detail']}")
        print(f"hard {'pass' if report.hard_ok else 'FAIL'}, soft {'pass' if report.soft_ok else 'FAIL'}")
        return 0 if report.hard_ok else 1
    return run(args)


if __name__ == "__main__":
    sys.exit(main())
