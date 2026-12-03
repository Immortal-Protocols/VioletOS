"""Host tests for the walkthrough judges and the talk-while-building eval: no model, a few seconds.

    /opt/homebrew/bin/python3.12 benchmarks/local-companion/suite/test_walkthrough.py
    WALKTHROUGH_CROSS=1 ... test_walkthrough.py Judges.test_no_app_passes_as_another    # every app against every ask, a minute

fixtures/ holds one hand-written reference app per ask, and apps the local
model built that a judge once got wrong (a game against the phone, a card that
is tapped to turn it, a list typed on a keyboard), ok_* apps that are right in
a way a judge once failed, and wrong_* apps that are wrong in one way a judge
once passed. The judges must pass each right app on
its own ask and on no other, and fail the hollow ones (a counter called
Solitaire, a screen of cards that only reshuffles), each wrong one on its
check, the crashing one and one that hangs. The talk eval and the walkthrough's own run
loop run against fake servers that, like the adapter, take one request at a time.
"""
import argparse
import contextlib
import io
import json
import os
import socket
import sys
import tempfile
import threading
import time
import types
import unittest
from unittest import mock
from concurrent.futures import ProcessPoolExecutor
from dataclasses import dataclass
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import lanes  # noqa: E402
import play  # noqa: E402
import talk_eval  # noqa: E402
import walkthrough  # noqa: E402
from play import Play, source_of  # noqa: E402
from summary import percentile, print_summary  # noqa: E402
from walkthrough import ASKS, BY_NAME, judge_python, row_of  # noqa: E402

FIXTURES = HERE / "fixtures"
REFERENCE = {"todo": "grocery", "water": "pushups"}      # asks judged on another ask's reference app
# Apps the local model built, each right for its ask in a way the judge once failed.
BUILT = {"tictactoe_computer": ("tictactoe",), "connect4_computer": ("connect4",), "flashcards_card": ("flashcards",),
         "todo_keyboard": ("todo", "grocery"), "scoreboard_undo": ("scoreboard",), "intervals_settings": ("intervals",),
         # a field tapped to bring up small letters; glasses that add lines to a history; "PLAYER 1" over each score;
         # a field drawn again with a border once it is chosen; a list of recent answers under the ball
         "todo_field": ("todo", "grocery"), "water_history": ("water", "pushups"), "scoreboard_players": ("scoreboard",),
         "tip_fields": ("tip",), "eightball_history": ("eightball",)}
# Right apps written by hand in a way a judge once failed: a count whose word follows it ("1 glass", "2 glasses"), a
# card whose second tap goes on to the next card, a cell lit up for the last move, a disc drawn falling.
RIGHT = {"ok_water_plural": ("water", "pushups"), "ok_pushup_plural": ("pushups", "water"),
         "ok_water_plural_small": ("water", "pushups"), "ok_flash_onebutton": ("flashcards",),
         "ok_flash_tapcard": ("flashcards",), "ok_ttt_last": ("tictactoe",), "ok_c4_anim": ("connect4",)}
# Apps written to be wrong in one way that a judge once passed: app -> (its ask, the hard checks it must fail).
WRONG = {"wrong_score_wipe": ("scoreboard", {"each side keeps its own score"}),
         "wrong_score_steal": ("scoreboard", {"each side keeps its own score"}),
         "wrong_score_shared": ("scoreboard", {"two sides"}),
         "wrong_todo_forgets": ("todo", {"remembers"}), "wrong_count_forgets": ("water", {"remembers"}),
         "wrong_ttt_vanish": ("tictactoe", {"marks stay"}), "wrong_ttt_xonly": ("tictactoe", {"takes moves"}),
         "wrong_c4_nofall": ("connect4", {"discs fall"}), "wrong_c4_nowin": ("connect4", {"ends"}),
         "wrong_words_cycle": ("flashcards", {"a card has two sides"}),
         "wrong_ttt_overwrite": ("tictactoe", {"marks stay"}), "wrong_c4_onedeep": ("connect4", {"discs stack"}),
         "wrong_todo_samename": ("todo", {"lists what was typed"}), "wrong_todo_onekey": ("todo", {"lists what was typed"}),
         "wrong_count_stale": ("water", {"remembers"}), "wrong_todo_savesfirst": ("todo", {"remembers"})}
APPS = sorted(f.stem for f in FIXTURES.glob("*.py"))
# The only apps that may pass an ask that is not theirs: the two lists and the two counters are one app each,
# and anything that counts taps and remembers the count is a counter (the soft checks tell some of them apart).
ALSO = {(ask, app) for ask in ("pushups", "water")
        for app in ("hollow_solitaire", "scoreboard", "tip", "scoreboard_undo", "flashcards_card", "intervals_settings",
                    "scoreboard_players", "wrong_score_shared", "wrong_score_steal", "wrong_score_wipe",
                    "alarm")}       # its hour is a count that is kept
# Leaks still open, found when the model-built apps joined the table: a shuffled deck answers like an eight ball, and
# small whole numbers (a card's place in its deck, a timer's seconds) line up as a bill, a percent and a tip, or wander
# like a die. Each is a judge to tighten; none may be added without saying so here.
LEAKS = {("eightball", "flashcards_card"), ("tip", "flashcards_card"), ("tip", "intervals_settings"), ("dice", "intervals_settings")}
# A history that gets a line at every tap and is saved is a list to a judge that cannot type into it (recent answers,
# glasses drunk), and a tic tac toe that never says who won fails only a soft check.
# Any app that fetches something is a weather app to a judge that only sees a request go out.
LEAKS |= {("weather", "stocks")}
LEAKS |= {(ask, app) for ask in ("grocery", "todo") for app in ("eightball_history", "water_history")} | {("tictactoe", "wrong_ttt_nowin")}
# Wrong apps that a judge once passed, one or two per judge; each must stay failed. WALKTHROUGH_CROSS=1 runs the whole table.
ONCE_PASSED = """solitaire=hollow_shuffler solitaire=hollow_solitaire pushups=crasher connect4=snake grocery=pushups dice=tip
    dice=grocery doodle=coin stopwatch=intervals eightball=grocery flashcards=eightball memory=tictactoe scoreboard=tip
    tip=eightball converter=tip breathing=intervals snake=stopwatch tictactoe=tip flashcards=intervals_settings
    scoreboard=intervals_settings scoreboard=flashcards_card flashcards=solitaire memory=tictactoe_computer"""
# A counter with a setting that wraps around, drawn before its count: the count is the place that keeps counting.
GOAL_FIRST = """import violet
goal, count = 8, violet.load("glasses", 0)
def draw(s):
    s.fill(violet.BACKGROUND)
    s.header("Water")
    s.button(60, 300, 600, 120, "Goal: %d glasses" % goal)
    COUNT
    s.button(60, 800, 600, 300, "+1 glass")
    s.button(60, 1200, 600, 140, "Reset")
    s.show()
s = violet.Screen()
draw(s)
for e in violet.events():
    if e.down and e.inside(60, 300, 600, 120):
        goal = 6 if goal >= 10 else goal + 2
    elif e.down and e.inside(60, 800, 600, 300):
        count += 1
    elif e.down and e.inside(60, 1200, 600, 140):
        count = 0
    violet.save("glasses", count)
    draw(s)
"""
SEEN = 's.text(60, 560, "%d today" % count, 96, violet.INK, True)'
UNDER = 's.text(60, 560, "%d today" % count, 96, violet.INK, True); s.rect(40, 520, 640, 200, violet.PANEL)'
_reports: dict = {}


def judge_pair(pair):
    ask, app = pair
    manifest = {"weather": "caps: net\n", "stocks": "caps: net\n", "alarm": "caps: audio-out\n"}.get(app, "")
    return judge_python(BY_NAME[ask], FIXTURES / f"{app}.py", manifest=manifest, python=sys.executable)


def judge(ask, app):
    if (ask, app) not in _reports:
        _reports[ask, app] = judge_pair((ask, app))
    return _reports[ask, app]


def judge_all(pairs):
    """Judge these (ask, app) pairs on several cores (reading the screen after every tap is the judge's own work)."""
    new = [pair for pair in dict.fromkeys(pairs) if pair not in _reports]
    with ProcessPoolExecutor(min(8, os.cpu_count() or 2)) as pool:
        _reports.update(zip(new, pool.map(judge_pair, new)))
    return {pair: _reports[pair] for pair in pairs}


def failed(report, soft=False):
    return {c["name"] for c in report.checks if not c["ok"] and c["soft"] == soft}


def judge_source(ask, source):
    with tempfile.TemporaryDirectory() as tmp:
        (Path(tmp) / "main.py").write_text(source)
        return judge_python(BY_NAME[ask], Path(tmp) / "main.py", python=sys.executable)


class Judges(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        judge_all([(a.name, REFERENCE.get(a.name, a.name)) for a in ASKS]
                  + [(ask, app) for app, asks in {**BUILT, **RIGHT}.items() for ask in asks]
                  + [(ask, app) for app, (ask, _) in WRONG.items()] + [("tictactoe", "wrong_ttt_nowin")]
                  + [tuple(pair.split("=")) for pair in ONCE_PASSED.split()])

    def test_every_ask_has_a_reference_app_that_passes(self):
        soft = {}
        for ask in ASKS:
            r = judge(ask.name, REFERENCE.get(ask.name, ask.name))
            self.assertTrue(r.hard_ok, f"{ask.name}: {[c for c in r.checks if not c['ok']]}")
            self.assertGreaterEqual(r.count(False)[1], 4, ask.name)
            if not r.soft_ok:
                soft[ask.name] = failed(r, soft=True)
        self.assertEqual(soft, {"dice": {"shows the number"}})      # its die is drawn with pips

    def test_hollow_solitaires_fail_though_they_run(self):
        r = judge("solitaire", "hollow_solitaire")
        self.assertEqual(failed(r), {"deals cards", "cards move", "one move at a time"})    # it starts and survives use
        r = judge("solitaire", "hollow_shuffler")
        self.assertEqual(failed(r), {"the table holds still", "one move at a time"})        # it even shows cards that change

    def test_hollow_solitaire_is_a_fine_counter(self):
        self.assertTrue(judge("pushups", "hollow_solitaire").hard_ok)

    def test_crashing_app_fails(self):
        r = judge("pushups", "crasher")
        self.assertFalse(r.hard_ok)
        self.assertIn("survives use", failed(r))
        self.assertIn("IndexError", next(c["detail"] for c in r.checks if c["name"] == "survives use"))

    def test_wrong_apps_that_once_passed_fail(self):
        for pair in ONCE_PASSED.split():
            ask, app = pair.split("=")
            self.assertFalse(judge(ask, app).hard_ok, pair)

    def test_apps_wrong_in_one_way_fail_that_check(self):
        for app, (ask, checks) in WRONG.items():
            self.assertEqual(failed(judge(ask, app)), checks, app)
        # Still open: a win that is never said is a soft check, so this one is hard and not soft.
        r = judge("tictactoe", "wrong_ttt_nowin")
        self.assertEqual((failed(r), failed(r, soft=True)), (set(), {"three in a row wins"}))

    @unittest.skipUnless(os.environ.get("WALKTHROUGH_CROSS"), "a minute: set WALKTHROUGH_CROSS=1")
    def test_no_app_passes_as_another(self):
        reports = judge_all([(a.name, app) for a in ASKS for app in APPS])
        passed = {pair for pair, r in reports.items() if r.hard_ok}
        own = ({(a.name, REFERENCE.get(a.name, a.name)) for a in ASKS}
               | {(ask, app) for app, asks in {**BUILT, **RIGHT}.items() for ask in asks})
        self.assertEqual(passed - own, ALSO | LEAKS)
        self.assertEqual(own - passed, set())

    def test_apps_the_model_built_pass_their_own_ask(self):
        soft = {}
        for app, asks in BUILT.items():
            for ask in asks:
                r = judge(ask, app)
                self.assertTrue(r.hard_ok, f"{ask}={app}: {[c for c in r.checks if not c['ok']]}")
                if not r.soft_ok:
                    soft[app] = failed(r, soft=True)
        self.assertEqual(soft, {"scoreboard_undo": {"nothing painted over"}})    # its points sit under its + and - buttons

    def test_right_apps_a_judge_once_failed_pass(self):
        for app, asks in RIGHT.items():
            for ask in asks:
                r = judge(ask, app)
                self.assertTrue(r.soft_ok, f"{ask}={app}: {[c for c in r.checks if not c['ok']]}")

    def test_a_count_keeps_its_name_when_its_word_changes(self):
        self.assertEqual([play.stem(w) for w in ("glass", "glasses", "Pushups", "time", "times", "penny", "pennies", "s")],
                         ["gla", "gla", "pushup", "tim", "tim", "penny", "penny", "s"])
        with tempfile.TemporaryDirectory() as tmp, Play(FIXTURES / "ok_water_plural.py", Path(tmp), python=sys.executable) as p:
            seen = [p.counts()]
            for _ in range(2):
                p.tap_text("Drink")
                seen.append(p.counts())
        self.assertEqual(seen, [{("# gla", 0, 0): float(n)} for n in (0, 1, 2)])

    def test_a_game_against_the_phone_is_judged_by_its_marks(self):
        r = judge("tictactoe", "tictactoe_computer")
        self.assertIn("three in a row wins", {c["name"] for c in r.checks if c["ok"]})
        source = (FIXTURES / "tictactoe_computer.py").read_text()
        self.assertIn("(0, 1, 2), (3, 4, 5), (6, 7, 8),", source)
        rows = judge_source("tictactoe", source.replace("(0, 1, 2), (3, 4, 5), (6, 7, 8),", "(0, 1, 5), (3, 4, 8), (6, 7, 2),"))
        self.assertEqual(failed(rows, soft=True), {"three in a row wins"})      # a row of three goes unnoticed
        r = judge("connect4", "connect4_computer")
        self.assertIn("four in a row wins", {c["name"] for c in r.checks if c["ok"]})
        source = (FIXTURES / "connect4_computer.py").read_text()
        self.assertIn("            state[\"board\"][r][col] = None\n", source)
        wiped = judge_source("connect4", source.replace("            state[\"board\"][r][col] = None\n",
                                                        "            state[\"board\"][ROWS - 1][col] = None\n"))
        self.assertIn("drops discs", failed(wiped))         # much as it was built: the phone's thinking wipes discs off the board

    def test_a_list_typed_on_a_keyboard_must_still_remember(self):
        source = (FIXTURES / "todo_keyboard.py").read_text()
        self.assertEqual(source.count("violet.save(NEW_KEY, state)"), 1)
        r = judge_source("todo", source.replace("violet.save(NEW_KEY, state)", "pass"))
        self.assertEqual(failed(r), {"remembers"})
        self.assertIn("a relaunch shows []", next(c["detail"] for c in r.checks if c["name"] == "remembers"))

    def test_a_count_is_the_place_that_keeps_counting_and_must_be_seen(self):
        r = judge_source("water", GOAL_FIRST.replace("COUNT", SEEN))
        self.assertTrue(r.soft_ok, r.failed())
        r = judge_source("water", GOAL_FIRST.replace("COUNT", UNDER))       # the count is painted over by a panel
        self.assertEqual((failed(r), failed(r, soft=True)), ({"keeps counting", "remembers"}, {"in even steps", "nothing painted over"}))

    def test_a_coin_may_say_it_in_a_sentence(self):
        source = (FIXTURES / "coin.py").read_text()
        self.assertIn("side or", source)
        r = judge_source("coin", source.replace("side or", '(side and f"It\'s {side}!") or'))
        self.assertTrue(r.hard_ok, r.failed())

    def test_an_app_that_hangs_fails_fast(self):
        source = "import violet\ns = violet.Screen()\ns.fill(0)\ns.header('Stuck')\ns.show()\nwhile True:\n    pass\n"
        t0 = time.monotonic()
        with mock.patch.object(play, "STEP_SECONDS", 2):
            r = judge_source("tictactoe", source)
        self.assertLess(time.monotonic() - t0, 8)       # one wait, not one per relaunch
        self.assertFalse(r.hard_ok)
        self.assertIn("hung", next(c["detail"] for c in r.checks if c["name"] == "starts"))

    def test_a_judge_gives_up_on_an_app_that_takes_too_long(self):
        app = walkthrough.App(FIXTURES / "coin.py", Path(tempfile.gettempdir()), python=sys.executable, budget=-1)
        with self.assertRaises(walkthrough.Stuck):
            app.play()

    def test_asks_and_rows(self):
        self.assertGreaterEqual(len(ASKS), 25)
        self.assertEqual(len(BY_NAME), len(ASKS))
        self.assertGreaterEqual(sum(a.split == "holdout" for a in ASKS), 8)
        sys.path.insert(0, str(walkthrough.REPO / "companion/mac"))
        from violet_builder.linter import route_language
        self.assertEqual({a.name for a in ASKS if route_language(a.said) == "rust"}, {a.name for a in ASKS if a.lang == "rust"})
        row = row_of(BY_NAME["tip"], judge("tip", "tip"), built=True, total_s=12.0)
        self.assertTrue(row["hard"] and row["soft"] and json.dumps(row))
        self.assertEqual(row["judge"], "play")
        traced = row_of(BY_NAME["snake"], judge("tip", "tip"), "trace", built=True, total_s=12.0)   # a Rust app that runs
        self.assertEqual((traced["hard"], traced["soft"], traced["runs"]), (False, False, True))


@dataclass
class Built:
    ok: bool
    name: str
    title: str = "App"
    lang: str = "python"
    path: str = ""
    total_s: float = 1.0
    repairs: int = 0
    error: str = ""


class Run(unittest.TestCase):
    """The walkthrough's own loop, with the builder replaced: each ask gets a row whatever the builder returns."""

    def walk(self, build, *argv, own=True):
        harness = types.ModuleType("violet_builder.harness")
        harness.build_app_local = build
        server = ThreadingHTTPServer(("127.0.0.1", 0), OneAtATime)
        server.busy = threading.Lock()
        threading.Thread(target=server.serve_forever, daemon=True).start()
        self.addCleanup(server.server_close)
        self.addCleanup(server.shutdown)
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        tmp = Path(holder.name)
        self.work, self.out = tmp / "ws", tmp / "out.jsonl"
        (self.work / "pylib").mkdir(parents=True)
        (self.work / "pylib/violet.py").write_bytes((walkthrough.REPO / "apps/lib/python/violet.py").read_bytes())
        if own:
            (self.work / ".walkthrough").write_text("")
        argv = ["walkthrough.py", "--port", str(server.server_address[1]), "--no-launch", "--workspace", str(self.work),
                "--out", str(self.out), "--host-python", sys.executable, *argv]
        printed = io.StringIO()
        with mock.patch.dict(sys.modules, {"violet_builder": types.ModuleType("violet_builder"), "violet_builder.harness": harness}), \
                mock.patch.object(sys, "argv", argv), contextlib.redirect_stdout(printed), contextlib.redirect_stderr(printed):
            code = walkthrough.main()
        rows = [json.loads(line) for line in self.out.read_text().splitlines()]
        return code, {r["ask"]: r for r in rows if "ask" in r}, printed.getvalue()

    def put(self, name, fixture):
        (self.work / "python" / name).mkdir(parents=True)
        (self.work / "python" / name / "main.py").write_text((FIXTURES / f"{fixture}.py").read_text())

    def test_every_ask_gets_a_row_and_the_table_keeps_kinds_apart(self):
        seen = []

        def build(request, workspace, *, port, host_python):
            seen.append(sorted(p.name for p in (workspace / "python").iterdir()) if (workspace / "python").is_dir() else [])
            if "coin" in request:
                self.put("flipper", "coin")
                return Built(True, "flipper")
            if "solitaire" in request:
                self.put("cards", "hollow_solitaire")
                return Built(True, "cards")
            if "tic tac" in request:
                return Built(True, "nofile")                    # says done, but nothing is there
            if "snake" in request:
                return Built(True, "snake", lang="rust")
            if "stopwatch" in request:
                return Built(False, "x", error=None)
            raise RuntimeError("the model went away")

        with mock.patch.object(walkthrough, "judge_rust", lambda ask, work, name: None):       # no Rust toolchain here
            code, rows, printed = self.walk(build, *(f"--name={n}" for n in ("coin", "solitaire", "tictactoe", "snake", "stopwatch", "tip")))
        self.assertEqual(code, 1)
        self.assertEqual(list(rows), ["solitaire", "tictactoe", "tip", "coin", "snake", "stopwatch"])
        self.assertEqual([walkthrough.mark_of(r) for r in rows.values()],
                         ["HOLLOW", "HOLLOW", "NO BUILD", "PASS", "UNJUDGED", "NO BUILD"])
        self.assertEqual(rows["tictactoe"]["failed"], ["has a program"])
        self.assertIn("RuntimeError", rows["tip"]["error"])
        self.assertTrue(all(apps == [] for apps in seen), seen)            # each ask met a workspace without earlier apps
        self.assertTrue((self.out.with_name("out-apps") / "coin.py").is_file())
        table = next(line.split() for line in printed.splitlines() if line.startswith("all "))
        #                           asks built played hard soft hollow rust   unjudged
        self.assertEqual(table[:9], ["all", "6", "4", "3", "1", "1", "2", "0/0", "1"])
        self.assertIn("unjudged: snake", printed)

    def test_a_rust_app_that_runs_is_not_a_hard_pass(self):
        ran = walkthrough.Report()
        ran.hard("survives use", True)
        with mock.patch.object(walkthrough, "judge_rust", lambda ask, work, name: ran):
            code, rows, printed = self.walk(lambda *a, **k: Built(True, "snake", lang="rust"), "--name", "snake")
        self.assertEqual((code, walkthrough.mark_of(rows["snake"]), rows["snake"]["hard"]), (0, "runs", False))
        table = next(line.split() for line in printed.splitlines() if line.startswith("all "))
        self.assertEqual(table[:9], ["all", "1", "1", "0", "0", "0", "0", "1/1", "0"])

    def test_someone_elses_workspace_is_left_alone(self):
        def build(request, workspace, *, port, host_python):
            return Built(True, "mine")

        with mock.patch.object(walkthrough, "own_workspace", lambda work: self.put("mine", "coin") or False):
            code, rows, printed = self.walk(build, "--name", "coin", own=False)
        self.assertEqual(code, 0)
        self.assertTrue((self.work / "python/mine/main.py").is_file())
        self.assertIn("was not made by the walkthrough", printed)

    def test_a_mistyped_ask_is_an_error(self):
        for argv in (["--name", "solitare"], ["--judge", "solitare", str(FIXTURES / "coin.py")]):
            with mock.patch.object(sys, "argv", ["walkthrough.py", *argv]), contextlib.redirect_stderr(io.StringIO()):
                with self.assertRaises(SystemExit) as raised:
                    walkthrough.main()
            self.assertEqual(raised.exception.code, 2)


class Player(unittest.TestCase):
    def test_relaunch_keeps_saved_state_and_time_is_fake(self):
        with tempfile.TemporaryDirectory() as tmp:
            with Play(FIXTURES / "hollow_solitaire.py", Path(tmp), python=sys.executable) as p:
                self.assertTrue(p.tap_text("Deal"))
                self.assertIn("Deals: 1", p.texts())
                t0 = time.monotonic()
                p.idle(3600)
                self.assertLess(time.monotonic() - t0, 2)
            with Play(FIXTURES / "hollow_solitaire.py", Path(tmp), python=sys.executable) as p:
                self.assertIn("Deals: 1", p.texts())
                self.assertEqual(p.numbers(), [1.0])

    def test_home_button_is_not_a_target_and_goes_home(self):
        with tempfile.TemporaryDirectory() as tmp:
            with Play(FIXTURES / "tictactoe.py", Path(tmp), python=sys.executable) as p:
                self.assertIsNone(p.find("Home"))
                self.assertEqual(len(p.cells(9)), 9)
                p.tap(100, 110)
                self.assertTrue(p.home and p.alive)

    def test_a_finger_only_reaches_the_screen(self):
        source = ("import violet\nn = 0\ns = violet.Screen()\n"
                  "def draw():\n    s.fill(0)\n    s.header('Keys')\n    s.text(40, 300, 'taps %d' % n)\n"
                  "    s.button(40, 1550, 300, 110, 'Low')\n    s.button(380, 1400, 300, 110, 'High')\n    s.show()\n"
                  "draw()\nfor e in violet.events():\n    if e.down:\n        n += 1\n    draw()\n")
        with tempfile.TemporaryDirectory() as tmp:
            (Path(tmp) / "main.py").write_text(source)
            with Play(Path(tmp) / "main.py", Path(tmp) / "data", python=sys.executable) as p:
                self.assertIsNone(p.find("Low"))            # its middle is below the screen's last row
                self.assertFalse(p.tap(190, 1605))
                self.assertIn("taps 0", p.texts())
                self.assertTrue(p.tap_text("High"))
                self.assertIn("taps 1", p.texts())
            r = judge_source("pushups", source)
            self.assertIn("fits the screen", failed(r, soft=True))

    def test_words_written_again_over_what_covered_them_are_seen(self):
        frame = ("import violet\ns = violet.Screen()\ns.fill(0)\ns.header('Field')\ns.text(60, 320, 'BILL', 40)\n"
                 "s.text(60, 420, 'TOTAL', 40)\ns.rect(40, 300, 640, 100, violet.PANEL)\nAGAIN\ns.show()\n"
                 "for e in violet.events():\n    pass\n")
        with tempfile.TemporaryDirectory() as tmp:
            for again, lost in (("s.text(60, 320, 'BILL', 40)", []), ("s.text(60, 420, 'BILL', 40)", ["BILL"]), ("pass", ["BILL"])):
                (Path(tmp) / "main.py").write_text(frame.replace("AGAIN", again))
                with Play(Path(tmp) / "main.py", Path(tmp) / "data", python=sys.executable) as p:
                    self.assertEqual(p.lost, lost, again)

    def test_numbers_keep_their_names_when_a_line_is_added(self):
        with tempfile.TemporaryDirectory() as tmp:
            with Play(FIXTURES / "water_history.py", Path(tmp), python=sys.executable) as p:
                total = ("# ml", 0, 0)
                self.assertEqual(p.counts()[total], 0)
                p.tap_text(r"\+250 ml")
                self.assertEqual((p.counts()[total], p.counts()["gla #", 0, 0]), (250, 1))

    def test_packaged_program_splits_into_source_and_manifest(self):
        with tempfile.TemporaryDirectory() as tmp:
            body = b"caps: net\n"
            packed = Path(tmp) / "app"
            packed.write_bytes(b"#!/bin/python3\nprint(1)\n" + body + len(body).to_bytes(2, "little") + b"VMF1")
            self.assertEqual(source_of(packed), ("#!/bin/python3\nprint(1)\n", "caps: net\n"))


class OneAtATime(BaseHTTPRequestHandler):
    """Like the adapter: one request at a time, 429 otherwise; a reply takes max_tokens milliseconds."""

    def do_POST(self):
        asked = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
        if not self.server.busy.acquire(blocking=False):
            return self._send(429, {"error": "busy"})
        try:
            time.sleep(asked["max_tokens"] / 1000)
            reply = getattr(self.server, "reply", "Okay.")
            if reply is None:
                return self._send(200, None)
            self._send(200, {"choices": [{"message": {"content": reply}, "finish_reason": "stop"}],
                             "usage": {"completion_tokens": asked["max_tokens"]}})
        finally:
            self.server.busy.release()

    def do_GET(self):
        self._send(200, {"status": "listening"})

    def _send(self, status, body):
        data = json.dumps(body).encode() if body is not None else b"not json"
        self.send_response(status)
        self.send_header("Content-Length", str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def log_message(self, *args):
        pass


class Talk(unittest.TestCase):
    def setUp(self):
        self.servers = []
        for _ in range(2):
            server = ThreadingHTTPServer(("127.0.0.1", 0), OneAtATime)
            server.busy = threading.Lock()
            threading.Thread(target=server.serve_forever, daemon=True).start()
            self.servers.append(server)
        self.voice, self.build = (s.server_address[1] for s in self.servers)

    def tearDown(self):
        for server in self.servers:
            server.shutdown()
            server.server_close()

    def run_talk(self, voice, build):
        return talk_eval.run(argparse.Namespace(voice_port=voice, build_port=build, turns=4, gap=0.05, head_start=0.1,
                                                patience=30, build_tokens=700, build_ask=None, effort=None))

    def test_two_lanes_answer_every_turn_first_try(self):
        row = self.run_talk(self.voice, self.build)
        self.assertTrue(row["pass"], row)
        self.assertEqual((row["turns"], row["answered_first_try"], row["rejections"]), (4, 4, 0))
        self.assertLess(row["p90_s"], 0.5)

    def test_one_lane_starves_the_voice(self):
        row = self.run_talk(self.build, self.build)
        self.assertFalse(row["pass"])
        self.assertGreater(row["rejections"], 0)
        self.assertGreater(row["max_s"], 0.5)      # the turn waited out the build
        self.assertTrue(row["build_ok"])
        print_summary([row])

    def test_a_lane_uses_a_running_server_or_starts_and_stops_one(self):
        with lanes.Lane(self.voice, launch=False) as lane:
            self.assertEqual(lane.meta()["started_here"], False)
            self.assertIn("unknown", lane.meta()["flags"])
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            free = probe.getsockname()[1]
        with self.assertRaises(SystemExit):
            lanes.Lane(free, launch=False).__enter__()
        server = ("import http.server, sys\n"
                  "class H(http.server.BaseHTTPRequestHandler):\n"
                  "    def do_GET(self):\n"
                  "        self.send_response(200); self.send_header('Content-Length', '2'); self.end_headers(); self.wfile.write(b'{}')\n"
                  "    def do_POST(self):\n"
                  "        open(sys.argv[-2], 'a').write(self.rfile.read(int(self.headers['Content-Length'])).decode() + '\\n')\n"
                  "        self.do_GET()\n"
                  "    def log_message(self, *a): pass\n"
                  "http.server.HTTPServer(('127.0.0.1', int(sys.argv[-1])), H).serve_forever()\n")
        holder = tempfile.TemporaryDirectory()
        self.addCleanup(holder.cleanup)
        posts = Path(holder.name) / "posts"
        fake = lambda port, environment=None: [sys.executable, "-c", server, "--engine", "native", "--loop-passes", "3",
                                               "--posts", str(posts), str(port)]
        with mock.patch.object(lanes, "command", fake):
            with lanes.Lane(free, wait=20) as lane:
                self.assertEqual(lanes.health(free), {})
                self.assertEqual(json.loads(posts.read_text())["max_tokens"], 8)        # the model was loaded before any measuring
                self.assertEqual(lane.meta(), {"port": free, "started_here": True,
                                               "flags": f"--engine native --loop-passes 3 --posts posts {free}"})
            self.assertIsNone(lanes.health(free))
            # Ctrl-C while it is starting: the server must not outlive the benchmark.
            lane = lanes.Lane(free, wait=20)
            with mock.patch.object(lanes, "chat_when_free", side_effect=KeyboardInterrupt), self.assertRaises(KeyboardInterrupt):
                lane.__enter__()
            self.assertIsNone(lane.proc)
            self.assertIsNone(lanes.health(free))

    def test_the_launch_command_comes_from_the_companion_and_dies_with_us(self):
        asked = []

        def ran(argv, **kw):
            asked.append(argv)
            return mock.Mock(returncode=0, stdout=json.dumps(["python", "nano_server.py", "--port", "1"]), stderr="")

        with mock.patch.object(lanes.subprocess, "run", ran):
            self.assertEqual(lanes.command(1, Path("/env"))[0], "python")
        self.assertEqual(asked[0][1:], [str(lanes.LAUNCH), "--port", "1", "--print", "--exit-with-parent", "--environment", "/env"])
        self.assertTrue(lanes.LAUNCH.is_file())

    def test_an_empty_reply_is_not_an_answer(self):
        self.servers[0].reply = ""
        row = self.run_talk(self.voice, self.build)
        self.assertEqual((row["turns"], row["answered"], row["answered_first_try"], row["pass"]), (4, 0, 0, False))
        self.assertEqual(row["voice_turns"][0]["finish"], "stop")

    def test_a_lane_that_answers_nonsense_or_dies_is_a_failed_row_not_a_traceback(self):
        self.servers[0].reply = None            # 200, but not JSON
        row = self.run_talk(self.voice, self.build)
        self.assertEqual((row["answered"], row["pass"], row["build_ok"]), (0, False, True))
        self.assertEqual(row["voice_turns"][0]["status"], 0)
        with socket.socket() as probe:
            probe.bind(("127.0.0.1", 0))
            gone = probe.getsockname()[1]
        row = self.run_talk(self.voice, gone)   # nothing listens on the build port
        self.assertEqual((row["build_ok"], row["pass"]), (False, False))
        self.assertIn("HTTP 0", row["build_detail"])
        print_summary([row])

    def test_percentile(self):
        self.assertEqual(percentile([1, 2, 3, 4, 5, 6, 7, 8, 9, 10], 0.9), 9)
        self.assertEqual(percentile([], 0.9), 0.0)


if __name__ == "__main__":
    unittest.main()
