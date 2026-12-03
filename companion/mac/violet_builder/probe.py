"""Behaviour checks for a generated Python app. harness.py runs this file in a
subprocess with VIOLET_FAKE=1, the workspace's violet.py and a scratch data folder:

    probe.py play  main.py OUT.json            # tap the app's own shapes, watch the screen
    probe.py tests main.py OUT.json TESTS.py   # run test_* functions against the module

`play` replaces violet.events() with taps aimed at what the app drew (every
rectangle and circle of the current frame, then a grid), then, if no tap
changed the screen, with drags in the four directions (an app that is only
swiped), and records whether
the screen changed, a crash with the tap that caused it, and drawing mistakes
(over the header, off the screen, buttons on top of each other, text painted
over by a later shape, characters the phone's font lacks), one issue per line
of main.py that makes the mistake. `tests` marks a test "broken" only when it
stopped without exercising the app (see _broken: new_state() alone is not
exercising it); an error raised while it reads what the app left behind, or a
table main.py defines, is a failed test.
"""
import ast
import json
import random
import re
import runpy
import signal
import sys
import time
import traceback
import zlib

W, H = 720, 1600
MAX_TAPS = 48
DRAG = 260          # how far a swipe travels, from the middle of the largest shape (or of the screen)
PLAY_SECONDS = 12
TEST_SECONDS = 4
MAX_ISSUES = 6
COVERED = 0.4       # this much of a text under a later shape is a text that cannot be read
FONT_EXTRA = "£¥°±·×÷–—‘’“”•…‹›€←↑→↓"


def _no_network():
    import socket

    def refuse(*_a, **_k):
        raise OSError("no network in the check run")

    class NoSocket(socket.socket):
        """Still a class, so ssl and http.client (which subclass socket.socket) import; it cannot be opened."""

        def __init__(self, *_a, **_k):
            refuse()

    socket.socket = NoSocket
    socket.create_connection = refuse


def _trace(path, tests_source=""):
    """The traceback as the model should see it: app frames only, as main.py."""
    etype, exc, tb = sys.exc_info()
    frames = [f for f in traceback.extract_tb(tb) if f.filename in (path, "tests.py")]
    test_lines = tests_source.splitlines()
    lines = []
    for f in frames[-6:]:
        name = "main.py" if f.filename == path else f.filename
        text = f.line or (test_lines[f.lineno - 1] if name == "tests.py" and 0 < f.lineno <= len(test_lines) else "")
        lines.append(f'  {name}, line {f.lineno}, in {f.name}: {text.strip()}')
    lines.append("".join(traceback.format_exception_only(etype, exc)).strip())
    return "\n".join(lines)


def play(path):
    import violet

    report = {"taps": 0, "changed": 0, "swipes": 0, "swipes_changed": 0, "screens": 0, "crash": "", "crash_tap": None, "crash_swipe": None, "issues": [], "severity": 0, "unshown": "",
              "header": False, "showed": False, "ticks_changed": False}
    frame = {"shapes": [], "texts": [], "buttons": [], "header": None, "depth": 0, "drawn": {}}
    found = {}      # (kind, line of main.py) -> the mistake made there
    drawn = {}      # (line of main.py, noun) -> the most shapes that line drew in one frame
    font = bool(violet._load_faces())
    scr = violet.Screen

    def site():
        """Where main.py drew what is being looked at: (line of the drawing call, "line N, in f: code" for it and its caller)."""
        frames = [f for f in traceback.extract_stack() if f.filename == path][-2:]
        if not frames:
            return 0, ""
        return frames[-1].lineno, " -> ".join(f"line {f.lineno}, in {f.name}: {(f.line or '').strip()[:80]}" for f in frames)

    def count(what):
        """Count a shape for its drawing line, so a mistake can be told as "16 of the 32 it draws"."""
        line = site()[0]
        key = (line, what.split(" ")[1] if what.startswith(("a ", "the ")) else what)
        frame["drawn"][key] = frame["drawn"].get(key, 0) + 1
        drawn[key] = max(drawn.get(key, 0), frame["drawn"][key])

    def issue(kind, text, box=None, noun="", at=None):
        """Note a drawing mistake under its kind and the line of main.py that drew it; one line that
        makes the same mistake many times (a loop of keys) is one issue, told with its extent."""
        line, where = at or site()
        rec = found.setdefault((kind, line), {"kind": kind, "where": where, "line": line, "noun": noun, "items": {}})
        if len(rec["items"]) < 200:
            rec["items"].setdefault(text, box)

    def bounds(what, x, y, w, h):
        """Complain about a shape or text outside the screen or over the header."""
        if frame["depth"]:
            return
        noun = what.split(" ")[1]
        if x < -2 or y < -2 or x + w > W + 2 or y + h > H + 2:
            issue("outside", f"{what} at x={int(x)}, y={int(y)}, {int(w)}x{int(h)} is outside the 720x1600 screen",
                  (int(x), int(y), int(w), int(h)), noun)
        for hx, hy, hw, hh in frame["header"] or ():
            if x < hx + hw and hx < x + w and y < hy + hh and hy < y + h:
                issue("header", f"{what} at x={int(x)}, y={int(y)}, {int(w)}x{int(h)} is drawn over the header; keep everything below y=260")
                break

    def covers(what, x, y, w, h):
        """A shape drawn now hides the text drawn before it in this frame: note text that is mostly gone."""
        # After the first taps a big panel over what was there is a dialog or a keyboard, drawn on purpose.
        meant = frame.get("tapped") and w * h > 0.08 * W * H
        for t in frame["texts"]:
            if t["hidden"] or not t["cells"]:
                continue
            t["cells"] = [(px, py) for px, py in t["cells"] if not (x <= px < x + w and y <= py < y + h)]
            if len(t["cells"]) <= t["all"] * (1 - COVERED):
                t["hidden"] = True
                if t["s"].strip() and not t["label"] and not meant:
                    tx, ty, tw, th = t["box"]
                    t["cover"] = (f"the text {t['s'][:24]!r} at x={tx}, y={ty} ({tw}x{th}, drawn by main.py line {t['line']}) is painted over by "
                                  f"{what} drawn after it at x={int(x)}, y={int(y)}, {int(w)}x{int(h)}: it cannot be read. The text is in "
                                  f"y={ty}..{ty + th} and the shape covers y={int(y)}..{int(y + h)}: if the text belongs on the shape, draw the "
                                  f"shape first; if not, move the text to end above y={int(y)} or start below y={int(y + h)}, or move the shape", site())

    def painted_over():
        """The frame is done: a text that was painted over and not written again in the same place is lost."""
        texts = frame["texts"]
        for i, t in enumerate(texts):
            if t.get("cover"):
                x, y, w, h = t["box"]
                again = any(u["s"] == t["s"] and not u["hidden"] and abs(u["box"][0] - x) < w and abs(u["box"][1] - y) < h
                            for u in texts[i + 1:])
                if not again:
                    issue("covered", t["cover"][0], at=t["cover"][1])
                del t["cover"]

    def note_text(s, x, y, w, h, label=False):
        """Remember a text of this frame and the points of it that can still be seen."""
        cells = [(x + w * (i + 0.5) / 6, y + h * (j + 0.5) / 3) for i in range(6) for j in range(3)] if w > 0 and h > 0 else []
        frame["texts"].append({"s": str(s), "box": (int(x), int(y), int(w), int(h)), "cells": cells, "all": len(cells),
                               "hidden": False, "label": label, "line": site()[0]})

    def wrap(name, before):
        orig = getattr(scr, name)

        def wrapped(self, *a, **k):
            before(*a, **k)
            frame["depth"] += 1
            try:
                return orig(self, *a, **k)
            finally:
                frame["depth"] -= 1

        setattr(scr, name, wrapped)

    def on_fill(color):
        frame["shapes"], frame["texts"], frame["buttons"], frame["header"], frame["drawn"] = [], [], [], None, {}
        frame["unshown"] = True

    def on_rect(x, y, w, h, color=0, radius=0):
        bounds("a rectangle", x, y, w, h)
        if not frame["depth"]:
            count("a rectangle")
            covers("the rectangle", x, y, w, h)
            frame["shapes"].append((int(x), int(y), int(w), int(h)))

    def on_circle(cx, cy, r, color=0):
        bounds("a circle", cx - r, cy - r, 2 * r, 2 * r)
        if not frame["depth"]:
            count("a circle")
            covers("the circle", cx - 0.7 * r, cy - 0.7 * r, 1.4 * r, 1.4 * r)
        frame["shapes"].append((int(cx - r), int(cy - r), int(2 * r), int(2 * r)))

    def on_button(x, y, w, h, label="", *a, **k):
        bounds(f"the button {str(label)!r}", x, y, w, h)
        if not frame["depth"]:
            count("the button")
            covers(f"the button {str(label)!r}", x, y, w, h)
            for other, ox, oy, ow, oh in frame["buttons"]:
                if min(x + w, ox + ow) - max(x, ox) >= 8 and min(y + h, oy + oh) - max(y, oy) >= 8:
                    issue("overlap", f"the buttons {other!r} (x={ox}, y={oy}, {ow}x{oh}) and {str(label)!r} (x={int(x)}, y={int(y)}, "
                          f"{int(w)}x{int(h)}) overlap: a tap there reaches only one of them")
            frame["buttons"].append((str(label), int(x), int(y), int(w), int(h)))
            frame["shapes"].append((int(x), int(y), int(w), int(h)))
            note_text(label, x + w / 4, y + h / 4, w / 2, h / 2, label=True)
        chars(label)

    def chars(s):
        bad = sorted({c for c in str(s) if not (" " <= c <= "~" or c in FONT_EXTRA)})
        if bad:
            issue("glyph", f"the text {str(s)[:24]!r} uses {' '.join(bad)}, which the phone's font lacks (it would show as ?)")

    def on_text(x, y, s, size=40, color=0, bold=False, bg=None):
        if frame["depth"]:
            return
        chars(s)
        width = violet.text_width(str(s), size, bold)
        count("the text")
        note_text(s, x, y + size * 0.15, width, size * 0.85)
        bounds(f"the text {str(s)[:24]!r}", x, y, width, int(size * 1.1))

    def on_text_center(x, y, w, s, size=40, color=0, bold=False, bg=None):
        on_text(x + (w - violet.text_width(str(s), size, bold)) // 2, y, s, size, color, bold, bg)

    def on_header(title):
        tw = violet.text_width(str(title), 48, True)
        report["header"] = True
        frame["pending_header"] = [violet.HOME_BOX, (40, 166, tw, 60)]

    wrap("fill", on_fill)
    wrap("line", lambda *a, **k: None)
    wrap("rect", on_rect)
    wrap("circle", on_circle)
    wrap("button", on_button)
    wrap("text", on_text)
    wrap("text_center", on_text_center)
    orig_header = scr.header

    def header(self, title):
        on_header(title)
        frame["depth"] += 1
        try:
            orig_header(self, title)
        finally:
            frame["depth"] -= 1
        frame["header"] = frame.pop("pending_header")

    scr.header = header
    orig_show = scr.show

    def show(self, *a, **k):
        report["showed"] = True
        frame["unshown"] = False
        painted_over()
        frame["sig"] = drawn_sig()
        return orig_show(self, *a, **k)

    scr.show = show

    def sig():
        """What the phone shows: the last drawing that s.show() put on the panel."""
        return frame.get("sig", 0)

    def drawn_sig():
        s = violet._screen
        if s is None:
            return 0
        # Without the phone's font no glyph is drawn: the words that are not painted over stand in for them.
        return zlib.crc32(s.fb) if font else hash((zlib.crc32(s.fb), tuple(t["s"] for t in frame["texts"][-400:] if not t["hidden"])))

    tapped = set()
    grid = [(x, y) for y in range(330, 1560, 150) for x in (72, 216, 360, 504, 648)]

    def next_point():
        for x, y, w, h in list(frame["shapes"]):
            if w < 40 or h < 40 or w * h > 0.5 * W * H:
                continue
            p = (x + w // 2, y + min(h // 2, 28))
            key = (p[0] // 8, p[1] // 8)
            if key not in tapped and 0 <= p[0] < W and 240 <= p[1] < H:
                tapped.add(key)
                return p
        while grid:
            p = grid.pop(0)
            key = (p[0] // 8, p[1] // 8)
            if key not in tapped:
                tapped.add(key)
                return p
        return None

    def swipes():
        """Drags left, right, up and down across the middle of what the app drew, twice (a board that
        cannot move one way can move another, and the second round finds it moved)."""
        boxes = [b for b in frame["shapes"] if b[2] >= 40 and b[3] >= 40 and b[1] >= 240]
        if boxes:
            x0, y0 = min(b[0] for b in boxes), min(b[1] for b in boxes)
            x1, y1 = max(b[0] + b[2] for b in boxes), max(b[1] + b[3] for b in boxes)
            cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
        else:
            cx, cy = W // 2, (260 + H) // 2
        cx, cy = min(max(cx, DRAG // 2 + 8), W - DRAG // 2 - 8), min(max(cy, 260 + DRAG // 2), H - DRAG // 2 - 8)
        half = DRAG // 2
        ways = [((cx + half, cy), (cx - half, cy)), ((cx - half, cy), (cx + half, cy)),
                ((cx, cy + half), (cx, cy - half)), ((cx, cy - half), (cx, cy + half))]
        return ways + ways

    started = []
    seen = set()

    def events(timeout=None):
        if started:
            raise SystemExit(0)
        started.append(1)
        yield violet.Event("focus", value=1)
        seen.add(sig())
        end = time.monotonic() + PLAY_SECONDS
        for _ in range(MAX_TAPS):
            p = next_point()
            if p is None or time.monotonic() > end:
                break
            before = sig()
            report["crash_tap"] = p
            frame["tapped"] = True
            yield violet.Event("down", *p)
            yield violet.Event("up", *p)
            if timeout is not None:
                yield None
            after = sig()
            if frame.get("unshown") and not report["unshown"]:
                # draw() cleared the screen and came back without s.show(): the phone still shows the old screen.
                report["unshown"] = "after the tap at x=%d, y=%d" % p
            report["taps"] += 1
            report["changed"] += before != after
            seen.add(after)
        report["crash_tap"] = None
        if timeout is not None:
            before = sig()
            for _ in range(3):
                yield None
            report["ticks_changed"] = sig() != before
        if not report["changed"] and not report["ticks_changed"]:
            # No tap did anything: the app may be one that is swiped (2048, a slider, a drawing pad).
            for a, b in swipes():
                if time.monotonic() > end:
                    break
                before = sig()
                report["crash_swipe"] = [a, b]
                yield violet.Event("down", *a)
                for i in (1, 2, 3):
                    yield violet.Event("move", a[0] + (b[0] - a[0]) * i // 4, a[1] + (b[1] - a[1]) * i // 4)
                yield violet.Event("move", *b)
                yield violet.Event("up", *b)
                if timeout is not None:
                    yield None
                after = sig()
                if frame.get("unshown") and not report["unshown"]:
                    report["unshown"] = "after the swipe from x=%d, y=%d to x=%d, y=%d" % (a + b)
                report["swipes"] += 1
                report["swipes_changed"] += before != after
                seen.add(after)
            report["crash_swipe"] = None

    violet.events = events
    random.seed(20261202)

    def too_long(*_):
        raise TimeoutError("the app did not come back from a tap within %d s" % (PLAY_SECONDS + 6))

    signal.signal(signal.SIGALRM, too_long)
    signal.alarm(PLAY_SECONDS + 6)
    try:
        runpy.run_path(path, run_name="__main__")
    except SystemExit:
        pass
    except BaseException:
        report["crash"] = _trace(path)
    signal.alarm(0)
    report["screens"] = len(seen)
    report["started"] = bool(started)
    report["issues"], report["severity"] = _told(found, drawn)
    return report


WEIGHT = {"outside": 3, "covered": 3, "overlap": 2, "header": 2, "glyph": 1}


def _told(found, drawn):
    """The mistakes as lines for the model, the worst kinds first and at least one of each kind, and how
    bad the screen is as one number (so a fix that leaves only a missing glyph beats the version it fixed)."""
    by_kind = {k: [] for k in WEIGHT}
    severity = 0
    for rec in found.values():
        items = list(rec["items"].items())
        n = len(items)
        text = items[0][0]
        boxes = [b for _, b in items if b]
        gone = [b for b in boxes if b[0] >= W or b[1] >= H or b[0] + b[2] <= 0 or b[1] + b[3] <= 0]
        severity += WEIGHT[rec["kind"]] * min(n, 4) + 2 * min(len(gone), 4)
        wide = max((b[2] for b in boxes), default=0) if rec["noun"] == "text" else 0
        if rec["kind"] == "outside" and wide > W - 16:
            # One text wider than the screen (measured: "Could not fetch: META, NVDA, ..." at 913 px, moved
            # about for four rounds): where it is drawn is not the mistake, what it says is too long.
            text = (f"{text.split(' is outside')[0]} is {wide} px wide, wider than the 720 px screen, so no position fits it. "
                    f"Say less (about {max(8, int(680 / (0.5 * max(b[3] for b in boxes))))} characters fit across at this size: "
                    "for a list of names show the first two and '+N more'), or split it "
                    "over two lines, or use a smaller size. Fix the string where it is made, not the layout")
            if n > 1:
                text += f" ({n} texts from this line are like it)"
        elif rec["kind"] == "outside" and len(boxes) > 1:
            total = max(drawn.get((rec["line"], rec["noun"]), 0), n)
            x0, y0 = min(b[0] for b in boxes), min(b[1] for b in boxes)
            x1, y1 = max(b[0] + b[2] for b in boxes), max(b[1] + b[3] for b in boxes)
            over = []
            if y1 > H:
                over.append(f"the lowest ends at y={y1}, {y1 - H} px below the bottom of the screen")
            if x1 > W:
                over.append(f"the rightmost ends at x={x1}, {x1 - W} px past the right edge")
            if x0 < 0 or y0 < 0:
                over.append(f"they start at x={x0}, y={y0}")
            text = (f"{n} of the {total} {rec['noun']}s this line draws are outside the 720x1600 screen ({'; '.join(over)})"
                    + (f"; {len(gone)} of them are wholly off the screen, where they cannot be seen or tapped" if gone else "")
                    + f". The first is {text.split(' is outside')[0]}. The whole group must fit: "
                    + ("count its rows again (the top of the first row + rows x (row height + gap) must end by y=1600), then use "
                       "fewer or shorter rows or start higher" if y1 > H else
                       "count across again (left edge + items x (width + gap) must end by x=720), then use narrower items or a second row"))
        elif n > 1:
            text += f" (and {n - 1} more like it from the same line)"
        if rec["where"]:
            text += f" (main.py {rec['where']})"
        by_kind[rec["kind"]].append(text)
    told = []
    while len(told) < MAX_ISSUES and any(by_kind.values()):
        for kind in WEIGHT:
            if by_kind[kind] and len(told) < MAX_ISSUES:
                told.append(by_kind[kind].pop(0))
    return told, severity


ARITY = re.compile(r"positional argument|required (positional|keyword-only) argument|unexpected keyword argument|"
                   r"got multiple values for argument|takes no arguments|takes exactly|takes at (least|most)")


PLAIN = (int, float, complex, str, bytes, bool, type(None))


def _app_values(ns):
    """The data main.py defines at its top level (its constants and tables), by identity."""
    return {id(v): v for k, v in ns.items() if not k.startswith("__") and not callable(v)
            and not isinstance(v, PLAIN + (type(sys),)) and not (isinstance(v, (tuple, frozenset)) and not v)}


def _reads_app_value(tb, tree, app_values):
    """Whether the test's line that raised subscripts or reads an attribute of a value main.py defines
    (NEIGHBOURS[4], or a local name bound to the same object)."""
    last = tb
    while last.tb_next is not None:
        last = last.tb_next
    scope, line = last.tb_frame, last.tb_lineno
    for node in ast.walk(tree) if tree is not None else ():
        if not isinstance(node, (ast.Subscript, ast.Attribute)) or not node.lineno <= line <= (node.end_lineno or node.lineno):
            continue
        root = node.value
        while isinstance(root, (ast.Subscript, ast.Attribute)):
            root = root.value
        if isinstance(root, ast.Name):
            value = scope.f_locals.get(root.id, scope.f_globals.get(root.id))
            if id(value) in app_values:
                return True
    return False


def _broken(exc, ns, called_app, path="", tree=None, app_values=()):
    """Whether a test that stopped says nothing about the app. Only when it never got to exercise it:
    it used a name that neither tests.py nor main.py defines, or it raised (in its own lines, in a call
    with arguments the function does not take, or inside the standard library) before its first call
    into an app function other than new_state(), which every test calls only to have a state to set up.
    Anything raised inside main.py, or after the app ran (an IndexError or KeyError while reading what
    the app left behind, an arity error from passing on what it left), or by indexing a table main.py
    defines, is what a wrong app looks like: a failed test."""
    if isinstance(exc, (AssertionError, TimeoutError)):
        return False
    frames = traceback.extract_tb(exc.__traceback__)
    if any(f.filename == path for f in frames):
        return False        # raised inside main.py, or in what main.py called: the app's own error
    if type(exc) is NameError and frames[-1].filename == "tests.py":
        return getattr(exc, "name", None) not in ns
    if called_app:
        return False
    if isinstance(exc, (LookupError, AttributeError)) and frames[-1].filename == "tests.py" \
            and _reads_app_value(exc.__traceback__, tree, app_values):
        return False
    return True


class _Explain(ast.NodeTransformer):
    """`assert a == b` that says what a and b were when it fails."""

    def visit_Assert(self, node):
        if node.msg is not None:
            return node
        src = ast.unparse(node.test)
        t = node.test
        if isinstance(t, ast.Compare) and len(t.ops) == 1:
            op = ast.unparse(ast.Compare(ast.Name("_left"), t.ops, [ast.Name("_right")]))
            new = ast.parse(f"_left = {ast.unparse(t.left)}\n_right = {ast.unparse(t.comparators[0])}\n"
                            f"assert {op}, {src!r} + ' is false: the left side is %r, the right side is %r' % (_left, _right)").body
        else:
            new = ast.parse(f"_value = {src}\nassert _value, {src!r} + ' is false (it is %r)' % (_value,)").body
        for n in new:
            for sub in ast.walk(n):
                ast.copy_location(sub, node)
        return new


def tests(path, tests_path):
    """Run each test_* of TESTS.py in a fresh copy of the app module's names."""
    import violet

    def no_events(timeout=None):
        return iter(())

    violet.events = no_events
    source = open(tests_path).read()
    report = {"passed": [], "failed": [], "error": ""}
    try:
        code = compile(ast.fix_missing_locations(_Explain().visit(ast.parse(source))), "tests.py", "exec")
    except SyntaxError as e:
        report["error"] = f"tests.py line {e.lineno}: {e.msg}"
        return report
    names = [n for n in code.co_names if n.startswith("test_")]

    def too_long(*_):
        raise TimeoutError(f"still running after {TEST_SECONDS} s (an endless loop?)")

    signal.signal(signal.SIGALRM, too_long)
    called = []
    setup = []      # the frame of a running new_state(): what it calls is not yet the test acting on the app
    tree = ast.parse(source)

    def watch(frame, event, arg):
        # The first Python function of main.py that the test enters, new_state() and what it calls aside:
        # from here on the test is about the app.
        if event == "call" and frame.f_code.co_filename == path and not setup:
            if frame.f_code.co_name == "new_state":
                setup.append(frame)
            else:
                called.append(1)
                sys.setprofile(None)
        elif event == "return" and setup and frame is setup[0]:
            del setup[:]

    for name in dict.fromkeys(names):
        random.seed(20261202)
        signal.alarm(TEST_SECONDS)
        ns = {}
        app_values = {}
        del called[:], setup[:]
        try:
            ns = runpy.run_path(path, run_name="violet_app")
            app_values = _app_values(ns)
            exec(code, ns)
            if not callable(ns.get(name)):
                continue
            del called[:], setup[:]
            sys.setprofile(watch)
            try:
                ns[name]()
            finally:
                sys.setprofile(None)
            report["passed"].append(name)
        except SystemExit:
            report["failed"].append({"name": name, "error": "the app called exit()"})
        except BaseException as exc:
            report["failed"].append({"name": name, "error": _trace(path, source), "broken": _broken(exc, ns, bool(called), path, tree, app_values)})
        signal.alarm(0)
    return report


def main():
    mode, path, out = sys.argv[1:4]
    tests_path = sys.argv[4] if len(sys.argv) > 4 else ""
    _no_network()
    sys.argv = [path]
    report = play(path) if mode == "play" else tests(path, tests_path)
    with open(out, "w") as f:
        json.dump(report, f)
    return 0


if __name__ == "__main__":
    sys.exit(main())
