#!/usr/bin/env python3
"""Bring a Faceplate design commit to the port: what changed, what it moves, what is left.

    tools/faceplate_sync.py                 the design's latest commit
    tools/faceplate_sync.py COMMIT          a named one
    tools/faceplate_sync.py --mark COMMIT   record that the port now follows COMMIT

What it does, in order:
 1. lists the design commits since the one the port follows (tools/faceplate_synced.txt) and
    the new paragraphs of HANDOFF.md, the files of the reference code that changed (os/,
    src/, tokens) and the reference scenes that were added or re-shot: the work list;
 2. pins the reference pictures of COMMIT in build/faceplate-reference-<commit> and points
    the comparison at them (build/faceplate-reference-current);
 3. imports the values, themes, icons and looks (tools/import_faceplate.py) from a clean
    export of COMMIT, never from the design's working folder (which may hold work in
    progress); git diff then shows exactly what the new values change;
 1b. lists every movement of the design (keyframes, transitions, springs, timers) that is new
    or changed against tools/motion_ledger.json (tools/faceplate_motion.py);
 4. builds the applications for the Mac and compares every scene with the pictures of COMMIT
    (tools/faceplate_host.py --all), then lists, against the last sync, every scene whose
    numbers got worse or better: build/faceplate-host/sync-<commit>.log.

The design folder is only read (git show / git archive); nothing in it is changed.
"""
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DESIGN = Path(os.environ.get("FACEPLATE_REPO", Path.home() / "Desktop/CLAUDE CODE/faceplate"))
SYNCED = ROOT / "tools/faceplate_synced.txt"
OUT = ROOT / "build/faceplate-host"
APPS = ["home", "missions", "myviolet", "settings", "agent", "faceplate-notes", "calculator", "health", "store", "chess", "arcade", "meld", "community", "recorder", "music", "maps", "compass", "pixels"]


def git(*args):
    return subprocess.run(["git", "-C", str(DESIGN), *args], capture_output=True, text=True, check=True).stdout


def sh(cmd, **kw):
    return subprocess.run(["/bin/zsh", "-c", cmd], cwd=ROOT, capture_output=True, text=True, **kw)


def numbers(log):
    found = {}
    for line in Path(log).read_text(errors="replace").splitlines() if Path(log).exists() else []:
        m = re.match(r"^([a-z0-9-]+): ([0-9.]+)% equal · edges (\d+)/(\d+) · colours (\d+)/(\d+) · placed (\d+)/(\d+)", line)
        if m:
            v = [float(m.group(2))] + [int(x) for x in m.groups()[2:]]
            found[m.group(1)] = v
    return found


def full(v):
    return v[1] == v[2] and v[5] == v[6]


def main(argv):
    if argv[:1] == ["--mark"]:
        commit = git("rev-parse", "--short", argv[1] if len(argv) > 1 else "HEAD").strip()
        SYNCED.write_text(commit + "\n")
        print(f"the port now follows design {commit}")
        return
    target = git("rev-parse", "--short", argv[0] if argv else "HEAD").strip()
    since = SYNCED.read_text().strip() if SYNCED.exists() else None

    # 1. the work list
    print(f"design {target}" + (f", the port follows {since}" if since else ""))
    if since:
        log = git("log", "--oneline", f"{since}..{target}").strip()
        print("\ncommits:\n" + (log or "  none: nothing new in the design"))
        added = [l[1:] for l in git("diff", f"{since}..{target}", "--", "HANDOFF.md").splitlines() if l.startswith("+") and not l.startswith("+++")]
        if added:
            print("\nnew in HANDOFF.md:\n" + "\n".join("  " + l[:200] for l in added if l.strip())[:6000])
        files = git("diff", "--name-status", f"{since}..{target}", "--", "os", "src", "tokens", "dist/tokens.rs", "handoff/data").strip()
        if files:
            print("\nreference code that changed:\n" + "\n".join("  " + l for l in files.splitlines()))
        scenes = [l for l in git("diff", "--name-status", f"{since}..{target}", "--", "handoff/screens").splitlines() if l.endswith(".json")]
        if scenes:
            print("\nscenes added (A) or re-shot (M):\n  " + " ".join(f"{l.split()[0]}:{Path(l.split()[-1]).stem}" for l in scenes))

    # 1b. every movement of the design against the motion ledger: what moves anew, or
    # differently, is work before anything goes to the phone (tools/faceplate_motion.py)
    motion = sh(f"/usr/bin/python3 tools/faceplate_motion.py {target}")
    print("\nmovements:\n" + "\n".join("  " + l for l in (motion.stdout + motion.stderr).strip().splitlines()))

    # 2. the pictures of the target
    pinned = ROOT / f"build/faceplate-reference-{target}"
    if not (pinned / "handoff/screens/index.json").exists():
        pinned.mkdir(parents=True, exist_ok=True)
        archive = subprocess.run(["git", "-C", str(DESIGN), "archive", target, "handoff/screens"], capture_output=True, check=True).stdout
        subprocess.run(["tar", "-x", "-C", str(pinned)], input=archive, check=True)
    current = ROOT / "build/faceplate-reference-current"
    if current.is_symlink() or current.exists():
        current.unlink()
    current.symlink_to(pinned.name)
    print(f"\nreference pictures: {pinned.relative_to(ROOT)}")

    # 3. values from a clean export of the target
    with tempfile.TemporaryDirectory() as tmp:
        archive = subprocess.run(["git", "-C", str(DESIGN), "archive", target, "dist", "handoff/data", "os/looks.css", "os/shell.js", "os/apps", "tokens"], capture_output=True, check=True).stdout
        subprocess.run(["tar", "-x", "-C", tmp], input=archive, check=True)
        r = sh(f"/usr/bin/python3 tools/import_faceplate.py '{tmp}'")
        if r.returncode:
            print(r.stdout + r.stderr)
            raise SystemExit("import failed")
    changed = sh("git status --porcelain apps/lib/violet/src/faceplate").stdout.strip()
    print("imported values:" + ("\n" + changed if changed else " nothing changed"))

    # 4. every scene against the target's pictures
    build = sh("source ../violet-build-env.sh && cd apps && VIOLET_MAC_HOST=1 cargo build --release --locked " + " ".join(f"-p {a}" for a in APPS) + " --target-dir ../build/open-cargo-host", timeout=3600)
    if build.returncode:
        print(build.stderr[-3000:])
        raise SystemExit("the applications do not build for the Mac")
    log = OUT / f"sync-{target}.log"
    OUT.mkdir(parents=True, exist_ok=True)
    with open(log, "w") as f:
        subprocess.run(["/usr/bin/python3", "tools/faceplate_host.py", "--faults", "6", "--all"], cwd=ROOT, stdout=f, stderr=subprocess.STDOUT, timeout=7200)
    now = numbers(log)
    last_file = OUT / "sync-last.txt"
    before = numbers(OUT / last_file.read_text().strip()) if last_file.exists() else {}
    worse = [k for k in now if k in before and (full(before[k]) and not full(now[k]) or now[k][0] < before[k][0] - 0.5)]
    better = [k for k in now if k in before and (full(now[k]) and not full(before[k]) or now[k][0] > before[k][0] + 0.5)]
    new = [k for k in now if k not in before]
    print(f"\n{len(now)} scenes, {sum(full(v) for v in now.values())} with every edge and placement of the reference ({log.relative_to(ROOT)})")
    for title, keys in (("worse than at the last sync", worse), ("better", better), ("new", new)):
        if keys:
            print(f"{title}: " + ", ".join(f"{k} ({now[k][0]:.1f}%, edges {now[k][1]}/{now[k][2]}, placed {now[k][5]}/{now[k][6]})" for k in keys))
    last_file.write_text(log.name)
    print(f"\nwhen the port follows {target}: tools/faceplate_sync.py --mark {target}")


if __name__ == "__main__":
    main(sys.argv[1:])
