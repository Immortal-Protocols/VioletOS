"""A phone app's live session (app_session.py) against fake speech, a fake bridge, a fake Inkling server, and
the real codex-bridge with fake Codex and Claude Code programs. No model, no audio, no phone."""
from __future__ import annotations

import http.server
import itertools
import json
import os
import queue
import shutil
import sys
import tempfile
import threading
import time
import types
import unittest
from dataclasses import dataclass
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parents[1]))
sys.path.insert(0, str(HERE))
try:
    import numpy  # noqa: F401
except ModuleNotFoundError:
    sys.modules["numpy"] = types.SimpleNamespace(ndarray=object)

from violet_voice import app_session as live  # noqa: E402
from violet_voice.app_session import (  # noqa: E402
    ActionLines, AppSessionConductor, BridgeBackend, InklingBackend, ScriptedBackend, check_arguments,
    parse_action, parse_session,
)
from violet_voice.local_inkling import LiveInklingChat  # noqa: E402

NODE = os.environ.get("VIOLET_NODE_BIN") or shutil.which("node")


def wait_for(predicate, timeout=3.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return True
        time.sleep(0.01)
    return False


# ----------------------------------------------------------------- fake speech
class FakeUtterance:
    """Plays ``play_s`` after ``finish``; until then nothing of it has been heard."""

    def __init__(self, speaker, rid, voice):
        self.speaker, self.id, self.voice = speaker, rid, voice
        self.text, self.heard_text = "", ""
        self.done = threading.Event()
        self.interrupted = False
        self.first_audio_at = None
        self.flushes = 0
        self.playing = False

    def add(self, text):
        self.text += text
        if self.first_audio_at is None:
            self.first_audio_at = time.monotonic()
        if self.speaker.play_while_streaming:
            self.playing = True

    def flush(self):
        self.flushes += 1

    def finish(self):
        def play():
            self.playing = True
            time.sleep(self.speaker.play_s)
            if not self.done.is_set():
                self.heard_text = self.text
                self.playing = False
                self.done.set()
        threading.Thread(target=play, daemon=True).start()

    def cancel(self):
        if not self.done.is_set():
            self.interrupted = True
            self.heard_text = self.text if self.playing and self.speaker.heard_on_cancel else ""
            self.playing = False
            self.done.set()

    def heard(self):
        return self.heard_text or (self.text if self.playing and self.speaker.heard_on_cancel else "")


class FakeSpeaker:
    def __init__(self, play_s=0.02):
        self.play_s = play_s
        self.play_while_streaming = False
        self.heard_on_cancel = True
        self.voice = "zoey"
        self.utterances: list[FakeUtterance] = []
        self.thinking_calls: list[bool] = []
        self.prepared: list[str] = []
        self.stops = 0

    @property
    def audible(self):
        return any(u.playing and not u.done.is_set() for u in self.utterances)

    def utterance(self, rid, t_user_end, origin="phone", voice=None):
        u = FakeUtterance(self, rid, voice)
        self.utterances.append(u)
        return u

    def prepare_voice(self, voice):
        self.prepared.append(voice)
        return voice

    def thinking(self, on):
        self.thinking_calls.append(on)

    def recent_spoken(self, window_s=15, with_ids=False):
        said = [(i, u.text) for i, u in enumerate(self.utterances) if u.playing or u.done.is_set()]
        return said if with_ids else [t for _, t in said]

    def stop(self):
        self.stops += 1
        self.paused = self.ducked = False
        for u in self.utterances:
            u.cancel()

    paused = ducked = False
    def duck(self, gain=0.25): self.ducked = True
    def unduck(self): self.ducked = False
    def pause(self): self.paused = True
    def resume(self): self.paused = self.ducked = False


@dataclass
class FakeCfg:
    start_p: float = 0.5
    start_p_audible: float = 0.6
    preroll_s: float = 0.3
    short_commit_s: float = 0.5
    preamble_commit_s: float = 0.7


def heard(text, **data):
    return SimpleNamespace(kind="turn_end", text=text, data={"endpoint_ms": 300, **data})


def speech_start(**data):
    return SimpleNamespace(kind="speech_start", text="", data=data)


# ----------------------------------------------------------------- a fake codex-bridge client
class FakeBridgeClient:
    """Stands in for CodexClient: each submit plays the next plan of its session.

    A plan is a list of ("say", text) and ("tool", name, arguments); consecutive tools are called together and
    the plan goes on once they are all answered, as Codex continues a turn after its tool results. ("wait",)
    holds the turn open until it is interrupted."""

    def __init__(self, on_event, plans):
        self.on_event, self.plans = on_event, plans
        self.requests: list[tuple[str, str, dict]] = []
        self.results: dict[str, str] = {}
        self.result_seen = threading.Condition()
        self.ids = itertools.count(1)
        self.interrupted: set[str] = set()
        self.threads = {}

    def request(self, op, session, _timeout=100, **params):
        self.requests.append((op, session, params))
        if op == "open":
            self.threads[session] = f"thread-{session}"
            return {"threadId": self.threads[session], "model": params.get("model")}
        if op == "submit":
            turn = f"turn-{next(self.ids)}"
            plan = list(self.plans.pop(0)) if self.plans else [("say", "Okay.")]
            threading.Thread(target=self._play, args=(session, turn, plan), daemon=True).start()
            return {"turn": {"id": turn}}
        if op == "interrupt":
            self.interrupted.add(session)
            with self.result_seen:
                self.result_seen.notify_all()
            return {}
        return {}

    def send(self, message):
        with self.result_seen:
            self.results[message["callId"]] = message["result"]["contentItems"][0]["text"]
            self.result_seen.notify_all()

    def submitted(self):
        return [p["text"] for op, _, p in self.requests if op == "submit"]

    def opened(self):
        return [(s, p) for op, s, p in self.requests if op == "open"]

    def _event(self, session, **e):
        self.on_event({"session": session, "threadId": self.threads[session], **e})

    def _play(self, session, turn, plan):
        self.interrupted.discard(session)
        self._event(session, event="started", turnId=turn)
        i = 0
        while i < len(plan):
            if session in self.interrupted:
                return
            step = plan[i]
            if step[0] == "say":
                for word in step[1].split(" "):
                    self._event(session, event="delta", turnId=turn, delta=word + " ")
                i += 1
            elif step[0] == "raw":  # one delta exactly as given (a message with no space after it)
                self._event(session, event="delta", turnId=turn, delta=step[1])
                i += 1
            elif step[0] == "wait":
                with self.result_seen:
                    self.result_seen.wait_for(lambda: session in self.interrupted, timeout=10)
                return
            else:
                calls = []
                while i < len(plan) and plan[i][0] == "tool":
                    cid = f"call-{next(self.ids)}"
                    calls.append(cid)
                    self._event(session, event="tool", callId=cid,
                                params={"tool": plan[i][1], "arguments": plan[i][2], "turnId": turn})
                    i += 1
                with self.result_seen:
                    self.result_seen.wait_for(lambda: all(c in self.results for c in calls)
                                              or session in self.interrupted, timeout=10)
        if session not in self.interrupted:
            self._event(session, event="done", turn={"id": turn, "status": "completed", "error": None})

    def close(self):
        pass


# ----------------------------------------------------------------- helpers
TOOLS = [{"name": "log_set", "description": "Log a set.",
          "parameters": {"type": "object", "properties": {"reps": {"type": "integer"}, "side": {"enum": ["left", "right"]}},
                         "required": ["reps"]}},
         {"name": "list_workout", "description": "Read the plan.", "parameters": {"type": "object", "properties": {}}}]


def session_dict(**extra):
    return {"system": "You are the coach.", "kickoff": "Start the workout.", "context": ["The plan: squats."],
            "history": [{"who": "user", "text": "Earlier words."}], "tools": TOOLS, "persona": "live", **extra}


class Harness:
    def __init__(self, case, backend, *, session=None, play_s=0.02, tool_timeout_s=5.0, data_dir=None):
        self.events: list[tuple[str, dict]] = []
        self.lock = threading.Lock()
        self.speaker = FakeSpeaker(play_s)
        self.listener = SimpleNamespace(cfg=FakeCfg())
        self.ended = []
        self.live = AppSessionConductor(
            7, "trainer", parse_session(session or session_dict()), backend, speaker=self.speaker,
            listener=self.listener, emit=self._emit, data_dir=data_dir, tool_timeout_s=tool_timeout_s,
            on_end=self.ended.append)
        case.addCleanup(lambda: self.live.end("end"))

    def _emit(self, ev, **fields):
        with self.lock:
            self.events.append((ev, fields))

    def of(self, kind):
        with self.lock:
            return [f for ev, f in self.events if ev == "app_session_" + kind]

    def coach_finals(self):
        return [f["text"] for f in self.of("coach") if f["final"]]

    def wait(self, predicate, timeout=3.0):
        return wait_for(predicate, timeout)

    def started(self, case):
        self.live.start()
        case.assertTrue(self.wait(lambda: self.of("ready")), self.events)
        case.assertTrue(self.wait(lambda: len(self.coach_finals()) >= 1), self.events)
        case.assertTrue(self.wait(lambda: self.live._turn is None))
        return self


def bridge(plans, opened=None):
    holder = {}

    def factory(on_event):
        holder["client"] = FakeBridgeClient(on_event, plans)
        return holder["client"]
    backend = BridgeBackend("codex", factory, Path(tempfile.mkdtemp()) / "workspace")
    return backend, holder


# ----------------------------------------------------------------- parsing and schemas
class ParsingTests(unittest.TestCase):
    def test_session_defaults_and_turn_rules(self):
        cfg = parse_session({"system": "S", "kickoff": "", "turn": {"holds": ["Hold on!", "wait"], "merge": True}})
        self.assertEqual(cfg.kickoff, live.DEFAULT_KICKOFF)
        self.assertEqual(cfg.turn.holds, ("hold on", "wait"))
        self.assertEqual(cfg.turn.backchannels, ())
        self.assertTrue(cfg.turn.merge)
        self.assertEqual(parse_session({"system": "S", "kickoff": "k"}).turn.holds, ())  # default: every word is a turn
        for bad in ({}, {"system": ""}, {"system": "S", "history": [{"who": "violet", "text": "x"}]},
                    {"system": "S", "tools": [{"name": "a"}, {"name": "a"}]}):
            with self.assertRaises(ValueError):
                parse_session(bad)

    def test_tools_convert_to_the_bridge_shape(self):
        tool = parse_session(session_dict()).tools[0]
        self.assertEqual(tool.for_bridge(), {"name": "log_set", "description": "Log a set.",
                                             "inputSchema": TOOLS[0]["parameters"]})
        text_schema = parse_session({"system": "S", "kickoff": "k", "tools": [
            {"name": "t", "parameters": json.dumps({"type": "object", "properties": {"a": {"type": "string"}}})}]})
        self.assertEqual(text_schema.tools[0].parameters["properties"], {"a": {"type": "string"}})

    def test_action_lines_are_cut_from_speech_across_pieces(self):
        said = []
        lines = ActionLines(said.append)
        for piece in ["Nice set", ", eight reps. ", "Rest now.\n>", "> log_set {\"reps\": 8}\n>", "> list_workout {}"]:
            lines.feed(piece)
        self.assertEqual(lines.finish(), [("log_set", '{"reps": 8}'), ("list_workout", "{}")])
        self.assertEqual("".join(said), "Nice set, eight reps. Rest now.\n")
        self.assertNotIn(">", "".join(said))

    def test_action_line_in_the_middle_of_a_line_ends_the_speech(self):
        said = []
        lines = ActionLines(said.append)
        lines.feed('Logged. >> log_set {"reps": 5} And that is all.')
        self.assertEqual("".join(said), "Logged. ")
        self.assertEqual(lines.finish()[0][0], "log_set")
        plain = ActionLines(said.append)
        plain.feed("Three > two.")
        self.assertEqual(plain.finish(), [])

    def test_action_arguments(self):
        self.assertEqual(parse_action('{"reps": 8, "side": "left"}'), {"reps": 8, "side": "left"})
        self.assertEqual(parse_action("reps=8 load=60.5 note='good form' done=true"),
                         {"reps": 8, "load": 60.5, "note": "good form", "done": True})
        self.assertEqual(parse_action(""), {})
        for bad in ('{"reps": 8', "[1, 2]", '{"a": 1} extra', "just words"):
            with self.assertRaises(ValueError):
                parse_action(bad)

    def test_schema_checks(self):
        schema = TOOLS[0]["parameters"]
        self.assertIsNone(check_arguments(schema, {"reps": 8}))
        self.assertIsNone(check_arguments(schema, {"reps": 8.0, "side": "left"}))
        self.assertEqual(check_arguments(schema, {}), "'reps' is required")
        self.assertIn("integer", check_arguments(schema, {"reps": "eight"}))
        self.assertIn("one of", check_arguments(schema, {"reps": 1, "side": "up"}))
        self.assertIn("boolean", check_arguments({"type": "object", "properties": {"x": {"type": "array", "items": {
            "type": "boolean"}}}}, {"x": [True, 3]}))
        self.assertIsNone(check_arguments(schema, {"reps": 3, "extra": "ignored"}))


# ----------------------------------------------------------------- the conductor on a fake bridge
class ConductorTests(unittest.TestCase):
    def test_coach_speaks_first_and_ready_names_backend_and_voice(self):
        backend, holder = bridge([[("say", "Welcome back. Ready for squats?")]])
        h = Harness(self, backend, session=session_dict(voice="easton")).started(self)
        client = holder["client"]
        self.assertEqual(h.of("ready"), [{"id": 7, "backend": "codex", "voice": "easton"}])
        self.assertEqual(h.speaker.prepared, ["easton"])
        self.assertEqual(h.speaker.utterances[0].voice, "easton")
        self.assertEqual(h.coach_finals(), ["Welcome back. Ready for squats?"])
        self.assertTrue(h.of("coach")[-1]["heard"])
        name, opened = client.opened()[0]
        self.assertRegex(name, r"^live-\d+$")
        self.assertIn("You are the coach.", opened["instructions"])
        self.assertIn("[Context] The plan: squats.", opened["instructions"])
        self.assertIn("Earlier words.", opened["instructions"])  # the app's history
        self.assertIn("[App event]", opened["instructions"])  # how to tell the app's messages from the user's
        self.assertEqual([t["name"] for t in opened["tools"]], ["log_set", "list_workout"])
        self.assertIn("inputSchema", opened["tools"][0])
        self.assertTrue(client.submitted()[0].startswith(live.START_EVENT + "Start the workout."))
        phases = [s["phase"] for s in h.of("state")]
        self.assertEqual(phases[0], "connecting")
        self.assertIn("listening", phases)

    def test_tool_round_trip_with_reply(self):
        backend, holder = bridge([[("say", "Hi.")],
                                  [("say", "Logging that."), ("tool", "log_set", {"reps": 8}), ("say", "Eight logged, rest now.")]])
        h = Harness(self, backend).started(self)
        h.live.on_listen(heard("I did eight"))
        self.assertTrue(h.wait(lambda: h.of("tool")))
        tool = h.of("tool")[0]
        self.assertEqual((tool["name"], tool["arguments"]), ("log_set", {"reps": 8}))
        self.assertEqual(h.speaker.utterances[-1].flushes, 1)  # what was written is spoken before the call runs
        h.live.command("app_session_tool_result", {"id": 7, "call": tool["call"], "output": "Logged 8 reps.", "reply": True})
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2), h.events)
        self.assertEqual(h.coach_finals()[1], "Logging that. Eight logged, rest now.")
        result = holder["client"].results[tool["call"]]
        self.assertTrue(result.startswith("Logged 8 reps."))
        self.assertTrue(result.endswith(live.REPLY_NOW))
        self.assertEqual(h.of("user")[-1], {"id": 7, "text": "I did eight", "final": True})

    def test_reply_false_drops_what_the_model_says_after(self):
        backend, holder = bridge([[("say", "Hi.")],
                                  [("say", "Saving."), ("tool", "log_set", {"reps": 5}), ("say", "I logged five reps for you.")]])
        h = Harness(self, backend).started(self)
        h.live.on_listen(heard("five"))
        self.assertTrue(h.wait(lambda: h.of("tool")))
        call = h.of("tool")[0]["call"]
        h.live.tool_result(call, "Entry saved.", reply=False)
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
        self.assertEqual(h.coach_finals()[1], "Saving.")
        self.assertEqual(holder["client"].results[call], live.NO_REPLY + "Entry saved.")

    def test_two_results_make_one_reply(self):
        backend, holder = bridge([[("say", "Hi.")],
                                  [("tool", "log_set", {"reps": 8}), ("tool", "list_workout", {}), ("say", "Next is lunges.")]])
        h = Harness(self, backend).started(self)
        h.live.on_listen(heard("done"))
        self.assertTrue(h.wait(lambda: len(h.of("tool")) == 2))
        calls = [t["call"] for t in h.of("tool")]
        h.live.tool_result(calls[0], "Logged.", reply=True)
        time.sleep(0.1)
        self.assertEqual(len(h.speaker.utterances), 1)  # nothing spoken until both are answered
        h.live.tool_result(calls[1], "Lunges next.", reply=True)
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
        self.assertEqual(h.coach_finals()[1], "Next is lunges.")
        self.assertEqual(len(holder["client"].submitted()), 2)  # one model turn, one reply
        time.sleep(0.2)
        self.assertEqual(len(h.coach_finals()), 2)

    def test_unanswered_tool_times_out_and_thinking_sound_covers_it(self):
        backend, holder = bridge([[("say", "Hi.")], [("tool", "list_workout", {}), ("say", "Sorry, I could not read it.")]])
        h = Harness(self, backend, tool_timeout_s=0.5).started(self)
        with mock.patch.object(live, "THINKING_AFTER_S", 0.15):
            h.live.on_listen(heard("what's next"))
            self.assertTrue(h.wait(lambda: h.speaker.thinking_calls == [True]), h.speaker.thinking_calls)
            self.assertIn("thinking", [s["phase"] for s in h.of("state")])
            self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
        self.assertEqual(h.speaker.thinking_calls, [True, False])
        self.assertTrue(list(holder["client"].results.values())[0].startswith(live.TIMED_OUT))
        self.assertEqual(h.coach_finals()[1], "Sorry, I could not read it.")

    def test_a_late_result_reaches_the_model_as_a_note(self):
        backend, holder = bridge([[("say", "Hi.")], [("tool", "log_set", {"reps": 3})], [("say", "Okay.")]])
        h = Harness(self, backend, tool_timeout_s=0.2).started(self)
        h.live.on_listen(heard("three"))
        self.assertTrue(h.wait(lambda: holder["client"].results))
        call = h.of("tool")[0]["call"]
        self.assertTrue(h.wait(lambda: h.live._turn is None))
        h.live.tool_result(call, "Logged 3 reps.", reply=True)
        h.live.on_listen(heard("and now"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))
        self.assertIn("[App event] The tool log_set answered late: Logged 3 reps.", holder["client"].submitted()[2])

    def test_nudges_wait_while_the_user_speaks_and_the_coach_is_audible(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Rest is over, next set.")]])
        h = Harness(self, backend, play_s=0.4)
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.nudge("The rest timer finished.")
        time.sleep(0.15)
        self.assertEqual(len(holder["client"].submitted()), 1)  # the greeting is still audible
        h.live.on_listen(speech_start())  # the user starts to speak before it ends
        self.assertTrue(h.wait(lambda: h.live._turn is None))
        h.live.nudge("Another.", key="other")
        time.sleep(0.2)
        self.assertEqual(len(holder["client"].submitted()), 1)  # held while the user speaks
        h.live.on_listen(SimpleNamespace(kind="noise", text="", data={}))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        text = holder["client"].submitted()[1]
        self.assertEqual(text, "[App event] The rest timer finished.\n[App event] Another.")  # one turn for both
        self.assertFalse(any(f["text"].startswith("[App event]") for f in h.of("user")))  # never the user's words
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))

    def test_nudges_coalesce_expire_and_cancel(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Go.")]])
        h = Harness(self, backend, play_s=0.5)
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.nudge("Timer at 30 s.", key="timer")
        h.live.nudge("Timer at 10 s.", key="timer")
        h.live.nudge("Stale.", expires_ms=50)
        h.live.nudge("Cancelled.", key="rest")
        h.live.cancel_nudge("rest")
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2, timeout=4))
        self.assertEqual(holder["client"].submitted()[1], "[App event] Timer at 10 s.")

    def test_urgent_nudge_interrupts_the_coach(self):
        backend, holder = bridge([[("say", "A long greeting that goes on.")], [("say", "Stop, the timer ended.")]])
        h = Harness(self, backend, play_s=2.0)
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.nudge("Timer done.", urgent=True)
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertTrue(h.speaker.utterances[0].interrupted)
        self.assertIn("[App event] Timer done.", holder["client"].submitted()[1])

    def test_reply_false_nudge_is_a_silent_note(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Sure.")]])
        h = Harness(self, backend).started(self)
        h.live.nudge("The user paused the timer.", reply=False)
        h.live.context("Music is on the loudspeaker.")
        time.sleep(0.2)
        self.assertEqual(len(holder["client"].submitted()), 1)
        h.live.on_listen(heard("okay"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertEqual(holder["client"].submitted()[1],
                         "[App event] The user paused the timer.\n[Context] Music is on the loudspeaker.\nokay")

    def test_holds_and_backchannels_reach_the_coach_by_default(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Sure.")], [("say", "Yes?")]])
        h = Harness(self, backend).started(self)
        h.live.on_listen(heard("Wait."))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertTrue(holder["client"].submitted()[1].endswith("Wait."))
        self.assertTrue(h.wait(lambda: h.live._turn is None))
        h.live.on_listen(speech_start())
        h.live.on_listen(heard("yeah"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))

    def test_session_holds_and_backchannels(self):
        backend, holder = bridge([[("say", "A long greeting that keeps going.")], [("say", "Okay.")]])
        h = Harness(self, backend, play_s=1.0,
                    session=session_dict(turn={"holds": ["hold on"], "backchannels": ["yeah"], "merge": False}))
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.on_listen(speech_start())
        h.live.on_listen(heard("yeah"))
        time.sleep(0.1)
        self.assertEqual(len(holder["client"].submitted()), 1)  # a backchannel under the coach is not a turn
        self.assertTrue(h.speaker.audible)
        h.live.on_listen(speech_start())
        h.live.on_listen(heard("Hold on."))
        self.assertTrue(h.wait(lambda: h.speaker.utterances[0].interrupted))
        time.sleep(0.1)
        self.assertEqual(len(holder["client"].submitted()), 1)  # a hold stops the coach and starts no turn
        h.live.on_listen(heard("go ahead"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertIn('The user said "Hold on.", and you stopped.', holder["client"].submitted()[1])

    def test_turn_merging_joins_words_said_before_any_reply_was_heard(self):
        backend, holder = bridge([[("say", "Hi.")], [("wait",)], [("say", "Sixty kilos, logged.")]])
        h = Harness(self, backend, session=session_dict(turn={"merge": True})).started(self)
        h.live.on_listen(heard("I did eight at"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        h.live.on_listen(heard("sixty kilos"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))
        self.assertTrue(holder["client"].submitted()[2].endswith("I did eight at sixty kilos"))
        self.assertIn("interrupt", [op for op, _, _ in holder["client"].requests])
        self.assertEqual(h.live.history.count(("user", "I did eight at sixty kilos")), 1)
        self.assertNotIn(("user", "I did eight at"), h.live.history)

    def test_barge_in_keeps_what_was_heard(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Your next set is ten squats at sixty kilos."), ("wait",)],
                                  [("say", "Fine.")]])
        h = Harness(self, backend, session=session_dict(turn={"merge": True}))
        h.speaker.play_while_streaming = True
        h.started(self)
        h.live.on_listen(heard("what now"))
        self.assertTrue(h.wait(lambda: len(h.speaker.utterances) == 2 and "kilos" in h.speaker.utterances[1].text))
        h.live.on_listen(heard("make it eight"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))
        self.assertIn("You were cut off", holder["client"].submitted()[2])
        self.assertTrue(holder["client"].submitted()[2].endswith("make it eight"))  # not merged: it was heard
        self.assertIn(("coach", "Your next set is ten squats at sixty kilos."), h.live.history)

    def test_a_reply_in_two_messages_gets_a_space_between_them(self):
        backend, holder = bridge([[("raw", "We can build your profile together."), ("raw", "Let's start."), ("raw", " It is 3."), ("raw", "5 kilos.")]])
        h = Harness(self, backend).started(self)
        self.assertTrue(h.wait(lambda: any("together. Let's start." in t for t in h.coach_finals())))
        self.assertFalse(any("together.Let" in t for t in h.coach_finals()))
        self.assertTrue(any("3.5 kilos" in t for t in h.coach_finals()), "a decimal point is left alone")

    def test_talking_over_silence_never_leaves_the_player_paused(self):
        # The barge ducks and pauses the player even when nothing plays. The next reply would queue behind a
        # paused player and never be heard (seen on the emulator: the call stuck on "speaking").
        backend, holder = bridge([[("say", "Hi.")], [("say", "Sure.")], [("say", "Okay.")]])
        h = Harness(self, backend, session=session_dict(turn={"merge": True})).started(self)
        self.assertTrue(h.wait(lambda: not h.speaker.audible and h.live._turn is None))
        h.live.on_listen(speech_start())
        self.assertTrue(h.wait(lambda: h.speaker.paused, timeout=2))
        h.live.on_listen(heard("wait a second"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertFalse(h.speaker.paused or h.speaker.ducked)
        # Again while that turn is still thinking (no speech yet): the merge cancels it with nothing to stop.
        h.live.on_listen(speech_start())
        self.assertTrue(h.wait(lambda: h.speaker.paused, timeout=2))
        h.live.on_listen(heard("and another thing"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) >= 3))
        self.assertFalse(h.speaker.paused or h.speaker.ducked)

    def test_mute_never_leaves_a_barge_paused_player_paused(self):
        # Muted, no turn_end comes to resume the player a barge paused: the coach would stay silent, audible
        # and busy (nudges held) for the whole mute and after it.
        backend, holder = bridge([[("say", "A long welcome that keeps going.")], [("say", "Okay.")]])
        h = Harness(self, backend, play_s=2.0)
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.on_listen(speech_start())
        self.assertTrue(h.wait(lambda: h.speaker.paused, timeout=2))
        h.live.command("app_session_mute", {"id": 7, "on": True})
        self.assertTrue(h.wait(lambda: h.live.muted))
        self.assertTrue(h.wait(lambda: not (h.speaker.paused or h.speaker.ducked)))
        self.assertTrue(h.speaker.audible)  # the coach goes on
        self.assertFalse(h.speaker.utterances[0].interrupted)
        self.assertTrue(h.wait(lambda: h.of("state")[-1]["phase"] == "muted"))

    def test_a_stopped_provider_reopens_the_session(self):
        # The bridge stays up but the Codex process behind live-N stopped: every later turn would fail.
        backend, holder = bridge([[("say", "Hi.")], [("say", "Back again.")]])
        h = Harness(self, backend).started(self)
        client = holder["client"]
        name = client.opened()[0][0]
        client._event(name, event="failure", stopped=True, message="Codex process stopped")
        self.assertTrue(h.wait(lambda: len(client.opened()) == 2))
        new, opened = client.opened()[1]
        self.assertNotEqual(new, name)
        self.assertIn("Hi.", opened["instructions"])  # the conversation so far
        h.live.on_listen(heard("are you there"))
        self.assertTrue(h.wait(lambda: "Back again." in h.coach_finals()), h.events)
        self.assertEqual([s for op, s, _ in client.requests if op == "submit"][-1], new)
        self.assertTrue(h.wait(lambda: ("close", name) in [(op, s) for op, s, _ in client.requests]))
        self.assertEqual(h.of("error"), [])

    def test_a_cancel_racing_the_first_words_stops_their_utterance(self):
        # _speak passed its cancelled check, then a barge ran before the utterance existed: the orphan would play
        # after the barge and hold every later utterance behind it.
        backend, holder = bridge([[("say", "Hi.")]])
        h = Harness(self, backend).started(self)
        gate, make = threading.Event(), h.speaker.utterance

        def slow(*a, **k):
            gate.wait(2)
            return make(*a, **k)
        h.speaker.utterance = slow
        turn = live._Turn(99, "user", "x", "x")
        with h.live._lock:
            h.live._turn = turn
        speak = threading.Thread(target=h.live._speak, args=(turn, "Sure, "))
        speak.start()
        time.sleep(0.05)
        cancel = threading.Thread(target=h.live._cancel, args=(turn, "barge"))
        cancel.start()
        time.sleep(0.1)
        gate.set()
        speak.join(2)
        cancel.join(3)
        self.assertEqual(h.speaker.utterances[-1].text, "Sure, ")
        self.assertTrue(h.speaker.utterances[-1].interrupted)

    def test_a_requeued_nudge_never_returns_after_a_cancel_or_a_newer_one(self):
        backend, _ = bridge([[("say", "Hi.")]])
        h = Harness(self, backend)
        h.live.nudge("Rest is over.", key="rest")
        h.live.nudge("Timer at 10 s.", key="timer")
        h.live.nudge("Plain.")
        taken, h.live._nudges = h.live._nudges, []  # dispatched to a turn that is then cut before it is heard
        h.live.cancel_nudge("rest")
        h.live.nudge("Timer at 5 s.", key="timer")
        h.live._requeue_nudges(taken)
        self.assertEqual([n.text for n in h.live._nudges], ["Plain.", "Timer at 5 s."])

    def test_handoff_opens_a_new_thread_with_the_conversation(self):
        backend, holder = bridge([[("say", "Let's plan.")], [("say", "Handing you over."), ("tool", "handoff_agent", {"agent": "live"})],
                                  [("say", "Coach here, first set.")]])
        session = session_dict(tools=TOOLS + [{"name": "handoff_agent", "description": "Hand off.",
                                               "parameters": {"type": "object", "properties": {"agent": {"type": "string"}}}}])
        h = Harness(self, backend, session=session, tool_timeout_s=0.3).started(self)
        h.live.on_listen(heard("let's go"))
        self.assertTrue(h.wait(lambda: h.of("tool")))
        time.sleep(0.5)
        self.assertEqual(holder["client"].results, {})  # untimed: the handoff is answered by instructions
        h.live.command("app_session_instructions", {"id": 7, "system": "You are the live coach.",
                                                    "tools": [TOOLS[0]], "kickoff": "Begin the first exercise.",
                                                    "persona": "live_coach"})
        self.assertTrue(h.wait(lambda: len(holder["client"].opened()) == 2))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))
        name, opened = holder["client"].opened()[1]
        self.assertNotEqual(name, holder["client"].opened()[0][0])
        self.assertIn("You are the live coach.", opened["instructions"])
        self.assertIn("let's go", opened["instructions"])      # the conversation so far is replayed
        self.assertIn("Let's plan.", opened["instructions"])
        self.assertEqual([t["name"] for t in opened["tools"]], ["log_set"])
        self.assertEqual(holder["client"].requests[-1][1], name)
        self.assertTrue(holder["client"].submitted()[2].startswith(live.START_EVENT + "Begin the first exercise."))
        self.assertTrue(h.wait(lambda: "Coach here, first set." in h.coach_finals()))
        self.assertEqual(h.live.persona, "live_coach")

    def test_mute_and_interrupt(self):
        backend, holder = bridge([[("say", "Hi there, a long welcome.")], [("say", "Okay.")]])
        h = Harness(self, backend, play_s=2.0)
        h.live.start()
        self.assertTrue(h.wait(lambda: h.speaker.audible))
        h.live.command("app_session_interrupt", {"id": 7})
        self.assertTrue(h.wait(lambda: h.speaker.utterances[0].interrupted))
        h.live.command("app_session_mute", {"id": 7, "on": True})
        self.assertTrue(h.wait(lambda: h.of("state") and h.of("state")[-1]["phase"] == "muted"))
        h.live.on_listen(heard("not heard while muted"))
        time.sleep(0.1)
        self.assertEqual(len(holder["client"].submitted()), 1)
        h.live.command("app_session_mute", {"id": 7, "on": False})
        self.assertTrue(h.wait(lambda: h.of("state")[-1]["phase"] != "muted"))
        h.live.on_listen(heard("back"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertIn("muted their microphone", holder["client"].submitted()[1])

    def test_end_stops_everything(self):
        backend, holder = bridge([[("say", "Hi.")], [("tool", "list_workout", {}), ("say", "never")]])
        h = Harness(self, backend).started(self)
        h.live.on_listen(heard("what's the plan"))
        self.assertTrue(h.wait(lambda: h.of("tool")))
        h.live._thinking_on()
        h.live.command("app_session_end", {"id": 7})
        self.assertEqual(h.of("ended"), [{"id": 7, "reason": "end"}])
        self.assertEqual(h.ended, [h.live])
        self.assertEqual(h.speaker.thinking_calls[-1], False)
        self.assertTrue(h.wait(lambda: "interrupt" in [op for op, _, _ in holder["client"].requests]))
        count = len(h.events)
        h.live.tool_result(h.of("tool")[0]["call"], "plan", reply=True)
        h.live.nudge("after the end")
        h.live.on_listen(heard("hello?"))
        time.sleep(0.2)
        self.assertEqual(len(h.events), count)
        self.assertEqual(len(holder["client"].submitted()), 2)

    def test_aside_cuts_the_coach_holds_nudges_and_hears_nothing(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Your next set is ten squats at sixty kilos."), ("wait",)],
                                  [("say", "Welcome back.")]])
        h = Harness(self, backend)
        h.speaker.play_while_streaming = True
        h.started(self)
        h.live.on_listen(heard("what now"))
        self.assertTrue(h.wait(lambda: len(h.speaker.utterances) == 2 and "kilos" in h.speaker.utterances[1].text))
        h.live.command("app_session_aside", {"id": 7, "on": True})
        self.assertTrue(h.live.in_aside)
        self.assertTrue(h.speaker.utterances[1].interrupted)  # at once, before Violet speaks
        self.assertTrue(h.wait(lambda: h.live._turn is None))
        self.assertIn(("coach", "Your next set is ten squats at sixty kilos."), h.live.history)  # what was heard stays
        self.assertTrue(h.wait(lambda: h.of("state")[-1]["phase"] == "muted"))
        stops = h.speaker.stops
        h.live.nudge("The rest timer finished.")
        h.live.nudge("Now!", urgent=True)
        h.live.on_listen(speech_start())
        h.live.on_listen(heard("Violet, what's the weather"))
        time.sleep(0.3)
        self.assertEqual(len(holder["client"].submitted()), 2)  # no nudge turn, and Violet's words are not the coach's
        self.assertFalse(any("weather" in f["text"] for f in h.of("user")))
        self.assertEqual(h.speaker.stops, stops)  # the player is Violet's: the session leaves it alone
        self.assertEqual(h.of("state")[-1]["phase"], "muted")
        h.live.command("app_session_aside", {"id": 7, "on": True})  # again: nothing changes
        self.assertTrue(h.live.in_aside)

    def test_aside_off_gives_the_note_and_nudges_resume(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "Rest is over.")], [("say", "Okay.")]])
        h = Harness(self, backend).started(self)
        h.live.command("app_session_mute", {"id": 7, "on": True})
        self.assertTrue(h.wait(lambda: h.live.muted))
        h.live.command("app_session_aside", {"id": 7, "on": True})
        h.live.nudge("The rest timer finished.")
        time.sleep(0.2)
        self.assertEqual(len(holder["client"].submitted()), 1)
        h.live._aside_from -= 12  # twelve seconds with Violet (and the 0.2 s above)
        h.live.command("app_session_aside", {"id": 7, "on": False})
        self.assertFalse(h.live.in_aside)
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        text = holder["client"].submitted()[1]
        self.assertIn("[Context] The user talked to Violet for 12 s.", text)
        self.assertTrue(text.endswith("[App event] The rest timer finished."))
        self.assertTrue(h.live.muted)  # a mute set before stays
        self.assertTrue(h.wait(lambda: h.live._turn is None))
        self.assertEqual(h.of("state")[-1]["phase"], "muted")
        h.live.command("app_session_mute", {"id": 7, "on": False})
        self.assertTrue(h.wait(lambda: h.of("state")[-1]["phase"] == "listening"))
        # The end of an utterance that began for Violet is not the coach's; the next one is.
        h.live.on_listen(heard("thanks Violet"))
        time.sleep(0.1)
        self.assertEqual(len(holder["client"].submitted()), 2)
        h.live.on_listen(speech_start())
        h.live.on_listen(heard("next set"))
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 3))
        self.assertTrue(holder["client"].submitted()[2].endswith("next set"))

    def test_a_handoff_kickoff_during_an_aside_waits_for_its_end(self):
        backend, holder = bridge([[("say", "Hi.")], [("say", "I am the planner.")]])
        h = Harness(self, backend).started(self)
        h.live.command("app_session_aside", {"id": 7, "on": True})
        h.live.instructions({"system": "You are the planner.", "tools": [], "kickoff": "Say hi.", "persona": "planner"})
        self.assertTrue(h.wait(lambda: len(holder["client"].opened()) == 2))
        time.sleep(0.2)
        self.assertEqual(len(holder["client"].submitted()), 1)
        self.assertEqual(len(h.speaker.utterances), 1)
        h.live.command("app_session_aside", {"id": 7, "on": False})
        self.assertTrue(h.wait(lambda: len(holder["client"].submitted()) == 2))
        self.assertIn("talked to Violet", holder["client"].submitted()[1])
        self.assertTrue(h.wait(lambda: "I am the planner." in h.coach_finals()))

    def test_loudspeaker_listening_is_stricter_and_restored(self):
        backend, _ = bridge([[("say", "Hi.")]])
        h = Harness(self, backend)
        original = h.listener.cfg
        h.live.set_route("speaker")
        self.assertEqual((h.listener.cfg.start_p, h.listener.cfg.short_commit_s), (0.7, 0.8))
        h.live.set_route("headphones")
        self.assertIs(h.listener.cfg, original)
        h.live.set_route("speaker")
        h.live.end()
        self.assertIs(h.listener.cfg, original)

    def test_latency_record_per_turn(self):
        with tempfile.TemporaryDirectory() as tmp:
            backend, _ = bridge([[("say", "Hi.")], [("say", "Logged.")]])
            h = Harness(self, backend, data_dir=Path(tmp)).started(self)
            h.live.on_listen(heard("eight reps"))
            self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
            self.assertTrue(h.wait(lambda: h.live._turn is None))
            rows = [json.loads(line) for line in (Path(tmp) / "latency.jsonl").read_text().splitlines()]
            turn = [r for r in rows if r.get("kind") == "user"][0]
            self.assertEqual(turn["from"], "end_of_speech")
            self.assertGreaterEqual(turn["commit_ms"], 290)  # the listener's endpoint time is counted
            self.assertGreaterEqual(turn["first_text_ms"], turn["submit_ms"])
            self.assertIsNotNone(turn["first_audio_ms"])
            self.assertNotIn("eight", json.dumps(rows))  # timings only: no words


# ----------------------------------------------------------------- scripted coach
class ScriptedTests(unittest.TestCase):
    def test_scripted_coach(self):
        backend = ScriptedBackend([{"say": "Hello."}, {"say": "Logging.", "tools": [{"name": "log_set", "arguments": {"reps": 4}}],
                                                       "then": "Four logged."}])
        h = Harness(self, backend).started(self)
        self.assertEqual(h.of("ready")[0]["backend"], "scripted")
        h.live.say("four")
        self.assertTrue(h.wait(lambda: h.of("tool")))
        h.live.tool_result(h.of("tool")[0]["call"], "ok", reply=True)
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
        self.assertEqual(h.coach_finals()[1], "Logging. Four logged.")
        h.live.say("again")
        self.assertTrue(h.wait(lambda: "I heard: again." in h.coach_finals()))


# ----------------------------------------------------------------- Inkling, action lines, fake server
class FakeInkling:
    """An OpenAI-style streaming server: each request gets the next reply, streamed in small pieces."""

    def __init__(self, case, replies):
        self.replies, self.requests = list(replies), []
        outer = self

        class Handler(http.server.BaseHTTPRequestHandler):
            def log_message(self, *a):
                pass

            def do_GET(self):
                body = json.dumps({"data": [{"id": "flint"}]}).encode()
                self.send_response(200)
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

            def do_POST(self):
                payload = json.loads(self.rfile.read(int(self.headers["Content-Length"])))
                outer.requests.append(payload)
                if not payload.get("stream"):
                    body = json.dumps({"choices": [{"message": {"role": "assistant", "content": "ok"}}]}).encode()
                    self.send_response(200)
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                reply = outer.replies.pop(0) if outer.replies else "Okay."
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                for i in range(0, len(reply), 7):
                    chunk = {"choices": [{"delta": {"content": reply[i:i + 7]}}]}
                    self.wfile.write(f"data: {json.dumps(chunk)}\n\n".encode())
                self.wfile.write(b"data: [DONE]\n\n")

        self.server = http.server.ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        threading.Thread(target=self.server.serve_forever, daemon=True).start()
        case.addCleanup(self.server.shutdown)
        self.port = self.server.server_address[1]

    def streamed(self):
        return [r for r in self.requests if r.get("stream")]


class InklingTests(unittest.TestCase):
    def make(self, replies, **kw):
        server = FakeInkling(self, replies)
        backend = InklingBackend(LiveInklingChat(port=server.port, log=lambda _l: None))
        return server, Harness(self, backend, **kw)

    def test_prompt_warm_and_no_one_sentence_rule(self):
        server, h = self.make(["Welcome! Today is legs. Ready?"])
        h.started(self)
        warm = [r for r in server.requests if not r.get("stream")][0]
        system = warm["messages"][0]["content"]
        self.assertIn("You are the coach.", system)
        self.assertIn(">> TOOL_NAME", system)
        self.assertIn("- log_set: Log a set.", system)
        self.assertNotIn("1 short spoken sentence", system)
        step = server.streamed()[0]
        self.assertEqual(step["reasoning_effort"], "none")
        self.assertNotIn("tools", step)
        self.assertGreaterEqual(step["max_tokens"], 1024)
        self.assertEqual(step["messages"][1], {"role": "user", "content": "Earlier words."})
        self.assertEqual(h.coach_finals(), ["Welcome! Today is legs. Ready?"])

    def test_action_line_becomes_a_tool_call_and_a_read_result_a_second_step(self):
        server, h = self.make(["Hi.", 'Let me check. >> list_workout {}', "Next is lunges, three sets."])
        h.started(self)
        h.live.say("what's next")
        self.assertTrue(h.wait(lambda: h.of("tool")))
        self.assertEqual((h.of("tool")[0]["name"], h.of("tool")[0]["arguments"]), ("list_workout", {}))
        h.live.tool_result(h.of("tool")[0]["call"], "Lunges 3x10.", reply=True)
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2), h.events)
        self.assertEqual(h.coach_finals()[1], "Let me check. Next is lunges, three sets.")
        second = server.streamed()[2]["messages"]
        self.assertEqual(second[-2]["content"], "Let me check.\n>> list_workout {}")
        self.assertTrue(second[-1]["content"].startswith("[Tool results]\nlist_workout: Lunges 3x10."))
        self.assertIn(live.REPLY_NOW, second[-1]["content"])
        self.assertFalse(any(">>" in f["text"] for f in h.of("coach")))

    def test_reply_false_result_ends_the_turn(self):
        server, h = self.make(["Hi.", 'Eight, nice. >> log_set {"reps": 8}'])
        h.started(self)
        h.live.say("eight")
        self.assertTrue(h.wait(lambda: h.of("tool")))
        self.assertEqual(h.of("tool")[0]["arguments"], {"reps": 8})
        h.live.tool_result(h.of("tool")[0]["call"], "Logged.", reply=False)
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2))
        time.sleep(0.2)
        self.assertEqual(len(server.streamed()), 2)  # no second step
        self.assertEqual(h.live.backend.chat.history[-1]["content"], 'Eight, nice.\n>> log_set {"reps": 8}')

    def test_invalid_action_lines_are_not_forwarded(self):
        server, h = self.make(["Hi.", '>> log_set {"side": "left"}\n>> fly {}', "Sorry, how many reps?"])
        h.started(self)
        h.live.say("left side done")
        self.assertTrue(h.wait(lambda: len(h.coach_finals()) == 2), h.events)
        self.assertEqual(h.of("tool"), [])
        results = server.streamed()[2]["messages"][-1]["content"]
        self.assertIn("log_set did not run: 'reps' is required", results)
        self.assertIn("Unknown tool 'fly' was called. This tool is not available.", results)
        self.assertEqual(h.coach_finals()[1], "Sorry, how many reps?")

    def test_a_cut_off_turn_keeps_the_users_words(self):
        server, h = self.make(["Hi.", "A long answer about squats and depth and knees."])
        h.speaker.play_while_streaming = True
        h.speaker.heard_on_cancel = False
        h.started(self)
        h.live.say("tell me about squats")
        self.assertTrue(h.wait(lambda: len(server.streamed()) == 2))
        self.assertTrue(h.wait(lambda: len(h.speaker.utterances) == 2))
        h.live.say("never mind")
        self.assertTrue(h.wait(lambda: len(server.streamed()) == 3))
        roles = [(m["role"], m["content"]) for m in server.streamed()[2]["messages"]]
        self.assertIn(("user", "tell me about squats"), roles)
        self.assertEqual(roles[-1], ("user", "never mind"))

    def test_a_barge_after_the_reply_was_generated_keeps_the_turn_once(self):
        server, h = self.make(["Hi.", "A long answer about squats and depth.", "Okay."])
        h.speaker.play_while_streaming = True
        h.started(self)
        h.speaker.play_s = 2.0
        h.live.say("tell me about squats")
        self.assertTrue(h.wait(lambda: (t := h.live._turn) is not None and t.generated and h.speaker.audible))
        h.live.say("never mind")
        self.assertTrue(h.wait(lambda: len(server.streamed()) == 3))
        msgs = [(m["role"], m["content"]) for m in server.streamed()[2]["messages"]]
        self.assertEqual(sum(1 for r, c in msgs if r == "user" and c.endswith("tell me about squats")), 1, msgs)
        self.assertEqual([c for r, c in msgs if r == "assistant" and "squats" in c],
                         ["A long answer about squats and depth. —"])
        self.assertEqual(msgs[-1], ("user", "never mind"))


# ----------------------------------------------------------------- the voice server's routing
class HostRoutingTests(unittest.TestCase):
    def setUp(self):
        from violet_voice import host
        from violet_voice.bus import Bus

        self.host = host
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        self.frames = []
        patch = mock.patch.object(host.frames, "event", side_effect=lambda **e: self.frames.append(e))
        patch.start()
        self.addCleanup(patch.stop)
        env = mock.patch.dict(os.environ, {"VIOLET_APP_SESSION_BACKEND": "scripted"})
        env.start()
        self.addCleanup(env.stop)

        class Conductor:
            def __init__(self):
                self.listened, self.contexts, self.holds = [], [], []

            def on_listen(self, ev, route=None):
                self.listened.append(ev.text)

            def set_conversation_context(self, lines, reset=False):
                self.contexts.append(lines)

            def hold(self, on, aside=False):
                self.holds.append((on, aside) if aside else on)

        class NoStore:
            def append(self, *a, **k):
                raise AssertionError("an app session wrote to Violet's transcripts")

        s = host.VoiceServer.__new__(host.VoiceServer)
        s.__dict__.update(
            profile=Path(self.tmp.name), assistant="codex", nano_port=0, ready=True, bus=Bus(),
            speaker=FakeSpeaker(), listener=SimpleNamespace(cfg=FakeCfg()), conductor=Conductor(),
            transport=SimpleNamespace(online=True), transcripts=NoStore(), app_session=None,
            _app_lock=threading.RLock(), _held_conversation=None, audio_route=None,
            _conversation_lock=threading.RLock(), _conversation_ready=threading.Event(), _conversation_lines=[],
            _conductor_started=True, _chat_lock=threading.Lock(), _chat_route=None, _stopping=threading.Event())
        self.bus = []
        s.bus.subscribe(self.bus.append)
        self.server = s

    def evs(self, name):
        return [e for e in self.frames if e.get("ev") == name]

    def test_session_owns_the_listener_holds_violet_and_writes_no_store(self):
        s = self.server
        s.app_session_command("app_session_start", {"id": 3, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: self.evs("app_session_ready")))
        self.assertEqual(s.conductor.holds, [True])
        self.assertTrue(wait_for(lambda: any(e["final"] for e in self.evs("app_session_coach"))))
        s.set_conversation([{"user": True, "text": "a chat switch"}])
        self.assertEqual(s.conductor.contexts, [])  # held: a reset would cut the coach off
        s._on_listen(heard("four reps"))
        self.assertTrue(wait_for(lambda: any("I heard: four reps." == e["text"] for e in self.evs("app_session_coach")
                                             if e["final"])))
        self.assertEqual(s.conductor.listened, [])
        s.app_session_command("app_session_end", {"id": 3})
        self.assertEqual(self.evs("app_session_ended"), [{"ev": "app_session_ended", "id": 3, "reason": "end"}])
        self.assertEqual(s.conductor.holds, [True, False])
        self.assertTrue(wait_for(lambda: s.conductor.contexts))  # the held chat switch, after the session
        kinds = {m["kind"] for m in self.bus}
        self.assertFalse(kinds & {"user_turn", "assistant_turn", "assistant_partial", "status", "error"})
        s._on_listen(heard("back to Violet"))
        self.assertEqual(s.conductor.listened, ["back to Violet"])
        rows = [json.loads(l) for l in (Path(self.tmp.name) / "app-sessions" / "latency.jsonl").read_text().splitlines()]
        self.assertEqual({r["event"] for r in rows}, {"start", "turn", "end"})

    def test_listener_words_stay_off_the_mac_link_during_a_session(self):
        s = self.server
        s.bus_out({"kind": "turn_end", "text": "Violet's turn"})
        s.app_session_command("app_session_start", {"id": 3, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: self.evs("app_session_ready")))
        for kind in ("partial", "turn_end", "assistant_say", "speech_start"):
            s.bus_out({"kind": kind, "text": "the coach's words"})
        s.bus_out({"kind": "warning", "message": "kept"})
        s.app_session_command("app_session_end", {"id": 3})
        s.bus_out({"kind": "partial", "text": "Violet again"})
        sent = [e["msg"] for e in self.evs("bus")]
        self.assertEqual([m["kind"] for m in sent], ["turn_end", "warning", "partial"])

    def test_an_aside_gives_the_listener_to_violet_and_back(self):
        s = self.server
        s.app_session_command("app_session_start", {"id": 3, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: self.evs("app_session_ready")))
        self.assertTrue(wait_for(lambda: any(e["final"] for e in self.evs("app_session_coach"))))
        live = s.app_session
        s.app_session_command("app_session_aside", {"id": 99, "on": True})  # another session's: ignored
        self.assertFalse(live.in_aside)
        s.app_session_command("app_session_aside", {"id": 3, "on": True})
        self.assertTrue(live.in_aside)
        self.assertEqual(s.conductor.holds, [True, (True, True)])  # Violet speaks again; announcements still wait
        s._on_listen(heard("Violet, how long have I been training"))
        self.assertEqual(s.conductor.listened, ["Violet, how long have I been training"])
        s.bus_out({"kind": "turn_end", "text": "Violet's words"})  # hers: they reach the Mac
        self.assertEqual([e["msg"]["kind"] for e in self.evs("bus")], ["turn_end"])
        s.app_session_command("app_session_aside", {"id": 3, "on": True})  # repeated: no change
        self.assertEqual(s.conductor.holds, [True, (True, True)])
        s.app_session_command("app_session_aside", {"id": 3, "on": False})
        self.assertEqual(s.conductor.holds, [True, (True, True), True])
        s.bus_out({"kind": "turn_end", "text": "the coach's words"})
        self.assertEqual(len(self.evs("bus")), 1)
        s._on_listen(speech_start())
        s._on_listen(heard("four reps"))
        self.assertTrue(wait_for(lambda: any("I heard: four reps." in e["text"] for e in self.evs("app_session_coach")
                                             if e["final"])))
        self.assertEqual(s.conductor.listened, ["Violet, how long have I been training"])
        s.app_session_command("app_session_end", {"id": 3})

    def test_end_or_replace_during_an_aside_restores_violet(self):
        s = self.server
        s.app_session_command("app_session_start", {"id": 3, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: self.evs("app_session_ready")))
        s.app_session_command("app_session_aside", {"id": 3, "on": True})
        s.app_session_command("app_session_end", {"id": 3})
        self.assertEqual(s.conductor.holds, [True, (True, True), False])
        self.assertIsNone(s.app_session)
        s._on_listen(heard("hello Violet"))
        self.assertEqual(s.conductor.listened, ["hello Violet"])
        s.conductor.holds.clear()
        s.app_session_command("app_session_start", {"id": 4, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: s.app_session is not None and s.app_session.ready.is_set()))
        s.app_session_command("app_session_aside", {"id": 4, "on": True})
        s.app_session_command("app_session_start", {"id": 5, "app": "trainer", "session": session_dict()})
        self.assertEqual(s.conductor.holds, [True, (True, True), True])  # the new session holds Violet fully
        self.assertFalse(s.app_session.in_aside)
        s._on_listen(heard("for the new coach"))
        self.assertEqual(s.conductor.listened, ["hello Violet"])
        s.app_session_command("app_session_end", {"id": 5})
        self.assertEqual(s.conductor.holds[-1], False)

    def test_start_refusals(self):
        s = self.server
        s.app_session_command("app_session_start", {"id": 4, "app": "x", "session": {"kickoff": "no system"}})
        self.assertEqual(self.evs("app_session_error")[-1]["code"], "invalid")
        self.assertEqual(self.evs("app_session_ended")[-1], {"ev": "app_session_ended", "id": 4, "reason": "error"})
        s.ready = False
        s.app_session_command("app_session_start", {"id": 5, "app": "x", "session": session_dict()})
        self.assertEqual(self.evs("app_session_error")[-1]["code"], "no_live")
        self.assertIsNone(s.app_session)

    def test_route_report_and_commands_for_other_ids(self):
        s = self.server
        s.playback_report({"type": "route", "output": "speaker"})
        s.app_session_command("app_session_start", {"id": 6, "app": "trainer", "session": session_dict()})
        self.assertTrue(wait_for(lambda: self.evs("app_session_ready")))
        self.assertEqual(s.listener.cfg.start_p, 0.7)
        s.app_session_command("app_session_end", {"id": 99})  # another session's: ignored
        self.assertIsNotNone(s.app_session)
        s.app_session_command("app_session_start", {"id": 8, "app": "trainer", "session": session_dict()})
        self.assertIn({"ev": "app_session_ended", "id": 6, "reason": "replaced"}, self.frames)
        self.assertEqual(s.app_session.id, 8)
        s.app_session_command("app_session_end", {"id": 8})
        self.assertEqual(s.listener.cfg.start_p, 0.5)


# ----------------------------------------------------------------- the real bridge
def _codex_fixture(case):
    from test_codex_bridge import FakeCodex
    return FakeCodex(case)


@unittest.skipUnless(NODE, "node is not installed")
class RealBridgeTests(unittest.TestCase):
    def test_codex_live_session_through_the_bridge(self):
        from violet_voice.codex_client import CodexClient

        codex = _codex_fixture(self)
        codex.set(turns=[{"text": "Hello, coach here."},
                         {"text": "Logging.", "tool": {"tool": "log_set", "arguments": {"reps": 8}}},
                         {"text": "Okay.", "tool": {"tool": "not_a_tool", "arguments": {}}}])
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        backend = BridgeBackend("codex", lambda on_event: CodexClient(on_event), tmp / "workspace", effort="low",
                                tool_timeout_s=7.0)
        h = Harness(self, backend)
        h.live.start()
        self.assertTrue(wait_for(lambda: h.of("ready"), 20), h.events)
        self.assertTrue(wait_for(lambda: h.coach_finals(), 10), h.events)
        self.assertEqual(h.coach_finals(), ["Hello, coach here."])
        h.live.say("eight")
        self.assertTrue(wait_for(lambda: h.of("tool"), 10), h.events)
        self.assertEqual((h.of("tool")[0]["name"], h.of("tool")[0]["arguments"]), ("log_set", {"reps": 8}))
        h.live.tool_result(h.of("tool")[0]["call"], "Logged 8.", reply=True)
        self.assertTrue(wait_for(lambda: codex.calls("tool result"), 10))
        text = codex.calls("tool result")[0]["contentItems"][0]["text"]
        self.assertTrue(text.startswith("Logged 8.") and text.endswith(live.REPLY_NOW))
        start = codex.calls("thread/start")[0]
        self.assertEqual([t["name"] for t in start["dynamicTools"]], ["log_set", "list_workout"])
        self.assertIn("You are the coach.", start["developerInstructions"])
        self.assertEqual([p["effort"] for p in codex.calls("turn/start")], ["low", "low"])
        self.assertTrue(wait_for(lambda: h.live._turn is None, 10))
        h.live.say("fly")
        self.assertTrue(wait_for(lambda: len(codex.calls("tool result")) == 2, 10))
        self.assertEqual(codex.calls("tool result")[1]["contentItems"][0]["text"],
                         "Unknown tool 'not_a_tool' was called. This tool is not available.")
        self.assertEqual(len(h.of("tool")), 1)  # the bridge answered it: the app never saw it

    def test_claude_live_session_tools_through_loopback_mcp(self):
        from violet_voice.codex_client import CodexClient

        env = {"VIOLET_CLAUDE_BIN": str(HERE / "fake_claude_cli.py"), "VIOLET_NODE_BIN": NODE}
        (HERE / "fake_claude_cli.py").chmod(0o755)
        patch = mock.patch.dict(os.environ, env)
        patch.start()
        self.addCleanup(patch.stop)
        tmp = Path(tempfile.mkdtemp())
        self.addCleanup(shutil.rmtree, tmp, True)
        backend = BridgeBackend("claude", lambda on_event: CodexClient(on_event, provider="claude"), tmp / "workspace")
        session = session_dict(tools=[{"name": "find_apps", "description": "Find.", "parameters": {
            "type": "object", "properties": {"query": {"type": "string"}}}}], kickoff="TRIGGER_PID")
        h = Harness(self, backend, session=session)
        h.live.start()
        self.assertTrue(wait_for(lambda: h.of("ready"), 20), h.events)
        self.assertEqual(h.of("ready")[0]["backend"], "claude")
        self.assertTrue(wait_for(lambda: h.coach_finals(), 10), h.events)
        self.assertIn("TURNS:1", h.coach_finals()[0])
        self.assertTrue(wait_for(lambda: h.live._turn is None, 5))
        h.live.say("TRIGGER_TOOL")
        self.assertTrue(wait_for(lambda: h.of("tool"), 10), h.events)
        self.assertEqual((h.of("tool")[0]["name"], h.of("tool")[0]["arguments"]), ("find_apps", {"query": "chess"}))
        h.live.tool_result(h.of("tool")[0]["call"], "Chess found.", reply=True)
        self.assertTrue(wait_for(lambda: len(h.coach_finals()) == 2, 10), h.events)
        self.assertTrue(h.coach_finals()[1].startswith("TOOL:Chess found."))


if __name__ == "__main__":
    unittest.main()
