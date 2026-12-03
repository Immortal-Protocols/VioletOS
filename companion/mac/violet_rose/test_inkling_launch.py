"""Host tests for the Inkling launch flags, the model receipts and the server's per-request
effort and prefill, with a stand-in for nanoattention's adapter (no model needed)."""
import json
import os
import subprocess
import sys
import tempfile
import time
import types
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import inkling_launch
from inkling_launch import MissingModel, resolve, server_command
from violet_builder import nano_server


def snapshot(root, name, files):
    path = root / name
    path.mkdir()
    for file in files:
        (path / file).write_text("{}")
    return path


class InklingLaunch(unittest.TestCase):
    def setUp(self):
        self.temporary = tempfile.TemporaryDirectory()
        self.root = Path(self.temporary.name).resolve()
        self.environment = self.root / "rose-env"
        self.environment.mkdir()
        self.checkpoint = snapshot(self.root, "inkling", ["config.json"])
        self.draft = snapshot(self.root, "dflash", ["config.json", "model.safetensors"])

    def tearDown(self):
        self.temporary.cleanup()

    def receipts(self):
        (self.environment / ".violet-inkling-snapshot").write_text(str(self.checkpoint))
        (self.environment / ".violet-dflash-snapshot").write_text(str(self.draft) + "\n")

    def test_command_is_the_benchmarked_configuration(self):
        runtime = self.environment / "nanoattention-0.3.4"
        command = server_command(8081, runtime=runtime, checkpoint=self.checkpoint, draft=self.draft, env={})
        self.assertEqual(command[:3], [str(self.environment / "bin/python"), str(inkling_launch.ADAPTER),
                                       str(self.checkpoint)])
        self.assertTrue(inkling_launch.ADAPTER.is_file())
        options = dict(zip(command[3::2], command[4::2]))
        self.assertEqual(options, {
            "--nano-tools": str(runtime / "tools"), "--engine": "native", "--binary": str(runtime / "nano"),
            "--draft": str(self.draft), "--loop-passes": "3", "--loopcd": "off", "--context": "32768",
            "--max-tokens": "8192", "--port": "8081",
        })

    def test_command_honours_runtime_overrides(self):
        env = {"VIOLET_NANO_BINARY": "/x/nano", "VIOLET_NANO_TOOLS": "/x/tools", "VIOLET_NANO_PYTHON": "/x/python"}
        command = server_command(1, runtime=self.environment / "r", checkpoint=self.checkpoint, draft=self.draft,
                                 env=env)
        self.assertEqual(command[0], "/x/python")
        self.assertEqual(command[command.index("--binary") + 1], "/x/nano")
        self.assertEqual(command[command.index("--nano-tools") + 1], "/x/tools")

    def test_resolve_reads_receipts(self):
        self.receipts()
        found = resolve(self.environment, {})
        self.assertEqual(found, dict(runtime=self.environment / "nanoattention-0.3.4", checkpoint=self.checkpoint,
                                     draft=self.draft, python=self.environment / "bin/python"))

    def test_resolve_prefers_the_environment_variables(self):
        self.receipts()
        other = snapshot(self.root, "other-inkling", ["config.json"])
        draft = snapshot(self.root, "other-dflash", ["config.json", "model.safetensors"])
        found = resolve(self.environment, {"VIOLET_INKLING_SNAPSHOT": str(other),
                                           "VIOLET_DFLASH_SNAPSHOT": str(draft), "VIOLET_NANO_PYTHON": "/x/python"})
        self.assertEqual((found["checkpoint"], found["draft"], found["python"]), (other, draft, Path("/x/python")))

    def test_missing_drafter_is_a_clear_error(self):
        (self.environment / ".violet-inkling-snapshot").write_text(str(self.checkpoint))
        with self.assertRaisesRegex(MissingModel, r"drafter \(DFlash2\) is not downloaded.*Run model setup"):
            resolve(self.environment, {})

    def test_incomplete_drafter_is_a_clear_error(self):
        self.receipts()
        (self.draft / "model.safetensors").unlink()
        with self.assertRaisesRegex(MissingModel, "incomplete.*model.safetensors"):
            resolve(self.environment, {})

    def test_missing_checkpoint_is_a_clear_error(self):
        (self.environment / ".violet-dflash-snapshot").write_text(str(self.draft))
        with self.assertRaisesRegex(MissingModel, "Inkling 2 Mini is not downloaded"):
            resolve(self.environment, {})

    def run_cli(self, *arguments):
        return subprocess.run([sys.executable, inkling_launch.__file__, "--environment", str(self.environment),
                               *arguments], capture_output=True, text=True, env={})

    def test_cli_prints_the_command(self):
        self.receipts()
        (self.environment / "bin").mkdir()
        (self.environment / "nanoattention-0.3.4").mkdir()
        for path in (self.environment / "bin/python", self.environment / "nanoattention-0.3.4/nano"):
            path.write_text("")
            path.chmod(0o755)
        result = self.run_cli("--port", "8080", "--print")
        self.assertEqual(result.returncode, 0, result.stderr)
        command = json.loads(result.stdout)
        self.assertEqual(command[command.index("--loop-passes") + 1], "3")
        self.assertEqual(command[command.index("--draft") + 1], str(self.draft))
        self.assertEqual(command[-2:], ["--port", "8080"])
        result = self.run_cli("--port", "8080", "--print", "--exit-with-parent")
        self.assertEqual(json.loads(result.stdout), command + ["--exit-with-parent"])

    def test_cli_refuses_without_the_drafter(self):
        (self.environment / ".violet-inkling-snapshot").write_text(str(self.checkpoint))
        result = self.run_cli("--port", "8080")
        self.assertEqual(result.returncode, 2)
        self.assertIn("drafter (DFlash2) is not downloaded", result.stderr)

    def test_cli_refuses_without_the_runtime(self):
        self.receipts()
        result = self.run_cli("--port", "8080", "--print")
        self.assertEqual(result.returncode, 2)
        self.assertIn("runtime is incomplete", result.stderr)


def fake_adapter(completion):
    """The parts of inkling_adapter that nano_server patches: prepare() renders the template
    with the module's EFFORT and execute() parses `completion` and records the turn."""
    adapter = types.ModuleType("inkling_adapter")
    adapter.EFFORT = "low"

    class AdapterError(ValueError):
        pass

    class Tokenizer:
        def apply_chat_template(self, messages, tokenize=False, **options):
            return "<effort {}>{}".format(options["reasoning_effort"], "<tools>" if options["tools"] else "")

    def parse(text, tools, stopped=True):
        return {"content": text, "reasoning_content": "", "tool_calls": [], "finish_reason": "stop" if stopped else "length"}

    class Backend:
        def __init__(self):
            self.tokenizer = Tokenizer()
            self.records = []

        def prepare(self, payload):
            if payload.get("reasoning_effort") or "prefill_text" in payload:
                raise AdapterError("the adapter rejects these keys")
            text = self.tokenizer.apply_chat_template(payload["messages"], tokenize=False, tools=payload.get("tools") or [],
                                                      add_generation_prompt=True, reasoning_effort=adapter.EFFORT)
            return dict(payload=payload, prompt=text)

        def execute(self, plan):
            parsed = adapter.base.parse_completion(completion, [], stopped=plan["payload"].get("stopped", True))
            self.records.append(dict(raw=completion))
            return dict(parsed, prompt=plan["prompt"])

    adapter.AdapterError = AdapterError
    adapter.InklingBackend = Backend
    adapter.base = types.SimpleNamespace(parse_completion=parse)
    return adapter


class NanoServerRequests(unittest.TestCase):
    PREFILL = "<|message_model|><|content_text|>"

    def ask(self, completion="Hello.<|end_message|>", default="none", **request):
        adapter = fake_adapter(completion)
        nano_server.install(adapter, default)
        self.backend = adapter.InklingBackend()
        self.adapter = adapter
        return self.backend.execute(self.backend.prepare(dict(messages=[], **request)))

    def test_default_effort_none_prefills_text(self):
        result = self.ask()
        self.assertEqual(result["prompt"], "<effort none>" + self.PREFILL)
        self.assertEqual(result["content"], "Hello.")
        # The echoed turn must be spliced back with the prefix the KV cache holds.
        self.assertEqual(self.backend.records[-1]["raw"], self.PREFILL + "Hello.<|end_message|>")

    def test_request_effort_reaches_the_template_and_is_restored(self):
        thinking = ("<|message_model|><|content_thinking|>Plan.<|end_message|>"
                    "<|message_model|><|content_text|>Hello.<|end_message|>")
        result = self.ask(thinking, reasoning_effort="low")
        self.assertEqual(result["prompt"], "<effort low>")
        self.assertEqual(result["content"], "Hello.")
        self.assertEqual(self.backend.records[-1]["raw"], thinking)
        self.assertEqual(self.adapter.EFFORT, "none")
        self.assertEqual(self.backend.execute(self.backend.prepare(dict(messages=[])))["prompt"],
                         "<effort none>" + self.PREFILL)

    def test_prefill_text_overrides_the_default(self):
        self.assertEqual(self.ask(prefill_text=False)["prompt"], "<effort none>")
        self.assertEqual(self.ask(reasoning_effort="low", prefill_text=True)["prompt"], "<effort low>" + self.PREFILL)

    def test_tools_are_not_prefilled_unless_asked(self):
        tools = [{"type": "function", "function": {"name": "list_apps"}}]
        self.assertEqual(self.ask(tools=tools)["prompt"], "<effort none><tools>")
        self.assertEqual(self.ask(tools=tools, prefill_text=True)["prompt"], "<effort none><tools>" + self.PREFILL)

    def test_bad_values_are_request_errors(self):
        for request in (dict(reasoning_effort="extreme"), dict(prefill_text="yes")):
            with self.assertRaises(ValueError):
                self.ask(**request)
            self.assertEqual(self.adapter.EFFORT, "none")

    def test_thinking_and_control_tokens_never_reach_content(self):
        cut = self.ask("<|message_model|><|content_thinking|>The user wants", reasoning_effort="low", stopped=False)
        self.assertEqual((cut["content"], cut["finish_reason"]), ("", "length"))
        self.assertEqual(self.ask("Half a sent", stopped=False)["content"], "Half a sent")
        self.assertEqual(nano_server.sanitize("<|content_thinking|>x<|end_message|><|content_text|>Hi<|end_message|>"), "Hi")

    def test_a_tool_call_the_adapter_did_not_accept_is_not_spoken(self):
        call = '<|message_model|>list_tasks<|content_invoke_tool_json|>{"name":"list_tasks","args":{}}<|end_message|>'
        self.assertEqual(self.ask(call, reasoning_effort="low")["content"], "")
        said = self.ask("<|message_model|><|content_text|>One moment.<|end_message|>" + call, reasoning_effort="low")
        self.assertEqual(said["content"], "One moment.")
        cut = self.ask('<|message_model|>list_apps<|content_invoke_tool_json|>{"name":"list', reasoning_effort="low",
                       stopped=False)
        self.assertEqual((cut["content"], cut["finish_reason"]), ("", "length"))

    def test_reasoning_survives_a_reply_cut_by_the_token_limit(self):
        cut = self.ask("<|message_model|><|content_thinking|>Plan.<|end_message|><|message_model|><|content_text|>Half a",
                       reasoning_effort="low", stopped=False)
        self.assertEqual((cut["content"], cut["reasoning_content"]), ("Half a", "Plan."))


class ExitWithParent(unittest.TestCase):
    def test_the_server_stops_when_its_parent_is_gone(self):
        # A parent starts the watcher in a child and exits; the child must end by SIGTERM.
        child = ("import os, sys, time; sys.path.insert(0, {!r}); from violet_builder import nano_server; "
                 "nano_server.exit_with_parent(os.getppid()); print(os.getpid(), flush=True); time.sleep(30)"
                 ).format(str(Path(__file__).resolve().parents[1]))
        parent = "import subprocess, sys; p = subprocess.Popen([sys.executable, '-c', {!r}], stdout=subprocess.PIPE); " \
                 "print(p.stdout.readline().decode().strip(), flush=True)".format(child)
        pid = int(subprocess.run([sys.executable, "-c", parent], capture_output=True, text=True, timeout=20).stdout)
        for _ in range(50):
            try:
                os.kill(pid, 0)
            except ProcessLookupError:
                return
            time.sleep(0.1)
        os.kill(pid, 9)
        self.fail("the child outlived its parent")


if __name__ == "__main__":
    unittest.main()
