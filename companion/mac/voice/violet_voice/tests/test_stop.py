"""Stop, touched on the phone: at once, all of the answer, and never the one after it."""
from __future__ import annotations

import json
import queue
import sys
import threading
import time
import types
import unittest
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parent))

import test_chat_model as chat
from test_chat_model import ASTRA, SOL, ConductorCase
from test_mac_typed_audio import _FakeSpeaker, _wait_for

from violet_voice import frames
from violet_voice.codex_conductor import TaskAnnouncement
from violet_voice.host import intake
from violet_voice.phone import VioletPhone, Workspace

QUICK = 0.1  # what the owner feels as "at once"


class StopTests(ConductorCase):
    def talking(self, text="what is the weather", **kw):
        self.speaker = _FakeSpeaker()
        self.stopped_at = []
        real = self.speaker.stop
        self.speaker.stop = lambda: (self.stopped_at.append(time.monotonic()), real())[1]
        self.conductor(speaker=self.speaker, **kw)
        self.codex.hold.add("conversation")
        self.c.inject_text_turn(text, origin="phone", route=SOL)
        self.assertTrue(_wait_for(lambda: self.c.sessions["conversation"].turn))
        self.stopped_at.clear()  # (a new question silences the answer before it, too)
        return self.c.sessions["conversation"]

    def stop(self, told=1):
        t = time.monotonic()
        self.c.stop_answer(told)
        return time.monotonic() - t

    def after_the_stop(self):
        i = next(i for i, e in enumerate(self.events) if e["kind"] == "stopped")
        return self.events[i + 1:]

    def test_nothing_of_the_answer_is_told_after_it(self):
        self.talking()
        self.codex.event("conversation", "delta", turnId="turn-1", delta="It rains")
        self.assertTrue(_wait_for(lambda: self.kinds("assistant_partial")))
        self.assertLess(self.stop(7), QUICK)
        self.assertEqual(self.kinds("stopped")[0]["stop"], 7)
        self.assertTrue(self.stopped_at, "she is silent")
        for more in (" all day", " and tomorrow"):
            self.codex.event("conversation", "delta", turnId="turn-1", delta=more)
        self.codex.event("conversation", "done", turn={"id": "turn-1", "status": "completed", "error": None})
        self.assertTrue(_wait_for(lambda: self.codex.ops("interrupt")), "the model is told to end")
        self.assertTrue(_wait_for(lambda: self.kinds("assistant_turn")))
        time.sleep(0.1)
        told = self.after_the_stop()
        self.assertEqual([e for e in told if e["kind"] in ("assistant_partial", "assistant_say")
                          or e["kind"] == "status" and e["state"] != "listening"], [])
        (end,) = self.kinds("assistant_turn")
        self.assertTrue(end["interrupted"])

    def test_it_waits_for_nothing_the_answer_holds(self):
        # an answer is begun, or thought under, with this lock held for seconds
        s = self.talking()
        held, let_go = threading.Event(), threading.Event()

        def holds():
            with s.submit_lock:
                held.set()
                let_go.wait(5)

        threading.Thread(target=holds, daemon=True).start()
        self.assertTrue(held.wait(2))
        self.assertLess(self.stop(), QUICK)
        self.assertTrue(self.stopped_at and s.cancelled.is_set() and self.kinds("stopped"))
        let_go.set()
        self.assertTrue(_wait_for(lambda: self.codex.ops("interrupt")))

    def test_a_stop_that_waited_does_not_end_the_next_answer(self):
        s = self.talking()
        held, let_go = threading.Event(), threading.Event()

        def holds():
            with s.submit_lock:
                held.set()
                let_go.wait(5)

        threading.Thread(target=holds, daemon=True).start()
        self.assertTrue(held.wait(2))
        self.stop()
        # the owner asks something else while the end of the old one still waits
        self.c.inject_text_turn("then dim the light", origin="phone", route=ASTRA)
        let_go.set()
        self.assertTrue(_wait_for(lambda: self.codex.routes() == [SOL, ASTRA]))
        time.sleep(0.2)
        self.assertEqual(self.codex.running.get("conversation"), "turn-2", "the new one goes on")
        self.assertFalse(s.cancelled.is_set())
        self.codex.event("conversation", "delta", turnId="turn-2", delta="It is dimmer")
        self.assertTrue(_wait_for(lambda: any(e["text"] == "It is dimmer" for e in self.kinds("assistant_partial"))))

    def test_what_was_asked_before_it_does_not_begin(self):
        s = self.talking()
        with s.submit_lock:  # two more wait for their turn
            self.c.inject_text_turn("one", origin="phone_text", route=SOL)
            self.c.inject_text_turn("two", origin="phone_text", route=SOL)
            time.sleep(0.05)
            self.stop()
        self.assertTrue(_wait_for(lambda: len([e for e in self.kinds("assistant_turn") if e["id"] is None]) == 2))
        self.assertEqual([e["text"] for e in self.kinds("user_turn")], ["what is the weather"])
        self.assertEqual(len(self.codex.ops("submit")), 1)
        # what is asked after it does
        self.codex.hold.clear()
        self.say("three", SOL)
        self.assertEqual(self.kinds("user_turn")[-1]["text"], "three")

    def test_a_stop_between_the_end_of_the_old_and_the_begin_of_the_new_one_counts(self):
        s = self.talking()
        real = self.c._interrupt_reply

        def slow(reason, *a, **kw):
            real(reason, *a, **kw)
            if reason == "new user turn":
                self.stop()  # just now
        self.c._interrupt_reply = slow
        self.c.inject_text_turn("and tomorrow", origin="phone", route=SOL)
        self.assertTrue(_wait_for(lambda: any(e["id"] is None for e in self.kinds("assistant_turn"))))
        self.assertTrue(s.cancelled.is_set())
        self.assertEqual(len(self.codex.ops("submit")), 1, "it never begins")

    def test_what_she_does_on_the_phone_ends_and_her_own_time_is_hers(self):
        self.talking()
        self.codex.hold |= {"app-1", "app-2"}
        self.call("phone_task", SOL, app="Maps", goal="find lunch")
        self.assertTrue(_wait_for(lambda: "app-1" in self.c.sessions and self.c.sessions["app-1"].turn))
        task = self.c.sessions["app-1"]
        self.stop()
        self.assertTrue(_wait_for(task.cancelled.is_set, 0.5))
        self.assertTrue(_wait_for(lambda: task.task.status == "cancelled"))
        time.sleep(0.15)
        self.assertEqual([e["text"] for e in self.kinds("assistant_turn") if e["id"] not in (1, None)], [], "nor does she tell of it")
        # (an app she uses in her own time)
        own = types.SimpleNamespace(task=types.SimpleNamespace(id=99, status="running"), origin="autonomous")
        self.c.sessions["app-99"], cancelled = own, []
        self.c.cancel = cancelled.append
        self.c._stop_work(self.c.sessions["conversation"], -1)
        del self.c.sessions["app-99"]
        self.assertEqual(cancelled, [])

    def test_what_finished_meanwhile_is_not_said_after_it_but_known(self):
        s = self.talking()
        self.c._announcements.put(TaskAnnouncement(self.c.conversation, 5, "The table is booked.", None, None))
        self.stop()
        self.assertTrue(_wait_for(lambda: not s.busy))
        time.sleep(0.2)
        self.assertFalse(any("booked" in str(e.get("text")) for e in self.events), "nobody hears of it now")
        self.codex.hold.clear()
        self.say("thanks", SOL, origin="phone_text")
        self.assertIn("The table is booked.", self.codex.ops("submit")[-1][1]["text"])

    def test_to_be_quiet_ends_only_the_voice(self):
        s = self.talking()
        self.c.hush()
        self.assertEqual(len(self.stopped_at), 1)
        self.assertFalse(s.cancelled.is_set())
        self.codex.event("conversation", "delta", turnId="turn-1", delta="It rains")
        self.assertTrue(_wait_for(lambda: self.kinds("assistant_partial")), "its words go on")
        self.assertEqual(self.codex.ops("interrupt"), [])


class StopCommandTests(unittest.TestCase):
    setUp, server = chat.HostCommandTests.setUp, chat.HostCommandTests.server
    frame = staticmethod(chat.HostCommandTests.frame)

    def test_it_does_not_wait_in_line(self):
        server, pending = self.server(), queue.Queue()
        server.conductor, server.ready = Mock(stops=3), True
        with server._conversation_lock:  # a chat switch is under way
            source = [self.frame(cmd="text", text="one"), self.frame(cmd="interrupt", stop=4), self.frame(cmd="hush")]
            reader = threading.Thread(target=intake, args=(server, source, pending), daemon=True)
            reader.start()
            reader.join(3)
            self.assertFalse(reader.is_alive(), "the stop waited for the chat switch")
        server.conductor.stop_answer.assert_called_once_with(4)
        server.conductor.hush.assert_called_once_with()
        ((_, _, c),) = list(iter(pending.get, None))
        self.assertEqual((c["text"], c["stops"]), ("one", 3), "the text knows that it was there before")
        server.submit_text("one", origin="phone_text", route=SOL, stops=3)
        server.conductor.inject_text_turn.assert_called_once_with("one", origin="phone_text", route=SOL, stops=3)

    def test_the_mac_hears_of_it_while_nobody_answers_yet(self):
        server, heard = self.server(), []
        server.bus.subscribe(heard.append)
        intake(server, [self.frame(cmd="interrupt", stop=1)], queue.Queue())
        self.assertEqual([(m["kind"], m["stop"]) for m in heard if m["kind"] == "stopped"], [("stopped", 1)])


class Phone(VioletPhone):
    connected = True


class WhoseActionTests(unittest.TestCase):
    def test_her_own_time_is_told_apart(self):
        told = []
        phone = Phone.__new__(Phone)
        phone._call = lambda name, args: (told.append(args), {"status": "ok"})[1]
        ws = Workspace(phone)
        ws.screenshot()
        ws.by_itself = lambda: True
        ws.command("screen_gesture", points=[[1, 2]], what="  Send\n message ")
        phone.call("front")
        self.assertEqual(told, [{"action": "screenshot_display", "args": {}},
                                {"action": "gesture", "args": {"points": [[1, 2]], "what": "Send message"}, "by_itself": True},
                                {"action": "front", "args": {}, "by_itself": True}])


if __name__ == "__main__":
    unittest.main()
