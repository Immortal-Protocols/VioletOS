"""Tests for Mac-origin typed message audio suppression, opt-in speech, text sync, and mixed turns."""
from __future__ import annotations

import subprocess
import sys
import threading
import tempfile
import time
import types
import unittest
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
try:
    import numpy  # noqa: F401
except ModuleNotFoundError:
    sys.modules["numpy"] = types.SimpleNamespace(ndarray=object)

from violet_voice.bus import Bus
from violet_voice.conductor import LocalInklingConductor, VioletConductor
from violet_voice.listener import ListenEvent
from violet_voice.transcripts import Transcripts


class VoiceShutdownTests(unittest.TestCase):
    def test_shutdown_with_parent_pipe_open(self):
        # Keep stdin open while the worker waits for the next frame, as during Mac quit.
        code = """
import threading, time
from violet_voice.frames import frames
seen = threading.Event()
def reader():
    for frame in frames():
        if frame == (1, b'hi'):
            seen.set()
threading.Thread(target=reader, daemon=True).start()
assert seen.wait(3)
time.sleep(0.05)
"""
        with subprocess.Popen([sys.executable, "-c", code], cwd=Path(__file__).resolve().parents[2],
                              stdin=subprocess.PIPE, stderr=subprocess.PIPE) as proc:
            try:
                proc.stdin.write(bytes([1, 0, 0, 0, 2]) + b"hi")
                proc.stdin.flush()
                rc = proc.wait(timeout=6)
                self.assertEqual(rc, 0, proc.stderr.read().decode(errors="replace"))
            finally:
                if proc.poll() is None:
                    proc.kill()


class _FakeUtterance:
    def __init__(self, reply_id: int, origin: str):
        self.id = reply_id
        self.origin = origin
        self.done = threading.Event()
        self.interrupted = False
        self.chunks: list[str] = []
        self.cancelled = False

    def add(self, text: str) -> None:
        self.chunks.append(text)

    def finish(self) -> None:
        self.done.set()

    def cancel(self) -> None:
        self.cancelled = True
        self.interrupted = True
        self.done.set()

    def heard(self) -> str:
        return "".join(self.chunks)


class _FakeSpeaker:
    def __init__(self):
        self.audible = False
        self.utterances: list[_FakeUtterance] = []
        self.stops = 0

    def utterance(self, reply_id: int, t_user_end: float | None, origin: str = "phone") -> _FakeUtterance:
        u = _FakeUtterance(reply_id, origin)
        self.utterances.append(u)
        return u

    def stop(self) -> None:
        self.stops += 1

    def duck(self, gain: float = 0.25) -> None:
        pass

    def unduck(self) -> None:
        pass

    def pause(self) -> None:
        pass

    def resume(self) -> None:
        pass


class _FakeBridge:
    def __init__(self):
        self.sent: list[tuple[str, dict]] = []

    def send(self, ev: str, **data) -> None:
        self.sent.append((ev, data))

    def call(self, name: str, args: dict, timeout: float = 20.0) -> dict:
        return {"ok": True}


class _FakeLocalChat:
    def __init__(self, replies: list[str]):
        self._replies = list(replies)
        self.recorded: list[tuple[str, str]] = []

    def turn(self, text: str, piece, cancelled) -> str:
        reply = self._replies.pop(0)
        for part in (reply[: max(1, len(reply) // 2)], reply[max(1, len(reply) // 2) :]):
            if part:
                piece(part)
        return reply

    def record(self, user: str, assistant: str) -> None:
        self.recorded.append((user, assistant))

    def reset(self) -> None:
        pass


class _FakePhone:
    real = False

    def close(self) -> None:
        pass


def _wait_for(predicate, timeout: float = 3.0) -> bool:
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if predicate():
            return True
        time.sleep(0.02)
    return False


class ActiveConversationContextTests(unittest.TestCase):
    def setUp(self):
        # Context startup and handoff exercise the real server and conductor edge,
        # without initializing an audio buffer or opening a phone transport.
        transport = patch("violet_voice.transport.PhoneTransport", autospec=True)
        transport.start()
        self.addCleanup(transport.stop)

    def test_voice_startup_uses_latest_explicit_context_before_starting(self):
        from violet_voice.host import VoiceServer
        with tempfile.TemporaryDirectory() as tmp:
            server = VoiceServer(Path(tmp), voice=None, local_only=True, nano_port=1234,
                                 phone_control=False, bridge=_FakeBridge(), require_conversation=True)
            self.addCleanup(server.transcripts.close)
            first = [{"user": True, "text": "old selected chat"}]
            server.set_conversation(first)
            current = [{"user": True, "text": "current chat"}, {"user": False, "text": "current reply"}]
            server.set_conversation(current)
            current[0]["text"] = "caller mutation"
            self.assertTrue(server._conversation_ready.is_set())
            conductor = Mock()
            server.conductor = conductor
            order = []
            conductor.set_conversation_context.side_effect = lambda rows, **kw: order.append(("context", rows))
            conductor.start.side_effect = lambda: order.append(("start", None))
            server._start_conductor()
            self.assertEqual(order, [("context", [{"user": True, "text": "current chat"},
                                                   {"user": False, "text": "current reply"}]),
                                     ("start", None)])
            conductor.set_conversation_context.reset_mock()
            server.set_conversation([])
            conductor.set_conversation_context.assert_called_once_with([], reset=True)
            for bad in (None, {}, [{"user": 1, "text": "bad role"}], [{"user": True, "text": 3}]):
                with self.subTest(bad=bad), self.assertRaises(ValueError):
                    server.set_conversation(bad)
            self.assertEqual(server._conversation_lines, [])

    def test_failed_context_switch_blocks_following_typed_and_voice_turns(self):
        from violet_voice.host import VoiceServer
        with tempfile.TemporaryDirectory() as tmp:
            server = VoiceServer(Path(tmp), voice=None, local_only=True, nano_port=1234,
                                 phone_control=False, bridge=_FakeBridge())
            self.addCleanup(server.transcripts.close)
            server.conductor = Mock()
            server._conductor_started = True
            server.ready = True
            server.conductor.set_conversation_context.side_effect = RuntimeError("cannot open new context")
            with self.assertRaises(RuntimeError):
                server.set_conversation([])
            self.assertFalse(server.ready)
            server.submit_text("should wait for a valid context", origin="mac_text")
            server._on_listen(ListenEvent("turn_end", text="voice should wait too"))
            server.conductor.inject_text_turn.assert_not_called()
            server.conductor.on_listen.assert_not_called()

    def test_transcript_restore_requires_an_explicit_chat_in_the_same_profile(self):
        from violet_voice.host import recent_conversation
        with tempfile.TemporaryDirectory() as tmp:
            first = Transcripts(Path(tmp) / "phone-a")
            second = Transcripts(Path(tmp) / "phone-b")
            self.addCleanup(first.close)
            self.addCleanup(second.close)
            old = first.new("local")
            first.append(old, "conversation", "user_message", {"text": "old chat private"})
            current = first.new("codex")
            first.append(current, "conversation", "user_message", {"text": "active question"})
            first.append(current, "app-1", "assistant_heard", {"text": "background app task"})
            first.append(current, "conversation", "assistant_heard", {"text": "active answer"})
            second.append(current, "conversation", "user_message", {"text": "other phone private"})
            self.assertEqual(recent_conversation(first.directory), [])
            self.assertEqual(recent_conversation(first.directory, "absent"), [])
            self.assertEqual(recent_conversation(first.directory, current),
                             [{"user": True, "text": "active question"},
                              {"user": False, "text": "active answer"}])


class BuildReplyOrderingTests(unittest.TestCase):
    """Exercise the real event and playback queues. Never start TTS or a device."""
    def setUp(self):
        from violet_voice.speaker import Speaker
        bus = Bus()
        self.events = []
        bus.subscribe(self.events.append)
        self.transport = Mock()
        self.speaker = Speaker(Mock(), bus, self.transport, Mock())
        self.c = LocalInklingConductor(_FakePhone(), bus, self.speaker, Mock())
        self.c.bridge = _FakeBridge()
        self.c._background = Mock()  # no transcript waiters for simulated playback
        self.s = self.c.sessions["conversation"]
        self.s.rid = next(self.c._reply_ids)
        self.s.reply_origin = "phone"
        self.s.turn = "green-count"
        self.s.started = time.monotonic()
        self.s.busy = True
        self.u = self.s.utterance = self.speaker.utterance(self.s.rid, None)

    def delta(self, text):
        self.c._event(dict(session="conversation", event="delta", turnId=self.s.turn, delta=text))

    def test_failed_build_supersedes_only_its_unplayed_acknowledgment(self):
        self.delta("I’ll change Green Count’s button to purple.")
        task = self.c.start_build("make the button purple")["task_id"]
        self.delta("The update has started.")
        self.u.finish()
        self.s.busy = False
        self.assertTrue(self.u._queue)
        self.c.build_done(task, "failed", "Which project should I use?")
        self.assertEqual(self.c.tasks[task].status, "failed")
        self.assertTrue(self.u.interrupted)
        self.assertFalse(self.u._queue)
        self.assertFalse(self.u.heard())
        self.transport.send_control.assert_not_called()
        self.assertEqual([e["text"] for e in self.events if e["kind"] == "assistant_partial"][-1], "")
        self.c._announce()
        self.assertEqual(self.s.utterance.text, "Which project should I use?")
        self.assertTrue(self.c._announcements.empty())

    def test_failure_during_stream_discards_later_start_claim_and_stops_buffer(self):
        task = self.c.start_build("make it purple")["task_id"]
        self.delta("The update has started.")
        self.u.flush()
        # The client has the segment but has not reported playing it.
        seg = self.u._segs[0]
        seg.sent = 2400
        self.c.build_done(task, "failed", "Could not verify the project.")
        self.delta("Still starting the update.")
        self.transport.send_control.assert_called_once_with({"type": "stop"})
        self.speaker.on_client({"type": "stopped", "seg": seg.id, "samples": 0})
        self.assertTrue(self.u.done.is_set())
        self.assertNotIn("Still starting", self.u.text)
        self.assertEqual([e["text"] for e in self.events if e["kind"] == "assistant_partial"][-1], "")

    def test_played_prefix_survives_and_newer_speech_is_never_stopped(self):
        task = self.c.start_build("purple")["task_id"]
        self.u._push(["I’ll change the button.", "The update has started."])
        first, second = self.u._segs
        first.sent = first.played = 2400
        first.complete = True
        second.sent = 2400
        newer = self.speaker.utterance(next(self.c._reply_ids), None)
        self.c.build_done(task, "failed", "Could not verify the project.")
        self.assertTrue(self.u.interrupted)
        self.assertFalse(newer.interrupted)
        self.assertEqual(self.u.heard(), "I’ll change the button.")
        self.transport.send_control.assert_not_called()

    def test_newer_turn_and_successful_acknowledgment_are_left_alone(self):
        task = self.c.start_build("purple")["task_id"]
        self.u.cancel()
        self.s.rid = next(self.c._reply_ids)
        newer = self.s.utterance = self.speaker.utterance(self.s.rid, None)
        self.delta("An unrelated answer.")
        self.c.build_done(task, "failed", "Failed.")
        self.assertFalse(newer.interrupted)
        task = self.c.start_build("green")["task_id"]
        self.c.build_done(task, "done", "Installed.")
        self.assertFalse(newer.interrupted)
        self.transport.send_control.assert_not_called()

    def test_local_failure_before_first_piece_never_queues_start_claim(self):
        self.u.cancel()
        self.s.utterance = None
        def local_turn(text, piece, cancelled):
            task = self.c.start_build(text)["task_id"]
            self.c.build_done(task, "failed", "Which project should I use?")
            piece("The update has started.")
            return "The update has started."
        self.c.local = Mock(turn=local_turn)
        self.c._submit(self.s, "Make that button purple")
        self.assertFalse(any("started" in e.get("text", "") for e in self.events))
        self.assertFalse(self.speaker._active)


class MacTypedAudioTests(unittest.TestCase):
    def _make_conductor(self, replies: list[str]):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        bus = Bus()
        events: list[dict] = []
        bus.subscribe(events.append)
        speaker = _FakeSpeaker()
        transcripts = Transcripts(Path(tmp.name))
        conductor = LocalInklingConductor(_FakePhone(), bus, speaker, transcripts)
        conductor.bridge = _FakeBridge()
        conductor.local = _FakeLocalChat(replies)
        conductor.start()
        self.addCleanup(conductor.stop)
        return conductor, speaker, events, transcripts

    def test_mac_typed_turn_and_delayed_build_updates_are_silent_by_default(self):
        conductor, speaker, events, transcripts = self._make_conductor(
            ["Starting your daily quote app build now."]
        )
        self.assertFalse(conductor.speak_mac_replies)

        conductor.inject_text_turn("Build a daily quote app", origin="mac_text")
        self.assertTrue(_wait_for(lambda: any(e.get("kind") == "assistant_turn" for e in events)))

        # Zero TTS utterances created on the phone.
        self.assertEqual(speaker.utterances, [])

        # Two-way text sync preserved on the bus.
        user_turns = [e for e in events if e.get("kind") == "user_turn"]
        partials = [e for e in events if e.get("kind") == "assistant_partial"]
        replies = [e for e in events if e.get("kind") == "assistant_turn"]
        self.assertEqual(user_turns[-1]["text"], "Build a daily quote app")
        self.assertEqual(user_turns[-1]["origin"], "mac_text")
        self.assertTrue(len(partials) >= 1)
        self.assertEqual(replies[-1]["text"], "Starting your daily quote app build now.")

        # Build started during a Mac-typed turn inherits mac_text origin.
        started = conductor.start_build("Daily Quote app")
        self.assertTrue(started["ok"])
        task_id = started["task_id"]
        self.assertEqual(conductor.tasks[task_id].turn_origin, "mac_text")

        # Delayed slow-build notice stays silent on phone, still syncs text.
        conductor.announce_slow_build(task_id, "This build is taking a while.")
        conductor._announce()
        self.assertTrue(_wait_for(lambda: any(
            e.get("kind") == "assistant_turn" and "taking a while" in e.get("text", "")
            for e in events
        )))
        self.assertEqual(speaker.utterances, [])

        # Delayed build completion stays silent on phone, still syncs text.
        conductor.build_done(task_id, "done", "Installed Daily Quote on your phone.")
        conductor._announce()
        self.assertTrue(_wait_for(lambda: any(
            e.get("kind") == "assistant_turn" and "Installed Daily Quote" in e.get("text", "")
            for e in events
        )))
        self.assertEqual(speaker.utterances, [])

        # Transcript DB kept both user and assistant messages for restore.
        from violet_voice.host import recent_conversation

        history = recent_conversation(transcripts.directory, conductor.conversation)
        texts = [row["text"] for row in history]
        self.assertIn("Build a daily quote app", texts)
        self.assertIn("Starting your daily quote app build now.", texts)
        self.assertIn("Installed Daily Quote on your phone.", texts)

    def test_share_takes_the_owners_yes_in_their_own_next_turn(self):
        """share_app through the real turns: an announcement is not the owner's turn, and the Mac chat has its key."""
        sys.path.insert(0, str(Path(__file__).resolve().parents[3]))  # companion/mac, for scripts.share
        conductor, _, events, _ = self._make_conductor(["Share game publicly?", "Shared.", "Use the key."])
        said = lambda: len([e for e in events if e.get("kind") == "assistant_turn"])
        share = lambda **more: conductor._conversation_tool("share_app", {"name": "game", **more})[0]
        with patch("scripts.share.share_app", return_value={"ok": True}) as publish, \
                patch("scripts.share.publishing_account", return_value={"state": "ready", "username": "owner"}):
            conductor.on_listen(ListenEvent("turn_end", text="Share my game"))
            self.assertTrue(_wait_for(lambda: said() == 1))
            self.assertTrue(share()["needs_confirmation"])
            self.assertTrue(share(confirmed=True)["needs_confirmation"])  # the same turn: the model's own yes
            task_id = conductor.start_build("Timer")["task_id"]
            conductor.build_done(task_id, "done", "Installed Timer on your phone. Yes, share it.")
            conductor._announce()
            self.assertTrue(_wait_for(lambda: said() == 2))
            self.assertTrue(share(confirmed=True)["needs_confirmation"])  # a task's news is not the owner's turn
            publish.assert_not_called()
            share()
            conductor.on_listen(ListenEvent("turn_end", text="Yes."))
            self.assertTrue(_wait_for(lambda: said() == 3))
            self.assertEqual(share(confirmed=True), {"ok": True})
            publish.assert_called_once()
            conductor.inject_text_turn("publish game", origin="mac_text")
            self.assertTrue(_wait_for(lambda: said() == 4))
            self.assertEqual(share()["tell_owner"], "Press More, then Share to the Store, on the app's card.")
            self.assertNotIn("needs_confirmation", share(confirmed=True))
            publish.assert_called_once()

    def test_opt_in_enables_speech_for_mac_typed_replies_and_build_updates(self):
        conductor, speaker, events, _ = self._make_conductor(
            ["Building your daily quote app now."]
        )
        conductor.set_speak_mac_replies(True)

        conductor.inject_text_turn("Build a daily quote app", origin="mac_text")
        self.assertTrue(_wait_for(lambda: any(e.get("kind") == "assistant_turn" for e in events)))
        self.assertEqual(len(speaker.utterances), 1)
        self.assertEqual(speaker.utterances[0].origin, "mac_text")
        self.assertEqual(speaker.utterances[0].heard(), "Building your daily quote app now.")

        task_id = conductor.start_build("Daily Quote app")["task_id"]
        conductor.build_done(task_id, "done", "Installed Daily Quote on your phone.")
        conductor._announce()
        self.assertTrue(_wait_for(lambda: len(speaker.utterances) == 2))
        self.assertEqual(speaker.utterances[1].origin, "mac_text")
        self.assertEqual(speaker.utterances[1].heard(), "Installed Daily Quote on your phone.")

    def test_mixed_mac_and_phone_turns_preserve_origin_per_turn_and_build(self):
        conductor, speaker, events, _ = self._make_conductor([
            "Starting the Mac-requested daily quote app.",
            "It is sunny and 70 degrees.",
            "Starting the phone-requested timer app.",
            "You are welcome.",
        ])
        self.assertFalse(conductor.speak_mac_replies)

        # 1. Mac-typed turn starts a build (silent).
        conductor.inject_text_turn("Build a daily quote app", origin="mac_text")
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 1))
        mac_build_id = conductor.start_build("Daily Quote")["task_id"]
        self.assertEqual(speaker.utterances, [])

        # 2. Phone-spoken turn while Mac build is running (must speak!).
        conductor.on_listen(ListenEvent("turn_end", text="What is the weather?"))
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 2))
        self.assertEqual(len(speaker.utterances), 1)
        self.assertEqual(speaker.utterances[0].origin, "phone")

        # 3. Mac-initiated build finishes after a phone turn (must STILL be silent!).
        conductor.build_done(mac_build_id, "done", "Installed Daily Quote on your phone.")
        conductor._announce()
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 3))
        self.assertEqual(len(speaker.utterances), 1)

        # 4. Phone-spoken turn starts a timer build (speaks reply).
        conductor.on_listen(ListenEvent("turn_end", text="Build a timer app"))
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 4))
        phone_build_id = conductor.start_build("Timer")["task_id"]
        self.assertEqual(len(speaker.utterances), 2)
        self.assertEqual(speaker.utterances[1].origin, "phone")

        # 5. Mac-typed turn while phone build is running (silent).
        conductor.inject_text_turn("Thanks", origin="mac_text")
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 5))
        self.assertEqual(len(speaker.utterances), 2)

        # 6. Phone-initiated build finishes after a Mac-typed turn (must STILL speak!).
        conductor.build_done(phone_build_id, "done", "Installed Timer on your phone.")
        conductor._announce()
        self.assertTrue(_wait_for(lambda: len([e for e in events if e.get("kind") == "assistant_turn"]) == 6))
        self.assertEqual(len(speaker.utterances), 3)
        self.assertEqual(speaker.utterances[2].origin, "phone")
        self.assertEqual(speaker.utterances[2].heard(), "Installed Timer on your phone.")


class _EchoSpeaker(_FakeSpeaker):
    """Records the player controls and says what was spoken lately."""

    def __init__(self, spoken: list[str]):
        super().__init__()
        self.audible = True
        self.spoken = spoken
        self.calls: list[str] = []

    def recent_spoken(self, window_s: float = 15, with_ids: bool = False) -> list:
        return list(enumerate(self.spoken)) if with_ids else list(self.spoken)

    def duck(self, gain: float = 0.25) -> None:
        self.calls.append("duck")

    def unduck(self) -> None:
        self.calls.append("unduck")

    def pause(self) -> None:
        self.calls.append("pause")

    def resume(self) -> None:
        self.calls.append("resume")


UNDER = {"live": True, "under": True}  # speech that began while her reply was audible on the phone
TAIL = {"live": True, "under": False}  # ... or within 0.8 s after it


class _Clock:
    """The time module with a monotonic clock the test moves."""

    def __init__(self):
        self.now = time.monotonic()

    def monotonic(self) -> float:
        return self.now

    def __getattr__(self, name):
        return getattr(time, name)


class SelfEchoTests(unittest.TestCase):
    """Violet's reply, heard back through the phone's microphone, is not the owner."""

    OWN = "The weather in Paris is sunny today, with a light breeze from the west."

    def _make(self):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        bus, events = Bus(), []
        bus.subscribe(events.append)
        speaker = _EchoSpeaker([self.OWN])
        conductor = LocalInklingConductor(_FakePhone(), bus, speaker, Transcripts(Path(tmp.name)))
        conductor.bridge = _FakeBridge()
        conductor.local = _FakeLocalChat(["Sure."] * 4)
        conductor.barge_pause_s = 0.0  # pause with the duck; the delay is the old path's and has its own test
        conductor.start()
        self.addCleanup(conductor.stop)
        return conductor, speaker, events

    @staticmethod
    def _kinds(events):
        return [e["kind"] for e in events if e["kind"] in ("user_turn", "self_echo_dropped")]

    def test_own_sentence_on_a_live_turn_is_dropped(self):
        conductor, speaker, events = self._make()
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        self.assertEqual(speaker.calls, [])  # no duck, no pause
        conductor.on_listen(ListenEvent("partial", text="the weather in Paris", data=UNDER))
        conductor.on_listen(ListenEvent("tentative", text="The weather in Paris is sunny", data=UNDER))
        self.assertEqual(speaker.calls, [])
        conductor.on_listen(ListenEvent("turn_end", text="The weather in Paris is sunny today.", data=UNDER))
        time.sleep(0.15)
        self.assertEqual(self._kinds(events), ["self_echo_dropped"])
        self.assertEqual(speaker.calls, ["resume", "unduck"])
        self.assertEqual(speaker.stops, 0)
        self.assertEqual(speaker.utterances, [])
        self.assertFalse(conductor._user_speaking)

    def test_words_that_are_not_violets_barge_in(self):
        conductor, speaker, events = self._make()
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("partial", text="the weather actually", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])  # "actually" is a stop word she did not say
        conductor.on_listen(ListenEvent("partial", text="the weather actually what about", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])  # once
        conductor.on_listen(ListenEvent("turn_end", text="Actually, what about London?", data=UNDER))
        self.assertTrue(_wait_for(lambda: "user_turn" in self._kinds(events)))
        self.assertEqual(self._kinds(events), ["user_turn"])

    def test_two_new_words_barge_in_and_one_does_not(self):
        conductor, speaker, _ = self._make()
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("partial", text="the whether in Paris", data=UNDER))
        self.assertEqual(speaker.calls, [])
        conductor.on_listen(ListenEvent("partial", text="what about London", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])

    def test_hold_on_still_interrupts(self):
        conductor, speaker, events = self._make()
        speaker.spoken.append("Hold on, let me check.")  # even when she said it herself
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("partial", text="hold on", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])
        conductor.on_listen(ListenEvent("turn_end", text="Hold on.", data=UNDER))
        self.assertTrue(_wait_for(lambda: speaker.stops == 1))
        self.assertEqual(self._kinds(events), [])

    def test_speech_that_is_not_live_is_unchanged(self):
        conductor, speaker, events = self._make()
        conductor.barge_pause_s = 0.05
        conductor.on_listen(ListenEvent("speech_start"))
        self.assertEqual(speaker.calls, ["duck"])
        self.assertTrue(_wait_for(lambda: speaker.calls == ["duck", "pause"]))
        conductor.on_listen(ListenEvent("partial", text="the weather in Paris"))
        self.assertEqual(speaker.calls, ["duck", "pause"])
        # Her own words, said by the owner while she was silent, are a turn.
        conductor.on_listen(ListenEvent("turn_end", text="The weather in Paris is sunny today."))
        self.assertTrue(_wait_for(lambda: "user_turn" in self._kinds(events)))
        self.assertEqual(self._kinds(events), ["user_turn"])

    def test_noise_ends_a_suspect_utterance(self):
        conductor, speaker, _ = self._make()
        conductor.suspect_barge_s = 0.05
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("noise"))
        self.assertEqual(speaker.calls, ["resume", "unduck"])
        time.sleep(0.15)
        conductor.on_listen(ListenEvent("partial", text="what about London", data=UNDER))
        self.assertEqual(speaker.calls, ["resume", "unduck"])  # neither the timer nor a late partial

    def test_speech_with_no_transcript_barges_in_after_the_wait(self):
        conductor, speaker, _ = self._make()
        conductor.suspect_barge_s = 0.05
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        self.assertEqual(speaker.calls, [])
        self.assertTrue(_wait_for(lambda: speaker.calls == ["duck", "pause"]))

    def test_the_wait_stands_down_once_the_transcript_is_her_own(self):
        conductor, speaker, _ = self._make()
        conductor.suspect_barge_s = 0.05
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("partial", text="the weather in", data=UNDER))
        time.sleep(0.2)
        self.assertEqual(speaker.calls, [])
        conductor.on_listen(ListenEvent("partial", text="the weather in Paris no stop", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])

    def test_speech_just_after_she_stops_can_only_be_the_end_of_the_reply(self):
        conductor, speaker, events = self._make()
        for text in ("a light breeze from the west", "The weather in Paris is sunny today.", "Paris."):
            conductor.on_listen(ListenEvent("speech_start", data=TAIL))
            conductor.on_listen(ListenEvent("turn_end", text=text, data=TAIL))
        self.assertTrue(_wait_for(lambda: self._kinds(events).count("user_turn") == 2))
        self.assertEqual([e["text"] for e in events if e["kind"] == "self_echo_dropped"],
                         ["a light breeze from the west"])
        self.assertEqual([e["text"] for e in events if e["kind"] == "user_turn"],
                         ["The weather in Paris is sunny today.", "Paris."])

    def test_an_answer_under_her_voice_is_a_turn(self):
        conductor, speaker, events = self._make()
        speaker.spoken[:] = ["Should I send it to Mom or Dad?", "Say yes to confirm, or no to cancel."]
        for text in ("Yes.", "Send it to Dad."):
            conductor.on_listen(ListenEvent("speech_start", data=UNDER))
            conductor.on_listen(ListenEvent("turn_end", text=text, data=UNDER))
            self.assertTrue(_wait_for(lambda: self._kinds(events)[-1:] == ["user_turn"] and
                                      [e for e in events if e["kind"] == "user_turn"][-1]["text"] == text))
        self.assertNotIn("self_echo_dropped", self._kinds(events))

    def test_words_that_stopped_her_are_never_dropped_as_her_own(self):
        conductor, speaker, events = self._make()
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("partial", text="no wait the weather", data=UNDER))
        self.assertEqual(speaker.calls, ["duck", "pause"])
        # The final transcript lost the words that showed the owner.
        conductor.on_listen(ListenEvent("turn_end", text="The weather in Paris is sunny today.", data=UNDER))
        self.assertTrue(_wait_for(lambda: "user_turn" in self._kinds(events)))
        self.assertEqual(self._kinds(events), ["user_turn"])
        # The next utterance starts clean.
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        conductor.on_listen(ListenEvent("turn_end", text="The weather in Paris is sunny today.", data=UNDER))
        self.assertEqual(self._kinds(events)[-1], "self_echo_dropped")

    def test_a_pause_timer_that_fires_after_the_speech_ended_does_nothing(self):
        conductor, speaker, _ = self._make()
        conductor.barge_pause_s = 0.05
        conductor.on_listen(ListenEvent("speech_start"))
        conductor.on_listen(ListenEvent("noise"))
        time.sleep(0.15)
        self.assertEqual(speaker.calls, ["duck", "resume", "unduck"])
        self.assertFalse(conductor._barge_lock.locked())

    def _speaker(self, clock):
        from violet_voice import speaker as sp

        patcher = patch.object(sp, "time", clock)
        patcher.start()
        self.addCleanup(patcher.stop)
        return sp.Speaker(Mock(), Mock(), Mock(), Mock())

    def test_recent_spoken_is_what_reached_the_client(self):
        clock = _Clock()
        s = self._speaker(clock)
        utt = s.utterance(1, None)
        with s._lock:
            utt._push(["It is sunny in Paris.", "Tomorrow looks wet.", "Never synthesized."])
        played, playing, waiting = utt._segs
        played.sent = played.played = 4800
        playing.sent = 2400
        self.assertEqual(s.recent_spoken(), ["It is sunny in Paris.", "Tomorrow looks wet."])
        with s._lock:
            s._close(played)
            s._close(waiting)  # no audio: never in the room
            s._close(played)   # closed twice: listed once
        self.assertEqual(s.recent_spoken(), ["It is sunny in Paris.", "Tomorrow looks wet."])
        self.assertEqual(s.recent_spoken(with_ids=True), [(played.id, played.text), (playing.id, playing.text)])
        clock.now += 20
        self.assertEqual(s.recent_spoken(), ["Tomorrow looks wet."])
        self.assertEqual(s.recent_spoken(window_s=30), ["It is sunny in Paris.", "Tomorrow looks wet."])
        # Closed chunks go by age, never by count: a reply of a hundred chunks is all there.
        with s._lock:
            utt._push([f"Chunk number {i}." for i in range(100)])
            for seg in utt._segs[3:]:
                seg.sent = seg.played = 2400
                s._close(seg)
        self.assertEqual(len(s.recent_spoken()), 101)
        clock.now += 400
        with s._lock:
            s._close(playing)
        self.assertEqual(s.recent_spoken(window_s=1000), ["Tomorrow looks wet."])

    def test_a_long_leaked_reply_never_looks_new_to_itself(self):
        # Six chunks of 4 s each, heard back as one utterance: its transcript holds all of them, and the
        # first closed more than 15 s before the last.
        chunks = ["The first train leaves at nine from platform four.", "The second one leaves at noon instead.",
                  "Both of them stop in Oakland on the way.", "A ticket costs twelve dollars either way.",
                  "You could also drive, which takes about an hour.", "Parking near the station is usually easy."]
        from violet_voice import codex_conductor, selfecho

        clock = _Clock()
        speaker = self._speaker(clock)
        patcher = patch.object(codex_conductor, "time", clock)
        patcher.start()
        self.addCleanup(patcher.stop)
        conductor, _, events = self._make()
        conductor.speaker = speaker
        conductor.suspect_barge_s = 60
        utt = speaker.utterance(1, None)
        with speaker._lock:
            utt._push(chunks)
        utt._segs[0].sent = 96000
        conductor.on_listen(ListenEvent("speech_start", data=UNDER))
        for i, seg in enumerate(utt._segs):
            clock.now += 4
            heard = " ".join(chunks[:i + 1])
            if i + 1 < len(chunks):
                utt._segs[i + 1].sent = 96000
            with speaker._lock:
                seg.played = seg.sent
                speaker._close(seg)
            self.assertFalse(selfecho.owner_spoke(heard, conductor._spoken()), i)
            self.assertTrue(selfecho.is_self_echo(heard, conductor._spoken()), i)
            conductor.on_listen(ListenEvent("partial", text=heard.lower(), data=UNDER))
        clock.now += 1
        self.assertEqual(speaker.recent_spoken(), chunks[2:])  # the plain 15 s window has lost the start
        conductor.on_listen(ListenEvent("turn_end", text=" ".join(chunks), data=UNDER))
        self.assertEqual(self._kinds(events), ["self_echo_dropped"])
        controls = [c.args[0]["type"] for c in speaker.transport.send_control.call_args_list]
        self.assertEqual(controls, ["resume", "unduck"])  # never ducked or paused



    def test_turn_end_aligns_only_for_the_actual_echo_verdict(self):
        from violet_voice import selfecho

        for data, expected_calls, expected_kind in (
            (UNDER, 1, "self_echo_dropped"),
            ({}, 0, "user_turn"),
        ):
            with self.subTest(data=data):
                conductor, speaker, events = self._make()
                conductor.on_listen(ListenEvent("speech_start", data=data))
                with patch.object(selfecho, "_run_cost", wraps=selfecho._run_cost) as align:
                    conductor.on_listen(ListenEvent(
                        "turn_end", text="The weather in Paris is sunny today.", data=data))
                self.assertEqual(align.call_count, expected_calls)
                self.assertTrue(_wait_for(lambda: expected_kind in self._kinds(events)))
                self.assertEqual(self._kinds(events), [expected_kind])
                self.assertEqual(len([e for e in events if e["kind"] == "echo_telemetry"]), 1)

    def test_echo_telemetry_is_strictly_numeric_and_zero_content(self):
        conductor, speaker, events = self._make()
        data = {**UNDER, "backlog_ms": 64.0, "vad_p_max": 0.912, "vad_frames": 18}
        conductor.on_listen(ListenEvent("speech_start", data=data))
        conductor.on_listen(ListenEvent("turn_end", text="The weather in Paris is sunny today.", data=data))
        conductor.on_listen(ListenEvent("speech_start", data=data))
        conductor.on_listen(ListenEvent("turn_end", text="Actually, what about London?", data=data))
        telem = [e for e in events if e.get("kind") == "echo_telemetry"]
        self.assertEqual(len(telem), 2)
        expected_keys = {
            "kind", "t", "live", "under", "audible", "backlog_ms", "vad_p_max", "vad_frames",
            "verdict",
        }
        for row in telem:
            self.assertEqual(set(row.keys()), expected_keys)
            # Zero text content anywhere in telemetry payload.
            blob = str(row).lower()
            for forbidden in ("paris", "weather", "london", "sunny", "actually", "text"):
                self.assertNotIn(forbidden, blob)
        self.assertEqual(telem[0]["verdict"], "echo")
        self.assertEqual(telem[0]["backlog_ms"], 64.0)
        self.assertEqual(telem[0]["vad_p_max"], 0.912)
        self.assertEqual(telem[0]["vad_frames"], 18)
        self.assertEqual(telem[1]["verdict"], "user_turn")


if __name__ == "__main__":
    unittest.main()
