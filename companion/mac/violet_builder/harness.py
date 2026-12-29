"""Single-shot + auto-build + targeted-repair local app builder harness for Inkling 2 Mini."""
from __future__ import annotations

import json
import os
import re
import subprocess
import sys
import time
import urllib.error
import urllib.request
from dataclasses import dataclass, field
from pathlib import Path
from typing import Callable

from .linter import lint_and_fix_python, lint_and_fix_rust, parse_model_output, select_language
from .prompts import PYTHON_SYSTEM_PROMPT, RUST_SYSTEM_PROMPT

REPO = Path(__file__).resolve().parents[3]
_STARTER_APPS = frozenset({"example", "tally"})
# A first Rust build compiles violet itself.
BUILD_SECONDS = 180
# What of a failed build goes back to the local model, whose context is small.
MOST_ERROR = 4000
_EDIT_INTENT_RE = re.compile(
    r"\b(update|edit|modify|change|fix|add|remove|improve|tweak|restyle|rename|existing|my)\b",
    re.IGNORECASE,
)


def _read_manifest_caps(app_dir: Path) -> list[str]:
    mf = app_dir / "manifest.txt"
    if not mf.is_file():
        return []
    caps: list[str] = []
    for line in mf.read_text(errors="replace").splitlines():
        clean = line.split("#", 1)[0].strip()
        if clean.startswith("caps:"):
            for word in re.split(r"[\s,]+", clean.split(":", 1)[1].strip()):
                if word and word not in caps:
                    caps.append(word)
    return caps


def find_existing_app(workspace: Path, request: str) -> dict | None:
    """Locate an existing app in workspace when the request asks to edit/update it."""
    text = (request or "").strip()
    if not text:
        return None
    low = text.lower()
    has_edit_intent = bool(_EDIT_INTENT_RE.search(low))
    candidates: list[tuple[int, dict]] = []
    for lang, root_name, entry_rel in (("python", "python", "main.py"), ("rust", "apps", "src/main.rs")):
        root = workspace / root_name
        if not root.is_dir():
            continue
        for app_dir in sorted(root.iterdir()):
            if not app_dir.is_dir():
                continue
            name = app_dir.name
            entry = app_dir / entry_rel
            if not entry.is_file():
                continue
            if name in _STARTER_APPS and not has_edit_intent:
                continue
            title_file = app_dir / "app.txt"
            title = title_file.read_text(errors="replace").strip() if title_file.is_file() else name.title()
            for needle in (name.lower(), title.lower()):
                if len(needle) < 2:
                    continue
                if re.search(rf"(?<![a-z0-9]){re.escape(needle)}(?![a-z0-9])", low):
                    candidates.append((len(needle), {
                        "name": name,
                        "title": title or name.title(),
                        "lang": lang,
                        "code": entry.read_text(errors="replace"),
                        "caps": _read_manifest_caps(app_dir),
                    }))
                    break
    if not candidates:
        return None
    candidates.sort(key=lambda item: item[0], reverse=True)
    return candidates[0][1]


def _existing_named_app(workspace: Path, name: str) -> dict | None:
    """A trusted preallocated package is an exact selection, never a title search."""
    if not re.fullmatch(r"[a-z0-9_-]{1,12}", name):
        raise ValueError("Invalid app package name")
    matches = []
    for language, relative in (("python", f"python/{name}/main.py"), ("rust", f"apps/{name}/src/main.rs")):
        entry = workspace / relative
        if not entry.exists():
            continue
        folder = entry.parent if language == "python" else entry.parent.parent
        for path in (entry, folder / "app.txt", folder / "manifest.txt"):
            if path.exists() and (path.resolve() != path or not path.is_file()):
                raise ValueError("Existing app source must use regular files without links")
        title_file = folder / "app.txt"
        matches.append({"name": name, "title": title_file.read_text().strip() if title_file.is_file() else name,
                        "lang": language, "code": entry.read_text(), "caps": _read_manifest_caps(folder)})
    if len(matches) > 1:
        raise ValueError("Several source languages share this package; select one source before editing")
    return matches[0] if matches else None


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
    summary: str = ""   # the error in one line, when the build tool gave one
    trace: list[dict] = field(default_factory=list)


def _call_nano(port: int, messages: list[dict], *, model: str = "flint", max_tokens: int = 1600,
               temperature: float = 0.0, reasoning_effort: str = "none", timeout: float = 90.0,
               busy_timeout: float = 45.0, on_busy: Callable[[], None] | None = None) -> tuple[str, float]:
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    payload = {
        "model": model,
        "messages": messages,
        "temperature": temperature,
        "max_tokens": max_tokens,
    }
    req = urllib.request.Request(
        url,
        data=json.dumps(payload).encode(),
        headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
    )
    t0 = time.monotonic()
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    busy_deadline = t0 + busy_timeout
    delay = 0.25
    waiting = False
    while True:
        try:
            with opener.open(req, timeout=timeout) as response:
                body = json.load(response)
            break
        except urllib.error.HTTPError as error:
            if error.code != 429:
                error.close()
                raise
            error.close()
            # Inkling runs one native sequence. Voice may still be finishing
            # the turn that submitted this build.
            remaining = busy_deadline - time.monotonic()
            if remaining <= 0:
                raise RuntimeError("Inkling stayed busy. Try the build again when the conversation is idle.") from error
            if not waiting and on_busy is not None:
                on_busy()
            waiting = True
            time.sleep(min(delay, remaining))
            delay = min(delay * 2, 2.0)
    dt = time.monotonic() - t0
    msg = body["choices"][0]["message"]
    content = msg.get("content") or ""
    return content, dt


def _merge_manifest_caps(app_dir: Path, caps: list[str]) -> None:
    """Generation may add capabilities, but must retain the owner's other manifest fields."""
    manifest = app_dir / "manifest.txt"
    text = manifest.read_text() if manifest.exists() else ""
    existing = _read_manifest_caps(app_dir)
    extra = [cap for cap in dict.fromkeys(caps) if cap not in existing]
    if text and not extra:
        return
    merged = [*existing, *extra]
    if not merged:
        return
    lines = text.splitlines(keepends=True)
    for index, line in enumerate(lines):
        clean, separator, comment = line.partition("#")
        if clean.strip().startswith("caps:"):
            ending = "\n" if line.endswith("\n") else ""
            suffix = (" #" + comment.rstrip("\r\n")) if separator else ""
            lines[index] = "caps: " + " ".join(merged) + suffix + ending
            break
    else:
        if lines and not lines[-1].endswith("\n"):
            lines[-1] += "\n"
        lines.append("caps: " + " ".join(merged) + "\n")
    manifest.write_text("".join(lines))


def _write_app_files(workspace: Path, name: str, title: str, lang: str, caps: list[str], code: str) -> Path:
    if lang == "python":
        app_dir = workspace / "python" / name
        app_dir.mkdir(parents=True, exist_ok=True)
        (app_dir / "app.txt").write_text(title + "\n")
        (app_dir / "main.py").write_text(code)
        _merge_manifest_caps(app_dir, caps)
        return app_dir
    else:
        app_dir = workspace / "apps" / name
        (app_dir / "src").mkdir(parents=True, exist_ok=True)
        (app_dir / "app.txt").write_text(title + "\n")
        (app_dir / "src" / "main.rs").write_text(code)
        needs_net = "net" in caps
        dep = 'violet = { workspace = true, features = ["net"] }' if needs_net else 'violet = { workspace = true }'
        cargo_toml = (
            f'[package]\nname = "{name}"\nversion = "0.1.0"\nedition = "2021"\n\n'
            f'[dependencies]\n{dep}\n'
        )
        # An edit owns its existing package/dependency settings. Generation must
        # not replace unrelated user metadata merely because the package is forced.
        if not (app_dir / "Cargo.toml").exists():
            (app_dir / "Cargo.toml").write_text(cargo_toml)
        _merge_manifest_caps(app_dir, caps)
        return app_dir


def _run_agent_build(workspace: Path, name: str, host_python: str = "/opt/homebrew/bin/python3.12") -> tuple[bool, dict, str, float]:
    t0 = time.monotonic()
    cmd = [host_python, str(REPO / "tools/agent_build.py"), "build", name, str(workspace)]
    env = dict(os.environ, VIOLET_HOST_PYTHON=host_python)
    try:
        r = subprocess.run(cmd, cwd=workspace, env=env, capture_output=True, text=True, timeout=BUILD_SECONDS)
    except subprocess.TimeoutExpired:
        return False, {}, f"The build was still running after {BUILD_SECONDS} seconds and was stopped.", time.monotonic() - t0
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
    # agent_build.py puts the errors first and drops the warnings: the start is what a repair needs.
    err = (r.stderr or r.stdout or "build failed").strip()
    return False, meta, err if len(err) <= MOST_ERROR else err[:MOST_ERROR].rstrip() + "\n[more errors not shown]", dt


def _capture_source_inputs(workspace: Path, name: str, lang: str) -> dict[str, bytes]:
    """Read only known compiler inputs, before compiling; never scan a workspace recursively."""
    if not re.fullmatch(r"[a-z0-9_-]{1,12}", name) or lang not in ("rust", "python"):
        raise ValueError("Invalid app source identity")
    root = workspace.resolve()
    directory = f"python/{name}" if lang == "python" else f"apps/{name}"
    paths = [directory + ("/main.py" if lang == "python" else "/src/main.rs"), directory + "/app.txt"]
    if lang == "rust":
        paths.append(directory + "/Cargo.toml")
    for optional in (directory + "/manifest.txt", directory + "/backend_url.txt", "Cargo.lock"):
        if (root / optional).exists():
            paths.append(optional)
    result: dict[str, bytes] = {}
    for relative in paths:
        path = root / relative
        if path.resolve() != path or not path.is_file() or path.stat().st_size > 8 * 1024 * 1024:
            raise ValueError("App source history needs regular source files without links")
        data = path.read_bytes()
        if len(data) > 8 * 1024 * 1024:
            raise ValueError("App source is too large for source history")
        result[relative] = data
    return result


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
    seed_caps: list[str] | None = None,
    max_repairs: int = 2,
    host_python: str = "/opt/homebrew/bin/python3.12",
    extra_check: Callable[[Path, str], tuple[bool, str]] | None = None,
    on_progress: Callable[[str], None] | None = None,
    on_source_inputs: Callable[[str, str, dict[str, bytes]], None] | None = None,
) -> BuildResult:
    """Generate, lint, auto-build, and repair a VioletOS Python or Rust app in minimal turns."""
    t_start = time.monotonic()
    workspace = Path(workspace).resolve()
    existing_lang = None
    if seed_code is None:
        try:
            existing = _existing_named_app(workspace, forced_name) if forced_name is not None else find_existing_app(workspace, request)
        except ValueError as exc:
            return BuildResult(ok=False, name=forced_name or "app", title=forced_title or "App", lang=lang or "rust", error=str(exc))
        if existing is not None:
            forced_name = existing["name"]
            forced_title = forced_title or existing["title"]
            existing_lang = existing["lang"]
            seed_code = existing["code"]
            seed_caps = list(existing["caps"])
    chosen_lang = select_language(request, requested=lang, existing=existing_lang)
    sys_prompt = PYTHON_SYSTEM_PROMPT if chosen_lang == "python" else RUST_SYSTEM_PROMPT

    user_msg = request.strip()
    if forced_name or forced_title:
        user_msg += f"\nUse app name '{forced_name or 'app'}' and title '{forced_title or 'App'}'."
    if seed_code:
        fence = "python" if chosen_lang == "python" else "rust"
        user_msg += (
            "\n\nThe following current project source is the authoritative starting point, "
            "including any source-only restore or unbuilt edits. Apply only the owner's "
            "requested changes. Preserve its other behavior, storage keys and app identity; "
            "do not replace it with an earlier version or infer old behavior from the title."
            f"\n\nExisting source to modify:\n```{fence}\n{seed_code.strip()}\n```"
        )

    messages: list[dict] = [
        {"role": "system", "content": sys_prompt},
        {"role": "user", "content": user_msg},
    ]

    llm_total = 0.0
    build_total = 0.0
    chars_total = 0
    trace: list[dict] = []
    last_name = forced_name or "app"
    last_title = forced_title or "App"
    last_err = ""
    last_summary = ""

    for attempt in range(max_repairs + 1):
        if on_progress:
            on_progress(f"Generating {chosen_lang} app (attempt {attempt + 1})…")
        try:
            effort = "none" if attempt == 0 else "minimal"
            reply, llm_dt = _call_nano(
                port, messages, model=model,
                max_tokens=1800 if chosen_lang == "rust" else 1400,
                reasoning_effort=effort,
                on_busy=(lambda: on_progress("Waiting for local Inkling to finish its current request…"))
                if on_progress is not None else None,
            )
        except Exception as exc:
            last_err, last_summary = f"Local model request failed: {exc}", ""
            trace.append({"attempt": attempt, "phase": "llm", "error": last_err})
            break

        llm_total += llm_dt
        chars_total += len(reply)
        messages.append({"role": "assistant", "content": reply})

        parsed = parse_model_output(reply, chosen_lang, forced_name or last_name, forced_title or last_title)
        name = forced_name or parsed.name
        title = forced_title or parsed.title
        last_name, last_title = name, title

        merged_caps = list(dict.fromkeys([*(seed_caps or []), *parsed.caps]))
        if chosen_lang == "python":
            code, caps, lint_err = lint_and_fix_python(parsed.code, merged_caps)
        else:
            code, caps, lint_err = lint_and_fix_rust(parsed.code, merged_caps)

        if lint_err:
            last_err, last_summary = lint_err, ""
            trace.append({"attempt": attempt, "phase": "lint", "llm_s": round(llm_dt, 2), "error": lint_err})
            messages.append({"role": "user", "content": f"Fix this error and output the complete JSON + code blocks:\n{lint_err}"})
            continue

        _write_app_files(workspace, name, title, chosen_lang, caps, code)
        try:
            source_inputs = _capture_source_inputs(workspace, name, chosen_lang)
            if on_source_inputs is not None:
                on_source_inputs(name, chosen_lang, source_inputs)
        except Exception as exc:
            last_err, last_summary = f"Could not capture exact app source before building: {exc}", ""
            trace.append({"attempt": attempt, "phase": "source", "error": last_err})
            break
        if on_progress:
            on_progress(f"Building {name} ({chosen_lang})…")
        ok, meta, build_err, b_dt = _run_agent_build(workspace, name, host_python=host_python)
        build_total += b_dt

        if ok and extra_check is not None:
            chk_ok, chk_msg = extra_check(workspace, name)
            if not chk_ok:
                ok = False
                build_err = chk_msg

        trace.append({
            "attempt": attempt,
            "phase": "build",
            "ok": ok,
            "llm_s": round(llm_dt, 2),
            "build_s": round(b_dt, 2),
            "chars": len(reply),
            "error": "" if ok else build_err[:300],
        })

        if ok:
            return BuildResult(
                ok=True,
                name=name,
                title=title,
                lang=chosen_lang,
                path=str(meta.get("path", "")),
                bytes=int(meta.get("bytes", 0)),
                total_s=round(time.monotonic() - t_start, 2),
                llm_s=round(llm_total, 2),
                build_s=round(build_total, 2),
                repairs=attempt,
                output_chars=chars_total,
                trace=trace,
            )

        last_err, last_summary = build_err, "" if meta.get("ok") else str(meta.get("error") or "")
        if meta.get("setup"):
            # this Mac lacks a tool: writing the app again cannot help
            break
        messages.append({
            "role": "user",
            "content": f"Build/check failed with:\n{build_err}\n\nFix it and output the complete JSON + {chosen_lang} code blocks.",
        })

    return BuildResult(
        ok=False,
        name=last_name,
        title=last_title,
        lang=chosen_lang,
        total_s=round(time.monotonic() - t_start, 2),
        llm_s=round(llm_total, 2),
        build_s=round(build_total, 2),
        repairs=max_repairs,
        output_chars=chars_total,
        error=last_err,
        summary=last_summary,
        trace=trace,
    )
