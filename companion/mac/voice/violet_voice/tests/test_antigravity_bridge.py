"""Unit tests for the Google Antigravity ACP voice bridge and host integration."""
from __future__ import annotations

import json
import os
import queue
import stat
import sys
import tempfile
import types
import unittest
from pathlib import Path
from unittest import mock

VOICE_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(VOICE_ROOT))

from violet_voice.codex_client import CodexClient
from violet_voice.host import Bridge, VoiceServer, startup_failure


FAKE_AGY = Path(__file__).resolve().parent / "fake_antigravity_acp.py"


class AntigravityBridgeTests(unittest.TestCase):
    def setUp(self):
        self.tmpdir = tempfile.TemporaryDirectory()
        self.addCleanup(self.tmpdir.cleanup)
        # Ensure fake executable bit is set
        FAKE_AGY.chmod(FAKE_AGY.stat().st_mode | stat.S_IXUSR)
        self.events = queue.Queue()

    def _spawn(self, extra_env=None):
        env = dict(os.environ)
        env["VIOLET_AGY_BIN"] = str(FAKE_AGY)
        env.pop("FAKE_AGY_SIGNED_OUT", None)
        env.pop("GEMINI_API_KEY", None)
        if extra_env:
            env.update(extra_env)
        patcher = mock.patch.dict(os.environ, env, clear=True)
        patcher.start()
        self.addCleanup(patcher.stop)
        client = CodexClient(self.events.put, provider="antigravity")
        self.addCleanup(client.close)
        return client

    def _wait_event(self, kind, timeout=10.0):
        seen = []
        deadline = __import__("time").monotonic() + timeout
        while True:
            rem = deadline - __import__("time").monotonic()
            if rem <= 0:
                self.fail(f"Timed out waiting for event {kind!r}; saw {seen}")
            ev = self.events.get(timeout=rem)
            seen.append(ev)
            if ev.get("event") == kind:
                return ev, seen

    def test_open_submit_stream_and_per_turn_model_switch(self):
        client = self._spawn()
        opened = client.request(
            "open",
            "conversation",
            cwd=self.tmpdir.name,
            model="gemini-4-hydrogen",
            modelPerTurn=True,
            instructions="Speak plainly.",
            tools=[],
        )
        self.assertEqual(opened["threadId"], "fake-agy-session-1")
        self.assertEqual(opened["authMode"], "google")
        self.assertTrue(opened["client"].startswith("antigravity-acp"))
        self.assertIsInstance(opened["account"], list)

        # Missing route under modelPerTurn is refused
        with self.assertRaises(RuntimeError) as ctx:
            client.request("submit", "conversation", text="hello")
        self.assertEqual(str(ctx.exception), "model_required")

        # Unknown model is refused
        with self.assertRaises(RuntimeError) as ctx:
            client.request("submit", "conversation", text="hello", route={"model": "nonexistent", "effort": "low"})
        self.assertEqual(str(ctx.exception), "model_unavailable")

        # Valid model + effort switches and streams response
        res = client.request(
            "submit",
            "conversation",
            text="hi there",
            route={"model": "gemini-4-hydrogen", "effort": "medium"},
        )
        self.assertIn("turn", res)
        done, seen = self._wait_event("done")
        self.assertEqual(done["turn"]["status"], "completed")
        deltas = "".join(e["delta"] for e in seen if e.get("event") == "delta")
        self.assertEqual(deltas, "[gemini-4-hydrogen-medium] echo: hi there")

        # Switch to another model on the next turn
        client.request(
            "submit",
            "conversation",
            text="second",
            route={"model": "gemini-pro-orchestrator-neon", "effort": None},
        )
        done2, seen2 = self._wait_event("done")
        self.assertEqual(done2["turn"]["status"], "completed")
        deltas2 = "".join(e["delta"] for e in seen2 if e.get("event") == "delta")
        self.assertEqual(deltas2, "[gemini-pro-orchestrator-neon] echo: second")

    def test_interrupt_waits_before_accepting_the_next_turn(self):
        client = self._spawn()
        client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True,
                       instructions="", tools=[])
        client.request("submit", "conversation", text="TRIGGER_PENDING_REPLY",
                       route={"model": "gemini-4-hydrogen", "effort": "medium"})
        client.request("interrupt", "conversation")
        client.request("submit", "conversation", text="second question",
                       route={"model": "gemini-pro-orchestrator-neon", "effort": None})
        done, seen = self._wait_event("done")
        self.assertEqual(done["turn"]["status"], "completed")
        messages = "".join(e.get("text", "") for e in seen if e.get("event") == "message")
        self.assertNotIn("LATE_CANCELLED_REPLY", messages)
        self.assertIn("[gemini-pro-orchestrator-neon] echo: second question", messages)

    def test_a_phone_turn_can_interrupt_antigravity_and_change_models(self):
        from test_chat_model import FakeLife, FakePhone
        from test_mac_typed_audio import _FakeBridge, _wait_for
        from violet_voice.bus import Bus
        from violet_voice.conductor import VioletConductor
        from violet_voice.transcripts import Transcripts
        marker = Path(self.tmpdir.name) / "pending-reply"
        with mock.patch.dict(os.environ, {"VIOLET_AGY_BIN": str(FAKE_AGY), "FAKE_AGY_PENDING_MARKER": str(marker)}):
            store = Transcripts(Path(self.tmpdir.name) / "transcripts")
            self.addCleanup(store.close)
            events, bus = [], Bus()
            bus.subscribe(events.append)
            c = VioletConductor(FakePhone(), bus, None, store, model="gemini-4-hydrogen", life=FakeLife(),
                                client_factory=lambda emit: CodexClient(emit, provider="antigravity"))
            c.bridge, c.assistant, c.phone_control = _FakeBridge(), "antigravity", True
            c.start()
            self.addCleanup(c.stop)
            c.inject_text_turn("TRIGGER_PENDING_REPLY", origin="phone", route={"model": "gemini-4-hydrogen", "effort": "medium"})
            self.assertTrue(_wait_for(marker.exists, 5))
            c.inject_text_turn("second question", origin="phone", route={"model": "gemini-pro-orchestrator-neon", "effort": None})
            self.assertTrue(_wait_for(lambda: any(e.get("kind") == "assistant_turn" for e in events), 8))
            replies = [e for e in events if e.get("kind") == "assistant_turn"]
            self.assertFalse([e for e in events if e.get("kind") == "error"], events)
            self.assertEqual(replies[-1]["text"], "[gemini-pro-orchestrator-neon] echo: second question")
            self.assertFalse(replies[-1].get("interrupted"))

            # Ending the phone session must settle the reply without a next turn.
            events.clear()
            marker.unlink()
            c.inject_text_turn("TRIGGER_PENDING_REPLY", origin="phone", route={"model": "gemini-pro-orchestrator-neon", "effort": None})
            self.assertTrue(_wait_for(marker.exists, 5))
            c._interrupt_reply("phone tap")
            self.assertTrue(_wait_for(lambda: any(e.get("kind") == "assistant_turn" for e in events), 5))
            terminals = [e for e in events if e.get("kind") == "assistant_turn"]
            self.assertEqual(len(terminals), 1)
            self.assertTrue(terminals[0]["interrupted"])
            self.assertEqual([e for e in events if e.get("kind") == "status"][-1]["state"], "listening")
            self.assertFalse(c.sessions["conversation"].busy)
            self.assertFalse([e for e in events if e.get("kind") == "error"], events)
            events.clear()
            c.inject_text_turn("after hanging up", origin="phone", route={"model": "gemini-pro-orchestrator-neon", "effort": None})
            self.assertTrue(_wait_for(lambda: any(e.get("kind") == "assistant_turn" for e in events), 5))
            self.assertFalse([e for e in events if e.get("kind") == "error"], events)
            self.assertIn("after hanging up", [e for e in events if e.get("kind") == "assistant_turn"][-1]["text"])

    def test_signed_out_rejected(self):
        client = self._spawn({"FAKE_AGY_SIGNED_OUT": "1"})
        with self.assertRaises(RuntimeError) as ctx:
            client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", instructions="", tools=[])
        self.assertEqual(str(ctx.exception), "antigravity_login_required")

    def test_missing_binary_classified_distinctly(self):
        client = self._spawn({"VIOLET_AGY_BIN": "/nonexistent/path/to/agy"})
        with self.assertRaises(RuntimeError) as ctx:
            client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", instructions="", tools=[])
        self.assertEqual(str(ctx.exception), "antigravity_missing")

    def test_acp_runs_sandboxed_without_the_macs_credentials(self):
        # Invariant 4 (docs/agent-security-rfc.md): Antigravity boxes its own commands with --sandbox, gets no
        # extra arguments from the environment, and inherits no SSH agent or other services' tokens.
        record = Path(self.tmpdir.name) / "launch.json"
        wrapper = Path(self.tmpdir.name) / "rec_agy.py"
        wrapper.write_text(
            "#!/usr/bin/env python3\n"
            "import json, os, sys\n"
            "if sys.argv[1:2] == ['acp']:\n"
            f"    open({str(record)!r}, 'w').write(json.dumps({{'argv': sys.argv[1:], 'env': sorted(os.environ)}}))\n"
            f"os.execv({str(FAKE_AGY)!r}, [{str(FAKE_AGY)!r}] + sys.argv[1:])\n"
        )
        wrapper.chmod(0o755)
        client = self._spawn({"VIOLET_AGY_BIN": str(wrapper), "SSH_AUTH_SOCK": "/tmp/agent.sock",
                              "GITHUB_TOKEN": "ghp_x", "AWS_SECRET_ACCESS_KEY": "a", "GEMINI_API_KEY": "g",
                              "VIOLET_AGY_ACP_ARGS": "--no-sandbox"})
        client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True, instructions="", tools=[])
        launched = json.loads(record.read_text())
        self.assertIn("--sandbox", launched["argv"])
        self.assertNotIn("--no-sandbox", launched["argv"])
        for gone in ("SSH_AUTH_SOCK", "GITHUB_TOKEN", "AWS_SECRET_ACCESS_KEY"):
            self.assertNotIn(gone, launched["env"])
        self.assertIn("GEMINI_API_KEY", launched["env"])

    def test_reopen_account_switch_via_dynamic_email_file(self):
        email_file = Path(self.tmpdir.name) / "email.txt"
        email_file.write_text("alice@example.com\n")
        wrapper = Path(self.tmpdir.name) / "dyn_agy.py"
        wrapper.write_text(
            "#!/usr/bin/env python3\n"
            "import os, pathlib, sys\n"
            f"os.environ['FAKE_AGY_EMAIL'] = pathlib.Path({str(email_file)!r}).read_text().strip()\n"
            f"os.execv({str(FAKE_AGY)!r}, [{str(FAKE_AGY)!r}] + sys.argv[1:])\n"
        )
        wrapper.chmod(0o755)
        client = self._spawn({"VIOLET_AGY_BIN": str(wrapper)})
        client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True, instructions="", tools=[])
        client.request("submit", "conversation", text="TRIGGER_EXIT", route={"model": "gemini-4-hydrogen", "effort": "low"})
        self._wait_event("failure")
        email_file.write_text("bob@example.com\n")
        with self.assertRaises(RuntimeError) as ctx:
            client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True, instructions="", tools=[], reopen=True)
        self.assertEqual(str(ctx.exception), "account_changed")

    def test_mcp_rejects_bad_bearer_token(self):
        client = self._spawn()
        tools = [{"name": "find_apps", "description": "Search", "inputSchema": {"type": "object", "properties": {}}}]
        client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True, instructions="", tools=tools)
        client.request("submit", "conversation", text="TRIGGER_UNAUTHORIZED_MCP", route={"model": "gemini-4-hydrogen", "effort": "low"})
        done, seen = self._wait_event("done")
        self.assertEqual(done["turn"]["status"], "completed")
        deltas = "".join(e["delta"] for e in seen if e.get("event") == "delta")
        self.assertEqual(deltas, "MCP_AUTH:401")

    def test_mcp_tool_allowed_and_host_shell_rejected(self):
        client = self._spawn()
        tools = [
            {
                "name": "find_apps",
                "description": "Search GitHub for VioletOS apps.",
                "inputSchema": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]},
            }
        ]
        client.request(
            "open",
            "conversation",
            cwd=self.tmpdir.name,
            model="gemini-4-hydrogen",
            modelPerTurn=True,
            instructions="Use tools.",
            tools=tools,
        )

        # 1. MCP tool call round-trip through violet_voice tool_result
        client.request("submit", "conversation", text="TRIGGER_TOOL", route={"model": "gemini-4-hydrogen", "effort": "low"})
        tool_ev, _ = self._wait_event("tool")
        self.assertEqual(tool_ev["params"]["tool"], "find_apps")
        self.assertEqual(tool_ev["params"]["arguments"], {"query": "chess"})
        client.send({
            "op": "tool_result",
            "session": "conversation",
            "callId": tool_ev["callId"],
            "result": {"success": True, "contentItems": [{"type": "inputText", "text": json.dumps({"apps": ["chess"]})}]},
        })
        done, seen = self._wait_event("done")
        self.assertEqual(done["turn"]["status"], "completed")
        deltas = "".join(e["delta"] for e in seen if e.get("event") == "delta")
        self.assertIn('TOOL:{"apps": ["chess"]}', deltas)

        # 2. Unauthorized host shell permission request must be denied
        client.request("submit", "conversation", text="TRIGGER_SHELL", route={"model": "gemini-4-hydrogen", "effort": "low"})
        done2, seen2 = self._wait_event("done")
        self.assertEqual(done2["turn"]["status"], "completed")
        deltas2 = "".join(e["delta"] for e in seen2 if e.get("event") == "delta")
        self.assertEqual(deltas2, "SHELL_OUTCOME:deny")

    def test_quota_error_classified_as_usage_limit(self):
        client = self._spawn()
        client.request("open", "conversation", cwd=self.tmpdir.name, model="gemini-4-hydrogen", modelPerTurn=True, instructions="", tools=[])
        client.request("submit", "conversation", text="TRIGGER_ERROR_QUOTA", route={"model": "gemini-4-hydrogen", "effort": "low"})
        done, _ = self._wait_event("done")
        self.assertEqual(done["turn"]["status"], "failed")
        self.assertEqual(done["turn"]["error"]["code"], "usage_limit")

    def test_voice_server_accepts_antigravity_assistant_and_chat_model(self):
        stub = types.ModuleType("violet_voice.transport")
        stub.PhoneTransport = type("PhoneTransport", (), {"__init__": lambda self, *a, **kw: None})
        with mock.patch.dict(sys.modules, {"violet_voice.transport": stub}):
            srv = VoiceServer(
                Path(self.tmpdir.name),
                voice="zoey",
                local_only=False,
                nano_port=0,
                phone_control=False,
                bridge=Bridge(),
                assistant="antigravity",
            )
            self.addCleanup(srv.transcripts.close)
            self.assertEqual(srv.assistant, "antigravity")
            self.assertFalse(srv.local_only)
            srv.set_chat_model("gemini-4-neon", "high", seq=1)
            self.assertEqual(srv.chat_route(), {"model": "gemini-4-neon", "effort": "high"})
            msg = startup_failure(RuntimeError("boom"), local_only=False, assistant="antigravity")
            self.assertIn("Google Antigravity", msg)


if __name__ == "__main__":
    unittest.main()
