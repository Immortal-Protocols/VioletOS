#!/usr/bin/env python3
"""Every movement of the design, and whether the phone has it: the motion ledger.

The pictures of the reference (tools/faceplate_host.py) check how a screen looks; they cannot
see how it moves. This lists every movement the design's code makes (CSS @keyframes,
`animation` and `transition` declarations, the springs and timers of its scripts) at a design
commit, and keeps for each, in tools/motion_ledger.json, where the port does it (or that it
does not apply on the phone). A design commit that adds or changes a movement shows up as
work, by name and value, before anything goes to the phone:

    tools/faceplate_motion.py                  the design's latest commit against the ledger
    tools/faceplate_motion.py COMMIT           a named commit
    tools/faceplate_motion.py --todo           every movement not yet ported
    tools/faceplate_motion.py --mark ID... --port 'apps/open/home/src/tremble.rs'
    tools/faceplate_motion.py --mark ID... --na 'hover: no hover on a phone'

An entry's id is the file and what it moves (the keyframes' name, the selector and property,
or the script line); its value is the declaration itself, so a changed duration, curve or
spring is a changed value. tools/faceplate_sync.py runs this as its first step.
"""
import json
import os
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DESIGN = Path(os.environ.get("FACEPLATE_REPO", Path.home() / "Desktop/CLAUDE CODE/faceplate"))
LEDGER = ROOT / "tools/motion_ledger.json"
FOLDERS = ("os", "src")


def git(*args):
    return subprocess.run(["git", "-C", str(DESIGN), *args], capture_output=True, text=True, check=True).stdout


def files(commit):
    out = git("ls-tree", "-r", "--name-only", commit, "--", *FOLDERS)
    return [f for f in out.splitlines() if f.endswith((".css", ".js"))]


def _selector(text, at):
    """The selector of the rule a declaration at `at` stands in."""
    start = text.rfind("{", 0, at)
    if start < 0:
        return ""
    prev = max(text.rfind("}", 0, start), text.rfind(";", 0, start), text.rfind("`", 0, start), text.rfind("\n\n", 0, start))
    return " ".join(text[prev + 1:start].split())[-120:]


def _keyframes(text):
    for m in re.finditer(r"@keyframes\s+([\w-]+)\s*\{", text):
        depth, i = 1, m.end()
        while i < len(text) and depth:
            depth += {"{": 1, "}": -1}.get(text[i], 0)
            i += 1
        yield m.group(1), " ".join(text[m.end():i - 1].split())


def inventory(commit):
    """{id: value} of every movement in the design at `commit`."""
    found = {}
    for f in files(commit):
        text = git("show", f"{commit}:{f}")
        for name, body in _keyframes(text):
            found[f"{f} @keyframes {name}"] = body
        for m in re.finditer(r"(?<![\w-])(animation|transition)\s*:\s*([^;{}`]+)", text):
            value = " ".join(m.group(2).split())
            if value in ("none", "none !important") or "${" in value and len(value) < 8:
                continue
            key = f"{f} {_selector(text, m.start())} {{{m.group(1)}}}"
            n, k = 2, key
            while k in found and found[k] != value:
                k = f"{key} #{n}"
                n += 1
            found[k] = value
        if f.endswith(".js"):
            for line in text.splitlines():
                s = " ".join(line.split())
                if re.search(r"SpringValue\(|spring:\s*'|\.to\(.*spring|setTimeout\([^)]*,\s*\d{2,}\)|animate\(", s) and not s.startswith(("//", "*")):
                    found[f"{f} js: {s[:160]}"] = s
    return found


def load():
    return json.loads(LEDGER.read_text()) if LEDGER.exists() else {}


def save(ledger):
    LEDGER.write_text(json.dumps(dict(sorted(ledger.items())), indent=1, ensure_ascii=False) + "\n")


def compare(commit):
    now = inventory(commit)
    ledger = load()
    new = [k for k in now if k not in ledger]
    changed = [k for k in now if k in ledger and ledger[k].get("value") != now[k] and ledger[k].get("status") != "n/a"]
    gone = [k for k in ledger if k not in now]
    todo = [k for k in now if ledger.get(k, {}).get("status", "todo") == "todo"]
    return now, ledger, new, changed, gone, todo


def main(argv):
    if argv[:1] == ["--mark"]:
        ids = [a for a in argv[1:] if not a.startswith("--")]
        port = argv[argv.index("--port") + 1] if "--port" in argv else None
        na = argv[argv.index("--na") + 1] if "--na" in argv else None
        ids = [i for i in ids if i not in (port, na)]
        now = inventory(git("rev-parse", "HEAD").strip())
        ledger = load()
        for i in ids:
            hits = [k for k in now if i in k]
            if not hits:
                print(f"no movement matches {i!r}")
            for k in hits:
                ledger[k] = {"value": now[k], "status": "n/a" if na else "ported", "where": na or port or ""}
                print(f"{'n/a' if na else 'ported'}: {k}")
        save(ledger)
        return
    commit = git("rev-parse", "--short", argv[0] if argv and not argv[0].startswith("--") else "HEAD").strip()
    now, ledger, new, changed, gone, todo = compare(commit)
    if not ledger:
        save({k: {"value": v, "status": "todo", "where": ""} for k, v in now.items()})
        print(f"ledger begun: {len(now)} movements of design {commit}, all to be checked (tools/motion_ledger.json)")
        return
    for k in new:
        ledger[k] = {"value": now[k], "status": "todo", "where": ""}
    for k in changed:
        ledger[k]["previous"] = ledger[k].get("value")
        ledger[k]["value"] = now[k]
        ledger[k]["status"] = "todo"
    save(ledger)
    print(f"design {commit}: {len(now)} movements; ported {sum(1 for k in now if ledger[k]['status'] == 'ported')}, "
          f"not for the phone {sum(1 for k in now if ledger[k]['status'] == 'n/a')}, to do {len([k for k in now if ledger[k]['status'] == 'todo'])}")
    for title, keys in (("new in the design", new), ("changed in the design (was → is)", changed), ("gone from the design", gone)):
        if keys:
            print(f"\n{title}:")
            for k in keys:
                was = f"  (was {ledger[k].get('previous')})" if k in changed else ""
                print(f"  {k}\n      {now.get(k, ledger.get(k, {}).get('value'))}{was}")
    if "--todo" in argv:
        print("\nto do:")
        for k in now:
            if ledger[k]["status"] == "todo":
                print(f"  {k}\n      {now[k]}")


if __name__ == "__main__":
    main(sys.argv[1:])
