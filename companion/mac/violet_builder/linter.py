"""Pre-flight static linter, parser, and auto-fixer for generated Python and Rust apps."""
from __future__ import annotations

import ast
import json
import re
from dataclasses import dataclass


@dataclass
class ParsedOutput:
    name: str
    title: str
    lang: str
    caps: list[str]
    code: str


# A fence the reply never closed (cut off at the token cap) still counts: its body runs to the end.
_FENCE_RE = re.compile(r"```([a-zA-Z0-9_-]*)[ \t]*\n(.*?)(?:```|\Z)", re.DOTALL)
_SLUG_RE = re.compile(r"[^a-z0-9_-]+")


def sanitize_name(raw: str, fallback: str = "app") -> str:
    slug = _SLUG_RE.sub("", (raw or "").lower().replace(" ", "-"))[:12].strip("-_")
    return slug or fallback[:12]


def fenced_blocks(text: str) -> list[tuple[str, str]]:
    """Every (tag, body) code fence of a reply, the last one closed or not."""
    return [(tag, body) for tag, body in _FENCE_RE.findall(text or "") if body.strip()]


def parse_model_output(text: str, default_lang: str, fallback_name: str = "app", fallback_title: str = "App") -> ParsedOutput:
    """Extract META JSON + CODE block from a single-shot Inkling response."""
    blocks = fenced_blocks(text)
    meta: dict = {}
    code = ""
    lang = default_lang

    for tag, body in blocks:
        t = tag.strip().lower()
        b = body.strip()
        if t == "json" and not meta:
            try:
                parsed = json.loads(b)
                if isinstance(parsed, dict):
                    meta = parsed
            except ValueError:
                pass
        elif t in ("python", "py"):
            code = b
            lang = "python"
        elif t in ("rust", "rs"):
            code = b
            lang = "rust"
        elif not code and ("import violet" in b or "def " in b or "fn main" in b):
            code = b
            if "fn main" in b:
                lang = "rust"
            elif "import violet" in b or "ui.run(" in b:
                lang = "python"

    # Fallback if model emitted raw code without fences
    if not code and text:
        stripped = text.strip()
        if "fn main" in stripped:
            code = stripped
            lang = "rust"
        elif "import violet" in stripped or "ui.run(" in stripped:
            code = stripped
            lang = "python"

    name = sanitize_name(str(meta.get("name") or fallback_name), fallback_name)
    title = str(meta.get("title") or fallback_title).strip() or fallback_title
    raw_caps = meta.get("caps") or []
    caps = [str(c).strip() for c in raw_caps if str(c).strip() in ("net", "mic", "camera", "audio-out", "bluetooth")]
    return ParsedOutput(name=name, title=title, lang=lang, caps=caps, code=code)


VIOLET_NAMES = ("BACKGROUND", "PANEL", "INK", "MUTED", "ACCENT", "GREEN", "RED", "BLACK", "WHITE", "rgb")
STDLIB = ("random", "math", "copy", "time", "json", "datetime", "itertools")


def lint_and_fix_python(code: str, caps: list[str]) -> tuple[str, list[str], str | None]:
    """Deterministically fix common Inkling Python slips before spawning build_python."""
    if not code.strip():
        return code, caps, "Empty Python source"

    fixed = code.strip() + "\n"

    # 1. Auto-inject missing `import violet` (prevented ledger/dispatch failures in PR #131)
    has_import_violet = bool(re.search(r"(?m)^\s*import\s+violet\b", fixed))
    has_from_violet = bool(re.search(r"(?m)^\s*from\s+violet\s+import\b", fixed))
    if not has_import_violet and not has_from_violet:
        header = "#!/bin/python3\nimport violet\nfrom violet import ui, Journal\n\n"
        fixed = header + re.sub(r"^#!/bin/python3\s*\n", "", fixed)
    elif not has_import_violet and re.search(r"\bviolet\.", fixed):
        fixed = re.sub(r"(?m)^(from\s+violet\s+import\b)", "import violet\n\\1", fixed, count=1)

    if not fixed.startswith("#!/bin/python3"):
        fixed = "#!/bin/python3\n" + fixed

    # 2. Auto-detect required capabilities
    caps_out = list(dict.fromkeys(caps))
    if "https_request" in fixed and "net" not in caps_out:
        caps_out.append("net")
    if ("violet.beep(" in fixed or "violet.play(" in fixed
            or re.search(r"(?m)^from\s+violet\s+import\b.*\b(beep|play)\b", fixed)) and "audio-out" not in caps_out:
        caps_out.append("audio-out")

    # 3. Fast AST syntax validation
    try:
        module = ast.parse(fixed, "main.py")
        # 4. Names of violet and modules of the standard library used without their import (measured:
        # WHITE drawn with and never imported, in two builds of seven; each cost a repair round).
        missing = undefined_names(fixed, "")
        lines = [f"from violet import {', '.join(n for n in missing if n in VIOLET_NAMES)}"] * any(n in VIOLET_NAMES for n in missing)
        lines += [f"import {n}" for n in missing if n in STDLIB]
        if lines:
            at = next((n.end_lineno for n in module.body if isinstance(n, (ast.Import, ast.ImportFrom))), 1)
            body = fixed.splitlines()
            fixed = "\n".join(body[:at] + lines + body[at:]) + "\n"
            module = ast.parse(fixed, "main.py")
        if not any(not isinstance(node, (ast.Import, ast.ImportFrom, ast.Pass)) for node in module.body):
            return fixed, caps_out, "Missing app implementation: output a complete runnable app"
    except SyntaxError as exc:
        return fixed, caps_out, f"SyntaxError at line {exc.lineno}: {exc.msg}"

    net = re.search(r"(?m)^\s*(?:import|from)\s+(urllib|requests|socket|http\.client|httpx|aiohttp|ssl)\b", fixed)
    if net:
        return fixed, caps_out, (f"main.py imports {net.group(1)}, which the phone does not allow. The only way to the internet is "
                                 "status, body = violet.https_request(\"GET\", url) (body is bytes; it raises OSError when "
                                 "offline). Remove that import and use violet.https_request.")
    return fixed, caps_out, None


def lint_and_fix_rust(code: str, caps: list[str]) -> tuple[str, list[str], str | None]:
    """Deterministically validate and fix common Rust slips before spawning cargo."""
    if not code.strip():
        return code, caps, "Empty Rust source"

    fixed = code.strip() + "\n"
    if "fn main" not in fixed:
        return fixed, caps, "Missing fn main() in Rust source"

    caps_out = list(dict.fromkeys(caps))
    if ("violet::http" in fixed or "http::get" in fixed or "http::post" in fixed) and "net" not in caps_out:
        caps_out.append("net")

    return fixed, caps_out, None


def route_language(request: str) -> str:
    """Python unless Rust is asked for or the app needs what only Rust has (60 fps drawing, Bluetooth, the camera).

    The name of a game is not such a need: a Rust app is only checked to compile, while a Python one is
    played, tested and reviewed, and a game that moves a few times a second is well within Python."""
    low = request.lower()
    if re.search(r"\brust\b", low):
        return "rust"
    if re.search(r"\bpython\b", low):
        return "python"
    if any(k in low for k in ("60fps", "60 fps", "bluetooth", "ble ", "camera")):
        return "rust"
    return "python"


# ---- Staged builds: structure and targeted edits ----

REQUIRED = ("new_state", "on_tap", "draw", "main")


def lint_structure(code: str) -> str | None:
    """The staged prompt's program structure, which the behaviour checks rely on."""
    try:
        tree = ast.parse(code)
    except SyntaxError as exc:
        return f"SyntaxError at line {exc.lineno}: {exc.msg}"
    funcs = [n for n in tree.body if isinstance(n, ast.FunctionDef)]
    missing = [n for n in REQUIRED if n not in {f.name for f in funcs}]
    if missing:
        return "main.py must define " + ", ".join(f"{n}()" for n in missing) + " at the top level (the program structure)"
    # A body of only `...` or `pass` (after a docstring): the model left the function for later.
    empty = [f.name for f in funcs if all(
        isinstance(b, ast.Pass) or (isinstance(b, ast.Expr) and isinstance(b.value, ast.Constant)) for b in f.body)]
    if empty:
        return ("These functions are placeholders with no code: " + ", ".join(f"{n}()" for n in empty)
                + ". Write each of them in full.")
    return None


def fix_structure(code: str) -> str:
    """The two slips of the program structure that need no model turn: the event loop written under
    `if __name__ == "__main__":` instead of in main(), and a main() that nothing calls. And a colour
    written as "#RRGGBB" (measured: a stock tracker's white button label, a crash and two repair
    rounds): colours are numbers, so it becomes the number."""
    code = re.sub(r"""(["'])#([0-9A-Fa-f]{6})\1""", lambda m: "0xFF" + m.group(2).upper(), code)
    try:
        tree = ast.parse(code)
    except SyntaxError:
        return code
    funcs = {n.name for n in tree.body if isinstance(n, ast.FunctionDef)}
    guard = next((n for n in tree.body if isinstance(n, ast.If) and "__name__" in ast.unparse(n.test) and not n.orelse), None)
    lines = code.splitlines()
    if "main" not in funcs and guard is not None and len(funcs & set(REQUIRED)) == 3:
        body = lines[guard.body[0].lineno - 1:guard.end_lineno]
        lines[guard.lineno - 1:guard.end_lineno] = ["def main():"] + body + ["", "", 'if __name__ == "__main__":', "    main()"]
    elif "main" in funcs and not any(isinstance(x, ast.Name) and x.id == "main" for n in tree.body
                                     if not isinstance(n, (ast.FunctionDef, ast.ClassDef)) for x in ast.walk(n)):
        lines += ["", "", 'if __name__ == "__main__":', "    main()"]
    else:
        return code
    return "\n".join(lines).rstrip() + "\n"


def _named(tree: ast.Module) -> dict[str, ast.stmt]:
    """Top-level definitions by name: functions, classes and single-name assignments."""
    out: dict[str, ast.stmt] = {}
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            out[node.name] = node
        elif isinstance(node, ast.Assign) and len(node.targets) == 1 and isinstance(node.targets[0], ast.Name):
            out[node.targets[0].id] = node
        elif isinstance(node, ast.AnnAssign) and isinstance(node.target, ast.Name):
            out[node.target.id] = node
    return out


def _span(node: ast.stmt) -> tuple[int, int]:
    first = min([node.lineno] + [d.lineno for d in getattr(node, "decorator_list", [])])
    return first - 1, node.end_lineno


def apply_edits(source: str, patch: str) -> tuple[str, list[str], str | None]:
    """Replace the top-level definitions of `source` that `patch` redefines, and add its new ones
    (functions before on_tap/main, constants before the first function). A patch that is a whole
    program replaces the source. Returns (new source, names changed, error)."""
    try:
        new = ast.parse(patch)
    except SyntaxError as exc:
        return source, [], f"The fix has a SyntaxError at line {exc.lineno}: {exc.msg}"
    theirs = _named(new)
    try:
        old = ast.parse(source)
    except SyntaxError:
        return _apply_by_text(source, patch, theirs)
    mine = _named(old)
    funcs = {n for n, node in mine.items() if isinstance(node, ast.FunctionDef)}
    if "main" in theirs and len(funcs & set(theirs)) >= 0.7 * len(funcs):
        return patch.strip() + "\n", ["(whole file)"], None
    lines, patch_lines = source.splitlines(), patch.splitlines()
    text = {n: patch_lines[slice(*_span(node))] for n, node in theirs.items()}
    # New imports the fix needs go to the top; existing lines are kept as they are.
    imports = ["\n".join(patch_lines[n.lineno - 1:n.end_lineno]) for n in new.body if isinstance(n, (ast.Import, ast.ImportFrom))]
    imports = [i for i in imports if i.strip() not in {l.strip() for l in lines}]
    if not theirs and not imports:
        return source, [], "The fix held no function, constant or import"
    edits: list[tuple[int, int, list[str]]] = []
    for name, body in text.items():
        if name in mine:
            a, b = _span(mine[name])
            edits.append((a, b, body))
    # A new definition goes above the first top-level statement that mentions it (a script may
    # run at the bottom of the file); failing that, functions above on_tap/draw/main or the first
    # statement that is not a definition, constants above the first function.
    anchor = next((n for n in ("on_tap", "draw", "main") if n in mine), None)
    runs = (ast.Expr, ast.For, ast.While, ast.If, ast.With, ast.Try)
    func_at = _span(mine[anchor])[0] if anchor else next(
        (n.lineno - 1 for n in old.body[1:] if isinstance(n, runs)), len(lines))
    first_def = min((_span(n)[0] for n in old.body if isinstance(n, (ast.FunctionDef, ast.ClassDef))), default=func_at)
    for name, body in text.items():
        if name not in mine:
            is_def = isinstance(theirs[name], (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef))
            used = next((_span(n)[0] if hasattr(n, "decorator_list") else n.lineno - 1 for n in old.body
                         if not isinstance(n, (ast.Import, ast.ImportFrom))
                         and any(isinstance(x, ast.Name) and x.id == name for x in ast.walk(n))), None)
            at = min(used, func_at if is_def else first_def) if used is not None else (func_at if is_def else first_def)
            edits.append((at, at, body + ["", ""]))
    if imports:
        at = next((n.lineno - 1 for n in old.body if isinstance(n, (ast.Import, ast.ImportFrom))), 0)
        edits.append((at, at, imports))
    # Bottom-up so earlier line numbers stay valid; insertions at one line keep the patch's order.
    for a, b, body in sorted(edits, key=lambda e: (e[0], e[1]), reverse=True):
        lines[a:b] = body
    return "\n".join(lines).rstrip() + "\n", list(text) + ["imports"] * bool(imports), None


_TOP_RE = re.compile(r"(def |class |@|if __name__|[A-Za-z_]\w* *=)")


def _apply_by_text(source: str, patch: str, theirs: dict[str, ast.stmt]) -> tuple[str, list[str], str | None]:
    """apply_edits for a source that does not parse (the fix is for its syntax error):
    swap whole functions found by their `def NAME(` line; a whole program replaces it."""
    if "main" in theirs and len(theirs) >= 4:
        return patch.strip() + "\n", ["(whole file)"], None
    lines, patch_lines = source.splitlines(), patch.splitlines()
    changed = []
    for name, node in theirs.items():
        start = next((i for i, l in enumerate(lines) if re.match(rf"def {re.escape(name)}\(", l)), None)
        if start is None or not isinstance(node, ast.FunctionDef):
            continue
        end = next((i for i in range(start + 1, len(lines)) if _TOP_RE.match(lines[i])), len(lines))
        lines[start:end] = patch_lines[slice(*_span(node))] + ["", ""]
        changed.append(name)
    if not changed:
        return source, [], "The fix did not redefine a function of main.py"
    return "\n".join(lines).rstrip() + "\n", changed, None


def split_tests(patch: str) -> tuple[str, str]:
    """A fix's definitions as (app part, test_ functions part)."""
    tree = ast.parse(patch)
    lines = patch.splitlines()
    app: list[str] = []
    tests: list[str] = []
    for node in tree.body:
        is_test = isinstance(node, ast.FunctionDef) and node.name.startswith("test_")
        a, b = _span(node) if hasattr(node, "decorator_list") else (node.lineno - 1, node.end_lineno)
        (tests if is_test else app).extend(lines[a:b] + ["", ""])
    return "\n".join(app).strip(), "\n".join(tests).strip()


def bound_names(code: str) -> set[str]:
    """Every name the source binds anywhere: definitions, arguments, assignments, imports, loop variables."""
    names: set[str] = set()
    for n in ast.walk(ast.parse(code)):
        if isinstance(n, (ast.FunctionDef, ast.AsyncFunctionDef, ast.ClassDef)):
            names.add(n.name)
        elif isinstance(n, ast.arg):
            names.add(n.arg)
        elif isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store):
            names.add(n.id)
        elif isinstance(n, ast.alias):
            names.add((n.asname or n.name).split(".")[0])
        elif isinstance(n, ast.ExceptHandler) and n.name:
            names.add(n.name)
    return names


def undefined_names(tests: str, app_code: str) -> list[str]:
    """Names the tests read that neither they nor the app (nor Python) define: tests using one cannot run."""
    import builtins
    try:
        bound = bound_names(tests) | bound_names(app_code) | set(dir(builtins))
        loads = [n.id for n in ast.walk(ast.parse(tests)) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Load)]
    except SyntaxError:
        return []
    return list(dict.fromkeys(n for n in loads if n not in bound))


def tests_with_support(block: str, app_code: str) -> str:
    """A tests reply as tests.py: its test_ functions and the helpers and constants they need. A definition
    the app already has is the app's (the tests run against the app as written, not a copy of it)."""
    tree = ast.parse(block)
    try:
        app = set(_named(ast.parse(app_code)))
    except SyntaxError:
        app = set()
    lines = block.splitlines()
    out: list[str] = []
    for node in tree.body:
        if isinstance(node, (ast.FunctionDef, ast.ClassDef)):
            keep = node.name.startswith("test_") or node.name not in app
        elif isinstance(node, (ast.Assign, ast.AnnAssign)):
            keep = not {n.id for n in ast.walk(node) if isinstance(n, ast.Name) and isinstance(n.ctx, ast.Store)} & app
        elif isinstance(node, ast.Import):
            keep = not any(a.name.split(".")[0] in ("main", "tests") for a in node.names)
        elif isinstance(node, ast.ImportFrom):
            keep = (node.module or "").split(".")[0] not in ("main", "tests", "")
        else:
            keep = False
        if keep:
            a, b = _span(node) if hasattr(node, "decorator_list") else (node.lineno - 1, node.end_lineno)
            out.extend(lines[a:b] + ["", ""])
    return "\n".join(out).strip()


def test_names(tests: str) -> list[str]:
    try:
        return [n.name for n in ast.parse(tests).body if isinstance(n, ast.FunctionDef) and n.name.startswith("test_")]
    except SyntaxError:
        return []


def without_definitions(source: str, names) -> str:
    """`source` without the top-level definitions called `names`."""
    tree = ast.parse(source)
    lines = source.splitlines()
    for node in sorted(tree.body, key=lambda n: n.lineno, reverse=True):
        if isinstance(node, (ast.FunctionDef, ast.ClassDef)) and node.name in names:
            a, b = _span(node)
            del lines[a:b]
    return re.sub(r"\n{4,}", "\n\n\n", "\n".join(lines)).strip()


def calls_and_asserts(func: ast.FunctionDef) -> tuple[set[str], int]:
    """The plain functions a test calls, and how many asserts it makes."""
    calls = {n.func.id for n in ast.walk(func) if isinstance(n, ast.Call) and isinstance(n.func, ast.Name)}
    return calls, sum(isinstance(n, ast.Assert) for n in ast.walk(func))


def sets_up_by_hand(func: ast.FunctionDef) -> bool:
    """True when a test writes into the state itself (state["x"] = ..., state["pile"].append(...)), so its
    position is the test's own claim; False when it only calls functions on a fresh state."""
    for n in ast.walk(func):
        targets = n.targets if isinstance(n, (ast.Assign, ast.Delete)) else [n.target] if isinstance(n, (ast.AugAssign, ast.AnnAssign)) else []
        if any(isinstance(t, (ast.Subscript, ast.Attribute)) for t in targets):
            return True
        if isinstance(n, ast.Call) and isinstance(n.func, ast.Attribute) and n.func.attr in (
                "append", "extend", "insert", "pop", "remove", "clear", "update", "setdefault", "add", "discard", "sort", "reverse"):
            return True
    return False
