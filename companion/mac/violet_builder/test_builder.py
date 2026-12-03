"""Host tests for the local app builder: a scripted model stands in for the build lane
(no model, no network); the apps are really built and tapped in a scratch workspace.

    python3 companion/mac/violet_builder/test_builder.py
"""
from __future__ import annotations

import json
import shutil
import sys
import tempfile
import threading
import time
import unittest
import urllib.error
from unittest import mock
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE.parent))
from violet_builder import harness, prompts  # noqa: E402
from violet_builder.harness import BuildResult, ModelError, Reply, build_app_local, call_model  # noqa: E402
from violet_builder.linter import apply_edits, lint_structure, parse_model_output, route_language, split_tests  # noqa: E402
from violet_builder.server import Server  # noqa: E402

# The system prompt's own example is a complete app in the staged structure.
LIGHTS = parse_model_output(prompts.APP_SYSTEM_PROMPT.split("write):\n")[1], "python").code
BRIEF = ('```json\n{"name": "lights", "title": "Lights Out", "kind": "form", "caps": [], "summary": "A puzzle of lights to turn off.",'
         ' "behaviours": ["tap a light to flip it and its neighbours", "New game deals a board"],'
         ' "checks": ["flipping a corner changes three lights"]}\n```')
TESTS = '''```python
def test_flip_corner():
    state = new_state()
    state["on"] = [[False] * N for _ in range(N)]
    flip(state, 0, 0)
    # a corner has two neighbours
    assert sum(map(sum, state["on"])) == 3
```'''


def code_reply(code: str, name: str = "lights", title: str = "Lights Out") -> str:
    return f'```json\n{{"name":"{name}","title":"{title}","caps":[]}}\n```\n```python\n{code}\n```'


class Script:
    """A model that answers each phase from a list, and records what it was asked."""

    def __init__(self, **by_phase):
        self.by_phase = {k: list(v) for k, v in by_phase.items()}
        self.calls: list[dict] = []

    def asked(self, phase):
        return [c for c in self.calls if c["phase"] == phase]

    def __call__(self, messages, *, max_tokens, effort, phase):
        self.calls.append({"phase": phase, "effort": effort, "ask": messages[-1]["content"], "turns": len(messages)})
        if phase == "review" and not self.by_phase.get("review"):
            return Reply(text="1. DONE: flip, the lights\n2. DONE: on_tap, New game")
        if phase == "tests" and not self.by_phase.get("tests"):
            return Reply(text="I have no tests to add.")
        got = self.by_phase[phase].pop(0)
        if isinstance(got, Exception):
            raise got
        return got if isinstance(got, Reply) else Reply(text=got, tokens=len(got) // 4, seconds=0.01, tok_s=100.0)


class Workspace(unittest.TestCase):
    """A scratch agent workspace with what a Python build needs (tools/agent_build.py setup)."""

    def setUp(self):
        self.ws = Path(tempfile.mkdtemp(prefix="violet-builder-test-")).resolve()
        (self.ws / "pylib").mkdir()
        (self.ws / "python").mkdir()
        shutil.copy2(REPO / "apps/lib/python/violet.py", self.ws / "pylib/violet.py")
        self.addCleanup(shutil.rmtree, self.ws, True)

    def build(self, request, llm, **kw) -> BuildResult:
        self.events: list[dict] = []
        return build_app_local(request, self.ws, llm=llm, host_python=sys.executable, on_event=self.events.append, **kw)


class Parser(unittest.TestCase):
    def test_unterminated_fence_is_code(self):
        got = parse_model_output('```json\n{"name":"a b","title":"T"}\n```\n```python\nimport violet\ndef f():\n    return 1', "python")
        self.assertEqual((got.name, got.title), ("a-b", "T"))
        self.assertEqual(got.code, "import violet\ndef f():\n    return 1")

    def test_edits_replace_and_add_definitions(self):
        new, names, err = apply_edits(LIGHTS, "import math\nN = 5\n\ndef solved(state):\n    return False\n\n"
                                              "def helper(a):\n    return math.floor(a)\n")
        self.assertIsNone(err)
        self.assertEqual(names, ["N", "solved", "helper", "imports"])
        self.assertIsNone(lint_structure(new))
        self.assertIn("import math\nimport random\n", new)
        self.assertIn("\nN = 5\nCELL = 150\n", new)
        self.assertIn("def solved(state):\n    return False\n\n\ndef cell_rect", new)
        self.assertLess(new.index("def helper"), new.index("def on_tap"))
        self.assertEqual(new.count("def solved"), 1)

    def test_edits_to_a_source_that_does_not_parse(self):
        broken = LIGHTS.replace("def solved(state):", "def solved(state:")
        new, names, err = apply_edits(broken, 'def solved(state):\n    """True when every light is off."""\n    return not any(any(r) for r in state["on"])\n')
        self.assertEqual((names, err), (["solved"], None))
        self.assertIsNone(lint_structure(new))

    def test_new_function_lands_above_the_script_that_runs(self):
        seed = ('#!/bin/python3\nimport violet\nfrom violet import ui, Journal\n\nstore = Journal("t", {"n": 0})\n\n'
                'def view(s):\n    return ui.Column(ui.BigNumber(f"Count {s[\'n\']}"))\n\nui.run("T", store, view)\n')
        patch = ('def toggle():\n    store.save()\n\ndef view(s):\n    return ui.Column(ui.Button("Theme", on_tap=toggle))\n')
        new, names, err = apply_edits(seed, patch)
        self.assertEqual((names, err), (["toggle", "view"], None))
        self.assertLess(new.index("def toggle"), new.index("ui.run("))
        self.assertEqual(new.count("def view"), 1)

    def test_fix_that_is_only_an_import(self):
        new, names, err = apply_edits(LIGHTS, "from violet import BACKGROUND, PANEL, INK, ACCENT, WHITE\n")
        self.assertEqual((names, err), (["imports"], None))
        self.assertIn("ACCENT, WHITE\nimport random\n", new)
        self.assertEqual(apply_edits(LIGHTS, "print('hi')\n")[2], "The fix held no function, constant or import")

    def test_nearly_json_brief_is_read(self):
        got = harness._json_block('{"name":"slug":"tipcalc","title":"Tip Calculator","kind":"form","caps":[],'
                                  '"summary":"Work out a tip.","behaviours":["Tap a preset (10%, 15%)","Tap \'Reset\'"],"checks":["50 at 20% is 10"]}')
        self.assertEqual((got["name"], got["title"], got["kind"], got["caps"]), ("tipcalc", "Tip Calculator", "form", []))
        self.assertEqual((got["behaviours"], got["checks"]), (["Tap a preset (10%, 15%)", "Tap 'Reset'"], ["50 at 20% is 10"]))

    def test_whole_program_fix_replaces_the_file(self):
        new, names, _ = apply_edits(LIGHTS, LIGHTS.replace("N = 4", "N = 3"))
        self.assertEqual(names, ["(whole file)"])
        self.assertIn("N = 3", new)

    def test_fix_is_split_into_app_and_tests(self):
        app, tests = split_tests("def flip(state, r, c):\n    pass\n\ndef test_flip():\n    assert True\n")
        self.assertTrue(app.startswith("def flip") and "test_" not in app)
        self.assertTrue(tests.startswith("def test_flip"))

    def test_structure_is_required(self):
        self.assertIn("on_tap()", lint_structure("def new_state():\n    return {}\ndef draw(s, state): pass\ndef main(): pass\n"))

    def test_placeholder_functions_are_named(self):
        hollow = LIGHTS.replace(LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")], "def draw(s, state):\n    ...\n\n\n")
        self.assertEqual(lint_structure(hollow), "These functions are placeholders with no code: draw(). Write each of them in full.")
        self.assertIsNone(lint_structure(LIGHTS))


class Lane(unittest.TestCase):
    def body(self, text="hi", finish="stop"):
        return 200, {"choices": [{"message": {"content": text}, "finish_reason": finish}], "usage": {"completion_tokens": 50},
                     "nanoattention": {"decode_seconds": 0.5, "prefill_seconds": 0.25}}

    def test_busy_lane_is_waited_for(self):
        answers = [(429, {}), (429, {}), self.body()]
        slept: list[float] = []
        got = call_model(1, [], post=lambda *a: answers.pop(0), sleep=slept.append)
        self.assertEqual((got.text, got.finish, got.tokens, got.tok_s, got.prefill_s), ("hi", "stop", 50, 100.0, 0.25))
        self.assertEqual(len(slept), 2)

    def test_effort_is_sent_and_dropped_for_an_old_adapter(self):
        sent: list[dict] = []
        answers = [(400, {"error": '{"message": "stop, logprobs and reasoning_effort controls are not supported"}'}), self.body()]

        def post(url, payload, timeout):
            sent.append(dict(payload))
            return answers.pop(0)

        harness._NO_EFFORT.discard(2)
        call_model(2, [], effort="low", post=post)
        self.assertEqual(sent[0]["reasoning_effort"], "low")
        self.assertNotIn("reasoning_effort", sent[1])
        self.assertEqual(sent[0]["temperature"], 0.0)
        harness._NO_EFFORT.discard(2)

    def test_other_errors_fail_the_turn(self):
        with self.assertRaises(ModelError):
            call_model(3, [], post=lambda *a: (500, {"error": "boom"}))

    def test_lane_that_is_not_listening_yet_is_waited_for(self):
        now = [0.0]

        def refuse(*a):
            raise urllib.error.URLError(ConnectionRefusedError(61, "Connection refused"))

        with self.assertRaises(ModelError):
            call_model(5, [], post=refuse, sleep=lambda s: now.__setitem__(0, now[0] + s), clock=lambda: now[0])
        self.assertGreaterEqual(now[0], harness.START_SECONDS)
        answers = [refuse, refuse, lambda *a: self.body()]
        self.assertEqual(call_model(5, [], post=lambda *a: answers.pop(0)(), sleep=lambda s: None).text, "hi")

    def test_reply_without_choices_is_a_model_error(self):
        with self.assertRaises(ModelError):
            call_model(6, [], post=lambda *a: (200, {"error": "x"}))

    def test_cancel_abandons_a_running_turn(self):
        cancel = threading.Event()
        threading.Timer(0.05, cancel.set).start()
        t0 = time.monotonic()
        with self.assertRaises(harness.Cancelled):
            call_model(4, [], cancel=cancel, post=lambda *a: time.sleep(5))
        self.assertLess(time.monotonic() - t0, 2)


class StagedBuild(Workspace):
    def test_brief_code_tests_check(self):
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.name, res.title, res.repairs, res.tests_passed, res.tests_total), ("lights", "Lights Out", 0, 1, 1))
        self.assertTrue(Path(res.path).read_text().startswith("#!/bin/python3"))
        self.assertEqual(res.summary, "Lights Out is ready: a puzzle of lights to turn off.")
        self.assertEqual([e["phase"] for e in self.events], ["brief", "code", "check"])
        # One conversation that only grows, so the lane's KV prefix is reused.
        self.assertEqual([c["turns"] for c in llm.calls], [2, 4, 6, 8])
        self.assertEqual(llm.calls[-1]["phase"], "review")
        self.assertIn("1. tap a light to flip it and its neighbours\n2. New game deals a board", llm.calls[-1]["ask"])
        turn = next(t for t in res.trace if t["phase"] == "code")
        self.assertEqual((turn["finish_reason"], turn["parser"], turn["tok_s"]), ("stop", "ok", 100.0))

    def test_slips_that_need_no_model_turn_are_fixed_in_place(self):
        # Measured: the loop written under `if __name__` with no main() (three rounds lost to it), and a
        # colour used without its import (a round each, two builds in seven).
        loop = LIGHTS[LIGHTS.index("def main():\n") + len("def main():\n"):LIGHTS.index('\n\nif __name__')]
        code = (LIGHTS[:LIGHTS.index("def main():")] + 'if __name__ == "__main__":\n' + loop).replace(
            'bold=True)', 'bold=True, color=WHITE)').replace("random.randrange(N), random.randrange(N)", "math.floor(random.randrange(N)), 1")
        self.assertNotIn("def main", code)
        llm = Script(brief=[BRIEF], code=[code_reply(code)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.repairs, res.error), (True, 0, ""))
        built = Path(res.path).read_text()
        self.assertIn("from violet import WHITE\nimport math\n", built)
        self.assertTrue(built.endswith('            draw(s, state)\n\n\nif __name__ == "__main__":\n    main()\n'))
        # A main() the model was asked for is not "a name nothing uses".
        app = harness._App(name="l", title="L", code=code)
        self.assertIsNone(harness._apply(app, Reply(text="```python\n" + LIGHTS[LIGHTS.index("def main():"):] + "\n```"), {}))

    def test_game_gets_design_notes(self):
        llm = Script(brief=[BRIEF.replace('"form"', '"canvas-game"')], design=["State: on, moves."],
                     code=[code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual([c["phase"] for c in llm.calls], ["brief", "design", "code", "tests", "review"])

    def test_card_game_gets_the_cards_kit_inlined(self):
        brief = BRIEF.replace('"form"', '"canvas-game"').replace("Lights Out", "Solitaire")
        code = LIGHTS.replace('"moves": 0}\n    for', '"moves": 0, "cards": len(new_deck())}\n    for')
        llm = Script(brief=[brief], design=["State: on, moves."], code=[code_reply(code)], tests=[TESTS])
        res = self.build("Build a solitaire app for me?", llm)
        self.assertTrue(res.ok, res.error)
        self.assertTrue(llm.calls[1]["ask"].startswith("This is a card game"))
        built = (self.ws / "python/lights/main.py").read_text()
        self.assertEqual(built.count(prompts.KIT_MARK), 1)
        self.assertLess(built.index("import random\n"), built.index(prompts.KIT_MARK))
        self.assertLess(built.index(prompts.KIT_MARK), built.index("N = 4"))
        # Other apps are told nothing about cards.
        other = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS])
        self.build("lights out please", other)
        self.assertNotIn("card game", "".join(c["ask"] for c in other.calls))

    def test_truncated_code_is_continued(self):
        cut = LIGHTS.index("def draw(")
        first = Reply(text='```json\n{"name":"lights","title":"Lights Out","caps":[]}\n```\n```python\n' + LIGHTS[:cut] + "def dr",
                      finish="length", tokens=4096)
        rest = "```python\n" + LIGHTS[cut:] + "\n```"
        llm = Script(brief=[BRIEF], code=[first, rest], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertIn("The last complete line was", llm.calls[2]["ask"])
        self.assertEqual([t["parser"] for t in res.trace if t["phase"] == "code"], ["truncated, continued", "ok"])

    def test_reply_without_code_is_reported_then_regenerated(self):
        llm = Script(brief=[BRIEF], code=["I would start by thinking about the grid.", code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual(res.repairs, 1)
        self.assertEqual(res.trace[1]["parser"], "no code")
        self.assertIn("held no code", res.trace[2]["error"])
        self.assertIn("I would start by thinking", res.trace[2]["error"])
        self.assertEqual(llm.calls[2]["ask"], prompts.NO_CODE_PROMPT)

    def test_reply_cut_off_twice_is_asked_for_again_compactly(self):
        cut = Reply(text="```python\n" + LIGHTS[:900], finish="length", tokens=4096)
        llm = Script(brief=[BRIEF], code=[cut, cut, cut, code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertIn("more compactly", llm.calls[4]["ask"])
        self.assertIn("cut off after", res.trace[4]["error"])

    def test_crash_on_tap_is_repaired_with_one_function(self):
        bad = LIGHTS.replace("state[\"on\"][r][c] = not state[\"on\"][r][c]", "state[\"on\"][r][c] = not state[\"off\"][r][c]")
        fix = '```python\ndef flip(state, row, col):\n    """Toggle."""\n' + LIGHTS.split("def flip(state, row, col):\n")[1].split("\n\n\ndef solved")[0].split('"""\n', 1)[1] + "\n```"
        llm = Script(brief=[BRIEF], code=[code_reply(bad)], tests=[TESTS], repair=[fix])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual(res.repairs, 1)
        repair = llm.asked("repair")[-1]
        self.assertIn("KeyError: 'off'", repair["ask"])
        self.assertEqual(repair["effort"], harness.REPAIR_EFFORT)
        self.assertEqual([t["parser"] for t in res.trace if t["phase"] == "repair"], ["edited flip"])
        self.assertEqual([e["phase"] for e in self.events], ["brief", "code", "check", "repair", "check"])

    def test_hollow_app_is_rejected(self):
        hollow = LIGHTS.replace("                    flip(state, row, col)", "                    pass").replace(
            "        state.clear()\n        state.update(new_state())", "        pass")
        llm = Script(brief=[BRIEF], code=[code_reply(hollow)], tests=["no tests"], repair=["```python\nX = 1\n```"] * 2)
        res = self.build("lights out please", llm, max_repairs=1)
        self.assertFalse(res.ok)
        self.assertEqual(res.path, "")
        self.assertIn("never changed", res.error)
        self.assertEqual(res.summary, "I couldn't finish Lights Out: nothing happened when it was tapped.")

    def test_drawing_over_the_header_is_sent_back(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        fix = "```python\n" + LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")] + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=[fix])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertIn("drawn over the header", llm.asked("repair")[-1]["ask"])
        self.assertEqual(res.warnings, [])

    def test_buttons_on_top_of_each_other_are_sent_back(self):
        over = LIGHTS.replace('    s.button(*NEW, "New game", size=48)', '    s.button(*NEW, "New game", size=48)\n    s.button(60, 1400, 300, 140, "Hint")')
        fix = "```python\n" + LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")] + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(over)], tests=[TESTS], repair=[fix])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertIn("the buttons 'New game' (x=60, y=1320, 600x140) and 'Hint' (x=60, y=1400, 300x140) overlap", llm.asked("repair")[0]["ask"])
        self.assertEqual(res.warnings, [])

    def test_fixes_that_go_round_in_a_circle_stop(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        there = "```python\n" + high[high.index("def draw("):high.index("def main(")].replace("0, 150, 720", "0, 160, 720") + "```"
        back = "```python\n" + high[high.index("def draw("):high.index("def main(")] + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=[there, back, there, back])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.repairs, res.warnings), (True, 2, ["some of it is drawn in the wrong place"]))

    def test_right_on_the_screen_beats_passing_its_own_tests(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        fix = ("```python\n" + LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")]
               + TESTS.split("```python\n")[1].replace("== 3", "== 4"))
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=[fix, "```python\nUNUSED = 1\n```"])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings), (True, ["some of its rules failed my checks"]))
        self.assertIn("s.text_center(0, 290, 720, status", Path(res.path).read_text())

    def test_failing_rule_test_gets_rounds_then_becomes_a_warning(self):
        wrong = TESTS.replace("== 3", "== 4")
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[wrong], repair=["```python\nUNUSED = 1\n```"] * 4)
        res = self.build("lights out please", llm)
        self.assertEqual((res.tests_passed, res.tests_total), (0, 1))
        self.assertTrue(res.ok, res.error)
        self.assertEqual(res.warnings, ["some of its rules failed my checks"])
        self.assertIn("the left side is 3, the right side is 4", llm.asked("repair")[0]["ask"])
        self.assertEqual(len(llm.asked("repair")), harness.TEST_ROUNDS)

    def test_what_was_said_during_the_brief_is_part_of_the_first_code_turn(self):
        # Measured: "I like Meta, NVIDIA", "Anthropic", "SpaceX and Tesla" were three edit passes after the build.
        said = [["I like Meta and NVIDIA", "and Tesla"]]
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm, additions=lambda: said.pop() if said else [])
        self.assertTrue(res.ok, res.error)
        ask = llm.asked("code")[0]["ask"]
        self.assertIn('the person added: "I like Meta and NVIDIA" "and Tesla"', ask)
        self.assertEqual(said, [])

    def test_text_too_long_for_the_screen_is_a_wording_mistake(self):
        long = LIGHTS.replace('s.text_center(0, 290, 720, status', 's.text_center(0, 290, 720, "Could not fetch: " + ", ".join(["META", "NVDA", "TSLA", "AAPL", "MSFT", "GOOG", "AMZN"])')
        llm = Script(brief=[BRIEF], code=[code_reply(long)], tests=[TESTS], repair=["```python\n" + LIGHTS + "```"])
        res = self.build("lights out please", llm)
        ask = llm.asked("repair")[0]["ask"]
        self.assertIn("wider than the 720 px screen, so no position fits it", ask)
        self.assertNotIn("count across again", ask)
        self.assertTrue(res.ok, res.error)

    def test_the_same_reply_twice_ends_the_repairs(self):
        # Measured: the same 123 characters four times in a row, a round each.
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=["```python\nimport violet\n```"] * 4)
        res = self.build("lights out please", llm)
        self.assertEqual(len(llm.asked("repair")), 2)
        self.assertIn("the same reply again: stopped", [t.get("parser") for t in res.trace])

    def test_app_that_goes_to_the_internet_by_itself_is_told_the_one_way(self):
        # Measured: `import urllib.request` crashed the check run with a TypeError about code objects.
        net = LIGHTS.replace("import violet\n", "import violet\nimport urllib.request\n", 1)
        llm = Script(brief=[BRIEF], code=[code_reply(net)], tests=[TESTS], repair=["```python\n" + LIGHTS + "```"])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertIn("violet.https_request", llm.asked("repair")[0]["ask"])
        self.assertIn("imports urllib", llm.asked("repair")[0]["ask"])

    def test_check_run_refuses_the_network_without_breaking_imports(self):
        import subprocess
        code = ("import sys; sys.path.insert(0, %r); import probe; probe._no_network(); import ssl, http.client\n"
                "try:\n    http.client.HTTPSConnection('example.com', timeout=1).request('GET', '/')\n"
                "except OSError as e:\n    print('refused', e)") % str(Path(harness.__file__).parent)
        out = subprocess.run([sys.executable, "-c", code], capture_output=True, text=True)
        self.assertIn("refused no network in the check run", out.stdout, out.stderr)

    def test_useless_fixes_stop_after_two(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=["```python\nN = 4\n```"] * 4)
        res = self.build("lights out please", llm)
        self.assertEqual(len([c for c in llm.calls if c["phase"] == "repair"]), 2)
        self.assertIn("Fix them in draw, the layout constants", llm.calls[-2]["ask"])
        # A fix that came back unchanged is not asked for again in the same words: the screen is laid out again.
        self.assertTrue(llm.calls[-1]["ask"].startswith("That reply could not be used (The fix changed nothing). The screen is still drawn wrongly:"))
        self.assertIn("main.py line", llm.calls[-1]["ask"])
        self.assertTrue(res.ok)
        self.assertEqual((res.warnings, res.tests_passed), (["some of it is drawn in the wrong place"], 1))
        self.assertTrue(res.summary.endswith("but some of it is drawn in the wrong place."))

    def test_fix_that_makes_it_worse_is_not_what_ships(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        dead = "```python\ndef on_tap(state, x, y):\n    return\n```"
        for repairs, rounds in (([dead] * 4, 2), ([dead, ModelError("lane died")], 2)):
            llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=repairs)
            res = self.build("lights out please", llm)
            self.assertTrue(res.ok, res.error)
            self.assertEqual(res.warnings, ["some of it is drawn in the wrong place"])
            self.assertEqual(res.repairs, rounds)       # rounds spent, not the round that won
            for built in (Path(res.path), self.ws / "python/lights/main.py"):
                self.assertIn("flip(state, row, col)\n\n\ndef draw", built.read_text())

    def test_counter_sold_as_the_game_is_rejected(self):
        counter = LIGHTS.replace("                    flip(state, row, col)", "                    state[\"moves\"] += 1")
        review = "1. MISSING: taps only count\n2. DONE: on_tap, New game"
        brief = BRIEF.replace('"New game deals a board"', '"New game deals a board", "it says when all lights are off"')
        llm = Script(brief=[brief], code=[code_reply(counter)], tests=["none"] * 2,
                     review=[review + "\n3. MISSING: never checked", review + "\n3. MISSING: never checked"], repair=[code_reply(counter.replace("+= 1", "+= 2"))])
        res = self.build("lights out please", llm)
        self.assertFalse(res.ok)
        self.assertEqual(res.summary, "I couldn't finish Lights Out: it did not do what was asked.")
        self.assertIn("It does not do most of what was asked. Missing:\n- tap a light to flip it and its neighbours (taps only count)",
                      llm.calls[-3]["ask"])
        self.assertIn("Write the complete app again", llm.calls[-3]["ask"])

    def test_colour_written_as_a_hex_string_becomes_the_number(self):
        from violet_builder.linter import fix_structure
        self.assertIn('ink=0xFFFFFFFF, bg=0xFF1A2B3C)', fix_structure(LIGHTS + "\ndef f(s):\n    s.text(0, 0, 'x', 40, ink=\"#FFFFFF\", bg='#1a2b3c')\n"))

    def test_a_list_that_never_ends_is_not_continued(self):
        words = "```python\n#!/bin/python3\nimport violet\nCARDS = [\n" + "".join('    ("palabra %d", "word"),\n' % (n % 40) for n in range(400))
        llm = Script(brief=[BRIEF], code=[Reply(text=words, finish="length", tokens=4096), code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        asks = [c["ask"] for c in llm.asked("code")]
        self.assertEqual(len(asks), 2)
        self.assertIn("at most 30 entries", asks[1])

    def test_a_conversation_too_long_for_the_model_is_not_sent(self):
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)])
        res = self.build("lights out please " + "x" * 80000, llm)
        self.assertFalse(res.ok)
        self.assertEqual(llm.calls, [])

    def test_one_missing_behaviour_is_a_warning_that_is_not_said(self):
        review = "**1. DONE**: flip\n2. MISSING: there is no New game button"
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS], review=[review], repair=["It is there already."])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.warnings, res.repairs), (["it does not do everything yet"], 1))    # asked once, no more
        self.assertEqual(res.summary, "Lights Out is ready: a puzzle of lights to turn off.")
        self.assertIn("it does not yet do this:\n- New game deals a board (there is no New game button)", llm.asked("repair")[0]["ask"])

    def test_missing_behaviour_is_added_in_one_round_and_reviewed_again(self):
        review = "1. DONE: flip\n2. MISSING: there is no New game button"
        fix = "```python\n" + LIGHTS[LIGHTS.index("def solved("):LIGHTS.index("def draw(")].replace("def solved(state):", "def solved(state):\n    state = dict(state)") + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS], review=[review, "1. DONE: flip\n2. DONE: New game"],
                     repair=[fix])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.warnings, res.repairs, len(llm.asked("review"))), ([], 1, 2))

    def test_model_error_after_a_good_build_keeps_it(self):
        wrong = TESTS.replace("== 3", "== 4")
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[wrong], repair=[ModelError("lane died")])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)

    def test_unusable_fix_is_asked_for_again(self):
        bad = LIGHTS.replace("state[\"on\"][r][c] = not state[\"on\"][r][c]", "state[\"on\"][r][c] = not state[\"off\"][r][c]")
        fix = "```python\n" + LIGHTS[LIGHTS.index("def flip("):LIGHTS.index("def solved(")] + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(bad)], tests=[TESTS], repair=["The bug is in flip.", fix])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertTrue(llm.asked("repair")[-1]["ask"].startswith("That reply could not be used: The reply held no code"))

    def test_model_error_is_said_plainly(self):
        res = self.build("lights out please", Script(brief=[ModelError("Local model request failed: refused")]))
        self.assertFalse(res.ok)
        self.assertEqual(res.summary, "I couldn't finish the app: the local model did not answer.")

    def test_cancel_stops_at_the_next_step(self):
        cancel = threading.Event()

        def llm(messages, **kw):
            cancel.set()
            return Reply(text=BRIEF)

        res = self.build("lights out please", llm, cancel=cancel)
        self.assertTrue(res.cancelled and not res.ok)
        self.assertEqual(res.summary, "I stopped building Lights Out.")


DRAW = "```python\n" + LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")] + "```"
# Tests the way the model writes them: through on_tap, at a point worked out by a helper.
TAP_TESTS = """```python
def test_tap_flips_the_corner():
    state = new_state()
    state["on"] = [[False] * N for _ in range(N)]
    state["on"][3][3] = True
    on_tap(state, *light_center(0, 0))
    # a corner has two neighbours
    assert sum(map(sum, state["on"])) == 4


def test_tap_counts_a_move():
    state = new_state()
    on_tap(state, *light_center(1, 1))
    # every flip is one move
    assert state["moves"] == 1
```"""
HELPER = '''def light_center(row, col):
    x, y, w, h = cell_rect(row, col)
    return x + w // 2, y + h // 2
'''


class OwnTests(Workspace):
    """The model's tests are evidence about the app only when they ran against it."""

    def test_helper_that_nobody_defined_gets_one_turn_and_lives_in_the_tests(self):
        # Measured on the live lane: memory, calculator and dice all tapped through a *_center helper the app lacked.
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TAP_TESTS, "```python\n" + HELPER + "```"])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.tests_passed, res.tests_total, res.repairs, res.warnings), (2, 2, 0, []))
        self.assertIn("they use light_center, which neither main.py nor the tests define", llm.asked("tests")[1]["ask"])
        self.assertNotIn("light_center", (self.ws / "python/lights/main.py").read_text())
        self.assertIn("def light_center", (self.ws / "python/lights/tests.py").read_text())

    def test_tests_reply_keeps_its_own_helpers_and_not_a_copy_of_the_app(self):
        stale = "def solved(state):\n    return True\n\n\nCORNER = (0, 0)\n\n\n"
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)],
                     tests=["```python\nfrom main import *\n" + stale + HELPER + "\n\n" + TAP_TESTS.split("```python\n")[1]])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total), (True, 2, 2))
        self.assertEqual(len(llm.asked("tests")), 1)
        tests = (self.ws / "python/lights/tests.py").read_text()
        self.assertIn("CORNER = (0, 0)", tests)
        self.assertNotIn("def solved", tests)
        self.assertNotIn("import", tests)

    def test_tests_that_cannot_run_are_dropped_and_never_fail_the_build(self):
        # No helper comes; a third test calls flip with too few arguments. None of them looked at the app.
        arity = TAP_TESTS.replace("```python\n", "```python\ndef test_flip_alone():\n    state = new_state()\n    flip(state, 0)\n    assert state\n\n\n", 1)
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[arity, "I would define it like this."])
        res = self.build("lights out please", llm)
        self.assertTrue(res.ok, res.error)
        # ... and with none left the rules were never checked: the result says so (not a silent 0 of 0).
        self.assertEqual((res.tests_passed, res.tests_total, res.repairs, res.warnings),
                         (0, 0, 0, ["none of my checks of its rules could run"]))
        self.assertEqual(res.summary, "Lights Out is ready: a puzzle of lights to turn off.")
        dropped = next(t for t in res.trace if t.get("parser", "").startswith("dropped"))
        self.assertEqual(dropped["parser"], "dropped 3 tests that could not run")
        self.assertIn("NameError: name 'light_center' is not defined", dropped["error"])
        self.assertIn("TypeError", dropped["error"])
        self.assertFalse((self.ws / "python/lights/tests.py").exists())
        # One that runs is kept and counted on its own.
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[arity.replace("flip(state, 0)", "flip(state, 0, 0)"), "no"])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total, res.warnings), (True, 1, 1, []))

    # The app is wrong: a flip toggles only the tapped light, never its neighbours (the screen still changes at a tap).
    ALONE = LIGHTS.replace("for r, c in ((row, col), (row - 1, col), (row + 1, col), (row, col - 1), (row, col + 1)):",
                           "for r, c in ((row, col),):")
    # Two right tests of the brief's rule that READ what the app left behind by position.
    INDEXING = '''```python
def lit(state):
    return [(r, c) for r in range(N) for c in range(N) if state["on"][r][c]]


def test_corner_lights_its_neighbours():
    state = new_state()
    state["on"] = [[False] * N for _ in range(N)]
    state["on"][3][3] = True
    on_tap(state, cell_rect(0, 0)[0] + 5, cell_rect(0, 0)[1] + 5)
    assert lit(state)[1] == (0, 1)
    assert lit(state)[2] == (1, 0)


def test_middle_lights_five():
    state = new_state()
    state["on"] = [[False] * N for _ in range(N)]
    state["on"][3][3] = True
    on_tap(state, cell_rect(1, 1)[0] + 5, cell_rect(1, 1)[1] + 5)
    assert lit(state)[4] == (2, 1)
```'''
    COUNTING = INDEXING.replace("assert lit(state)[1] == (0, 1)\n    assert lit(state)[2] == (1, 0)", "assert len(lit(state)) == 4").replace(
        "assert lit(state)[4] == (2, 1)", "assert len(lit(state)) == 6")

    def test_error_while_reading_what_the_app_left_is_a_failed_test(self):
        # Reviewed: an IndexError in the test's own line, raised by indexing the list a wrong app left too short,
        # was "broken", the test was dropped uncounted and the wrong app shipped ok with 0 tests and no warning.
        self.assertNotEqual(self.ALONE, LIGHTS)
        for tests in (self.INDEXING, self.COUNTING):
            llm = Script(brief=[BRIEF], code=[code_reply(self.ALONE)], tests=[tests], repair=["```python\nUNUSED = 1\n```"] * 4)
            res = self.build("lights out please", llm)
            self.assertEqual((res.ok, res.tests_passed, res.tests_total), (False, 0, 2), tests)
            self.assertEqual(res.summary, "I couldn't finish Lights Out: some of its rules failed my checks.")
            self.assertFalse([t for t in res.trace if t.get("parser", "").startswith("dropped")])
        self.assertIn("len(lit(state)) == 4 is false: the left side is 2", res.error)
        # The same tests on the right app pass.
        res = self.build("lights out please", Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[self.INDEXING]))
        self.assertEqual((res.ok, res.tests_passed, res.tests_total, res.warnings), (True, 2, 2, []))

    def test_which_errors_say_nothing_about_the_app(self):
        tests = '''def test_setup_of_its_own():
    board = [[0] * 3]
    board[5][0] = 1
    state = new_state()
    assert state


def test_key_the_app_never_set():
    state = new_state()
    on_tap(state, 5, 5)
    assert state["score"] == 0


def test_attribute_after_the_app_ran():
    state = new_state()
    assert state.moves == 0


def test_bad_call_after_the_app_ran():
    state = new_state()
    flip(state, 0)


def test_keyword_the_app_lacks():
    flip(new_state(), row=0, column=0)


def test_name_nobody_defined():
    state = new_state()
    on_tap(state, *nowhere(0, 0))


def test_app_raises():
    flip(new_state(), "a", 0)


def test_passes():
    assert new_state()["moves"] == 0
'''
        (self.ws / "python/lights").mkdir()
        (self.ws / "python/lights/main.py").write_text(LIGHTS)
        got = harness._run_probe(self.ws, "lights", "tests", sys.executable, tests)
        self.assertEqual(got["passed"], ["test_passes"])
        self.assertEqual({f["name"]: f["broken"] for f in got["failed"]}, {
            "test_setup_of_its_own": True, "test_key_the_app_never_set": False, "test_attribute_after_the_app_ran": True,
            "test_bad_call_after_the_app_ran": True, "test_keyword_the_app_lacks": True, "test_name_nobody_defined": True,
            "test_app_raises": False})

    def classify(self, app, tests):
        shutil.rmtree(self.ws / "python/lights", ignore_errors=True)
        (self.ws / "python/lights").mkdir()
        (self.ws / "python/lights/main.py").write_text(app)
        got = harness._run_probe(self.ws, "lights", "tests", sys.executable, tests)
        self.assertEqual(got["error"], "")
        self.assertEqual(got["passed"], [])
        return {f["name"]: f["broken"] for f in got["failed"]}

    EMPTY = '    state = new_state()\n    state["on"] = [[False] * N for _ in range(N)]\n'

    def test_wrong_app_is_not_excused_by_how_its_test_stopped(self):
        # Reviewed: both of these were "broken", so the wrong app shipped untested.
        # An arity error in the test's own call, caused by what the app left behind (too few lit cells to pass on).
        passed_on = ('def both(a, b):\n    assert a and b\n\n\ndef test_corner():\n' + self.EMPTY + '    flip(state, 0, 0)\n'
                     '    lit = [(r, k) for r in range(N) for k in range(N) if state["on"][r][k]]\n    both(*lit[1:])\n')
        self.assertEqual(self.classify(self.ALONE, passed_on), {"test_corner": False})
        # A table main.py defines, indexed without calling any function of the app (also through a local name).
        table = self.ALONE.replace("N = 4", "N = 4\nNEIGHBOURS = ((0, 0),)\nNAMES = {}")
        self.assertNotEqual(table, self.ALONE)
        reads = ('def test_index():\n    assert NEIGHBOURS[4] == (0, 1)\n\n\ndef test_alias():\n    around = NEIGHBOURS\n'
                 '    assert around[1] == (-1, 0)\n\n\ndef test_key():\n    assert NAMES["up"] == (-1, 0)\n')
        self.assertEqual(self.classify(table, reads), {"test_index": False, "test_alias": False, "test_key": False})
        llm = Script(brief=[BRIEF], code=[code_reply(self.ALONE)], tests=["```python\n" + passed_on.replace(
            "def test_corner", "def test_middle():\n" + self.EMPTY + "    flip(state, 1, 1)\n    lit = [(r, k) for r in range(N) "
            "for k in range(N) if state[\"on\"][r][k]]\n    both(*lit[3:])\n\n\ndef test_corner") + "```"],
            repair=["```python\nUNUSED = 1\n```"] * 4)
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total), (False, 0, 2))
        # The note that the APP must be wrong goes only with a failed assert, and these stopped on a TypeError.
        self.assertNotIn("the APP is wrong", llm.asked("repair")[0]["ask"])

    def test_right_app_is_not_blamed_for_a_test_that_stopped_in_its_own_setup(self):
        # Reviewed: new_state() counted as "the app ran", so each of these mistakes of the test failed a right app.
        tests = '''def test_row_past_the_board():
    state = new_state()
    state["on"][N][0] = True
    flip(state, 0, 0)
    assert state["moves"] == 0


def test_column_past_the_board():
    state = new_state()
    state["on"][0][N] = False
    flip(state, 1, 1)
    assert state


def test_key_new_state_lacks():
    state = new_state()
    state["lights"][0][0] = True
    assert state


def test_reads_a_key_new_state_lacks():
    state = new_state()
    assert state["count"] == 0


def test_wrong_type_of_a_fresh_field():
    state = new_state()
    assert len(state["moves"]) == 0


def test_library_refuses_before_the_app():
    import random
    pick = random.choice([])
    state = new_state()


def test_library_cannot_parse_before_the_app():
    import json
    json.loads("{")
    state = new_state()
'''
        self.assertEqual(self.classify(LIGHTS, tests), dict.fromkeys(harness.test_names(tests), True))
        # ... the same error raised by the app's own call into the library is the app's.
        inside = LIGHTS.replace("def flip(state, row, col):", "def flip(state, row, col):\n    random.choice([])")
        self.assertNotEqual(inside, LIGHTS)
        self.assertEqual(self.classify(inside, "def test_flip():\n    flip(new_state(), 0, 0)\n"), {"test_flip": False})
        # All of them dropped: the right app ships, and says that nothing checked its rules.
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=["```python\n" + tests + "```", "no"])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total, res.warnings),
                         (True, 0, 0, ["none of my checks of its rules could run"]))

    def test_app_that_fails_every_rule_it_was_tested_on_is_still_no_build(self):
        wrong = (TAP_TESTS.replace("== 4", "== 6").replace("== 1", "== 2")).replace("```python\n", "```python\n" + HELPER + "\n\n", 1)
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[wrong], repair=["```python\nUNUSED = 1\n```"] * 4)
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total), (False, 0, 2))
        self.assertEqual(res.summary, "I couldn't finish Lights Out: some of its rules failed my checks.")
        # The failing test that only tapped a fresh app: the model is told what that means.
        self.assertIn("test_tap_counts_a_move failed:", llm.asked("repair")[0]["ask"])
        self.assertEqual(llm.asked("repair")[0]["ask"].count("so its position is real: the APP is wrong"), 1)

    def test_fix_that_corrects_only_a_test_is_checked_again(self):
        # Measured (connect four, snake): the corrected test was never run, so the build kept its warning.
        wrong = TAP_TESTS.replace("== 4", "== 6").replace("```python\n", "```python\n" + HELPER + "\n\n", 1)
        right = "```python\n" + TAP_TESTS.split("```python\n")[1].split("\n\n\ndef test_tap_counts")[0] + "\n```"
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[wrong], repair=[right])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total, res.warnings), (True, 2, 2, []))
        self.assertIn("== 4", (self.ws / "python/lights/tests.py").read_text())

    def test_fix_that_adds_a_helper_for_the_tests_goes_to_the_tests(self):
        app = harness._App(name="lights", title="Lights Out", code=LIGHTS, tests=harness.tests_with_support(
            HELPER + "\n\n" + TAP_TESTS.split("```python\n")[1].rstrip("`").replace("== 4", "== 6"), LIGHTS))
        fix = ("```python\ndef corner_point():\n    return light_center(0, 0)\n\n\ndef test_tap_flips_the_corner():\n    state = new_state()\n"
               "    state[\"on\"] = [[False] * N for _ in range(N)]\n    state[\"on\"][3][3] = True\n    on_tap(state, *corner_point())\n    assert sum(map(sum, state[\"on\"])) == 4\n```")
        entry = {}
        self.assertIsNone(harness._apply(app, Reply(text=fix), entry))
        self.assertEqual(app.code, LIGHTS)
        self.assertIn("def corner_point", app.tests)
        self.assertIn("== 4", app.tests)
        self.assertNotIn("== 6", app.tests)
        self.assertEqual(entry["parser"], "edited corner_point, test_tap_flips_the_corner")

    def test_failing_test_may_not_be_rewritten_to_test_less(self):
        # Measured (connect four): the drop-a-disc test failed, the model called the TEST wrong, rewrote it to
        # skip on_tap, left the app alone and it shipped unplayable.
        tests = HELPER + "\n\n" + TAP_TESTS.split("```python\n")[1].rstrip("`")
        broken = LIGHTS.replace("    state[\"moves\"] += 1\n\n\ndef solved", "\n\ndef solved")       # a flip no longer counts as a move
        dodge = "```python\ndef test_tap_counts_a_move():\n    state = new_state()\n    state[\"moves\"] = 1\n    assert state[\"moves\"] == 1\n```"
        real = "```python\n" + LIGHTS[LIGHTS.index("def flip("):LIGHTS.index("def solved(")] + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(broken)], tests=["```python\n" + tests + "```"], repair=[dodge, real])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.tests_passed, res.tests_total, res.warnings), (True, 2, 2, []))
        self.assertIn("test_tap_counts_a_move cannot be made to pass by testing less", llm.asked("repair")[1]["ask"])
        self.assertIn("on_tap(state, *light_center(1, 1))", (self.ws / "python/lights/tests.py").read_text())


class Screen(Workspace):
    """What the probe sees of the drawing, and what the repair rounds do with it."""

    CELLS = "    for row in range(N):\n        for col in range(N):\n            x, y, w, h = cell_rect"

    def test_text_painted_over_by_a_later_shape_is_sent_back(self):
        # Measured (water tracker): the total was drawn, then a panel over it; every tap "changed the screen".
        over = LIGHTS.replace(self.CELLS, "    s.rect(40, 280, 640, 90, PANEL)\n" + self.CELLS)
        llm = Script(brief=[BRIEF], code=[code_reply(over)], tests=[TESTS], repair=[DRAW])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings, res.repairs), (True, [], 1))
        ask = llm.asked("repair")[0]["ask"]
        self.assertIn("is painted over by the rectangle drawn after it at x=40, y=280, 640x90: it cannot be read", ask)
        self.assertIn("the text 'Moves: 0'", ask)

    def test_tap_that_changes_only_hidden_text_changes_nothing(self):
        dead = LIGHTS.replace("                    flip(state, row, col)", "                    state[\"moves\"] += 1").replace(
            "        state.clear()\n        state.update(new_state())", "        state[\"moves\"] += 1").replace(
            self.CELLS, "    s.rect(40, 280, 640, 90, PANEL)\n" + self.CELLS)
        llm = Script(brief=[BRIEF], code=[code_reply(dead)], tests=["none"], repair=["```python\nX = 1\n```"] * 2)
        res = self.build("lights out please", llm, max_repairs=1)
        self.assertFalse(res.ok)
        self.assertIn("never changed in", res.error)
        self.assertIn("taps on the app's own buttons and shapes or in 8 swipes across them", res.error)

    def test_app_that_is_only_swiped_is_not_static(self):
        # Reviewed: the probe only tapped, so 2048 (down, move, up: a swipe) "never changed" and was no build.
        swiped = (REPO / "benchmarks/local-companion/suite/fixtures/2048.py").read_text()
        app = harness._App(name="slide", title="2048", code=swiped, mode="direct")
        fails, meta, _ = harness._check(harness._Run(None, None, None, None), app, self.ws, sys.executable, None)
        self.assertEqual(([f.kind for f in fails], bool(meta.get("path"))), ([], True))
        report = harness._run_probe(self.ws, "slide", "play", sys.executable)
        self.assertGreater(report["taps"], 0)
        self.assertEqual((report["changed"], report["swipes"], report["crash"]), (0, 8, ""))
        self.assertGreaterEqual(report["swipes_changed"], 2)
        # A crash in a swipe is told as one.
        app.code = swiped.replace("            draw(s)\n        start = None\n", "            draw(s)\n            int(\"x\")\n        start = None\n")
        fails, _, _ = harness._check(harness._Run(None, None, None, None), app, self.ws, sys.executable, None)
        self.assertEqual([f.kind for f in fails], ["crash"], fails[0].text)
        self.assertIn("The app crashed during a swipe from x=", fails[0].text)

    KEYS = '    for i in range(4):\n        s.button(60 + i * 10, 1440 + i * 130, 100, 120, "K")\n    s.button(*NEW, "New ⌫", size=48)'

    def test_draw_that_returns_before_show_is_nothing_happening(self):
        # Measured (to do list): with its keyboard up, draw() returned before s.show(); on the phone the keyboard never appeared.
        early = LIGHTS.replace('    s.button(*NEW, "New game", size=48)\n', '    if state["moves"]:\n        return\n    s.button(*NEW, "New game", size=48)\n')
        llm = Script(brief=[BRIEF], code=[code_reply(early)], tests=[TESTS], repair=[DRAW])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings, res.repairs), (True, [], 1))
        self.assertIn("returned without calling s.show()", llm.asked("repair")[0]["ask"])

    def test_one_line_that_draws_many_shapes_off_the_screen_is_one_issue_with_its_extent(self):
        # Measured (eight ball): a 4-row key grid, told as five lines about three keys, nudged 20 px a round.
        grid = LIGHTS.replace('    s.button(*NEW, "New game", size=48)', self.KEYS).replace("NEW = (60, 1320, 600, 140)", "NEW = (60, 1180, 600, 140)")
        llm = Script(brief=[BRIEF], code=[code_reply(grid)], tests=[TESTS], repair=[DRAW])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings), (True, []))
        ask = llm.asked("repair")[0]["ask"]
        self.assertIn("3 of the 4 buttons this line draws are outside the 720x1600 screen (the lowest ends at y=1950, "
                      "350 px below the bottom of the screen); 2 of them are wholly off the screen", ask)
        self.assertEqual(ask.count("is outside"), 0)
        # A lesser mistake of another kind is told in the same round, not hidden behind the first five lines.
        self.assertIn("which the phone's font lacks", ask)

    def test_fix_that_leaves_a_lesser_mistake_is_what_ships(self):
        # Measured (tip calculator): round 2 put the keypad on the screen and left one missing glyph; it tied
        # with the original, a reply that changed nothing followed, and the original shipped.
        grid = LIGHTS.replace('    s.button(*NEW, "New game", size=48)', self.KEYS).replace("NEW = (60, 1320, 600, 140)", "NEW = (60, 1180, 600, 140)")
        better = "```python\n" + grid[grid.index("def draw("):grid.index("def main(")].replace("60 + i * 10, 1440 + i * 130", "60 + i * 150, 1340") + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(grid)], tests=[TESTS], repair=[better, "```python\nN = 4\n```", "```python\nN = 4\n```"])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings), (True, ["some of it is drawn in the wrong place"]))
        self.assertIn("60 + i * 150, 1340, 100, 120", Path(res.path).read_text())
        self.assertTrue(llm.asked("repair")[2]["ask"].startswith("That reply could not be used (The fix changed nothing). The app draws some things wrongly:"))
        self.assertNotIn("outside the 720x1600", llm.asked("repair")[2]["ask"])

    def test_fix_that_repeats_the_whole_file_and_is_cut_off_is_continued(self):
        # Measured (tip calculator): three rounds each sent main.py from the top and stopped at the token cap
        # before draw(), the one function that had to change.
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        cut = LIGHTS.index("def draw(")
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS],
                     repair=[Reply(text="```python\n" + LIGHTS[:cut] + "def dr", finish="length", tokens=3000), "```python\n" + LIGHTS[cut:] + "\n```"])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings, res.repairs), (True, [], 1))
        self.assertIn("The last complete line was", llm.asked("repair")[1]["ask"])
        self.assertEqual([t["parser"] for t in res.trace if t["phase"] == "repair"], ["truncated, continued", "edited (whole file)"])

    def test_screen_still_wrong_after_a_fix_is_laid_out_again(self):
        high = LIGHTS.replace("s.text_center(0, 290, 720, status", "s.text_center(0, 150, 720, status")
        nudge = "```python\n" + high[high.index("def draw("):high.index("def main(")].replace("0, 150, 720", "0, 160, 720") + "```"
        llm = Script(brief=[BRIEF], code=[code_reply(high)], tests=[TESTS], repair=[nudge, DRAW])
        res = self.build("lights out please", llm)
        self.assertEqual((res.ok, res.warnings, res.repairs), (True, [], 2))
        asks = [c["ask"] for c in llm.asked("repair")]
        self.assertIn("The app draws some things wrongly", asks[0])
        self.assertIn("lay the screen out again", asks[1])
        self.assertIn("drawn over the header", asks[1])


class OtherBuilds(Workspace):
    TALLY = (REPO / "tools/agent-workspace/pyexample/main.py").read_text()

    def test_spelled_out_ask_is_one_turn(self):
        llm = Script(code=[code_reply(self.TALLY, "tally", "Tally")])
        res = self.build("Build a counter. Show exact status 'Count N'. Buttons: '+1' and 'Reset'.", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.name, [c["phase"] for c in llm.calls]), ("tally", ["code"]))
        self.assertTrue(llm.calls[0]["ask"].startswith("Build a counter"))

    def test_one_turn_repair_asks_for_the_whole_file(self):
        llm = Script(code=[code_reply("import violet\nboom(", "tally", "Tally")], repair=[code_reply(self.TALLY, "tally", "Tally")])
        res = self.build("Build a counter. Show exact status 'Count N'. Buttons: '+1' and 'Reset'.", llm, forced_name="count")
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.name, res.repairs), ("count", 1))
        self.assertIn("SyntaxError", llm.calls[1]["ask"])

    def test_change_to_a_built_app_edits_its_source(self):
        app = self.ws / "python/lights"
        app.mkdir()
        (app / "main.py").write_text(LIGHTS)
        (app / "app.txt").write_text("Lights Out\n")
        llm = Script(code=["```python\nN = 3\n```"])
        res = self.build("make the Lights Out board three by three", llm)
        self.assertTrue(res.ok, res.error)
        self.assertEqual((res.name, res.title), ("lights", "Lights Out"))
        self.assertEqual(res.summary, "I changed Lights Out as you asked.")
        self.assertIn(LIGHTS.strip()[:200], llm.calls[0]["ask"])
        self.assertIn("N = 3\n", (app / "main.py").read_text())
        # A change that only adds a name nothing uses is asked for again.
        fix = "```python\n" + LIGHTS[LIGHTS.index("def draw("):LIGHTS.index("def main(")].replace("ACCENT if", "LIT if") + "```"
        llm = Script(code=["```python\nLIT = GREEN\n```"], repair=["```python\nfrom violet import GREEN\nLIT = GREEN\n\n" + fix[10:]])
        res = self.build("make the lit lights of Lights Out green", llm, seed_code=LIGHTS, forced_name="lights", forced_title="Lights Out")
        self.assertTrue(res.ok, res.error)
        self.assertIn("That only added LIT, which nothing in main.py uses", llm.calls[1]["ask"])
        self.assertIn("LIT if state", (app / "main.py").read_text())
        # Asking to build one is a new app, not a change.
        self.assertIsNone(harness._existing_app("build me a lights out game", self.ws))

    def test_rust_is_one_turn_and_reports_the_build_error(self):
        llm = Script(code=['```json\n{"name":"dice","title":"Dice","caps":[]}\n```\n```rust\nfn main() {}\n```'])
        res = self.build("a dice roller in rust", llm, max_repairs=0)
        self.assertEqual((res.lang, res.name), ("rust", "dice"))
        self.assertFalse(res.ok)      # this scratch workspace has no Cargo workspace
        self.assertEqual(res.summary, "I couldn't finish Dice: this Mac is not set up to build it.")
        self.assertEqual((self.ws / "apps/dice/src/main.rs").read_text(), "fn main() {}\n")

    RUST = '```json\n{"name":"snake","title":"Snake","caps":[]}\n```\n```rust\nfn main() {}\n```'

    def no_rust(self, *a, **k):
        return False, {}, "Install the Rust target first: rustup target add aarch64-unknown-linux-musl", 0.1

    def test_rust_that_this_mac_cannot_build_is_not_sent_back_to_the_model(self):
        llm = Script(code=[self.RUST])
        with mock.patch.object(harness, "_run_agent_build", self.no_rust):
            res = self.build("a snake game in rust", llm)
        self.assertEqual(len(llm.calls), 1)
        self.assertEqual((res.ok, res.repairs), (False, 0))
        self.assertEqual(res.summary, "I couldn't finish Snake: this Mac is not set up to build it.")

    def test_a_game_by_name_is_a_staged_python_build(self):
        # Rust is only checked to compile; a game that is asked for by name is played, tested and reviewed.
        llm = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS])
        res = self.build("make me a snake game", llm)
        self.assertEqual((res.ok, res.lang, llm.calls[0]["phase"]), (True, "python", "brief"))
        self.assertEqual(route_language("an arcade pong game"), "python")
        self.assertEqual(route_language("show the camera at 60fps"), "rust")
        self.assertIn("Rect::new(x, y, x + w, y + h)", prompts.RUST_SYSTEM_PROMPT)

    def test_game_routed_to_rust_falls_back_to_python(self):
        real = harness._run_agent_build
        llm = Script(brief=[BRIEF], code=[self.RUST, code_reply(LIGHTS)], tests=[TESTS])
        with mock.patch.object(harness, "_run_agent_build", lambda ws, name, *a: self.no_rust() if name == "snake" else real(ws, name, *a)):
            res = self.build("make me a bluetooth scanner", llm)
            self.assertTrue(res.ok, res.error)
            self.assertEqual((res.lang, res.name), ("python", "lights"))
            # The next such ask in this workspace does not try Rust first.
            again = Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS])
            self.assertTrue(self.build("make me a camera toy", again).ok)
            self.assertEqual(again.calls[0]["phase"], "brief")
        harness._NO_RUST.discard(self.ws)

    def test_one_turn_repair_that_repeats_itself_stops(self):
        bad = code_reply("import violet\nboom()", "tally", "Tally")
        llm = Script(code=[bad], repair=[bad] * 4)
        res = self.build("Build a counter. Show exact status 'Count N'. Buttons: '+1' and 'Reset'.", llm)
        self.assertFalse(res.ok)
        self.assertEqual((res.repairs, len(llm.calls)), (1, 2))

    def test_failed_change_leaves_the_app_as_it_was(self):
        first = self.build("lights out please", Script(brief=[BRIEF], code=[code_reply(LIGHTS)], tests=[TESTS]))
        source, built = (self.ws / "python/lights/main.py").read_text(), Path(first.path).read_bytes()
        dead = "```python\ndef on_tap(state, x, y):\n    return\n```"
        res = self.build("make taps do nothing", Script(code=[dead], repair=["no"] * 4), seed_code=source,
                         forced_name="lights", forced_title="Lights Out")
        self.assertFalse(res.ok)
        self.assertEqual(res.summary, "I couldn't finish Lights Out: nothing happened when it was tapped.")
        self.assertEqual((self.ws / "python/lights/main.py").read_text(), source)
        self.assertEqual(Path(first.path).read_bytes(), built)
        self.assertTrue((self.ws / "python/lights/tests.py").exists())

    def test_which_asks_change_an_app_that_is_there(self):
        for name, title in (("timer", "Timer"), ("tipcalc", "Tip Calculator"), ("grocery", "Grocery List"),
                            ("g2048", "2048"), ("tictactoe", "Tic Tac Toe"), ("klondike", "Klondike Solitaire")):
            (self.ws / "python" / name).mkdir()
            (self.ws / "python" / name / "main.py").write_text("# " + name)
            (self.ws / "python" / name / "app.txt").write_text(title + "\n")
        asks = {
            "the tip calculator doesn't round properly, fix it so it's right": "tipcalc",
            "I want the grocery list to sort alphabetically": "grocery",
            "the 2048 game should have an undo button": "g2048",
            "in tic tac toe make X red": "tictactoe",
            "add a New Game button to timer": "timer",
            "Make Tip Calculator just work out the tip automatically and remove the split button": "tipcalc",
            "Klondike Solitaire needs bigger cards": "klondike",
            "make another grocery list for my wife": None,
            "build a tip calculator": None,
            "fix the solitaire game, I can't move cards from the waste": "klondike",
            "I want a timer I can add laps to": None,
            "a workout timer that lets me add rest in the middle": None,
            "add a grocery list app": None,
            "make me a tic tac toe game": None,
            "build a timer like the tip calculator": None,
            "I want a tip calculator": None,
        }
        got = {ask: (harness._existing_app(ask, self.ws) or [None])[0] for ask in asks}
        self.assertEqual(got, asks)

    def test_apostrophes_are_not_quotes(self):
        self.assertFalse(harness._is_spelled_out("I'd say it's time for a chess game, don't you think it's a good idea"))
        self.assertTrue(harness._is_spelled_out("Show exact status 'Count N'. Buttons: '+1' and 'Reset'."))


class Protocol(unittest.TestCase):
    def setUp(self):
        self.events: list[dict] = []
        self.got = threading.Condition()
        self.ws = Path(tempfile.mkdtemp(prefix="violet-builder-test-")).resolve()
        self.addCleanup(shutil.rmtree, self.ws, True)
        self.builds: list[dict] = []
        self.gate = threading.Event()
        self.gate.set()

    def emit(self, **event):
        json.dumps(event)
        with self.got:
            self.events.append(event)
            self.got.notify_all()

    def build(self, request, workspace, **kw):
        self.builds.append(dict(kw, request=request))
        kw["on_event"]({"phase": "code", "attempt": 0, "detail": "Writing Dice."})
        while not self.gate.wait(0.01):
            if kw["cancel"].is_set():
                return BuildResult(ok=False, name="dice", title="Dice", lang="python", cancelled=True, summary="I stopped building Dice.")
        if "broken" in request:
            return BuildResult(ok=False, name="dice", title="Dice", lang="python", summary="I couldn't finish Dice: it would not start.")
        (self.ws / "python/dice").mkdir(parents=True, exist_ok=True)
        (self.ws / "python/dice/main.py").write_text("# " + request)
        return BuildResult(ok=True, name="dice", title="Dice", lang="python", path="/tmp/dice", summary="Dice is ready: it rolls dice.")

    def server(self, **kw) -> Server:
        return Server(self.emit, workspace=self.ws, port=18182, build=self.build, **kw)

    def wait(self, ev, n=1):
        with self.got:
            self.assertTrue(self.got.wait_for(lambda: len([e for e in self.events if e["ev"] == ev]) >= n, 5), self.events)
        return [e for e in self.events if e["ev"] == ev][n - 1]

    def test_done_waits_for_the_phone(self):
        s = self.server()
        s.handle({"cmd": "build", "id": 7, "request": "dice", "lang": None})
        install = self.wait("install")
        self.assertEqual(install, {"ev": "install", "id": 7, "name": "dice", "title": "Dice", "path": "/tmp/dice"})
        time.sleep(0.15)
        self.assertFalse([e for e in self.events if e["ev"] == "done"])
        s.handle({"cmd": "installed", "id": 7, "ok": True, "text": ""})
        done = self.wait("done")
        self.assertEqual((done["ok"], done["summary"], done["name"], done["title"], done["lang"]),
                         (True, "Dice is ready: it rolls dice.", "dice", "Dice", "python"))
        phases = [(e["phase"], e["attempt"], e["detail"]) for e in self.events if e["ev"] == "progress"]
        self.assertEqual(phases, [("code", 0, "Writing Dice."), ("install", 0, "Sending Dice to the phone.")])
        self.assertEqual(self.builds[0]["port"], 18182)

    def test_refused_and_unconfirmed_installs(self):
        s = self.server(install_seconds=0.2)
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("install")
        s.handle({"cmd": "installed", "id": 1, "ok": False, "text": "no room"})
        self.assertEqual(self.wait("done")["summary"], "I built Dice, but the phone did not install it: no room")
        s.handle({"cmd": "build", "id": 2, "request": "dice"})
        done = self.wait("done", 2)
        self.assertEqual((done["ok"], done["summary"]), (False, "I built Dice, but the phone did not confirm the install."))

    def test_failed_build_says_why_and_installs_nothing(self):
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "broken"})
        done = self.wait("done")
        self.assertEqual((done["ok"], done["summary"]), (False, "I couldn't finish Dice: it would not start."))
        self.assertFalse([e for e in self.events if e["ev"] == "install"])

    def test_cancel_is_read_while_building(self):
        self.gate.clear()
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("progress")
        s.handle({"cmd": "cancel", "id": 1})
        done = self.wait("done")
        self.assertEqual((done["ok"], done["summary"]), (False, "I stopped building Dice."))

    def test_second_build_waits_for_the_lane(self):
        self.gate.clear()
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("progress")
        s.handle({"cmd": "build", "id": 2, "request": "dice two"})
        time.sleep(0.1)
        self.assertEqual(len(self.builds), 1)
        self.gate.set()
        self.wait("install")
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        self.wait("install", 2)
        self.assertEqual(len(self.builds), 2)

    def test_update_during_and_after_a_build(self):
        self.gate.clear()
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("progress")
        s.handle({"cmd": "update", "id": 1, "instruction": "two dice"})
        self.gate.set()
        self.wait("install")
        self.assertEqual([b["request"] for b in self.builds], ["dice", "two dice"])
        self.assertEqual((self.builds[1]["forced_name"], self.builds[1]["seed_code"]), ("dice", "# dice"))
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        self.wait("done")
        s.handle({"cmd": "update", "id": 1, "instruction": "red dice"})
        self.wait("install", 2)
        self.assertEqual(self.builds[2]["seed_code"], "# two dice")
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        self.assertTrue(self.wait("done", 2)["ok"])
        s.handle({"cmd": "update", "id": 9, "instruction": "x"})
        self.assertEqual(self.wait("done", 3)["summary"], "I couldn't find that build to change.")

    def test_several_updates_are_one_change(self):
        self.gate.clear()
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("progress")
        for more in ("two dice", "make them red", "and bigger"):
            s.handle({"cmd": "update", "id": 1, "instruction": more})
        self.gate.set()
        self.wait("install")
        self.assertEqual([b["request"] for b in self.builds], ["dice", "two dice Also: make them red Also: and bigger"])

    def test_update_while_the_phone_installs_is_made_and_sent_again(self):
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("install")
        s.handle({"cmd": "update", "id": 1, "instruction": "make it green"})
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        self.wait("install", 2)
        self.assertEqual([(b["request"], b.get("seed_code")) for b in self.builds], [("dice", None), ("make it green", "# dice")])
        self.assertFalse([e for e in self.events if e["ev"] == "done"])
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        self.assertTrue(self.wait("done")["ok"])
        time.sleep(0.1)
        self.assertEqual(len([e for e in self.events if e["ev"] == "done"]), 1)

    def test_failed_update_keeps_the_app_and_says_so(self):
        self.gate.clear()
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("progress")
        s.handle({"cmd": "update", "id": 1, "instruction": "broken colours"})
        self.gate.set()
        self.wait("install")
        s.handle({"cmd": "installed", "id": 1, "ok": True})
        done = self.wait("done")
        self.assertEqual((done["ok"], done["summary"]),
                         (True, "Dice is ready: it rolls dice. I couldn't make the change you asked for after that."))
        self.assertEqual(len([e for e in self.events if e["ev"] == "install"]), 1)

    def test_update_to_a_build_that_failed_builds_it_with_the_change(self):
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "broken dice"})
        self.wait("done")
        s.handle({"cmd": "update", "id": 1, "instruction": "make the button green"})
        self.wait("done", 2)
        self.assertEqual([(b["request"], b.get("seed_code")) for b in self.builds],
                         [("broken dice", None), ("broken dice\nAlso: make the button green", None)])

    def test_cancel_while_the_phone_installs(self):
        s = self.server()
        s.handle({"cmd": "build", "id": 1, "request": "dice"})
        self.wait("install")
        s.handle({"cmd": "cancel", "id": 1})
        done = self.wait("done")
        self.assertEqual((done["ok"], done["summary"]), (False, "I stopped waiting for the phone; Dice may still have been installed."))


if __name__ == "__main__":
    unittest.main()
