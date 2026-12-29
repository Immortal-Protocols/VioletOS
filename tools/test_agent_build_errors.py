"""What a failed app build tells the agent that wrote the app, and the owner."""
import contextlib
import hashlib
import io
import json
from pathlib import Path
import re
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

import agent_build

ROOT = Path(__file__).resolve().parents[1]
HEADER = "# The Violet Agent's app workspace\n[workspace]\nresolver = \"2\"\nmembers = [\"apps/*\"]\n"
WARNING = """warning: unused variable: `x`
 --> apps/one/src/main.rs:3:19
  |
3 | fn unused() { let x = 1; }
  |                   ^ help: if this is intentional, prefix it with an underscore: `_x`

"""
MISMATCH = """error[E0308]: mismatched types
  --> apps/one/src/main.rs:4:31
   |
 4 |         ui.card_stat("Count", *n);
   |            ---------          ^^ expected `&str`, found `i32`
   |            |
   |            arguments to this method are incorrect
   |
note: method defined here
  --> /checkout/apps/lib/violet/src/ui.rs:84:12
"""
TAIL = """
For more information about this error, try `rustc --explain E0308`.
warning: `one` (bin "one") generated 1 warning
error: could not compile `one` (bin "one") due to 1 previous error; 1 warning emitted
"""


def run(work, name):
    """agent_build.py build NAME, in this process: exit status, result line, stderr."""
    out, err = io.StringIO(), io.StringIO()
    with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
        status = agent_build.main(["build", name, str(work)])
    return status, json.loads(out.getvalue().splitlines()[-1]), err.getvalue()


class DiagnoseTests(unittest.TestCase):
    def test_rust_errors_come_first_without_warnings_or_cargo_chatter(self):
        summary, text, count = agent_build.diagnose("   Compiling one v0.1.0\n" + WARNING + MISMATCH + TAIL, "one")
        self.assertEqual(summary, "mismatched types: expected `&str`, found `i32` (src/main.rs line 4)")
        self.assertEqual(count, 1)
        self.assertEqual(text, MISMATCH.rstrip())

    def test_many_errors_keep_the_first_whole_and_count_the_rest(self):
        raw = "\n".join(MISMATCH.replace(":4:31", f":{n}:31") for n in range(1, 101)) + WARNING * 40 + TAIL
        summary, text, count = agent_build.diagnose(raw, "one")
        self.assertEqual(count, 100)
        self.assertIn("(src/main.rs line 1, and 99 more errors)", summary)
        self.assertTrue(text.startswith(MISMATCH.rstrip().replace(":4:31", ":1:31")))
        self.assertLessEqual(len(text), agent_build.MOST_DIAGNOSTICS)
        self.assertRegex(text, r"\[\d+ more errors not shown; fix these first\]$")

    def test_clang_and_linker(self):
        raw = ("phone.c:2:9: warning: unused variable 'q' [-Wunused-variable]\n    2 |     int q;\n"
               "phone.c:3:13: error: use of undeclared identifier 'foo'\n    3 |     return foo;\n      |            ^\n1 error generated.\n")
        summary, text, count = agent_build.diagnose(raw, "cee")
        self.assertEqual((summary, count), ("use of undeclared identifier 'foo' (phone.c line 3)", 1))
        self.assertNotIn("warning", text)
        summary, _, _ = agent_build.diagnose("ld.lld: error: undefined symbol: foo\n>>> referenced by phone.c\n"
                                             "clang: error: linker command failed with exit code 1\n", "cee")
        self.assertEqual(summary, "undefined symbol: foo")

    def test_another_apps_manifest_is_named(self):
        summary, _, _ = agent_build.diagnose(
            "error: no matching package named `serde_yaml` found\nrequired by package `dep v0.1.0 (/w/apps/dep)`\n", "one", Path("/w"))
        self.assertEqual(summary, "no matching package named `serde_yaml` found (from another app in this workspace, dep)")

    def test_unknown_output_and_silence_still_say_something(self):
        self.assertEqual(agent_build.diagnose("\nlld went missing\n", "one")[0], "lld went missing")
        self.assertTrue(agent_build.diagnose("", "one")[0])


class ReportTests(unittest.TestCase):
    def setUp(self):
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.work = Path(temporary.name).resolve()

    def test_cargo_failure_reports_errors_to_both_readers(self):
        app = self.work / "apps/one"
        app.mkdir(parents=True)
        (app / "Cargo.toml").touch()
        cargo = subprocess.CompletedProcess([], 101, "", WARNING * 60 + MISMATCH + WARNING * 60 + TAIL)
        with patch.object(agent_build, "environment", return_value=("cargo", {}, "aarch64")), \
             patch.object(agent_build, "seed_offline_registry"), patch.object(agent_build, "seed_trusted_registry_lock"), \
             patch.object(agent_build.subprocess, "run", return_value=cargo):
            status, result, stderr = run(self.work, "one")
        self.assertEqual((status, result["ok"], result["errors"]), (1, False, 1))
        self.assertIn("line 4", result["error"])
        self.assertEqual(stderr, MISMATCH.rstrip() + "\n")

    def test_python_crash_names_the_error_and_its_line(self):
        app = self.work / "python/crash"
        app.mkdir(parents=True)
        (app / "main.py").write_text("def draw(c):\n    c.text('hi')\n\ndraw(None)\n")
        with patch.object(agent_build, "HOST_PYTHON", sys.executable):
            status, result, stderr = run(self.work, "crash")
        self.assertEqual(status, 1)
        self.assertEqual(result["error"], "AttributeError: 'NoneType' object has no attribute 'text' (main.py line 2)")
        self.assertIn("Traceback", stderr)

    def test_a_refusal_is_a_result_too(self):
        status, result, stderr = run(self.work, "nosuch")
        self.assertEqual((status, result["ok"]), (1, False))
        self.assertIn("no app at apps/nosuch", result["error"])
        self.assertNotIn("setup", result)
        self.assertIn("no app at", stderr)

    def test_a_missing_toolchain_is_not_the_apps_fault(self):
        with patch.object(agent_build, "build", side_effect=agent_build.SetupProblem("Install cargo alongside rustc")):
            status, result, _ = run(self.work, "one")
        self.assertEqual((status, result["setup"], result["error"]), (1, True, "Install cargo alongside rustc"))

    def test_a_game_recipes_compiler_errors_are_kept(self):
        def compile_game(*_):
            code = "import sys; sys.stderr.write(\"src/app.c:7:2: error: expected ';'\\n\"); sys.exit(1)"
            subprocess.run([sys.executable, "-c", code], check=True)

        def build(*_):
            with agent_build.compiler_output() as said:
                try:
                    compile_game()
                except subprocess.CalledProcessError as e:
                    said.seek(0)
                    e.stderr = said.read()
                    raise

        with patch.object(agent_build, "build", side_effect=build):
            _, result, _ = run(self.work, "game")
        self.assertEqual(result["error"], "expected ';' (src/app.c line 7)")

    def test_a_c_app_does_not_break_the_rust_apps_beside_it(self):
        manifest = self.work / "Cargo.toml"
        manifest.write_text(HEADER)
        for app in ("cee", "rusty"):
            (self.work / "apps" / app).mkdir(parents=True)
        (self.work / "apps/rusty/Cargo.toml").touch()
        agent_build.skip_native_neighbours(self.work)
        self.assertEqual(re.findall(r"^exclude = \[(.*)\]", manifest.read_text(), re.M), ['"apps/cee"'])
        once = manifest.read_text()
        agent_build.skip_native_neighbours(self.work)
        self.assertEqual(manifest.read_text(), once)
        (self.work / "apps/cee/Cargo.toml").touch()
        agent_build.skip_native_neighbours(self.work)
        self.assertEqual(manifest.read_text(), HEADER)
        manifest.write_text("# the owner's own\n[workspace]\nmembers = [\"apps/*\"]\n")
        (self.work / "apps/cee/Cargo.toml").unlink()
        agent_build.skip_native_neighbours(self.work)
        self.assertNotIn("exclude", manifest.read_text())


class PinnedRecipeTests(unittest.TestCase):
    def test_the_companion_pins_this_build_script(self):
        """Violet Agent refuses to build West3D with a script it does not know: change the digest with the script."""
        swift = (ROOT / "companion/mac/VioletAgent/West3DPhoneBuild.swift").read_text()
        for path, digest in re.findall(r'\("(tools/\w+\.py)", "([0-9a-f]{64})"\)', swift):
            with self.subTest(path=path):
                self.assertEqual(hashlib.sha256((ROOT / path).read_bytes()).hexdigest(), digest)


if __name__ == "__main__":
    unittest.main()
