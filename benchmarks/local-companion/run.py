"""Generate a submission, or rebuild and judge one of the recorded submissions."""
import argparse
import json
import os
from pathlib import Path
import shutil
import signal
import subprocess
import sys
import tempfile
import time
import urllib.request

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
TASKS = {"ladder": ["counter", "playlist", "outbox"], "hard": ["stock", "ledger", "dispatch"]}
TITLES = {"counter": "Pocket Counter", "playlist": "Pocket Playlist", "outbox": "Pocket Outbox",
          "stock": "Stock Desk", "ledger": "Undo Ledger", "dispatch": "Ticket Dispatch"}


def tool(name, description, fields):
    return {"type": "function", "function": {"name": name, "description": description,
            "parameters": {"type": "object", "properties": {k: {"type": "string"} for k in fields},
                           "required": fields, "additionalProperties": False}}}


TOOLS = [tool("write_app", "Replace one allowed file with complete contents", ["path", "source"]),
         tool("build_app", "Run real Violet builder and independent behavior checks. Completion requires passing.", [])]


def backend(args):
    if args.model == "qwen":
        from mlx_vlm import load, generate
        sys.path.insert(0, str(REPO / "companion/mac/roseos/prototypes/voice-phone-demo"))
        from rose.brain import parse_tool_calls
        model, processor = load(str(args.checkpoint.resolve(strict=True)))

        def ask(messages, limit):
            prompt = processor.tokenizer.apply_chat_template(messages, tools=TOOLS, tokenize=False,
                        add_generation_prompt=True, enable_thinking=False)
            reply = generate(model, processor, prompt, temperature=0, max_tokens=limit, verbose=False).text
            return {"role": "assistant", "content": reply}, [(c.name, c.arguments, "") for c in parse_tool_calls(reply)]
    else:
        def ask(messages, limit):
            payload = dict(model="flint", messages=messages, tools=TOOLS, temperature=0, max_tokens=limit)
            req = urllib.request.Request(f"http://127.0.0.1:{args.port}/v1/chat/completions",
                    data=json.dumps(payload).encode(), headers={"Content-Type": "application/json",
                    "Authorization": "Bearer local"})
            with urllib.request.build_opener(urllib.request.ProxyHandler({})).open(req, timeout=150) as r:
                reply = json.load(r)["choices"][0]["message"]
            calls = [(c["function"]["name"], json.loads(c["function"]["arguments"]), c["id"])
                     for c in reply.get("tool_calls", [])]
            return {k: v for k, v in reply.items() if k in ("role", "content", "tool_calls") and v is not None}, calls
    ask([{"role": "user", "content": "Reply ready in one word."}], 128)
    return ask


def sandbox_run(command, work, host_python):
    # Model code receives only an empty scratch home and explicitly supplied runtime paths.
    quote = lambda p: json.dumps(str(p))
    policy = ('(version 1)(allow default)(deny network*)(deny file-write*)'
              f'(allow file-write* (subpath {quote(work)}))(deny file-read-data (subpath "/Users"))'
              f'(allow file-read-data (subpath {quote(REPO / "tools")}) (subpath {quote(HERE)})'
              f' (subpath {quote(work)}) (subpath {quote(host_python.resolve().parent.parent)}))')
    env = dict(PATH="/opt/homebrew/bin:/usr/bin:/bin", HOME=str(work / "tmp"), TMPDIR=str(work / "tmp"),
               PYTHONDONTWRITEBYTECODE="1", VIOLET_FAKE="1", VIOLET_FAKE_DATA=str(work / "tmp"),
               PYTHONPATH=str(work / "pylib"), VIOLET_HOST_PYTHON=str(host_python))
    proc = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", policy, *command], cwd=work, env=env,
                            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, start_new_session=True)
    try:
        output = proc.communicate(timeout=25)[0]
    except subprocess.TimeoutExpired:
        os.killpg(proc.pid, signal.SIGKILL)
        proc.communicate()
        return False, "Timed out"
    return proc.returncode == 0, output.strip()[-850:]


def run(args):
    suite = HERE / args.suite
    index = TASKS[args.suite].index(args.task)
    ask = backend(args) if args.action == "generate" else None
    work = Path(tempfile.mkdtemp(prefix="violet-model-build-", dir="/private/tmp")).resolve()
    app = work / "python" / args.task
    app.mkdir(parents=True)
    (work / "tmp").mkdir()
    lib = work / "pylib"
    lib.mkdir()
    shutil.copy(REPO / "apps/lib/python/violet.py", lib)
    shutil.copy(args.font, lib / "violet_font.bin")
    (app / "app.txt").write_text(TITLES[args.task])
    src = app / "main.py"
    files = ["logic.py", "ui.py"] if args.suite == "hard" else [str(src.relative_to(work))]
    print(f"Workspace {work}", flush=True)
    start = time.monotonic()

    def log(**data):
        data["elapsed_s"] = round(time.monotonic() - start, 2)
        line = json.dumps(data)
        print(line, flush=True)
        with (work / "results.jsonl").open("a") as f:
            print(line, file=f)

    def build(holdout=False):
        if any(not (work / f).is_file() or not (work / f).read_text().strip() for f in files):
            return False, "Missing source file"
        if args.suite == "hard":
            src.write_text("\n\n".join((work / f).read_text() for f in files))
        commands = [[str(args.host_python), str(REPO / "tools/agent_build.py"), "build", args.task, str(work)],
                    [str(args.host_python), str(suite / "judge.py"), str(index)]]
        if holdout and args.suite == "hard":
            commands.append([str(args.host_python), str(suite / "holdout.py"), str(index)])
        for cmd in commands:
            ok, note = sandbox_run(cmd, work, args.host_python)
            if not ok:
                return False, note
        return True, "All checks passed"

    if not ask:
        for f in files:
            shutil.copy(suite / "submissions" / args.model / args.task / Path(f).name, work / f)
        passed, detail = build(holdout=True)
        log(passed=passed, detail=detail)
        return passed
    system, request = (suite / "prompts" / (args.task + ".txt")).read_text().rstrip().rsplit("\n", 1)
    messages = [dict(role="system", content=system.rstrip()), dict(role="user", content=request)]
    hard = args.suite == "hard"
    for turn in range(1, 13):
        if time.monotonic() - start > (160 if hard else 240):
            break
        msg, calls = ask(messages, 2500 if hard else 4096)
        messages.append(msg)
        if not calls:
            messages.append(dict(role="user", content="Use one native write_app or build_app tool call now."))
            log(turn=turn, valid=False)
        for name, fields, cid in calls:
            passed = False
            if len(calls) != 1:
                detail = "One call per turn required"
            elif name == "write_app" and set(fields) == {"path", "source"} and fields["path"] in files and isinstance(fields["source"], str):
                (work / fields["path"]).write_text(fields["source"])
                detail = "Write OK"
            elif name == "build_app" and fields == {}:
                passed, detail = build()
            else:
                detail = "Tool rejected: invalid name, path or schema"
            log(turn=turn, tool=name, passed=passed, detail=detail)
            if passed:
                return True
            messages.append(dict(role="tool", name=name, tool_call_id=cid, content=detail))
    return False


if __name__ == "__main__":
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("action", choices=["generate", "replay"])
    p.add_argument("suite", choices=TASKS)
    p.add_argument("model", choices=["nano", "qwen"])
    p.add_argument("task")
    p.add_argument("--host-python", type=Path, default=Path("/opt/homebrew/bin/python3.12"),
                   help="Host interpreter for isolated builds, separate from the model environment")
    p.add_argument("--font", type=Path, required=True)
    p.add_argument("--checkpoint", type=Path, help="Cached Qwen MLX snapshot for generation")
    p.add_argument("--port", type=int, default=8080, help="Local nanoattention adapter port")
    args = p.parse_args()
    if args.task not in TASKS[args.suite]:
        p.error(f"Select one of {TASKS[args.suite]}")
    if args.action == "generate" and args.model == "qwen" and not args.checkpoint:
        p.error("Qwen generation requires --checkpoint")
    sys.exit(0 if run(args) else 1)
