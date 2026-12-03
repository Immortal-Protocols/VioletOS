"""Host tests for the Inkling voice lane: a scripted model stands in for the server (no model, no network).

    python3 companion/mac/violet_rose/test_local_inkling.py
"""
from __future__ import annotations

import copy
import itertools
import json
import os
import sys
import tempfile
import time
import types
import unittest
from dataclasses import dataclass, field
from pathlib import Path
from unittest.mock import Mock, patch
from urllib.error import HTTPError

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent / "roseos" / "prototypes" / "voice-phone-demo"))
sys.path.insert(0, str(HERE.parent))
from violet_rose import instructions, local_inkling  # noqa: E402
from violet_rose.local_inkling import (  # noqa: E402
    BUILD_STARTED_REPLY, BUSY_REPLY, FAILED_REPLY, LOST_REPLY, NUDGE_NOTE, TOOL_DONE_REPLY, TOOL_FAILED_REPLY,
    TRIM_NOTE, UNHEARD_NOTE, VIOLET_LOCAL_TOOLS, WARM_NOTE, LocalInklingChat, narrates_tool, sanitize_inkling_text)

NAMES = [t["function"]["name"] for t in VIOLET_LOCAL_TOOLS]
BUSY = HTTPError("http://127.0.0.1", 429, "busy", {}, None)


def say(text, finish="stop", reasoning="Just answer."):
    message = {"role": "assistant", "content": text}
    if reasoning:
        message["reasoning_content"] = reasoning
    return {"choices": [{"message": message, "finish_reason": finish}],
            "usage": {"prompt_tokens": 100, "completion_tokens": 9}, "nanoattention": {"reused_prefix_tokens": 90}}


def call(name, /, **args):
    body = say("", "tool_calls")
    body["choices"][0]["message"]["tool_calls"] = [
        {"id": "call_abc_0", "type": "function", "function": {"name": name, "arguments": json.dumps(args)}}]
    return body


class Lane:
    """The HTTP edge: answers each request with the next scripted reply and keeps what was sent."""

    def __init__(self, *replies):
        self.replies, self.requests = list(replies), []

    def __call__(self, port, payload, timeout=45.0):
        self.requests.append(copy.deepcopy(payload))
        self.timeouts = [*getattr(self, "timeouts", []), timeout]
        reply = self.replies.pop(0)
        if isinstance(reply, Exception):
            raise reply
        return reply


class Turns(unittest.TestCase):
    def chat(self, *replies, executor=None, status=None, system="SYSTEM", local_only=True):
        self.lane = Lane(*replies)
        patcher = patch.object(local_inkling, "_chat_completion", self.lane)
        patcher.start()
        self.addCleanup(patcher.stop)
        self.executor = executor or Mock(return_value={"ok": True})
        chat = LocalInklingChat(lambda: system, local_only=local_only, tool_executor=self.executor, status=status, log=Mock())
        chat.ready.set()
        return chat

    def turn(self, chat, text, cancelled=lambda: False):
        spoken = []
        return chat.turn(text, spoken.append, cancelled), spoken

    def test_the_model_chooses_and_no_words_route(self):
        # Words that used to force a build or a tool turn are only words: every turn is the same request shape.
        chat = self.chat(say("A tip calculator sounds handy."), say("Hi."))
        reply, spoken = self.turn(chat, "Can you build me a solitaire game?")
        self.turn(chat, "Hey there.")
        self.assertEqual(reply, "A tip calculator sounds handy.")
        self.executor.assert_not_called()
        for request in self.lane.requests:
            self.assertEqual(request["tools"], VIOLET_LOCAL_TOOLS)
            self.assertEqual(request["messages"][0], {"role": "system", "content": "SYSTEM"})
            self.assertEqual(request["temperature"], 0)
            self.assertNotIn("stream", request)

    def test_offered_tools(self):
        self.assertEqual(NAMES, ["find_apps", "build_app", "open_app", "list_apps", "remove_app", "share_app",
                                 "list_tasks", "update_task", "cancel_task"])
        from rose.codex_conductor import CONVERSATION_TOOLS
        theirs = {t["name"]: t["inputSchema"] for t in CONVERSATION_TOOLS}
        for tool in VIOLET_LOCAL_TOOLS:
            mine = tool["function"]
            if mine["name"] in theirs:  # the task tools are Rose's: same argument names and types
                self.assertEqual(mine["parameters"]["properties"], theirs[mine["name"]]["properties"])
                self.assertEqual(mine["parameters"]["required"], theirs[mine["name"]]["required"])

    def test_tool_call_runs_once_then_the_model_acknowledges(self):
        executor = Mock(return_value={"ok": True, "task_id": 7, "status": "building"})
        chat = self.chat(call("build_app", request="a solitaire game"),
                         say("On it. I'll tell you when Solitaire is on your phone."), executor=executor)
        reply, spoken = self.turn(chat, "can you make me a solitaire game")
        executor.assert_called_once_with("build_app", {"request": "a solitaire game"})
        self.assertEqual(reply, "On it. I'll tell you when Solitaire is on your phone.")
        self.assertEqual(spoken, ["On it. ", "I'll tell you when Solitaire is on your phone. "])  # by sentence
        self.assertNotIn("Task", reply)
        second = self.lane.requests[1]
        self.assertEqual(second["messages"][-1], {"role": "tool", "tool_call_id": "call_abc_0",
                                                  "content": json.dumps({"ok": True, "task_id": 7, "status": "building"})})
        self.assertLess(second["max_tokens"], self.lane.requests[0]["max_tokens"])  # the acknowledgement is short

    def test_every_request_extends_the_last_one_and_its_reply(self):
        # The server reuses its KV prefix only for such a request; its own messages go back untouched.
        replies = [say("Hello."), call("list_apps"), say("Clock and notes."), say("You're welcome.")]
        chat = self.chat(*copy.deepcopy(replies))
        for text in ("Hi", "What apps do I have?", "Thanks"):
            self.turn(chat, text)
        for before, reply, after in zip(self.lane.requests, replies, self.lane.requests[1:]):
            grown = before["messages"] + [reply["choices"][0]["message"]]
            self.assertEqual(after["messages"][:len(grown)], grown)
        self.assertIn("reasoning_content", self.lane.requests[-1]["messages"][2])
        self.assertEqual(chat.last["cached_tokens"], 90)

    def test_status_note_ends_the_newest_message_and_is_not_repeated(self):
        notes = iter(["", "[status note: running 5 seconds]", "[status note: finished]", "[status note: finished]"])
        chat = self.chat(say("a"), say("b"), say("c"), say("d"), status=lambda: next(notes))
        for text in ("one", "two", "three", "four"):
            self.turn(chat, text)
        users = [m["content"] for m in self.lane.requests[-1]["messages"] if m["role"] == "user"]
        self.assertEqual(users, ["one", "two\n\n[status note: running 5 seconds]", "three\n\n[status note: finished]", "four"])
        self.assertEqual({r["messages"][0]["content"] for r in self.lane.requests}, {"SYSTEM"})

    def test_narrated_tool_call_is_not_spoken_or_run_and_gets_one_retry(self):
        narrated = say('{"name": "remove_app", "arguments": {"name": "clock"}}')
        chat = self.chat(narrated, call("list_apps"), say("Clock and notes."))
        reply, spoken = self.turn(chat, "what apps do I have")
        self.assertEqual(reply, "Clock and notes.")
        self.assertEqual("".join(spoken).strip(), reply)
        self.executor.assert_called_once_with("list_apps", {})
        retry = self.lane.requests[1]["messages"]
        self.assertEqual(retry[-1], {"role": "user", "content": NUDGE_NOTE})
        self.assertNotIn("remove_app", json.dumps(retry))  # the narrated text is not kept either

    def test_twice_unusable_says_so_honestly(self):
        for bad in ('{"name": "build_app", "arguments": {"request": "x"}}', "I will call build_app now.", "",
                    "<|content_thinking|>The user wants an app"):
            chat = self.chat(say(bad), say(bad))
            reply, spoken = self.turn(chat, "make me an app")
            self.assertEqual(reply, FAILED_REPLY)
            self.assertEqual(spoken, [FAILED_REPLY + " "])
            self.executor.assert_not_called()
            self.assertEqual(chat.history, [{"role": "user", "content": "make me an app"},
                                            {"role": "assistant", "content": FAILED_REPLY}])

    def test_narration_is_recognised(self):
        for text in ('{"name": "list_apps"}', '[{"type": "function", "function": {"name": "x", "arguments": {}}}]',
                     "Calling list_tasks for you.", "I will call build_app now.", 'tool_call: open',
                     'build_app({"request": "x"})', "<tool_call>open_app"):
            self.assertTrue(narrates_tool(text, NAMES), text)
        for text in ("On it. I'll tell you when Solitaire is on your phone.", "You have clock [a classic] and notes.",
                     'Your list is ["milk", "eggs"].', 'He said "arguments" matter.', "It has a tool call feature.",
                     "Sure, the app is called list_apps."):
            self.assertFalse(narrates_tool(text, NAMES), text)

    def test_busy_lane_is_waited_for_briefly(self):
        chat = self.chat(BUSY, BUSY, say("Hello."))
        with patch.object(local_inkling.time, "sleep") as sleep:
            reply, _ = self.turn(chat, "Hi")
        self.assertEqual(reply, "Hello.")
        self.assertLessEqual(sum(c.args[0] for c in sleep.call_args_list), local_inkling.BUSY_WAIT_S)

    def test_busy_lane_gets_a_short_line_not_an_error(self):
        chat = self.chat(*[BUSY] * 100)
        slept = []
        clock = itertools.count(0, 0.05)
        with patch.object(local_inkling.time, "sleep", slept.append), \
                patch.object(local_inkling.time, "monotonic", lambda: next(clock) + sum(slept)):
            reply, spoken = self.turn(chat, "Hi")
        self.assertEqual(reply, BUSY_REPLY)  # a reply: the conductor reports 'error' only for None
        self.assertEqual(spoken, [BUSY_REPLY + " "])
        self.assertLessEqual(sum(slept), local_inkling.BUSY_WAIT_S)
        self.assertEqual(chat.history, [{"role": "user", "content": "Hi"}, {"role": "assistant", "content": BUSY_REPLY}])

    def test_a_slow_or_dead_lane_gets_a_spoken_line_soon(self):
        for failure in (TimeoutError("timed out"), ConnectionRefusedError("down"), HTTPError("http://127.0.0.1", 500, "x", {}, None)):
            chat = self.chat(failure)
            reply, spoken = self.turn(chat, "Hi")
            self.assertEqual((reply, "".join(spoken).strip()), (LOST_REPLY, LOST_REPLY))
            self.assertEqual(chat.history[-1], {"role": "assistant", "content": LOST_REPLY})
            self.assertLessEqual(self.lane.timeouts[0], 30)  # not the 45 s default: the owner is waiting in silence

    def test_with_codex_behind_it_a_failed_turn_is_handed_back(self):
        chat = self.chat(ConnectionRefusedError("down"), local_only=False)
        self.assertIsNone(self.turn(chat, "Hi")[0])
        self.assertEqual(chat.history, [])

    def test_a_lane_that_fails_after_a_tool_ran_says_what_ran(self):
        # The build has started: "still finishing my last thought" or an error event would both be false.
        cases = [("build_app", {"ok": True, "task_id": 1}, BUILD_STARTED_REPLY),
                 ("open_app", {"ok": True}, TOOL_DONE_REPLY),
                 ("open_app", {"ok": False, "reason": "no such app"}, TOOL_FAILED_REPLY),
                 ("list_apps", {"ok": True, "apps": ["clock"]}, LOST_REPLY)]
        for failure in (BUSY, TimeoutError("timed out")):
            for name, result, line in cases:
                chat = self.chat(call(name), *[failure] * 100, executor=Mock(return_value=result), local_only=False)
                with patch.object(local_inkling.time, "sleep"):
                    reply, spoken = self.turn(chat, "do it")
                self.assertEqual((reply, "".join(spoken).strip()), (line, line))
                self.assertEqual(self.executor.call_count, 1)
                self.assertEqual([m["role"] for m in chat.history], ["user", "assistant", "tool", "assistant"])
                self.assertEqual(chat.history[-1]["content"], line)

    def test_a_tool_chain_that_never_answers_says_what_ran(self):
        chat = self.chat(call("build_app", request="x"), say(""), say(""))
        self.assertEqual(self.turn(chat, "build x")[0], BUILD_STARTED_REPLY)

    # remove_app: the scripted model is as careless as a model can be; the code alone must hold the line.
    def removal(self, *turns):
        """Run (owner's words, scripted replies...) turns; the remove_app calls that reached the phone."""
        chat = self.chat(*[reply for _, *replies in turns for reply in replies])
        for text, *_ in turns:
            self.turn(chat, text)
        return [c.args[1]["name"] for c in self.executor.call_args_list if c.args[0] == "remove_app"]

    def test_remove_needs_the_owners_yes(self):
        chat = self.chat(call("remove_app", name="Counter"), say("Do you want me to remove Counter?"),
                         call("remove_app", name="counter"), say("Counter is removed."))
        self.turn(chat, "Delete the counter app.")
        self.executor.assert_not_called()
        refused = json.loads(self.lane.requests[1]["messages"][-1]["content"])
        self.assertFalse(refused["ok"])
        self.assertIn("confirm", refused["error"])
        self.turn(chat, "Yes, go ahead.")
        self.executor.assert_called_once_with("remove_app", {"name": "counter"})

    def test_remove_after_the_model_asked_first(self):
        asked = ("Get rid of notes.", say("Are you sure you want me to delete Notes?"))
        for yes in ("Yep.", "Yes please.", "Yep, I'm sure.", "Go ahead.", "Do it.", "Sure, remove it."):
            self.assertEqual(self.removal(asked, (yes, call("remove_app", name="notes"), say("Notes is removed."))), ["notes"], yes)
        # The question need not say "remove": the owner's request did, and the question names the app.
        self.assertEqual(self.removal(("Get rid of settings.", say("Which one, the Settings app?")),
                                      ("Yep, I'm sure.", call("remove_app", name="Settings"), say("Gone."))), ["Settings"])

    def test_remove_is_refused_without_a_yes(self):
        asked = ("Remove notes.", say("Do you want me to remove Notes?"))
        again = (call("remove_app", name="notes"), say("Should I remove Notes?"))
        for answer in ("No, keep it.", "what time is it", "Hmm.", "No wait, don't.", "I'm not sure.", "Never mind."):
            self.assertEqual(self.removal(asked, (answer, *again)), [], answer)
        # Refused once, the next call still needs a yes; and a yes then is enough.
        self.assertEqual(self.removal(("The clock is ugly.", *again), ("What's the weather?", *again)), [])
        self.assertEqual(self.removal(asked, ("Hmm.", *again), ("Okay, yes.", call("remove_app", name="notes"), say("Removed."))), ["notes"])

    def test_remove_is_only_for_the_app_that_was_asked_about(self):
        asked = ("Remove counter.", say("Shall I remove Counter?"))
        other = (call("remove_app", name="clock"), say("Shall I remove Clock too?"))
        self.assertEqual(self.removal(asked, ("Yes.", *other)), [])
        self.assertEqual(self.removal(asked, ("Yes, and clock.", *other)), [])
        # Talk of removing is not a question about this app, and a statement is not a question.
        self.assertEqual(self.removal(("Remove counter.", say("Do you want me to remove Counter?")),
                                      ("Yes.", call("remove_app", name="counter"), say("Counter is removed.")),
                                      ("Yes, I never use notes.", call("remove_app", name="notes"), say("Remove Notes?"))), ["counter"])
        self.assertEqual(self.removal(("How do I delete photos?", say("You can delete photos from the gallery by holding one.")),
                                      ("okay", *other)), [])
        self.assertEqual(self.removal(("Open clock.", say("Do you want me to open Clock?")), ("Yes.", *other)), [])

    def test_a_yes_goes_stale(self):
        asked = ("Remove notes.", say("Do you want me to remove Notes?"))
        late = ("Yes.", call("remove_app", name="notes"), say("Shall I remove Notes?"))
        self.assertEqual(self.removal(asked, ("What's the weather?", say("I can't see the weather.")), late), [])
        # An announcement in between, or a question the owner cut off before hearing, was not answered by this yes.
        chat = self.chat(asked[1], *late[1:])
        self.turn(chat, asked[0])
        chat.record("(no message: you told them a task finished)", "Solitaire is installed.")
        self.turn(chat, late[0])
        chat = self.chat(asked[1], *late[1:])
        heard = iter([False, True, True])
        self.assertEqual(self.turn(chat, asked[0], cancelled=lambda: next(heard, False)), ("", []))
        self.turn(chat, late[0])
        self.executor.assert_not_called()

    def test_a_reply_the_owner_cut_off_unheard_is_marked(self):
        chat = self.chat(say("A long answer."), say("Sure."), say("Yes."))
        state = iter([False, True, True])
        self.assertEqual(self.turn(chat, "Tell me", cancelled=lambda: next(state, False)), ("", []))
        self.assertEqual(chat.history[-1]["content"], "A long answer.")  # kept: the model did write it
        self.turn(chat, "Actually, skip it")
        self.turn(chat, "Thanks")
        users = [m["content"] for m in self.lane.requests[-1]["messages"] if m["role"] == "user"]
        self.assertEqual(users, ["Tell me", UNHEARD_NOTE + "\n\nActually, skip it", "Thanks"])

    def test_unknown_tools_and_bad_arguments_never_run(self):
        bad = call("list_apps")
        bad["choices"][0]["message"]["tool_calls"][0]["function"]["arguments"] = "[1, 2"
        chat = self.chat(call("look_at_screen"), call("phone_task", app="Mail", goal="send"), bad, say("I can't do that."))
        reply, _ = self.turn(chat, "What's on my screen?")
        self.assertEqual(reply, "I can't do that.")
        self.executor.assert_not_called()

    def test_a_tool_that_raises_is_reported_to_the_model(self):
        chat = self.chat(call("open_app", name="clock"), say("I couldn't open it."), executor=Mock(side_effect=OSError("link down")))
        self.assertEqual(self.turn(chat, "Open clock")[0], "I couldn't open it.")
        self.assertIn("link down", self.lane.requests[1]["messages"][-1]["content"])

    def test_interrupted_before_a_tool_runs(self):
        chat = self.chat(call("build_app", request="x"))
        state = iter([False, True, True, True, True])
        reply, spoken = self.turn(chat, "build x", cancelled=lambda: next(state))
        self.assertEqual((reply, spoken), ("", []))
        self.executor.assert_not_called()
        self.assertEqual([m["role"] for m in chat.history], ["user", "assistant", "tool"])  # what the model saw
        self.assertIn("interrupted", chat.history[-1]["content"])

    def test_a_reply_cut_by_the_limit_is_kept_as_text(self):
        chat = self.chat(say("Once upon a time there", finish="length"))
        self.assertEqual(self.turn(chat, "Tell me a story")[0], "Once upon a time there")
        self.assertEqual(chat.history[-1], {"role": "assistant", "content": "Once upon a time there …"})

    def test_a_long_tool_chain_ends(self):
        chat = self.chat(*[call("list_apps")] * local_inkling.MAX_STEPS)
        self.assertEqual(self.turn(chat, "apps?")[0], LOST_REPLY)
        self.assertEqual(self.executor.call_count, local_inkling.MAX_STEPS)
        self.assertEqual(chat.history[-1], {"role": "assistant", "content": LOST_REPLY})

    def test_without_an_executor_a_tool_turn_is_handed_back(self):
        self.lane = Lane(call("list_apps"))
        chat = LocalInklingChat(lambda: "SYSTEM", log=Mock())
        chat.ready.set()
        with patch.object(local_inkling, "_chat_completion", self.lane):
            self.assertIsNone(chat.turn("apps?", lambda p: None, lambda: False))
        self.assertEqual(chat.history, [])

    def test_announcements_are_remembered(self):
        chat = self.chat(say("Yes, it is installed."))
        chat.record("(no message: you told them a task finished)", "Solitaire is installed on your phone.")
        self.turn(chat, "Is it done?")
        self.assertEqual(self.lane.requests[0]["messages"][2], {"role": "assistant", "content": "Solitaire is installed on your phone."})

    def test_warm_up_stays_in_the_history(self):
        chat = self.chat(say("ready"), say("Hello."))
        with patch.object(local_inkling, "_request", return_value={"status": "listening"}):
            chat.ready.clear()
            chat.start(wait=True)
        self.turn(chat, "Hi")
        first, second = self.lane.requests
        self.assertEqual(first["messages"][1:], [{"role": "user", "content": WARM_NOTE}])
        self.assertEqual(second["messages"][:3], first["messages"] + [say("ready")["choices"][0]["message"]])

    def test_a_cut_warm_up_is_not_kept(self):
        chat = self.chat(say("", finish="length"))
        chat._warm(WARM_NOTE)
        self.assertEqual(chat.history, [])

    def test_ready_does_not_wait_on_the_warm_up(self):
        chat = self.chat(OSError("completions are down"), say("Hello."))
        chat.ready.clear()
        with patch.object(local_inkling, "_request", return_value={"status": "listening"}), \
                patch.object(local_inkling.time, "sleep") as sleep:
            chat.start(wait=True)
        self.assertTrue(chat.ready.is_set())
        self.assertEqual((len(self.lane.requests), sleep.call_count), (1, 0))
        self.assertEqual(self.turn(chat, "Hi")[0], "Hello.")

    def test_start_gives_up_by_the_clock(self):
        chat = self.chat()
        chat.ready.clear()
        slept = []
        with patch.object(local_inkling, "_request", side_effect=ConnectionRefusedError("down")), \
                patch.object(local_inkling.time, "sleep", slept.append), \
                patch.object(local_inkling.time, "monotonic", lambda: 7.0 * len(slept)):  # a slow refusal each time
            with self.assertRaisesRegex(RuntimeError, "ConnectionRefusedError"):
                chat.start(wait=True)
        self.assertLessEqual(7.0 * len(slept), local_inkling.START_WAIT_S + 7.0)

    def test_history_is_cut_by_half_then_warmed(self):
        chat = self.chat(*[say(f"reply {i}") for i in range(6)], say("ready"))
        with patch.object(local_inkling, "MAX_USER_TURNS", 5), patch.object(chat, "_warm_soon", chat._warm):
            for i in range(6):
                self.turn(chat, f"turn {i}")
        self.assertEqual([m["content"] for m in chat.history if m["role"] == "user"],
                         ["turn 3", "turn 4", "turn 5", TRIM_NOTE])  # mid-conversation: not "the session is starting"
        self.assertNotIn("starting", TRIM_NOTE)
        self.assertEqual(self.lane.requests[-1]["messages"][1]["content"], "turn 3")


class Sanitizer(unittest.TestCase):
    def test_strips_escaped_thinking_leak(self):
        raw = "<|end_message|><|message_model|><|content_thinking|>The user wants to rename me."
        self.assertEqual(sanitize_inkling_text(raw), "")

    def test_preserves_text_after_thinking_block(self):
        raw = ("<|message_model|><|content_thinking|>User wants a rename.<|end_message|>"
               "<|message_model|><|content_text|>Sure, you can rename me in the top bar!<|end_message|>"
               "<|content_model_end_sampling|>")
        self.assertEqual(sanitize_inkling_text(raw), "Sure, you can rename me in the top bar!")


class Instructions(unittest.TestCase):
    OTHERS = ["look_at_screen", "phone_task", "computer_task", "rename_assistant", "change_voice", "rosie_life"]

    def test_rules_mention_only_offered_tools(self):
        self.assertTrue(all(name in instructions.inkling_rules("Violet", NAMES) for name in NAMES))
        for offered in ([], *([n for n in NAMES if n != dropped] for dropped in NAMES)):
            text = instructions.inkling_rules("Violet", offered)
            self.assertEqual([n for n in NAMES + self.OTHERS if n in text], offered)

    def test_prompt_is_the_rules_and_the_owners_style(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / instructions.FILENAME
            shown = instructions.inkling_preview(path, "Violet", NAMES)
            self.assertEqual(shown["local"], shown["effective"])
            self.assertTrue(shown["effective"].startswith("You are Violet,"))
            self.assertIn(instructions.DEFAULTS["style"], shown["effective"])
            # The default workflow is the Codex builder's (GitHub installs, backends): only the owner's own is added.
            self.assertNotIn("OWNER/REPO", shown["effective"])
            self.assertEqual([n for n in NAMES + self.OTHERS if n in shown["effective"]], NAMES)
            instructions.save(path, {**instructions.DEFAULTS, "workflow": "Always build games in Rust."})
            self.assertTrue(instructions.inkling_preview(path, "Violet", NAMES)["effective"].endswith(
                "Always build games in Rust.\n\n" + instructions.INKLING_LENGTH))
            # The Codex path's prompt is as it was.
            self.assertTrue(instructions.preview(path, "RUNTIME")["effective"].startswith("RUNTIME\n\n" + instructions.DEFAULTS["style"]))


@dataclass
class _Task:  # rose.tasks.Task's fields, where its module (which loads MLX) cannot be imported
    id: int
    kind: str
    goal: str
    status: str = "running"
    steps: list = field(default_factory=list)
    result: str = ""
    started: float = field(default_factory=time.time)
    finished: float | None = None
    detail: str = ""
    updates: list = field(default_factory=list)

    def to_dict(self):
        return {"id": self.id, "kind": self.kind, "goal": self.goal, "status": self.status, "result": self.result}


class Conductor(unittest.TestCase):
    def setUp(self):
        try:
            import rose.tasks  # noqa: F401
        except ImportError:
            stub = patch.dict(sys.modules, {"rose.tasks": types.SimpleNamespace(Task=_Task)})
            stub.start()
            self.addCleanup(stub.stop)
        from rose.bus import Bus
        from rose.transcripts import Transcripts
        from violet_rose.conductor import InklingConductor
        self.tmp = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmp.cleanup)
        env = patch.dict(os.environ, {"ROSE_CONFIG_DIR": self.tmp.name})
        env.start()
        self.addCleanup(env.stop)
        store = Transcripts(self.tmp.name)
        self.addCleanup(store.close)
        self.c = InklingConductor(None, Bus(), None, store)
        self.c.bridge = Mock()
        self.c.bridge.call.return_value = {"ok": True, "apps": ["clock"]}

    def test_system_prompt_names_only_the_offered_tools(self):
        text = self.c.local_system()
        self.assertEqual(self.c.instruction_settings()["tools"], NAMES)
        self.assertEqual([n for n in NAMES + Instructions.OTHERS if n in text], NAMES)
        self.assertEqual(text, self.c.local_system())  # byte-stable between turns

    def test_build_tools_drive_a_build_task(self):
        started = self.c.voice_tool("build_app", {"request": "a solitaire game"})
        self.assertEqual((started["ok"], started["task_id"]), (True, 1))
        self.assertIn("not finished", started["status"])
        self.c.bridge.send.assert_called_once_with("build", task=1, request="a solitaire game")
        again = self.c.voice_tool("build_app", {"request": "A Solitaire game"})
        self.assertEqual((again["task_id"], len(self.c.tasks)), (1, 1))  # asked twice: one build
        self.assertTrue(self.c.voice_tool("update_task", {"task_id": 1, "instruction": "bigger cards"})["ok"])
        self.c.bridge.send.assert_called_with("build_update", task=1, instruction="bigger cards")
        self.assertFalse(self.c.voice_tool("cancel_task", {"task_id": 9})["ok"])
        self.assertFalse(self.c.voice_tool("update_task", {"task_id": "one", "instruction": "x"})["ok"])
        self.assertTrue(self.c.voice_tool("cancel_task", {"task_id": 1})["ok"])
        self.c.bridge.send.assert_called_with("build_cancel", task=1)
        self.assertFalse(self.c.voice_tool("build_app", {"request": " "})["ok"])

    def test_a_second_app_is_its_own_build_and_waits(self):
        # It used to be sent to the running build as an update, and the model then promised both apps.
        self.c.voice_tool("build_app", {"request": "a chess game"})
        second = self.c.voice_tool("build_app", {"request": "a tip calculator"})
        self.assertEqual(second["task_id"], 2)
        self.assertIn("not started", second["status"])
        self.assertIn("a chess game", second["status"])
        self.assertEqual([c.args + tuple(c.kwargs.items()) for c in self.c.bridge.send.call_args_list],
                         [("build", ("task", 1), ("request", "a chess game")),
                          ("build", ("task", 2), ("request", "a tip calculator"))])
        note = self.c.build_status()
        self.assertIn('the build "a chess game" (task 1) is running', note)
        self.assertIn('the build "a tip calculator" (task 2) is waiting for the build before it, not started', note)
        self.c.build_progress(2, "Waiting for the current build to finish.")  # Violet Agent's word for queued
        self.assertIn("(task 2) is waiting", self.c.build_status())
        self.assertTrue(self.c.voice_tool("cancel_task", {"task_id": 1})["ok"])
        self.c.build_done(1, "cancelled", "Stopped the build.")
        self.c.build_progress(2, "Writing the app.", "code", 1)
        self.assertIn("(task 2) is running, not finished", self.c.build_status())
        self.assertIn("Writing the app.", self.c.build_status())

    def test_a_change_after_the_build_finished_edits_that_app(self):
        # It used to start a new build from the instruction alone, with no link to the app.
        self.c.voice_tool("build_app", {"request": "a solitaire game"})
        self.c.build_done(1, "done", "Solitaire is ready.")
        changed = self.c.voice_tool("update_task", {"task_id": 1, "instruction": "make the cards bigger"})
        self.assertTrue(changed["ok"])
        self.assertIn("not finished", changed["status"])
        self.c.bridge.send.assert_called_with("build", task=2, request="make the cards bigger", change_of=1)
        self.assertFalse(self.c.voice_tool("cancel_task", {"task_id": 1})["ok"])
        # Nothing was built: the request is made again with the change added.
        self.c.build_done(2, "failed", "I couldn't finish it.")
        self.c.voice_tool("update_task", {"task_id": 2, "instruction": "use red"})
        self.c.bridge.send.assert_called_with("build", task=3, request="make the cards bigger. Also: use red")

    def test_the_codex_builder_still_takes_more_for_the_running_build(self):
        from violet_rose.conductor import VioletConductor
        self.assertFalse(VioletConductor.queues_builds)
        with patch.object(type(self.c), "queues_builds", False):
            self.c.start_build("a chess game")
            self.assertEqual(self.c.start_build("with a timer").id, 1)
        self.c.bridge.send.assert_called_with("build_update", task=1, instruction="with a timer")

    def test_app_tools_go_to_the_phone_and_nothing_else_runs(self):
        self.assertEqual(self.c.voice_tool("list_apps", {}), {"ok": True, "apps": ["clock"]})
        self.c.bridge.call.assert_called_once_with("list_apps", {}, timeout=20)
        for name in ("look_at_screen", "phone_task", "rename_assistant", "computer_task"):
            self.assertFalse(self.c.voice_tool(name, {"app": "Mail", "goal": "send", "name": "x"})["ok"])
        self.assertEqual(self.c.bridge.call.call_count, 1)

    def test_status_note_states_only_what_the_task_says(self):
        self.assertEqual(self.c.build_status(), "")
        self.c.voice_tool("build_app", {"request": "a solitaire game"})
        task = self.c.tasks[1]
        self.c.build_progress(1, "Checking that the app runs.", "check", 2)
        note = self.c.build_status(now=task.started + 42)
        self.assertEqual(note, '[status note: the build "a solitaire game" (task 1) is running, not finished, '
                               '42 seconds so far: Checking that the app runs. (attempt 2)]')
        self.assertEqual(self.c.voice_tool("list_tasks", {})["tasks"][0].split(",")[0],
                         'the build "a solitaire game" (task 1) is running')
        self.c.build_done(1, "failed", "The app crashed when it started.")
        done = self.c.build_status(now=task.finished + 60)
        self.assertEqual(done, '[status note: the build "a solitaire game" (task 1) failed: The app crashed when it started.]')
        self.assertNotIn("installed", done)
        self.assertEqual(self.c.build_status(now=task.finished + self.c.STATUS_FINISHED_S + 1), "")
        self.c.voice_tool("build_app", {"request": "a timer"})
        self.c.build_done(2, "done", "Timer is installed on your phone.")
        self.assertIn("(task 2) finished: Timer is installed on your phone.", self.c.build_status())


if __name__ == "__main__":
    unittest.main()
