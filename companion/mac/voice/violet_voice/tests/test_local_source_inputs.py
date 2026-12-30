"""Exact local build inputs, without a model server, actual compiler, or phone."""
import base64
import io
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from violet_builder import harness, server


def response(code):
    return '```json\n{"name":"counter","title":"Counter"}\n```\n```python\n' + code + '\n```'


class LocalSourceInputsTests(unittest.TestCase):
    def test_capture_is_before_compiler_and_keeps_bytes_after_user_edit(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp)
            captured = []

            def compile_app(*args, **kwargs):
                self.assertEqual(len(captured), 1)
                self.assertEqual(captured[0]["python/counter/main.py"], b"#!/bin/python3\nimport violet\n")
                (workspace / "python/counter/main.py").write_text("# user pending edit\n")
                return True, {"path": str(workspace / "target/counter")}, "", 0

            with patch.object(harness, "_call_nano", return_value=(response("import violet"), 0)), \
                 patch.object(harness, "_run_agent_build", side_effect=compile_app):
                result = harness.build_app_local("Build it in Python", workspace, lang="python", max_repairs=0,
                    on_source_inputs=lambda name, lang, files: captured.append(files))
            self.assertTrue(result.ok, result.error)
            self.assertEqual(captured[0]["python/counter/main.py"], b"#!/bin/python3\nimport violet\n")
            self.assertEqual((workspace / "python/counter/main.py").read_text(), "# user pending edit\n")

    def test_repair_replaces_capture_before_each_compile(self):
        with tempfile.TemporaryDirectory() as tmp:
            order, captures = [], []

            def inputs(name, language, files):
                order.append("source")
                captures.append(files)

            def compile_app(*args, **kwargs):
                order.append("compile")
                return (False, {}, "fix it", 0) if len(captures) == 1 else (True, {"path": "/test/counter"}, "", 0)

            with patch.object(harness, "_call_nano", side_effect=[(response("import violet\n# first"), 0), (response("import violet\n# repaired"), 0)]), \
                 patch.object(harness, "_run_agent_build", side_effect=compile_app):
                result = harness.build_app_local("Build it in Python", Path(tmp), lang="python", max_repairs=1, on_source_inputs=inputs)
            self.assertTrue(result.ok, result.error)
            self.assertEqual(order, ["source", "compile", "source", "compile"])
            self.assertIn(b"# first", captures[0]["python/counter/main.py"])
            self.assertIn(b"# repaired", captures[1]["python/counter/main.py"])

    def test_fixed_allowlist_excludes_credentials_outputs_and_saves(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp)
            harness._write_app_files(workspace, "counter", "Counter", "rust", [], "fn main() {}")
            for name in [".env", "credentials.json", "secrets.json", "target/result.txt", "saves/progress.json"]:
                path = workspace / "apps/counter" / name
                path.parent.mkdir(exist_ok=True)
                path.write_text("private")
            (workspace / "apps/counter/backend_url.txt").write_text("https://public.example")
            (workspace / "Cargo.lock").write_text("dependency versions")
            files = harness._capture_source_inputs(workspace, "counter", "rust")
            self.assertEqual(set(files), {"apps/counter/src/main.rs", "apps/counter/Cargo.toml", "apps/counter/app.txt", "apps/counter/backend_url.txt", "Cargo.lock"})
            source = workspace / "apps/counter/src/main.rs"
            source.unlink()
            source.symlink_to(workspace / "apps/counter/credentials.json")
            with self.assertRaises(ValueError):
                harness._capture_source_inputs(workspace, "counter", "rust")

    def test_capture_error_stops_before_compile(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(harness, "_call_nano", return_value=(response("import violet"), 0)), \
             patch.object(harness, "_run_agent_build") as compiler:
            def reject(*args):
                raise ValueError("source capture unavailable")
            result = harness.build_app_local("Build it in Python", Path(tmp), lang="python", max_repairs=0, on_source_inputs=reject)
            self.assertFalse(result.ok)
            compiler.assert_not_called()
            self.assertIn("capture exact app source", result.error)

    def test_server_forwards_frozen_inputs_before_success_and_forced_identity(self):
        captured_arguments = {}
        raw = json.dumps({"cmd": "build", "id": 4, "request": "Counter", "lang": "python", "name": "private123", "title": "My Counter"}) + "\n"
        output = io.StringIO()

        def fake_build(*args, **kwargs):
            captured_arguments.update(kwargs)
            kwargs["on_source_inputs"]("private123", "python", {"python/private123/main.py": b"exact"})
            return harness.BuildResult(ok=True, name="private123", title="My Counter", lang="python", path="/test/artifact")

        with patch.object(sys, "argv", ["server", "--workspace", "/test/workspace"]), \
             patch.object(sys, "stdin", io.StringIO(raw)), patch.object(sys, "stdout", output), \
             patch.object(server.os, "getpgrp", return_value=123), patch.object(server.os, "getpid", return_value=123), \
             patch.object(server, "build_app_local", side_effect=fake_build):
            self.assertEqual(server.main(), 0)
        events = [json.loads(line) for line in output.getvalue().splitlines()]
        self.assertEqual([e["ev"] for e in events], ["ready", "source_inputs", "install", "done"])
        self.assertEqual(base64.b64decode(events[1]["files"]["python/private123/main.py"]), b"exact")
        self.assertEqual(captured_arguments["forced_name"], "private123")
        self.assertEqual(captured_arguments["forced_title"], "My Counter")

    def test_forced_existing_package_seeds_exact_source_and_keeps_cargo_edits(self):
        with tempfile.TemporaryDirectory() as tmp:
            workspace = Path(tmp).resolve()
            harness._write_app_files(workspace, "private123", "Counter", "rust", [], "fn main() { /* existing exact source */ }")
            cargo = workspace / "apps/private123/Cargo.toml"
            cargo.write_text(cargo.read_text() + "\n# user metadata retained\n")
            reply = '```json\n{"name":"wrong","title":"Wrong"}\n```\n```rust\nfn main() {}\n```'
            with patch.object(harness, "_call_nano", return_value=(reply, 0)) as model, \
                 patch.object(harness, "_run_agent_build", return_value=(True, {"path": "/test/artifact"}, "", 0)):
                result = harness.build_app_local("Make the button larger", workspace, forced_name="private123", forced_title="Counter", max_repairs=0)
            self.assertTrue(result.ok, result.error)
            self.assertEqual(result.name, "private123")
            self.assertIn("existing exact source", model.call_args.args[1][1]["content"])
            self.assertIn("# user metadata retained", cargo.read_text())

    def test_edit_preserves_manifest_fields_and_merges_caps_for_both_languages(self):
        for language, code, directory in [("rust", "fn main() {}", "apps"), ("python", "import violet", "python")]:
            with self.subTest(language=language), tempfile.TemporaryDirectory() as tmp:
                workspace = Path(tmp)
                app = harness._write_app_files(workspace, "counter", "Counter", language, [], code)
                manifest = app / "manifest.txt"
                manifest.write_text("# owner configuration\ndata: progress.json\ncaps: audio-out # retained comment\ncustom: keep-me\n")
                harness._write_app_files(workspace, "counter", "Counter", language, ["net"], code)
                result = manifest.read_text()
                self.assertIn("data: progress.json\n", result)
                self.assertIn("custom: keep-me\n", result)
                self.assertIn("caps: audio-out net # retained comment\n", result)
                harness._write_app_files(workspace, "counter", "Counter", language, [], code)
                self.assertEqual(manifest.read_text(), result)
                captured = harness._capture_source_inputs(workspace, "counter", language)
                self.assertEqual(captured[f"{directory}/counter/manifest.txt"], result.encode())

    def test_manifest_without_caps_is_retained_when_generator_needs_none(self):
        with tempfile.TemporaryDirectory() as tmp:
            app = harness._write_app_files(Path(tmp), "counter", "Counter", "python", [], "import violet")
            manifest = app / "manifest.txt"
            original = "# keep exact metadata\ndata: saved-count\n"
            manifest.write_text(original)
            harness._write_app_files(Path(tmp), "counter", "Counter", "python", [], "import violet\n# edit")
            self.assertEqual(manifest.read_text(), original)

    def test_forced_root_uses_current_source_not_other_installed_workspace(self):
        with tempfile.TemporaryDirectory() as tmp:
            current, installed = Path(tmp) / "current", Path(tmp) / "installed"
            for root, source in [(current, "# RESTORED CURRENT SOURCE\nimport violet"), (installed, "# OLD INSTALLED SOURCE\nimport violet")]:
                harness._write_app_files(root, "counter", "Counter", "python", [], source)
            with patch.object(harness, "_call_nano", return_value=(response("import violet\n# edited"), 0)) as model, \
                 patch.object(harness, "_run_agent_build", return_value=(True, {"path": "/test/artifact"}, "", 0)):
                result = harness.build_app_local("Change only the heading to Saved total; preserve current behavior.", current, forced_name="counter", max_repairs=0)
            self.assertTrue(result.ok, result.error)
            prompt = model.call_args.args[1][1]["content"]
            self.assertIn("Change only the heading to Saved total; preserve current behavior.", prompt)
            self.assertIn("current project source is the authoritative starting point", prompt)
            self.assertIn("including any source-only restore or unbuilt edits", prompt)
            self.assertIn("RESTORED CURRENT SOURCE", prompt)
            self.assertNotIn("OLD INSTALLED SOURCE", prompt)
            self.assertIn("OLD INSTALLED SOURCE", (installed / "python/counter/main.py").read_text())

    def serve(self, build):
        """The events the companion reads for one build request. `build` stands in for build_app_local."""
        raw = json.dumps({"cmd": "build", "id": 7, "request": "Counter", "lang": "python", "name": "counter"}) + "\n"
        output = io.StringIO()
        with tempfile.TemporaryDirectory() as tmp, patch.object(sys, "argv", ["server", "--workspace", tmp]), \
             patch.object(sys, "stdin", io.StringIO(raw * 2)), patch.object(sys, "stdout", output), \
             patch.object(server.os, "getpgrp", return_value=123), patch.object(server.os, "getpid", return_value=123), \
             patch.object(server, "build_app_local", side_effect=build):
            self.assertEqual(server.main(), 0)
        return [e for e in map(json.loads, output.getvalue().splitlines()) if e["ev"] == "done"]

    def test_failed_build_sends_its_first_errors_to_the_writer_and_the_card(self):
        errors = "error[E0308]: mismatched types\n" + "x" * 9000
        failed = subprocess.CompletedProcess([], 1, json.dumps(
            {"ok": False, "name": "counter", "error": "mismatched types (src/main.rs line 4)"}), errors)
        prompts = []

        def answer(port, messages, **kwargs):
            prompts.append(messages[-1]["content"])
            return response("import violet"), 0

        with tempfile.TemporaryDirectory() as tmp, patch.object(harness, "_call_nano", side_effect=answer), \
             patch.object(harness.subprocess, "run", return_value=failed):
            result = harness.build_app_local("Counter", Path(tmp), lang="python", max_repairs=1)
        self.assertEqual(len(prompts), 2)
        self.assertIn("error[E0308]: mismatched types", prompts[1])
        self.assertLess(len(prompts[1]), 4300)
        done = self.serve(lambda *a, **k: result)[0]
        self.assertTrue(done["summary"].startswith("mismatched types (src/main.rs line 4)\n\nerror[E0308]"))

    def test_missing_toolchain_is_not_written_again(self):
        failed = subprocess.CompletedProcess([], 1, json.dumps({"ok": False, "error": "Install cargo", "setup": True}), "Install cargo")
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(harness, "_call_nano", return_value=(response("import violet"), 0)) as model, \
             patch.object(harness.subprocess, "run", return_value=failed):
            result = harness.build_app_local("Counter", Path(tmp), lang="python", max_repairs=2)
        self.assertFalse(result.ok)
        self.assertEqual(model.call_count, 1)

    def test_slow_or_broken_build_is_reported_and_the_server_stays_up(self):
        with tempfile.TemporaryDirectory() as tmp, \
             patch.object(harness.subprocess, "run", side_effect=subprocess.TimeoutExpired("build", 1)):
            ok, _, error, _ = harness._run_agent_build(Path(tmp), "counter")
        self.assertFalse(ok)
        self.assertIn("still running", error)

        def broken(*args, **kwargs):
            raise OSError("disk full")
        done = self.serve(broken)
        self.assertEqual([e["ok"] for e in done], [False, False])
        self.assertIn("disk full", done[1]["summary"])


if __name__ == "__main__":
    unittest.main()
