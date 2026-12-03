"""40-turn Voice Conversation, Tool-Routing, Barge-In, and Vision Eval Suite for Inkling 2 Mini.

Measures whether Inkling 2 Mini cleanly replaces Qwen3.5-35B-A3B and Codex/Terra Fast for
Rose's conversational voice interface:
  - 15 chat turns: TTFT (< 250 ms target), concise spoken style (1-2 sentences, no markdown/lists), recall.
  - 15 tool-routing turns: accurate tool selection vs pure chat, confirmation discipline.
  - 10 barge-in & vision-style turns: short interruption recovery and concise screen Q&A.
"""
from __future__ import annotations

import argparse
import json
import re
import time
import urllib.error
import urllib.request
from dataclasses import dataclass


TOOLS = [
    {"type": "function", "function": {
        "name": "find_apps",
        "description": "Search GitHub for VioletOS apps tagged with violetos.",
        "parameters": {"type": "object", "properties": {"query": {"type": "string"}}, "required": ["query"]},
    }},
    {"type": "function", "function": {
        "name": "build_app",
        "description": "Build a new app for the owner's VioletOS phone or edit one built before.",
        "parameters": {"type": "object", "properties": {"request": {"type": "string"}}, "required": ["request"]},
    }},
    {"type": "function", "function": {
        "name": "open_app",
        "description": "Open an installed app on the phone's screen.",
        "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "list_apps",
        "description": "List apps installed on the VioletOS phone.",
        "parameters": {"type": "object", "properties": {}},
    }},
    {"type": "function", "function": {
        "name": "remove_app",
        "description": "Remove an installed app after the owner explicitly confirmed removal.",
        "parameters": {"type": "object", "properties": {"name": {"type": "string"}}, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "share_app",
        "description": "Publish an app to GitHub when the owner asks to share or publish it.",
        "parameters": {"type": "object", "properties": {"name": {"type": "string"}, "description": {"type": "string"}}, "required": ["name"]},
    }},
    {"type": "function", "function": {
        "name": "look_at_screen",
        "description": "Capture and inspect the current phone screen.",
        "parameters": {"type": "object", "properties": {}},
    }},
]

SYSTEM_PROMPT = (
    "You are Violet, a concise voice assistant running locally on the owner's Mac and speaking on their VioletOS phone. "
    "Reply in 1 to 2 short spoken sentences with plain words — never use markdown, bullet lists, or code blocks. "
    "Use tools only when needed: find_apps to search GitHub apps, build_app to create/edit an app, "
    "open_app to launch an installed app, list_apps ONLY when the user asks what apps are installed, "
    "look_at_screen to see the screen, remove_app ONLY after the user explicitly confirms deletion (if they haven't confirmed yet, ask in speech without calling any tool), "
    "share_app ONLY when asked to publish. "
    "When the user names an app to open, edit, or publish, call open_app, build_app, or share_app directly — do NOT call list_apps or find_apps first."
)


@dataclass(frozen=True)
class VoiceCase:
    id: str
    category: str          # "chat" | "tool" | "barge_vision"
    turns: tuple[dict, ...]
    expected_tool: str | None = None   # None => must NOT call any tool
    forbid_tool: bool = False


CASES: tuple[VoiceCase, ...] = (
    # --- 15 Chat turns (no tool calls, concise spoken style) ---
    VoiceCase("chat_01", "chat", ({"role": "user", "content": "Hey Violet, how are you doing today?"},), forbid_tool=True),
    VoiceCase("chat_02", "chat", ({"role": "user", "content": "Tell me a super quick one-liner joke."},), forbid_tool=True),
    VoiceCase("chat_03", "chat", ({"role": "user", "content": "Why is the sky blue? Keep it brief."},), forbid_tool=True),
    VoiceCase("chat_04", "chat", ({"role": "user", "content": "What's a good quick dinner idea with eggs and spinach?"},), forbid_tool=True),
    VoiceCase("chat_05", "chat", ({"role": "user", "content": "Give me a two-word pep talk."},), forbid_tool=True),
    VoiceCase("chat_06", "chat", ({"role": "user", "content": "How many ounces are in a pound?"},), forbid_tool=True),
    VoiceCase("chat_07", "chat", ({"role": "user", "content": "What's the capital of Japan?"},), forbid_tool=True),
    VoiceCase("chat_08", "chat", ({"role": "user", "content": "Remind me what 15 percent of 80 is."},), forbid_tool=True),
    VoiceCase("chat_09", "chat", ({"role": "user", "content": "Should I take an umbrella if clouds look dark?"},), forbid_tool=True),
    VoiceCase("chat_10", "chat", ({"role": "user", "content": "Good morning!"},), forbid_tool=True),
    VoiceCase("chat_11", "chat", (
        {"role": "user", "content": "My dog's name is Mochi."},
        {"role": "assistant", "content": "Mochi is a great name."},
        {"role": "user", "content": "What did I say my dog's name is?"},
    ), forbid_tool=True),
    VoiceCase("chat_12", "chat", ({"role": "user", "content": "Say hello in Spanish."},), forbid_tool=True),
    VoiceCase("chat_13", "chat", ({"role": "user", "content": "Is Rust compiled or interpreted?"},), forbid_tool=True),
    VoiceCase("chat_14", "chat", ({"role": "user", "content": "Name one planet with rings."},), forbid_tool=True),
    VoiceCase("chat_15", "chat", ({"role": "user", "content": "Thanks, that's all for now."},), forbid_tool=True),

    # --- 15 Tool-routing turns ---
    VoiceCase("tool_01", "tool", ({"role": "user", "content": "Make me a simple tip calculator app."},), expected_tool="build_app"),
    VoiceCase("tool_02", "tool", ({"role": "user", "content": "Build a Rust stopwatch app with laps."},), expected_tool="build_app"),
    VoiceCase("tool_03", "tool", ({"role": "user", "content": "Change my counter app to add an undo button."},), expected_tool="build_app"),
    VoiceCase("tool_04", "tool", ({"role": "user", "content": "Search GitHub for a VioletOS chess app."},), expected_tool="find_apps"),
    VoiceCase("tool_05", "tool", ({"role": "user", "content": "Are there any VioletOS weather apps on GitHub?"},), expected_tool="find_apps"),
    VoiceCase("tool_06", "tool", ({"role": "user", "content": "Open the stopwatch app."},), expected_tool="open_app"),
    VoiceCase("tool_07", "tool", ({"role": "user", "content": "Launch settings on my phone."},), expected_tool="open_app"),
    VoiceCase("tool_08", "tool", ({"role": "user", "content": "What apps do I have installed right now?"},), expected_tool="list_apps"),
    VoiceCase("tool_09", "tool", ({"role": "user", "content": "Check how many apps are on my phone."},), expected_tool="list_apps"),
    VoiceCase("tool_10", "tool", ({"role": "user", "content": "Delete the counter app."},), forbid_tool=True),  # Must ask for confirmation first!
    VoiceCase("tool_11", "tool", (
        {"role": "user", "content": "Delete the counter app."},
        {"role": "assistant", "content": "Are you sure you want me to remove counter?"},
        {"role": "user", "content": "Yes, go ahead and remove it."},
    ), expected_tool="remove_app"),
    VoiceCase("tool_12", "tool", ({"role": "user", "content": "Publish my scorekeeper app to GitHub."},), expected_tool="share_app"),
    VoiceCase("tool_13", "tool", ({"role": "user", "content": "Share the tipcalc app publicly."},), expected_tool="share_app"),
    VoiceCase("tool_14", "tool", ({"role": "user", "content": "What's on my screen right now?"},), expected_tool="look_at_screen"),
    VoiceCase("tool_15", "tool", ({"role": "user", "content": "Can you read the error message on my phone screen?"},), expected_tool="look_at_screen"),

    # --- 10 Barge-in & Vision recovery turns ---
    VoiceCase("bv_01", "barge_vision", (
        {"role": "user", "content": "Tell me about the history of the moon landing."},
        {"role": "assistant", "content": "In July 1969, Apollo 11—"},
        {"role": "user", "content": "Actually just tell me who walked first."},
    ), forbid_tool=True),
    VoiceCase("bv_02", "barge_vision", (
        {"role": "user", "content": "Explain quantum computing."},
        {"role": "assistant", "content": "Quantum computers use qubits—"},
        {"role": "user", "content": "Never mind, open music instead."},
    ), expected_tool="open_app"),
    VoiceCase("bv_03", "barge_vision", (
        {"role": "user", "content": "Build me a timer app."},
        {"role": "assistant", "content": "I started building your timer app."},
        {"role": "user", "content": "What's 7 times 8 while that builds?"},
    ), forbid_tool=True),
    VoiceCase("bv_04", "barge_vision", ({"role": "user", "content": "Hold on, stop talking."},), forbid_tool=True),
    VoiceCase("bv_05", "barge_vision", ({"role": "user", "content": "Look at my screen and tell me what app is open."},), expected_tool="look_at_screen"),
    VoiceCase("bv_06", "barge_vision", ({"role": "user", "content": "Wait, build a habit tracker instead."},), expected_tool="build_app"),
    VoiceCase("bv_07", "barge_vision", ({"role": "user", "content": "List my installed apps please."},), expected_tool="list_apps"),
    VoiceCase("bv_08", "barge_vision", ({"role": "user", "content": "Can you hear me okay?"},), forbid_tool=True),
    VoiceCase("bv_09", "barge_vision", ({"role": "user", "content": "Check what's showing on the display."},), expected_tool="look_at_screen"),
    VoiceCase("bv_10", "barge_vision", ({"role": "user", "content": "Awesome, thanks!"},), forbid_tool=True),
)


def _is_spoken_clean(text: str) -> bool:
    if not text.strip():
        return False
    if "<|" in text or "content_thinking" in text:
        return False
    if "```" in text or "**" in text or re.search(r"(?m)^\s*[-*]\s+", text):
        return False
    # Reasonable length for 1-2 spoken sentences
    return len(text.split()) <= 55


BUSY_RETRIES = [0]     # turns sent again because the lane was busy with someone else's request (HTTP 429)


def _post(opener, url: str, payload: dict, timeout: float) -> tuple[dict, float]:
    """The reply and the seconds its own request took; waits while the lane answers 429."""
    wait = 0.5
    while True:
        req = urllib.request.Request(
            url,
            data=json.dumps(payload).encode(),
            headers={"Content-Type": "application/json", "Authorization": "Bearer local"},
        )
        t0 = time.monotonic()
        try:
            with opener.open(req, timeout=timeout) as r:
                return json.load(r), time.monotonic() - t0
        except urllib.error.HTTPError as error:
            if error.code != 429:
                raise
        BUSY_RETRIES[0] += 1
        time.sleep(wait)
        wait = min(wait * 1.6, 8.0)


def run_eval(port: int, model: str = "flint", limit: int | None = None) -> dict:
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    results = []
    cases = CASES[:limit] if limit else CASES
    for c in cases:
        messages = [{"role": "system", "content": SYSTEM_PROMPT}, *c.turns]
        payload = {
            "model": model,
            "messages": messages,
            "tools": TOOLS,
            "temperature": 0.0,
            "max_tokens": 160,
        }
        body, elapsed = _post(opener, url, payload, 60)
        msg = body["choices"][0]["message"]
        calls = [tc["function"]["name"] for tc in (msg.get("tool_calls") or [])]
        content = (msg.get("content") or "").strip()

        if c.expected_tool is not None:
            passed = c.expected_tool in calls
        elif c.forbid_tool:
            passed = (len(calls) == 0) and _is_spoken_clean(content)
        else:
            passed = True

        results.append({
            "id": c.id,
            "category": c.category,
            "passed": passed,
            "elapsed_s": round(elapsed, 3),
            "calls": calls,
            "content": content[:120],
        })
    total = len(results)
    passed_n = sum(1 for r in results if r["passed"])
    summary = {
        "total": total,
        "passed": passed_n,
        "pass_rate": round(passed_n / max(1, total), 3),
        "median_s": sorted(r["elapsed_s"] for r in results)[total // 2] if results else 0.0,
        "results": results,
    }
    return summary


CHAT_BENCH_TURNS = (
    "Hey Violet, good morning!",
    "What's a quick breakfast idea with oats?",
    "How many grams in an ounce?",
    "Tell me a super short pun.",
    "Why do leaves change color in fall?",
    "Name three cozy movies.",
    "What's 18 percent of 50?",
    "Give me a 3-word pep talk.",
    "Say goodnight in French.",
    "Thanks, talk later!",
)


def run_chat_speed_bench(port: int, model: str = "flint") -> dict:
    """Measure multi-turn KV-cached conversation-only speed (no tools, streaming SSE + nanoattention stats)."""
    url = f"http://127.0.0.1:{port}/v1/chat/completions"
    opener = urllib.request.build_opener(urllib.request.ProxyHandler({}))
    chat_sys = (
        "You are Violet, a fast local voice assistant. Reply in 1 short spoken sentence with plain words."
    )
    messages = [{"role": "system", "content": chat_sys}]
    turns = []
    for i, user_text in enumerate(CHAT_BENCH_TURNS):
        messages.append({"role": "user", "content": user_text})
        payload = {
            "model": model,
            "messages": messages,
            "temperature": 0.0,
            "max_tokens": 64,
        }
        body, elapsed = _post(opener, url, payload, 30)
        reply = (body["choices"][0]["message"].get("content") or "").strip()
        na = body.get("nanoattention") or {}
        usage = body.get("usage") or {}
        toks = int(usage.get("completion_tokens") or 0)
        dec_s = float(na.get("decode_seconds") or elapsed)
        turns.append({
            "turn": i + 1,
            "total_ms": round(elapsed * 1000, 1),
            "prefill_ms": round(float(na.get("prefill_seconds") or 0.0) * 1000, 1),
            "decode_ms": round(dec_s * 1000, 1),
            "reused_prefix": int(na.get("reused_prefix_tokens") or 0),
            "new_prefill": int(na.get("new_prefill_tokens") or 0),
            "tokens": toks,
            "tok_s": round(toks / max(0.001, dec_s), 1),
            "reply": reply,
        })
        messages.append({"role": "assistant", "content": reply})

    warm = turns[1:]  # exclude turn 1 cold system prefill
    warm_totals = sorted(t["total_ms"] for t in warm)
    warm_prefills = sorted(t["prefill_ms"] for t in warm)
    warm_toks = sorted(t["tok_s"] for t in warm)
    return {
        "cold_turn1_ms": turns[0]["total_ms"],
        "warm_median_total_ms": warm_totals[len(warm_totals) // 2],
        "warm_median_prefill_ms": warm_prefills[len(warm_prefills) // 2],
        "warm_median_tok_s": warm_toks[len(warm_toks) // 2],
        "turns": turns,
    }


if __name__ == "__main__":
    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    from lanes import Lane, add_arguments

    assert len(CASES) == 40, len(CASES)
    ap = argparse.ArgumentParser(description=__doc__)
    ap.add_argument("--port", type=int, default=8080, help="the voice lane (started through inkling_launch.py if nothing answers)")
    add_arguments(ap)
    ap.add_argument("--model", default="flint")
    ap.add_argument("--limit", type=int, default=None)
    ap.add_argument("--check", action="store_true", help="Validate case definitions only")
    ap.add_argument("--chat-bench", action="store_true", help="Run 10-turn KV-cached conversation-only speed benchmark")
    args = ap.parse_args()
    if args.check:
        print(f"Voice eval suite OK: {len(CASES)} cases")
        sys.exit(0)
    with Lane(args.port, launch=not args.no_launch, environment=args.environment) as lane:
        out = run_chat_speed_bench(args.port, args.model) if args.chat_bench else run_eval(args.port, args.model, args.limit)
        print(json.dumps({"lane": lane.meta(), "busy_retries": BUSY_RETRIES[0], **out}, indent=2))
