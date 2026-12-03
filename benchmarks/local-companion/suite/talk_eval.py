"""Talk while building: does conversation stay instant while a build is running?

Starts one long build on the build lane and, while it runs, sends short chat
turns to the voice lane. A turn the server turns away (HTTP 429: it handles one
request at a time) is sent again until it is answered, and its latency is the
whole time the person waited. A turn is answered when the reply has words in it
(an empty reply, or no reply, is not an answer). Passes when every turn was
answered first try and the build completed.

    python3.12 talk_eval.py --voice-port 18181 --build-port 18182     # two lanes
    python3.12 talk_eval.py --voice-port 18182 --build-port 18182     # one lane: shows the starvation

The build is a plain long generation by default (--build-tokens), or a real app
build through the companion's builder with --build-ask "Build a solitaire app for me?".
"""
from __future__ import annotations

import argparse
import json
import statistics
import sys
import threading
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE))

from lanes import Lane, add_arguments, chat, chat_when_free  # noqa: E402
from summary import percentile, print_summary  # noqa: E402

VOICE_SYSTEM = "You are Violet, a fast local voice assistant. Reply in one short spoken sentence with plain words."
TURNS = (
    "How is the build going?",
    "What's seven times eight?",
    "Tell me a very short joke.",
    "What's the capital of Japan?",
    "How many ounces are in a pound?",
    "Say hello in Spanish.",
    "Name one planet with rings.",
    "Give me a two word pep talk.",
    "Is it okay to keep talking while you work?",
    "Thanks, that's all for now.",
)
LONG_TASK = ("Write a complete, long Python module implementing a text adventure game engine with rooms, items, "
             "an inventory, a parser and a save format. Write only code, with docstrings.")


def build_generation(port: int, tokens: int, effort: dict) -> dict:
    t0 = time.monotonic()
    status, body = chat_when_free(port, {"messages": [{"role": "user", "content": LONG_TASK}], "max_tokens": tokens,
                                         "temperature": 0.0, **effort})
    made = (body.get("usage") or {}).get("completion_tokens", 0) if status == 200 else 0
    return {"ok": status == 200 and made >= tokens // 2, "seconds": time.monotonic() - t0, "tokens": made,
            "detail": "" if status == 200 else f"HTTP {status} {body.get('error', '')}"[:200]}


def build_app(port: int, ask: str, workspace: Path, host_python: str) -> dict:
    sys.path.insert(0, str(REPO / "companion/mac"))
    from violet_builder.harness import build_app_local
    t0 = time.monotonic()
    res = build_app_local(ask, workspace.resolve(), port=port, host_python=host_python)
    return {"ok": res.ok, "seconds": time.monotonic() - t0, "tokens": 0, "detail": (res.error or res.name)[:200]}


def run(args) -> dict:
    result: dict = {}
    effort = {"reasoning_effort": args.effort} if args.effort else {}

    def job():
        t0 = time.monotonic()
        try:
            if args.build_ask:
                result.update(build_app(args.build_port, args.build_ask, args.workspace, args.host_python))
            else:
                result.update(build_generation(args.build_port, args.build_tokens, effort))
        except Exception as error:      # a build that raises is a failed build with a reason, not a traceback
            result.update(ok=False, seconds=time.monotonic() - t0, tokens=0, detail=f"{type(error).__name__}: {error}"[:200])

    # Warm the voice lane so its first measured turn is not the cold system-prompt prefill.
    chat_when_free(args.voice_port, {"messages": [{"role": "system", "content": VOICE_SYSTEM},
                                                  {"role": "user", "content": "Hi."}], "max_tokens": 16, **effort})
    builder = threading.Thread(target=job, daemon=True)
    builder.start()
    time.sleep(args.head_start)
    messages = [{"role": "system", "content": VOICE_SYSTEM}]
    turns = []
    for n in range(args.turns):
        if not builder.is_alive():
            break
        messages.append({"role": "user", "content": TURNS[n % len(TURNS)]})
        payload = {"messages": messages, "max_tokens": 48, "temperature": 0.0, **effort}
        t0, rejected, wait = time.monotonic(), 0, 0.25
        while True:
            status, body = chat(args.voice_port, payload, timeout=120)
            if status != 429 or time.monotonic() - t0 > args.patience:
                break
            rejected += 1
            time.sleep(wait)
            wait = min(wait * 1.5, 2.0)
        seconds = time.monotonic() - t0
        choice = (body.get("choices") or [{}])[0] if status == 200 else {}
        reply = ((choice.get("message") or {}).get("content") or "").strip()
        turns.append({"turn": n + 1, "seconds": round(seconds, 3), "rejected": rejected, "status": status,
                      "answered": bool(reply), "finish": choice.get("finish_reason") or "",
                      "during_build": builder.is_alive(), "reply": reply[:80] or str(body.get("error", ""))[:80]})
        messages.append({"role": "assistant", "content": reply or "Okay."})
        time.sleep(args.gap)
    builder.join()
    times = [t["seconds"] for t in turns]
    first_try = sum(1 for t in turns if t["answered"] and not t["rejected"])
    return {
        "suite": "talk", "mode": "one lane" if args.voice_port == args.build_port else "two lanes",
        "voice_port": args.voice_port, "build_port": args.build_port,
        "turns": len(turns), "answered": sum(t["answered"] for t in turns), "answered_first_try": first_try,
        "rejections": sum(t["rejected"] for t in turns),
        "median_s": round(statistics.median(times), 3) if times else 0.0, "p90_s": round(percentile(times, 0.9), 3),
        "max_s": round(max(times, default=0.0), 3),
        "build_ok": bool(result.get("ok")), "build_s": round(result.get("seconds", 0.0), 1), "build_tokens": result.get("tokens", 0),
        "build": args.build_ask or f"{args.build_tokens}-token generation", "build_detail": result.get("detail", ""),
        "pass": bool(turns) and first_try == len(turns) and bool(result.get("ok")),
        "voice_turns": turns,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--voice-port", type=int, required=True)
    ap.add_argument("--build-port", type=int, required=True, help="the same port as --voice-port measures one lane")
    ap.add_argument("--turns", type=int, default=8, help="voice turns to send while the build runs")
    ap.add_argument("--gap", type=float, default=0.3, help="seconds between voice turns")
    ap.add_argument("--head-start", type=float, default=1.0, help="seconds the build runs before the first turn")
    ap.add_argument("--patience", type=float, default=300.0, help="longest wait for one turn while the lane answers 429")
    ap.add_argument("--build-tokens", type=int, default=1500, help="size of the stand-in build (a plain generation)")
    ap.add_argument("--effort", default=None, choices=["none", "minimal", "low", "medium", "high"],
                    help="send this reasoning_effort (the companion's adapter honours it; nanoattention's own refuses it)")
    ap.add_argument("--build-ask", default=None, help="build this app with the companion's builder instead")
    ap.add_argument("--workspace", type=Path, default=REPO / "build/agent-workspace")
    ap.add_argument("--host-python", default="/opt/homebrew/bin/python3.12")
    ap.add_argument("--out", type=Path, help="append the result as one JSON line here")
    add_arguments(ap)
    args = ap.parse_args()
    with Lane(args.build_port, launch=not args.no_launch, environment=args.environment) as build, \
            Lane(args.voice_port, launch=not args.no_launch, environment=args.environment) as voice:
        meta = {"suite": "talk", "meta": {"voice": voice.meta(), "build": build.meta(), "when": time.strftime("%Y-%m-%d %H:%M:%S")}}
        row = run(args)
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        with args.out.open("a") as f:
            f.write(json.dumps(meta) + "\n" + json.dumps(row) + "\n")
    for t in row["voice_turns"]:
        print(f"turn {t['turn']}: {t['seconds']:6.2f} s, turned away {t['rejected']} times, HTTP {t['status']} "
              f"{t['finish']}  {t['reply'] if t['answered'] else 'NO ANSWER ' + t['reply']}")
    print_summary([meta, row])
    return 0 if row["pass"] else 1


if __name__ == "__main__":
    sys.exit(main())
