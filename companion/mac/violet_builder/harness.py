"""Local app builder for Inkling 2 Mini on the build lane.

A vague spoken ask ("Build a solitaire app for me?") goes through stages, each
one model turn: BRIEF (what to build, as JSON), DESIGN (notes, for games),
CODE (main.py in a fixed structure with the rules in plain functions), TESTS
(the model's own rule tests), then CHECK (tools/agent_build.py, taps on what
the app drew, the tests, and a review of the app against the brief that
rejects a hollow one) and targeted REPAIR turns. An ask that already
spells the app out (quoted labels, a benchmark spec) or asks for Rust is
written in one turn, and a change to an app in the workspace edits its source.
What ships is the best version that was checked; a build that fails puts back
any app it wrote over.

A build is ONE conversation that only grows: the lane keeps a single KV
prefix and reuses it only when a prompt extends the previous one (measured:
a branch from a shared system prompt re-prefills all of it at ~450 tok/s).
"""
from __future__ import annotations

import ast
import json
import os
import re
import shutil
import subprocess
import threading
import time
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

from . import prompts
from .linter import (REQUIRED, apply_edits, calls_and_asserts, fenced_blocks, fix_structure, lint_and_fix_python, lint_and_fix_rust, lint_structure,
                     parse_model_output, route_language, sanitize_name, sets_up_by_hand, split_tests, test_names,
                     tests_with_support, undefined_names, without_definitions)

REPO = Path(__file__).resolve().parents[3]
PROBE = Path(__file__).resolve().parent / "probe.py"

# Output budgets per turn (the lane's cap is 8192).
BRIEF_TOKENS, DESIGN_TOKENS, CODE_TOKENS, TESTS_TOKENS, REPAIR_TOKENS = 700, 1600, 6000, 2000, 3000
# Repair rounds spent on failing rule tests before they become a warning. Measured on Inkling 2 Mini
# without thinking: about half of its failing tests are themselves wrong and it cannot tell which,
# so one round, and a failing test never fails the build (unless none pass at all).
# A test that stopped without exercising the app (probe._broken) never counts: it is dropped (_check),
# after one turn to define a helper it uses that nobody wrote (_write_tests). All of them dropped is
# the warning "untested".
TEST_ROUNDS = 1
# After the checks pass the model is asked which of the brief's behaviours the app cannot do.
# Most of them missing is a hollow app (measured: 6 of 6 for a Deal counter under a Klondike
# brief, 0 of 6 for a real Klondike): it is written again once and reviewed again, and that
# answer stands. A few missing are only a warning: measured on tic tac toe, the one "missing"
# behaviour was the brief's own mistake and adding it broke the game.
REVIEWS, REVIEW_TOKENS = 2, 400
# The lane reads 32768 tokens. Code and word lists run near 2.5 characters a token (measured: 63,000
# characters of a Spanish word list no longer fitted with 4,096 to write).
CONTEXT_TOKENS, CHARS_PER_TOKEN = 31000, 2.4
# Every turn of a build runs at one effort: the effort line sits right after the system prompt in
# Inkling's template, so a repair at another effort would make the lane re-read the whole build.
# "none" (the answer starts at once) is what all of this was measured with.
REPAIR_EFFORT = "none"
BUSY_SECONDS = 900         # how long a build waits for a busy lane (HTTP 429) before giving up
START_SECONDS = 120        # ... and for a lane that is not listening yet (starting, or restarting)

# Failures a build cannot ship with, and how each is said aloud.
HARD = ("model", "reply", "lint", "setup", "build", "crash", "static", "judge", "hollow")
PLAIN = {
    "model": "the local model did not answer",
    "reply": "the model did not write usable code",
    "lint": "the code had a mistake I could not fix",
    "setup": "this Mac is not set up to build it",
    "build": "it would not start",
    "crash": "it kept crashing when tapped",
    "static": "nothing happened when it was tapped",
    "layout": "some of it is drawn in the wrong place",
    "tests": "some of its rules failed my checks",
    "untested": "none of my checks of its rules could run",
    "judge": "it did not do what was asked",
    "hollow": "it did not do what was asked",
    "missing": "it does not do everything yet",
}

# A failed build that no change to the source can fix: the toolchain or the workspace is not set up.
_SETUP_RE = re.compile(r"Install the Rust target first|no matching package named|failed to (load|parse) manifest|"
                       r"failed to select a version|can't find crate for `(std|core)`|could not find `Cargo.toml`|"
                       r"believes it's in a workspace|is not installed on this Mac|^no app at |did not finish in", re.MULTILINE)


@dataclass
class BuildResult:
    ok: bool
    name: str
    title: str
    lang: str
    path: str = ""
    bytes: int = 0
    total_s: float = 0.0
    llm_s: float = 0.0
    build_s: float = 0.0
    repairs: int = 0
    output_chars: int = 0
    error: str = ""
    trace: list[dict] = field(default_factory=list)
    summary: str = ""                 # one spoken sentence: what was made or what went wrong
    warnings: list[str] = field(default_factory=list)
    kind: str = ""
    lines: int = 0
    tests_passed: int = 0
    tests_total: int = 0
    cancelled: bool = False


@dataclass
class Reply:
    text: str = ""
    finish: str = "stop"
    tokens: int = 0
    seconds: float = 0.0
    tok_s: float = 0.0
    prefill_s: float = 0.0


class ModelError(Exception):
    pass


class Cancelled(Exception):
    pass


def _post(url: str, payload: dict, timeout: float) -> tuple[int, dict]:
    req = urllib.request.Request(url, data=json.dumps(payload).encode(),
                                 headers={"Content-Type": "application/json", "Authorization": "Bearer local"})
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    try:
        with opener.open(req, timeout=timeout) as r:
            return r.status, json.load(r)
    except urllib.error.HTTPError as e:
        return e.code, {"error": e.read()[:300].decode(errors="replace")}


_NO_EFFORT: set[int] = set()   # lanes that refuse "reasoning_effort" (they run at their launch effort)


def call_model(port: int, messages: list[dict], *, model: str = "flint", max_tokens: int = 1600,
               effort: str = "none", timeout: float | None = None,
               cancel: threading.Event | None = None, post=_post, sleep=time.sleep, clock=time.monotonic) -> Reply:
    """One chat completion on the lane. A busy lane (429) is waited for, and so is one that is
    not listening yet (for START_SECONDS: it may be loading the model)."""
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    # The native engine decodes greedily: it refuses any temperature but 0.
    payload = {"model": model, "messages": messages, "temperature": 0.0, "max_tokens": max_tokens}
    if port not in _NO_EFFORT:
        payload["reasoning_effort"] = effort
    timeout = timeout or max(120.0, max_tokens / 10)
    t0 = clock()
    delay = 1.0
    while True:
        if cancel is not None and cancel.is_set():
            raise Cancelled()
        box: list = []

        def run():
            try:
                box.append(post(url, payload, timeout))
            except Exception as exc:  # connection refused, timeout, bad JSON
                box.append(exc)

        t = threading.Thread(target=run, daemon=True)
        sent = time.monotonic()
        t.start()
        while t.is_alive():
            t.join(0.2)
            if cancel is not None and cancel.is_set():
                raise Cancelled()   # the lane finishes the turn on its own; nobody reads it
        got = box[0]
        if isinstance(got, Exception):
            if isinstance(got, urllib.error.URLError) and isinstance(got.reason, ConnectionError) \
                    and clock() - t0 < START_SECONDS:
                sleep(2.0)
                continue
            raise ModelError(f"Local model request failed: {got}")
        status, body = got
        if status == 429:
            if clock() - t0 > BUSY_SECONDS:
                raise ModelError("The build lane stayed busy")
            sleep(delay)
            delay = min(delay * 1.6, 8.0)
            continue
        if status == 400 and "reasoning_effort" in payload and "reasoning_effort" in str(body.get("error")):
            _NO_EFFORT.add(port)        # an adapter older than nano_server.py's per-request effort
            del payload["reasoning_effort"]
            continue
        if status != 200:
            raise ModelError(f"Local model answered HTTP {status}: {body.get('error', '')}")
        try:
            choice = body["choices"][0]
            text = choice["message"].get("content") or ""
        except (KeyError, IndexError, TypeError, AttributeError):
            raise ModelError(f"Local model sent no reply: {str(body)[:200]}")
        seconds = time.monotonic() - sent
        tokens = int((body.get("usage") or {}).get("completion_tokens") or 0)
        nano = body.get("nanoattention") or {}
        decode = float(nano.get("decode_seconds") or 0) or seconds
        return Reply(text=text, finish=choice.get("finish_reason") or "stop",
                     tokens=tokens, seconds=seconds, tok_s=round(tokens / decode, 1) if decode else 0.0,
                     prefill_s=round(float(nano.get("prefill_seconds") or 0), 2))


class _Run:
    """One build's model edge, progress callbacks and the per-turn record."""

    def __init__(self, llm, on_progress, on_event, cancel):
        self.llm, self.on_progress, self.on_event, self.cancel = llm, on_progress, on_event, cancel
        self.trace: list[dict] = []
        self.llm_s = self.build_s = 0.0
        self.chars = 0
        self.repairs = 0                            # repair rounds asked of the model
        self.disk: dict[Path, str] = {}             # app folder -> the source this build last wrote there
        self.before: dict[Path, dict | None] = {}   # app folder -> its files before this build touched it
        self.additions = None                       # () -> what the person said since the build began, taken once

    def say(self, phase: str, attempt: int, detail: str) -> None:
        if self.cancel is not None and self.cancel.is_set():
            raise Cancelled()
        if self.on_progress:
            self.on_progress(detail)
        if self.on_event:
            self.on_event({"phase": phase, "attempt": attempt, "detail": detail})

    def ask(self, phase: str, attempt: int, messages: list[dict], ask: str, max_tokens: int, *,
            effort: str = "none") -> tuple[Reply, dict]:
        """One model turn: `ask` and the reply are appended to the conversation. Returns the reply
        and its trace entry (the caller fills in "parser")."""
        if self.cancel is not None and self.cancel.is_set():
            raise Cancelled()
        messages.append({"role": "user", "content": ask})
        if sum(len(m["content"]) for m in messages) / CHARS_PER_TOKEN + max_tokens > CONTEXT_TOKENS:
            # Never send what cannot fit: the lane answers 400 and has then stopped answering at all.
            raise ModelError("the conversation about this app grew longer than the local model can read")
        reply = self.llm(messages, max_tokens=max_tokens, effort=effort, phase=phase)
        messages.append({"role": "assistant", "content": reply.text})
        self.llm_s += reply.seconds
        self.chars += len(reply.text)
        entry = {"phase": phase, "attempt": attempt, "finish_reason": reply.finish, "completion_tokens": reply.tokens,
                 "tok_s": reply.tok_s, "llm_s": round(reply.seconds, 2), "prefill_s": reply.prefill_s,
                 "chars": len(reply.text), "parser": ""}
        self.trace.append(entry)
        return reply, entry


@dataclass
class _App:
    name: str
    title: str
    lang: str = "python"
    caps: list[str] = field(default_factory=list)
    code: str = ""
    tests: str = ""
    kind: str = "form"
    brief: dict = field(default_factory=dict)
    structured: bool = False     # follows the staged program structure (new_state, on_tap, draw, main)
    mode: str = "staged"         # "staged", "direct" (one turn, whole-file repairs) or "edit"
    messages: list[dict] = field(default_factory=list)   # the build's one conversation
    tests_asked: bool = False
    kit: str = ""                # helpers inlined into main.py (prompts.CARDS_KIT)
    test_rounds: int = 0
    layout_rounds: int = 0       # repair rounds spent on drawing mistakes
    relaid: bool = False         # the screen was laid out again from a list of regions
    reviews: int = 0             # times the model was asked which behaviours are missing
    missing: list[str] = field(default_factory=list)     # its last answer
    rewritten: bool = False      # written again from the start since the last review
    missing_asked: bool = False  # the one round to add what the review found missing was spent
    reviewed_again: bool = True  # False after that round: the review is asked once more
    untested: str = ""           # every test written for it was dropped as unable to run: why (a warning)


@dataclass
class _Fail:
    kind: str
    text: str     # for the model
    weight: int = 0     # layout: how much of the screen is wrong (probe.py's severity)


# ---- Files, the workspace's build, the probe ----

_APP_FILES = ("main.py", "src/main.rs", "Cargo.toml", "app.txt", "manifest.txt")


def _app_dir(workspace: Path, lang: str, name: str) -> Path:
    return workspace / ("python" if lang == "python" else "apps") / name


def _app_files(app_dir: Path) -> dict | None:
    """The app's files as text, or None when there is no app there."""
    files = {f: (app_dir / f).read_text() for f in _APP_FILES if (app_dir / f).is_file()}
    return files if "main.py" in files or "src/main.rs" in files else None


def _write_app_files(workspace: Path, name: str, title: str, lang: str, caps: list[str], code: str) -> Path:
    app_dir = _app_dir(workspace, lang, name)
    if lang == "python":
        app_dir.mkdir(parents=True, exist_ok=True)
        (app_dir / "main.py").write_text(code)
    else:
        (app_dir / "src").mkdir(parents=True, exist_ok=True)
        (app_dir / "src" / "main.rs").write_text(code)
        dep = 'violet = { workspace = true, features = ["net"] }' if "net" in caps else 'violet = { workspace = true }'
        (app_dir / "Cargo.toml").write_text(
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n\n[dependencies]\n{dep}\n')
    (app_dir / "app.txt").write_text(title + "\n")
    mf = app_dir / "manifest.txt"
    if caps:
        mf.write_text("caps: " + " ".join(caps) + "\n")
    elif mf.exists():
        mf.unlink()
    return app_dir


def _run_agent_build(workspace: Path, name: str, host_python: str = "/opt/homebrew/bin/python3.12",
                     timeout: float = 60) -> tuple[bool, dict, str, float]:
    t0 = time.monotonic()
    cmd = [host_python, str(REPO / "tools/agent_build.py"), "build", name, str(workspace)]
    env = dict(os.environ, VIOLET_HOST_PYTHON=host_python)
    try:
        r = subprocess.run(cmd, cwd=workspace, env=env, capture_output=True, text=True, timeout=timeout)
    except subprocess.TimeoutExpired:
        return False, {}, f"The build did not finish in {timeout:.0f} s", time.monotonic() - t0
    dt = time.monotonic() - t0
    meta = {}
    for line in reversed(r.stdout.splitlines()):
        line = line.strip()
        if line.startswith("{") and line.endswith("}"):
            try:
                meta = json.loads(line)
                break
            except ValueError:
                pass
    if r.returncode == 0 and meta.get("ok"):
        return True, meta, "", dt
    err = (r.stderr or r.stdout or "build failed").strip()
    return False, meta, err[-1400:], dt


def _run_probe(workspace: Path, name: str, mode: str, host_python: str, tests: str = "") -> dict:
    """probe.py on python/NAME/main.py, the way ./build runs an app: fake screen, scratch data, no network."""
    tmp = workspace / "target/tmp" / f"probe-{name}"
    shutil.rmtree(tmp, ignore_errors=True)
    tmp.mkdir(parents=True)
    out = tmp / "report.json"
    args = [host_python, str(PROBE), mode, str(workspace / "python" / name / "main.py"), str(out)]
    if mode == "tests":
        (tmp / "tests.py").write_text(tests)
        args.append(str(tmp / "tests.py"))
    data = tmp / "data"
    data.mkdir()
    env = dict(os.environ, VIOLET_FAKE="1", VIOLET_FAKE_DATA=str(data), PYTHONPATH=str(workspace / "pylib"),
               PYTHONDONTWRITEBYTECODE="1", TMPDIR=str(tmp))
    env.pop("VIOLET_HOST_SESSION", None)
    try:
        r = subprocess.run(args, cwd=data, env=env, capture_output=True, text=True, timeout=40)
        return json.loads(out.read_text())
    except subprocess.TimeoutExpired:
        return {"error": "The check run did not finish in 40 s (an endless loop?)"}
    except (OSError, ValueError):
        return {"error": "The check run failed:\n" + (r.stderr or "")[-800:]}


def _check(run: _Run, app: _App, workspace: Path, host_python: str, extra_check) -> tuple[list[_Fail], dict, dict]:
    """Everything that can be wrong with the app as written: (failures, build meta, counts)."""
    counts = {"tests_passed": 0, "tests_total": 0}
    if app.kit and prompts.KIT_MARK not in app.code:
        app.code = _inline_kit(app.code, app.kit)
    if app.lang == "python":
        code, caps, err = lint_and_fix_python(fix_structure(app.code) if app.structured else app.code, app.caps)
        err = err or (lint_structure(code) if app.structured else None)
    else:
        code, caps, err = lint_and_fix_rust(app.code, app.caps)
    if err:
        return [_Fail("lint", err)], {}, counts
    app.code, app.caps = code, caps
    app_dir = _app_dir(workspace, app.lang, app.name)
    run.before.setdefault(app_dir, _app_files(app_dir))
    _write_app_files(workspace, app.name, app.title, app.lang, caps, code)
    run.disk[app_dir] = code
    ok, meta, build_err, dt = _run_agent_build(workspace, app.name, host_python, 60 if app.lang == "python" else 600)
    run.build_s += dt
    if not ok:
        setup = _SETUP_RE.search(build_err) and (app.lang == "rust" or "not installed on this Mac" in build_err)
        return [_Fail("setup" if setup else "build", build_err)], meta, counts
    fails: list[_Fail] = []
    if app.lang == "python":
        t0 = time.monotonic()
        report = _run_probe(workspace, app.name, "play", host_python)
        if report.get("error"):
            fails.append(_Fail("crash", report["error"]))
        elif report["crash"]:
            where = f"after a tap at x={report['crash_tap'][0]}, y={report['crash_tap'][1]}" if report["crash_tap"] else "while running"
            if report.get("crash_swipe"):
                (ax, ay), (bx, by) = report["crash_swipe"]
                where = f"during a swipe from x={ax}, y={ay} to x={bx}, y={by} (down, move, up events)"
            fails.append(_Fail("crash", f"The app crashed {where}:\n{report['crash']}"))
        elif not report["started"] or not report["showed"]:
            fails.append(_Fail("static", "The app never " + ("calls s.show()" if report["started"] else "reads violet.events()")
                               + ", so it shows nothing and takes no taps."))
        elif report.get("unshown"):
            fails.append(_Fail("static", f"{report['unshown']} draw() drew a new screen and returned without calling s.show(), so the "
                               "phone still shows the old one (nothing seems to happen). Every path through draw() must end with "
                               "s.show(): look for a return before it."))
        elif (report["taps"] and not report["changed"] and not report["ticks_changed"] and not report.get("swipes_changed")
              and "https_request" not in code):
            fails.append(_Fail("static", f"The screen never changed in {report['taps']} taps on the app's own buttons and "
                               "shapes" + (f" or in {report['swipes']} swipes across them" if report.get("swipes") else "")
                               + ": taps do nothing. Check on_tap's rectangles against what draw() draws."))
        if not fails and app.structured:
            issues = list(report["issues"])
            if not report["header"]:
                issues.append("draw() must call s.header(title) after s.fill()")
            if issues:
                fails.append(_Fail("layout", "Drawing mistakes:\n- " + "\n- ".join(issues),
                                   weight=int(report.get("severity") or len(issues)) + 2 * (not report["header"])))
        if app.tests and not any(f.kind in HARD for f in fails):
            tested = _run_probe(workspace, app.name, "tests", host_python, app.tests)
            failed = tested.get("failed", [])
            # A test that stopped without exercising the app (a helper that exists nowhere, or a call with the
            # wrong arguments or an error of its own before its first call into the app, new_state() aside:
            # probe._broken) never looked at the app: it is thrown away, not held against the build. An error
            # after it called the app (an index into what the app left behind) is a failed test.
            broken = [f for f in failed if f.get("broken")]
            if tested.get("error"):
                broken, failed = [{"name": "tests.py", "error": tested["error"]}], []
                app.tests = ""
            elif broken:
                failed = [f for f in failed if not f.get("broken")]
                app.tests = without_definitions(app.tests, {f["name"] for f in broken})
                app.tests = app.tests if test_names(app.tests) else ""
            if broken:
                run.trace.append({"phase": "tests", "parser": f"dropped {len(broken)} tests that could not run",
                                  "error": "; ".join(f"{f['name']}: {f['error'].strip().splitlines()[-1][:120]}" for f in broken[:4])})
            counts = {"tests_passed": len(tested.get("passed", [])), "tests_total": len(tested.get("passed", [])) + len(failed),
                      "tests_dropped": len(broken)}
            if broken and not counts["tests_total"]:
                # Every test was thrown away: the rules were never checked, and the result says so.
                app.untested = "None of the tests could run:\n" + "\n".join(
                    f"{f['name']}: {f['error'].strip().splitlines()[-1][:160]}" for f in broken[:4])
            elif counts["tests_total"]:
                app.untested = ""
            if failed:
                fails.append(_Fail("tests", "\n\n".join(f"{f['name']} failed:\n{f['error']}{_real_position(app.tests, f)}"
                                                        for f in failed[:3])))
                counts["failed_names"] = [f["name"] for f in failed]
        if app.untested and not app.tests and not any(f.kind in HARD for f in fails):
            fails.append(_Fail("untested", app.untested))
        run.build_s += time.monotonic() - t0
    if extra_check is not None and not any(f.kind in HARD for f in fails):
        chk_ok, chk_msg = extra_check(workspace, app.name)
        if not chk_ok:
            fails.append(_Fail("judge", chk_msg))
    return fails, meta, counts


def _test_funcs(tests: str) -> dict[str, ast.FunctionDef]:
    try:
        return {n.name: n for n in ast.parse(tests).body if isinstance(n, ast.FunctionDef) and n.name.startswith("test_")}
    except SyntaxError:
        return {}


def _real_position(tests: str, failed: dict) -> str:
    """A line for the model when a test that never wrote into the state failed an assert: it cannot call its
    position impossible. Only for an assert: a test that stopped on another error may itself be the mistake."""
    if not failed["error"].strip().splitlines()[-1].startswith("AssertionError"):
        return ""
    func = _test_funcs(tests).get(failed["name"])
    if func is None or sets_up_by_hand(func):
        return ""
    return ("\n(This test only calls the app's functions on a fresh state, so its position is real: the APP is wrong "
            "unless the value the test expects contradicts the brief.)")


def _inline_kit(code: str, kit: str) -> str:
    """main.py with the kit's helpers after its imports (the model was told they are already there)."""
    try:
        tree = ast.parse(code)
    except SyntaxError:
        return code
    lines = code.splitlines()
    at = max((n.end_lineno for n in tree.body if isinstance(n, (ast.Import, ast.ImportFrom))), default=0)
    if not at and tree.body and isinstance(tree.body[0], ast.Expr):
        at = tree.body[0].end_lineno          # after the docstring
    return "\n".join(lines[:at] + ["", kit.rstrip(), ""] + lines[at:]) + "\n"


# ---- Model turns ----

def _json_block(text: str) -> dict:
    for tag, body in fenced_blocks(text):
        if tag.lower() in ("json", ""):
            try:
                got = json.loads(body)
                if isinstance(got, dict):
                    return got
            except ValueError:
                pass
    m = re.search(r"\{.*\}", text or "", re.DOTALL)
    try:
        got = json.loads(m.group(0)) if m else None
    except ValueError:
        got = None
    if isinstance(got, dict):
        return got
    # Nearly JSON (a stray key, a missing brace): take the fields one by one.
    out: dict = {}
    for key in ("name", "title", "kind", "summary"):
        found = re.findall(rf'"{key}"\s*:\s*(?:"[a-z ]*"\s*:\s*)?"((?:[^"\\]|\\.)*)"', text or "")
        if found:
            out[key] = found[0]
    for key in ("caps", "behaviours", "checks"):
        m = re.search(rf'"{key}"\s*:\s*\[(.*?)\]', text or "", re.DOTALL)
        if m:
            out[key] = re.findall(r'"((?:[^"\\]|\\.)*)"', m.group(1))
    return out


def _python_blocks(text: str) -> str:
    blocks = [b for t, b in fenced_blocks(text) if t.lower() in ("python", "py", "")]
    return "\n\n\n".join(b.strip("\n") for b in blocks)


def _runaway(code: str) -> bool:
    """Is this cut-off program a list of data that never ended? Its last 80 lines hold no statement."""
    lines = [l for l in code.splitlines() if l.strip()]
    return len(lines) >= 120 and not any(re.match(r"\s*(def|class|if|for|while|return|elif|else|fn|let|match)\b", l) for l in lines[-80:])


def _write_code(run: _Run, app: _App, ask: str, phase: str, attempt: int, max_tokens: int, again: bool = True) -> str | None:
    """A turn that must return the whole program. A reply cut off at the token cap is continued;
    a reply with no code is recorded as that. Returns the error, or None with app.code set."""
    fence = "python" if app.lang == "python" else "rust"
    reply, entry = run.ask(phase, attempt, app.messages, ask, max_tokens)
    text = reply.text
    parsed = parse_model_output(text, app.lang, app.name, app.title)
    code = parsed.code
    if again and reply.finish == "length" and _runaway(code):
        # Measured (flashcards for Spanish): a word list that went round and round to the token cap, was
        # continued twice, written again and continued, until the conversation no longer fitted the model
        # (228 s, and the lane died). Continuing a list that does not end only makes more of it: keep its
        # start in the conversation and ask for the app again with a short list.
        entry["parser"] = "a list that did not end"
        app.messages[-1]["content"] = text[:1200] + "\n(the list went on like this to the end of the reply)"
        return _write_code(run, app, prompts.RUNAWAY_PROMPT.replace("python", fence), phase, attempt, max_tokens, again=False)
    for _ in range(2):
        if reply.finish != "length" or not code:
            break
        lines = code.rstrip().splitlines()[:-1]          # the last line may be half written
        while lines and not lines[-1].strip():
            lines.pop()
        if not lines:
            break
        entry["parser"] = "truncated, continued"
        reply, entry = run.ask(phase, attempt, app.messages,
                               prompts.CONTINUE_PROMPT.format(last=lines[-1]).replace("python", fence), max_tokens)
        rest = (_python_blocks(reply.text) if app.lang == "python" else parse_model_output(reply.text, "rust").code) or reply.text
        rest_lines = rest.strip("\n").splitlines()
        if rest_lines and rest_lines[0].strip() == lines[-1].strip():
            rest_lines = rest_lines[1:]
        code = "\n".join(lines + rest_lines)
        text = text + "\n" + reply.text
    if not code.strip():
        entry["parser"] = "no code"
        return f"The model's reply held no code (finish: {reply.finish}); it began: {text.strip()[:200]!r}"
    app.code = code
    if reply.finish == "length":
        entry["parser"] = "truncated"
        return f"The reply was cut off after {len(code.splitlines())} lines of code"
    entry["parser"] = "ok"
    app.caps = parsed.caps or app.caps
    if app.mode == "direct" and phase == "code":     # one-turn asks: the reply names the app
        app.name, app.title = parsed.name, parsed.title
    return None


def _brief(run: _Run, app: _App, request: str, forced_name: str | None, forced_title: str | None) -> dict:
    ask = prompts.BRIEF_PROMPT.format(request=request.strip().replace('"', "'"))
    brief: dict = {}
    for attempt in range(2):
        reply, entry = run.ask("brief", attempt, app.messages, ask, BRIEF_TOKENS)
        brief = _json_block(reply.text)
        entry["parser"] = "ok" if brief.get("behaviours") else f"no brief: {reply.text.strip()[:200]!r}"
        if brief.get("behaviours"):
            break
        ask = "That was not the JSON block asked for. Reply with only the ```json block."
    words = re.findall(r"[a-z0-9]+", request.lower())
    skip = ("build", "make", "create", "write", "want", "need", "a", "an", "the", "me", "i", "app", "for", "can", "you", "please")
    fallback = next((w for w in words if w not in skip), "app")
    brief["name"] = forced_name or sanitize_name(str(brief.get("name") or fallback), "app")
    brief["title"] = forced_title or str(brief.get("title") or fallback.title()).strip()[:28]
    brief["kind"] = brief.get("kind") if brief.get("kind") in ("form", "canvas-game", "net") else "form"
    brief["caps"] = [c for c in brief.get("caps") or [] if c in ("net", "audio-out")]
    brief["behaviours"] = [str(b) for b in brief.get("behaviours") or [request.strip()]][:8]
    brief["checks"] = [str(c) for c in brief.get("checks") or []][:6]
    brief["summary"] = str(brief.get("summary") or "").strip()
    return brief


def _tests_of(text: str, app: _App, entry: dict) -> str:
    """tests.py from a reply: its test_ functions and the helpers they need."""
    tests = _python_blocks(text)
    try:
        return tests_with_support(tests, app.code)
    except SyntaxError as exc:
        # Cut off or malformed: keep the definitions that parse.
        good = []
        for chunk in re.split(r"(?m)^(?=def )", tests):
            try:
                compile(chunk, "tests.py", "exec")
                if chunk.startswith("def "):
                    good.append(chunk.strip())
            except SyntaxError:
                pass
        entry["parser"] = f"kept {sum(c.startswith('def test_') for c in good)} tests (SyntaxError line {exc.lineno})"
        try:
            return tests_with_support("\n\n\n".join(good), app.code)
        except SyntaxError:
            return ""


def _write_tests(run: _Run, app: _App, attempt: int) -> None:
    """The model's own rule tests for the brief's checks. Tests that use a name nobody defines (measured:
    a third of builds call a tap-point helper the app does not have) get one turn to define it."""
    ask = prompts.EDIT_TESTS_PROMPT if app.mode == "edit" else prompts.TESTS_PROMPT
    reply, entry = run.ask("tests", attempt, app.messages, ask, TESTS_TOKENS)
    tests = _tests_of(reply.text, app, entry)
    entry["parser"] = entry["parser"] or (f"{len(test_names(tests))} tests" if test_names(tests) else f"no tests: {reply.text.strip()[:200]!r}")
    app.tests = tests if test_names(tests) else ""
    missing = undefined_names(app.tests, app.code + "\n" + app.kit) if app.tests else []
    if missing:
        names = ", ".join(missing[:6])
        reply, entry = run.ask("tests", attempt, app.messages, prompts.TEST_HELPERS_PROMPT.format(names=names), TESTS_TOKENS)
        try:
            patch = tests_with_support(_python_blocks(reply.text), app.code)
            merged, changed, err = apply_edits(app.tests, patch) if patch else (app.tests, [], "no code")
        except SyntaxError as exc:
            merged, changed, err = app.tests, [], f"SyntaxError line {exc.lineno}"
        if not err and test_names(merged):
            app.tests = merged
        entry["parser"] = err or f"defined {', '.join(changed)} for the tests (they used {names})"


def _apply(app: _App, reply: Reply, entry: dict) -> str | None:
    """Put a reply's definitions into the app (and its test_ functions into the tests)."""
    patch = _python_blocks(reply.text)
    if not patch.strip():
        entry["parser"] = "no code"
        return f"The reply held no code; it began: {reply.text.strip()[:200]!r}"
    if reply.finish == "length":
        parts = re.split(r"(?m)^(?=def |[A-Z_]+ = )", patch)
        patch = "".join(parts[:-1]) if len(parts) > 1 else patch     # drop the definition that was cut off
    try:
        app_part, test_part = split_tests(patch)
    except SyntaxError as exc:
        entry["parser"] = f"SyntaxError line {exc.lineno}"
        return f"The fix has a SyntaxError at line {exc.lineno}: {exc.msg}"
    changed: list[str] = []
    refused: list[str] = []
    if app.tests:
        app_part, test_part = _support_to_tests(app, app_part, test_part)
        test_part, refused = _ratchet(app, test_part)
    if app_part:
        code, changed, err = apply_edits(app.code, app_part)
        if err:
            entry["parser"] = err
            return err
        changed = [] if code == app.code else changed
        # New names that nothing mentions leave the app as it was (measured: asked for a green
        # button, the model added ADD_BG = GREEN and nothing else).
        unused = [n for n in changed if n.isidentifier() and n not in REQUIRED and len(re.findall(rf"\b{n}\b", code)) == 1]
        if changed and len(unused) == len(changed):
            entry["parser"] = "unused " + ", ".join(unused)
            return (f"That only added {', '.join(unused)}, which nothing in main.py uses, so the app is unchanged. "
                    "Include the definitions that use it.")
        app.code = code
    if test_part and app.tests:
        tests, names, _ = apply_edits(app.tests, test_part)
        changed += [] if tests == app.tests else names
        app.tests = tests
    entry["parser"] = ("edited " + ", ".join(changed) if changed else "no change") + (
        f"; kept {', '.join(refused)} as written" if refused else "")
    if changed:
        return None
    if refused:
        return (f"{', '.join(refused)} cannot be made to pass by testing less: a corrected test still acts through the same "
                "functions (on_tap stays on_tap) and keeps its asserts. Fix the app function that breaks the rule instead")
    if reply.finish == "length":
        return ("The reply repeated main.py from the top and was cut off before it reached anything that changes. "
                "Send only the definitions that change, the ones the failure names")
    return "The fix changed nothing"


def _fix(run: _Run, app: _App, attempt: int, ask: str, max_tokens: int) -> str | None:
    """A repair turn: the reply's definitions go into the app. A reply cut off at the token cap is continued
    (measured: asked for the definitions that change, the model sent the whole file again, every round, and each
    was cut off before draw(), the function that had to change: 110 s for nothing)."""
    reply, entry = run.ask("repair", attempt, app.messages, ask, max_tokens, effort=REPAIR_EFFORT)
    patch = _python_blocks(reply.text)
    for _ in range(2):
        lines = patch.rstrip().splitlines()[:-1]          # the last line may be half written
        while lines and not lines[-1].strip():
            lines.pop()
        if reply.finish != "length" or not lines:
            break
        entry["parser"] = "truncated, continued"
        reply, entry = run.ask("repair", attempt, app.messages, prompts.CONTINUE_PROMPT.format(last=lines[-1]), max_tokens,
                               effort=REPAIR_EFFORT)
        rest = (_python_blocks(reply.text) or reply.text).strip("\n").splitlines()
        if rest and rest[0].strip() == lines[-1].strip():
            rest = rest[1:]
        patch = "\n".join(lines + rest)
    return _apply(app, Reply(text=f"```python\n{patch}\n```" if patch.strip() else reply.text, finish=reply.finish), entry)


def _support_to_tests(app: _App, app_part: str, test_part: str) -> tuple[str, str]:
    """Move a fix's new definitions that only the tests use (a tap-point helper) from the app part to the tests."""
    if not app_part:
        return app_part, test_part
    try:
        tree, mine = ast.parse(app_part), _bound_top(app.code)
        support = _bound_top(app.tests) - set(_test_funcs(app.tests))
    except SyntaxError:
        return app_part, test_part
    lines = app_part.splitlines()
    tests_text = app.tests + "\n" + test_part
    stay: list[str] = []
    move: list[str] = []
    for node in tree.body:
        a, b = (min([node.lineno] + [d.lineno for d in getattr(node, "decorator_list", [])]) - 1, node.end_lineno)
        name = getattr(node, "name", None) or next((t.id for t in getattr(node, "targets", []) if isinstance(t, ast.Name)), None)
        rest = "\n".join(lines[:a] + lines[b:])
        used = lambda text: bool(name and re.search(rf"\b{re.escape(name)}\b", text))  # noqa: E731
        mover = name and name not in mine and (name in support or (used(tests_text) and not used(app.code) and not used(rest)))
        (move if mover else stay).extend(lines[a:b] + ["", ""])
    return "\n".join(stay).strip(), ("\n".join(move).strip() + "\n\n\n" + test_part).strip()


def _bound_top(code: str) -> set[str]:
    """The names a source defines at its top level."""
    out: set[str] = set()
    for node in ast.parse(code).body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            out.add(node.name)
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            out |= {n.id for n in ast.walk(node) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)}
    return out


def _ratchet(app: _App, test_part: str) -> tuple[str, list[str]]:
    """A failing test may be corrected, not dissolved (measured: told its drop-a-disc test failed, the model
    rewrote the test to skip on_tap and shipped the broken game). A rewritten test that no longer calls an
    app function the original called, or asserts less, is refused: (the test part without it, names refused)."""
    old, new = _test_funcs(app.tests), _test_funcs(test_part)
    try:
        funcs = {n.name for n in ast.parse(app.code).body if isinstance(n, ast.FunctionDef)}
    except SyntaxError:
        return test_part, []
    refused = []
    for name, func in new.items():
        if name in old:
            was, now = calls_and_asserts(old[name]), calls_and_asserts(func)
            if (was[0] & funcs) - now[0] or now[1] < was[1]:
                refused.append(name)
    return (without_definitions(test_part, set(refused)) if refused else test_part), refused


# A quoted label ('Count N', "Reset"), not the apostrophe of "doesn't".
_QUOTED_RE = re.compile(r"(?<![A-Za-z0-9])'[^']{1,40}'(?![A-Za-z])|\"[^\"]{1,40}\"")
_REFERS = ("the", "my", "that", "this", "our", "in", "to", "on", "of", "from",
           "change", "update", "edit", "fix", "modify", "tweak", "improve")
_NEW = ("a", "an", "another", "new", "second", "different")
_GENERIC = ("calculator", "tracker", "counter", "timer", "list", "game", "app", "notes", "simple", "quick")


def _existing_app(request: str, workspace: Path) -> tuple[str, str, str] | None:
    """(name, title, source) of the workspace's Python app this request asks to change, if any.

    A change speaks of the app as something that is there ("the tip calculator", "in tic tac toe",
    "fix grocery list"); "a timer", "another timer" and "like the timer" ask for a new app."""
    low = re.sub(r"[^a-z0-9']+", " ", _QUOTED_RE.sub(" ", request.lower()))
    apps = []
    for main in sorted((workspace / "python").glob("*/main.py")):
        name = main.parent.name
        title = (main.parent / "app.txt").read_text().strip() if (main.parent / "app.txt").exists() else name.title()
        if name != "tally":       # the workspace's own example
            apps.append((name, title, main))
    for name, title, main in apps:
        others = " ".join(t.lower() for n, t, _ in apps if n != name)
        phrases = {name, title.lower()} | {w for w in title.lower().split()
                                           if len(w) >= 5 and w not in _GENERIC and w not in others.split()}
        for phrase in phrases:
            for m in re.finditer(rf"(?<![a-z0-9]){re.escape(phrase)}(?![a-z0-9])", low):
                lead = low[:m.start()].split()
                if "like" in lead[-2:] or "as" in lead[-2:-1]:
                    continue
                if lead and lead[-1] in _REFERS:
                    return name, title, main.read_text()
                # The app's own whole title of two words or more ("make Stock Watch update by itself") is the
                # app that is there, unless a new one is asked for ("a stock watch", "another stock watch").
                if phrase == title.lower() and len(phrase.split()) >= 2 and (not lead or lead[-1] not in _NEW):
                    return name, title, main.read_text()
    return None


def _is_spelled_out(request: str) -> bool:
    """The ask already gives labels or status text in quotes: nothing to work out, write it in one turn."""
    return len(_QUOTED_RE.findall(request)) >= 2


# ---- The build ----

_NO_RUST: set[Path] = set()    # workspaces whose Rust build is not set up (found out by trying)


def build_app_local(
    request: str,
    workspace: Path,
    *,
    port: int = 8080,
    model: str = "flint",
    lang: str | None = None,
    forced_name: str | None = None,
    forced_title: str | None = None,
    seed_code: str | None = None,
    max_repairs: int = 4,
    host_python: str = "/opt/homebrew/bin/python3.12",
    extra_check: Callable[[Path, str], tuple[bool, str]] | None = None,
    on_progress: Callable[[str], None] | None = None,
    on_event: Callable[[dict], None] | None = None,
    cancel: threading.Event | None = None,
    llm: Callable[..., Reply] | None = None,
    additions: Callable[[], list[str]] | None = None,
) -> BuildResult:
    """Build (or change) a VioletOS app for `request` in `workspace` and return what happened.

    on_progress gets a spoken-style sentence per step; on_event the same with its phase and attempt.
    `cancel` stops the build at the next step. `llm(messages, max_tokens=, effort=, phase=) -> Reply`
    replaces the lane (tests). A build that fails leaves the workspace's apps as they were."""
    t_start = time.monotonic()
    workspace = Path(workspace).resolve()
    chosen = lang or route_language(request)
    # Rust picked by a keyword ("bluetooth"), not asked for: Python will do when this Mac cannot build Rust.
    routed = lang is None and chosen == "rust" and not re.search(r"\brust\b", request.lower())
    if routed and workspace in _NO_RUST:
        chosen = "python"
    if llm is None:
        def llm(messages, *, max_tokens, effort, phase):
            return call_model(port, messages, model=model, max_tokens=max_tokens, effort=effort, cancel=cancel)
    run = _Run(llm, on_progress, on_event, cancel)
    run.additions = additions
    app = _App(name=forced_name or "app", title=forced_title or "App", lang=chosen)
    best: dict = {}
    error = ""
    cancelled = False
    try:
        while True:
            app = _App(name=forced_name or "app", title=forced_title or "App", lang=chosen)
            best = {}
            existing = None if (seed_code or forced_name or chosen != "python") else _existing_app(request, workspace)
            if chosen == "python" and (seed_code or existing):
                if existing and not forced_name:
                    app.name, app.title = existing[0], forced_title or existing[1]
                error = _start_edit(run, app, request, seed_code or existing[2])
            elif chosen == "python" and not forced_name and not _is_spelled_out(request):
                error = _start_staged(run, app, request, forced_name, forced_title)
            else:
                error = _start_direct(run, app, request, forced_name, forced_title, seed_code)
            _check_and_repair(run, app, best, workspace, host_python, extra_check, max_repairs, error)
            if not (routed and chosen == "rust" and any(f.kind == "setup" for f in best.get("fails", []))):
                break
            _NO_RUST.add(workspace)
            _put_back(run, workspace, host_python, rebuild=False)
            chosen = "python"
    except Cancelled:
        cancelled = True
        error = "Cancelled"
    except ModelError as exc:
        error = str(exc)
        run.trace.append({"phase": "model", "error": error})
        if not best.get("meta"):
            best["fails"] = [_Fail("model", error)]

    name, title = best.get("name", app.name), best.get("title", app.title)
    app_dir = _app_dir(workspace, chosen, name)
    if best.get("meta") and run.disk.get(app_dir) != best["code"] and not cancelled:
        # The last version checked was not the best one (a fix that made it worse): build the best again.
        _write_app_files(workspace, name, title, chosen, best["caps"], best["code"])
        run.disk[app_dir] = best["code"]
        built, meta, _, dt = _run_agent_build(workspace, name, host_python, 60 if chosen == "python" else 600)
        run.build_s += dt
        best["meta"] = meta if built else {}
    try:        # the whole exchange, for whoever wonders why a build came out as it did
        log = workspace / "target/tmp"
        log.mkdir(parents=True, exist_ok=True)
        (log / f"build-{name}.json").write_text(json.dumps({"request": request, "messages": app.messages, "trace": run.trace}, indent=1))
    except OSError:
        pass
    fails: list[_Fail] = best.get("fails", [])
    hard = [f for f in fails if f.kind in HARD]
    counts = best.get("counts", {})
    if counts.get("tests_total", 0) >= 2 and counts.get("tests_passed", 0) == 0:
        hard += [f for f in fails if f.kind == "tests"]     # no rule holds: not the app that was asked for
    meta = best.get("meta", {})
    ok = bool(meta.get("path")) and not hard and not cancelled
    if not ok:
        _put_back(run, workspace, host_python)
    elif app.mode == "staged" or (app.mode == "edit" and best.get("tests")):
        tests = app_dir / "tests.py"
        tests.write_text(best["tests"]) if best.get("tests") else tests.unlink(missing_ok=True)
    warnings = [PLAIN[f.kind] for f in fails] if ok else []
    said = str(app.brief.get("summary") or "").strip().rstrip(".")
    title = "the app" if title == "App" and not forced_title else title      # it failed before it had a name
    # Said aloud: what was seen (layout). Its own tests and its own review are too often the wrong side.
    spoken = [w for w in warnings if w not in (PLAIN["tests"], PLAIN["untested"], PLAIN["missing"])]
    if cancelled:
        summary = f"I stopped building {title}."
    elif ok and app.mode == "edit":
        summary = f"I changed {title} as you asked" + (f", but {spoken[0]}" if spoken else "") + "."
    elif ok:
        summary = f"{title} is ready" + (f": {said[:1].lower() + said[1:]}" if said else "") + (f", but {spoken[0]}" if spoken else "") + "."
    else:
        summary = f"I couldn't finish {title}: {PLAIN[(hard or [_Fail('model', '')])[0].kind]}."
    return BuildResult(
        ok=ok, name=name, title=best.get("title", app.title), lang=chosen,
        path=str(meta.get("path", "")) if ok else "", bytes=int(meta.get("bytes", 0)) if ok else 0,
        total_s=round(time.monotonic() - t_start, 2), llm_s=round(run.llm_s, 2), build_s=round(run.build_s, 2),
        repairs=run.repairs, output_chars=run.chars,
        error="" if ok else (hard[0].text if hard else error or "The build did not produce an app")[:1400],
        trace=run.trace, summary=summary, warnings=warnings, kind=app.kind,
        lines=len(best.get("code", app.code).splitlines()), tests_passed=counts.get("tests_passed", 0),
        tests_total=counts.get("tests_total", 0), cancelled=cancelled)


def _put_back(run: _Run, workspace: Path, host_python: str, rebuild: bool = True) -> None:
    """Undo a failed build's writes over apps that were there before it: their files, and (by
    building them again) the files the phone installs. A new app's failed source stays to be read."""
    for app_dir, files in run.before.items():
        if files is None or app_dir not in run.disk:
            continue
        for f in _APP_FILES:
            (app_dir / f).write_text(files[f]) if f in files else (app_dir / f).unlink(missing_ok=True)
        del run.disk[app_dir]
        if rebuild:
            run.build_s += _run_agent_build(workspace, app_dir.name, host_python, 60 if "main.py" in files else 600)[3]


def _start_staged(run: _Run, app: _App, request: str, forced_name, forced_title) -> str | None:
    """BRIEF, DESIGN (games) and CODE for a vague Python ask. Returns the code turn's error, if any."""
    app.messages = [{"role": "system", "content": prompts.APP_SYSTEM_PROMPT}]
    app.structured = True
    run.say("brief", 0, "Working out what the app needs.")
    app.brief = _brief(run, app, request, forced_name, forced_title)
    app.name, app.title, app.kind, app.caps = app.brief["name"], app.brief["title"], app.brief["kind"], app.brief["caps"]
    said = " ".join([request, app.title, *app.brief["behaviours"]]).lower()
    kit_doc = ""
    if re.search(r"\b(solitaire|klondike|playing cards?|deck of cards|card game|blackjack|poker)\b", said):
        app.kit, kit_doc = prompts.CARDS_KIT, prompts.CARDS_KIT_DOC
    if app.kind == "canvas-game":
        run.say("design", 0, f"Designing {app.title}.")
        reply, entry = run.ask("design", 0, app.messages, kit_doc + prompts.DESIGN_PROMPT, DESIGN_TOKENS)
        entry["parser"] = "notes" if reply.text.strip() else "empty"
        kit_doc = prompts.CARDS_KIT_REMINDER if app.kit else ""
    run.say("code", 0, f"Writing {app.title}.")
    # What the person went on to say while the brief was being worked out ("I like Meta and NVIDIA"):
    # part of this app from its first line, not a change made to it afterwards.
    said_since = [a.strip() for a in (run.additions() if run.additions else []) if a.strip()]
    more = ("While you were deciding, the person added: " + " ".join(f'"{a}"' for a in said_since)
            + " Include that.\n\n") if said_since else ""
    if said_since:
        run.trace.append({"phase": "additions", "parser": f"{len(said_since)} folded into the code turn"})
    return _write_code(run, app, kit_doc + prompts.CODE_PROMPT.format(title=app.title, more=more), "code", 0, CODE_TOKENS)


def _start_direct(run: _Run, app: _App, request: str, forced_name, forced_title, seed_code) -> str | None:
    """One turn with the pinned one-shot prompt: Rust, and asks that spell the app out."""
    user = request.strip()
    if forced_name or forced_title:
        user += f"\nUse app name '{forced_name or 'app'}' and title '{forced_title or 'App'}'."
    if seed_code:
        user += f"\n\nExisting source to modify:\n```{'python' if app.lang == 'python' else 'rust'}\n{seed_code.strip()}\n```"
    app.mode = "direct"
    app.messages = [{"role": "system", "content": prompts.PYTHON_SYSTEM_PROMPT if app.lang == "python" else prompts.RUST_SYSTEM_PROMPT}]
    app.brief = {"request": request.strip(), "summary": ""}
    run.say("code", 0, f"Writing the {'Rust ' if app.lang == 'rust' else ''}app.")
    err = _write_code(run, app, user, "code", 0, 1800 if app.lang == "rust" else 1400)
    app.name, app.title = forced_name or app.name, forced_title or app.title
    return err


def _start_edit(run: _Run, app: _App, request: str, source: str) -> str | None:
    """Change an existing Python app: the model returns only the definitions that change."""
    app.code = source.rstrip() + "\n"
    app.structured = lint_structure(app.code) is None
    app.mode = "edit"
    app.brief = {"request": request.strip(), "summary": ""}
    app.messages = [{"role": "system", "content": prompts.APP_SYSTEM_PROMPT if app.structured else prompts.PYTHON_SYSTEM_PROMPT}]
    run.say("code", 0, f"Changing {app.title}.")
    ask = prompts.EDIT_PROMPT.format(title=app.title, name=app.name, code=app.code.rstrip(), request=request.strip().replace('"', "'"))
    reply, entry = run.ask("code", 0, app.messages, ask, CODE_TOKENS)
    return _apply(app, reply, entry)


def _review(run: _Run, app: _App, attempt: int) -> list[str]:
    """Ask which of the brief's behaviours the app as written cannot do. The checks above only
    see that taps change the screen; a counter sold as a card game passes them."""
    behaviours = app.brief.get("behaviours") or []
    listing = "\n".join(f"{i}. {b}" for i, b in enumerate(behaviours, 1))
    reply, entry = run.ask("review", attempt, app.messages, prompts.REVIEW_PROMPT.format(behaviours=listing), REVIEW_TOKENS)
    missing = []
    for m in re.finditer(r"(?m)^\W*(\d+)\W+(DONE|MISSING)\b\W*(.*)$", reply.text):
        if m.group(2) == "MISSING" and 1 <= int(m.group(1)) <= len(behaviours):
            missing.append(behaviours[int(m.group(1)) - 1] + (f" ({m.group(3).strip()})" if m.group(3).strip() else ""))
    entry["parser"] = f"{len(missing)} of {len(behaviours)} missing"
    return missing


def _check_and_repair(run: _Run, app: _App, best: dict, workspace: Path, host_python: str, extra_check,
                      max_repairs: int, error: str | None) -> None:
    """CHECK and REPAIR until the app passes or the rounds run out. `best` is the best version
    seen so far (it survives a model error); build_app_local leaves that one built."""
    stuck = unusable = 0
    regenerated = False
    undone = ""
    asked, tests_again = "", False  # the kind of failure the last repair was asked to fix
    current: list[_Fail] = []      # what the last check found wrong with app.code as it is now
    checked: set[tuple[str, str]] = set()
    fence = "python" if app.lang == "python" else "rust"
    for attempt in range(max_repairs + 2):     # the last one is only for what the review found missing
        unusable = unusable + 1 if error else 0
        if error:
            fails, meta, counts = [_Fail("reply", error)], {}, {}
        elif (app.code, app.tests) in checked:
            break               # a version that was checked before (measured: it moves a keypad back and forth)
        else:
            run.say("check", attempt, f"Testing {app.title}.")
            if app.structured:
                app.code = fix_structure(app.code)
            checked.add((app.code, app.tests))
            if app.mode in ("staged", "edit") and app.structured and not app.tests_asked and lint_structure(app.code) is None:
                app.tests_asked = True
                _write_tests(run, app, attempt)
            fails, meta, counts = _check(run, app, workspace, host_python, extra_check)
            checked.add((app.code, app.tests))
            if app.mode == "staged" and not any(f.kind in HARD for f in fails):
                if app.reviews == 0 or (app.rewritten and app.reviews < REVIEWS) or not app.reviewed_again:
                    app.reviews += 1
                    app.rewritten, app.reviewed_again = False, True
                    app.missing = _review(run, app, attempt)
                if app.missing:
                    hollow = 2 * len(app.missing) > len(app.brief["behaviours"])     # most of what was asked for
                    fails.insert(0, _Fail("hollow" if hollow else "missing", "- " + "\n- ".join(app.missing)))
            current = fails
        run.trace.append({"phase": "check", "attempt": attempt, "ok": not fails,
                          "fails": [f.kind for f in fails], "error": fails[0].text[:300] if fails else "", **counts})
        # Best first: no hard failure, then the least wrong on the screen (that was seen; the model's own
        # tests and review are opinions. Measured: a fix that put a keypad back on the screen and left one
        # missing glyph tied with the version it fixed, and was thrown away), then fewer failures, then
        # more tests passing.
        score = (not any(f.kind in HARD for f in fails), -sum(max(f.weight, 1) for f in fails if f.kind == "layout"),
                 -len(fails), counts.get("tests_passed", 0))
        if not best or score > best["score"]:
            best.update(score=score, fails=fails, meta=meta, counts=counts, code=app.code, tests=app.tests,
                        caps=list(app.caps), name=app.name, title=app.title)
            stuck, undone = 0, ""
        else:
            stuck += 1
            if error and current and best.get("meta") and score < best["score"]:
                # A reply that could not be used changed nothing: go on from the version it was asked to fix
                # (which may be a later one than the best: half fixed, and no worse).
                undone = f"That reply could not be used ({error}). "
                fails = current
                if asked == "tests" and not tests_again and "testing less" in error:   # told why, it gets the round again
                    tests_again = True
                    app.test_rounds -= 1
            elif best.get("meta") and score < best["score"]:    # a fix that made it worse: back to the best version
                undone = f"That change made it worse ({fails[0].text[:200]}), so it was undone. "
                app.code, app.tests, app.caps = best["code"], best["tests"], list(best["caps"])
                fails = current = best["fails"]
            else:
                undone = "That did not fix it. "
        # What to fix next. Failing rule tests get their rounds and then stay a warning; so does a
        # behaviour the review found missing, and the last review of a hollow app stands.
        fail = next((f for f in fails if not (f.kind == "tests" and app.test_rounds >= TEST_ROUNDS)
                     and f.kind not in ("missing", "untested") and not (f.kind == "hollow" and app.reviews >= REVIEWS)), None)
        if fail is None and not app.missing_asked and not error:
            # Everything else passes and the review names a thing or two the app does not do (measured: a
            # stock tracker that fetched prices on Refresh and never on opening): one round to add them,
            # kept only if the app is no worse for it.
            fail = next((f for f in fails if f.kind == "missing"), None)
        if fail is None or fail.kind == "setup" or attempt > max_repairs or (attempt == max_repairs and fail.kind != "missing") \
                or (unusable >= 2 and best.get("meta")):
            break               # passed, nothing the model can fix, out of rounds, or it keeps sending a fix that cannot be used
        app.test_rounds += fail.kind == "tests"
        asked = fail.kind
        run.repairs += 1
        run.say("repair", attempt + 1, f"Fixing {app.title}: {PLAIN[fail.kind]}.")
        if app.mode == "direct":
            name, title = app.name, app.title
            error = _write_code(run, app, f"Build/check failed with:\n{fail.text}\n\nFix it and output the complete JSON + {fence} code blocks.",
                                "repair", attempt + 1, 2400 if app.lang == "rust" else 2000)
            app.name, app.title = name, title
            if not error and app.messages[-1]["content"] == app.messages[-3]["content"]:
                run.trace[-1]["parser"] = "the same code again"
                break           # it answers a failure with what it wrote before: more rounds would be the same
        elif fail.kind == "missing":
            app.missing_asked, app.reviewed_again = True, False
            error = _fix(run, app, attempt + 1, prompts.MISSING_PROMPT.format(failure=fail.text), REPAIR_TOKENS)
        elif app.mode == "staged" and fail.kind == "reply" and (not app.code.strip() or "cut off" in fail.text):
            ask = prompts.NO_CODE_PROMPT if not app.code.strip() else prompts.COMPACT_PROMPT.format(lines=350)
            error = _write_code(run, app, ask, "code", attempt + 1, CODE_TOKENS)
        elif app.mode == "staged" and not regenerated and fail.kind in HARD and (
                fail.kind == "hollow" or stuck >= 2 or (fail.kind == "lint" and attempt >= 1)):
            regenerated = app.rewritten = True
            app.tests, app.tests_asked = "", False
            failure = "It does not do most of what was asked. Missing:\n" + fail.text if fail.kind == "hollow" else fail.text
            error = _write_code(run, app, prompts.REGENERATE_PROMPT.format(failure=failure[:900]), "repair", attempt + 1, CODE_TOKENS)
        elif app.mode in ("staged", "edit") and app.structured and fail.kind == "layout" and app.layout_rounds and not app.relaid \
                and re.search(r"outside the 720x1600|painted over|overlap|over the header", fail.text):
            # One fix did not put things where they fit (measured: a 4-row key grid the model took for 2 rows,
            # nudged up 20 px a round; a keypad under a results panel, sent back four times with the same
            # numbers): lay the screen out again from a list of regions with their arithmetic.
            app.relaid = True
            app.layout_rounds += 1
            error = _fix(run, app, attempt + 1, undone + prompts.LAYOUT_PROMPT.format(failure=fail.text), CODE_TOKENS)
        else:
            ask = {"tests": prompts.REPAIR_TESTS_PROMPT, "reply": prompts.REPLY_PROMPT,
                   "layout": prompts.DRAWING_PROMPT}.get(fail.kind, prompts.REPAIR_PROMPT)
            undone = "" if fail.kind == "reply" else undone
            # The functions whose lines drew the mistakes (the probe names them), so the fix is those and not the file.
            where = list(dict.fromkeys(re.findall(r"line \d+, in ([a-z_]\w*):", fail.text)))
            names = ", ".join(n for n in where if n != "main") or "draw"
            app.layout_rounds += fail.kind == "layout"
            error = _fix(run, app, attempt + 1, undone + ask.format(failure=fail.text, names=names), REPAIR_TOKENS)
        said = [m["content"] for m in app.messages if m["role"] == "assistant"]
        if len(said) >= 2 and said[-1] == said[-2]:
            # Word for word what it sent before (measured: the same 123 characters four times, and the same
            # layout fix twice): another round would be the same. Ship the best version there is.
            run.trace.append({"phase": "repair", "attempt": attempt + 1, "parser": "the same reply again: stopped"})
            break
