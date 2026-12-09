#!/usr/bin/env python3
"""Keep the phone in step with the design on localhost, screen for screen (9 Dec, the owner: "make sure that in the
future, whenever I change something there, it also will look exactly like it did in the localhost").

    tools/owner_sync.py            the whole loop, then a table of every owner screen
    tools/owner_sync.py --compare  only build and compare (the design not re-shot, nothing imported)

1. In the design (~/Desktop/CLAUDE CODE/faceplate, its dev server on :4410 running): re-shoot every owner-* scene
   (tools/export-handoff.mjs: the owner's own system, Studio with their settings) so the reference pictures are
   what localhost shows now.
2. Import the design's values, themes, looks, icons, the rough marker pictures and the interaction numbers into the
   handset's code from a clean export of the design's last commit (tools/import_faceplate.py).
3. Pin those pictures as the reference (build/faceplate-reference-current), build every application for the Mac and
   draw every owner-* scene (tools/faceplate_host.py), compared pixel for pixel.
4. Print each screen's figure; anything under 97 % is listed as work, with its pair picture
   (build/faceplate-host/<scene>-pair.png: the design, the phone, their difference) and build/faceplate-host/index.html.

The design folder is only read: committed work is exported with git archive, never the working copy (which may hold
work in progress), except step 1, which needs the live server and writes only handoff/screens/owner-*.
"""
import json
import os
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DESIGN = Path(os.environ.get("FACEPLATE_REPO", Path.home() / "Desktop/CLAUDE CODE/faceplate"))
APPS = ["home", "missions", "music", "recorder", "compass", "calculator", "faceplate-notes", "arcade", "health", "store",
        "settings", "agent", "myviolet", "chess", "bitchat"]
THRESHOLD = 97.0
# only the packages this checkout has (an application merged later joins by itself)
APPS = [a for a in APPS if any(f'name = "{a}"' in c.read_text() for c in (ROOT / "apps/open").glob("*/Cargo.toml"))]


def sh(cmd, cwd=ROOT, timeout=3600):
    p = subprocess.run(["/bin/zsh", "-c", cmd], cwd=cwd, capture_output=True, text=True, timeout=timeout)
    return p.returncode, p.stdout + p.stderr


def owner_scenes():
    sys.path.insert(0, str(ROOT / "tools"))
    import importlib
    names = set()
    for f in sorted((ROOT / "tools").glob("faceplate_scenes*.py")):
        names.update(n for n in importlib.import_module(f.stem).SCENES if n.startswith("owner-"))
    return sorted(names)


def main():
    compare_only = "--compare" in sys.argv
    if not compare_only:
        js = (DESIGN / "tools/export-handoff.mjs").read_text()
        wanted = sorted(set(re.findall(r"o\('([a-z0-9-]+)'", js)))
        print(f"1. re-shooting {len(wanted)} owner scenes on localhost …")
        code, out = sh("node tools/export-handoff.mjs --only " + ",".join(f"owner-{w}" for w in wanted), cwd=DESIGN, timeout=1800)
        print("   " + (out.strip().splitlines() or ["?"])[-1])
        print("2. importing the design's values, pictures and numbers …")
        with tempfile.TemporaryDirectory() as tmp:
            subprocess.run(f"git -C '{DESIGN}' archive HEAD | tar -x -C '{tmp}'", shell=True, check=True)
            # the interaction numbers as the design states them now (handoff/data/interactions.json may lag a commit)
            subprocess.run(["node", "--input-type=module", "-e",
                            "import { INTERACTIONS } from './os/interactions.js'; import { writeFileSync, readFileSync } from 'node:fs';"
                            "const o = JSON.parse(readFileSync('handoff/data/interactions.json','utf8'));"
                            "writeFileSync('handoff/data/interactions.json', JSON.stringify({ note: o.note, ...INTERACTIONS }, null, 1));"], cwd=tmp, check=True)
            code, out = sh(f"/usr/bin/python3 tools/import_faceplate.py '{tmp}'")
            print("   " + (out.strip().splitlines() or ["done"])[-1])
            # the reference pictures as localhost shows them now (the working copy's owner-* shots)
        head = subprocess.run(["git", "-C", str(DESIGN), "rev-parse", "--short", "HEAD"], capture_output=True, text=True).stdout.strip()
        ref = ROOT / f"build/faceplate-reference-{head}-owner"
        (ref / "handoff/screens").mkdir(parents=True, exist_ok=True)
        subprocess.run(f"git -C '{DESIGN}' archive HEAD handoff/screens | tar -x -C '{ref}'", shell=True, check=True)
        subprocess.run(f"cp '{DESIGN}'/handoff/screens/owner-* '{ref}/handoff/screens/'", shell=True, check=True)
        link = ROOT / "build/faceplate-reference-current"
        if link.is_symlink() or link.exists():
            link.unlink()
        link.symlink_to(ref.name)
    print("3. building the applications for the Mac …")
    code, out = sh("source ../violet-build-env.sh && cd apps && VIOLET_MAC_HOST=1 cargo build --release --locked "
                   + " ".join(f"-p {a}" for a in APPS) + " --target-dir ../build/open-cargo-host")
    if code:
        print(out[-3000:])
        return 1
    scenes = owner_scenes()
    print(f"   comparing {len(scenes)} screens …")
    code, out = sh("FACEPLATE_PHONE=1 /usr/bin/python3 tools/faceplate_host.py " + " ".join(scenes), timeout=3600)
    rows, work = [], []
    for line in out.splitlines():
        m = re.match(r"^(owner-[a-z0-9-]+): ([0-9.]+)% equal", line)
        if m:
            rows.append((m.group(1), float(m.group(2))))
            if float(m.group(2)) < THRESHOLD:
                work.append(m.group(1))
        elif line.startswith("owner-"):
            rows.append((line.split(":")[0], None))
    print("\n4. the phone against localhost\n")
    for name, pct in rows:
        print(f"   {name:32} {'–' if pct is None else f'{pct:6.2f} %'}{'   ← work' if name in work else ''}")
    print(f"\n{len(rows) - len(work)} of {len(rows)} screens at {THRESHOLD:g} % or more. Pairs: build/faceplate-host/<scene>-pair.png")
    (ROOT / "build/faceplate-host/owner-sync.json").write_text(json.dumps({"rows": rows, "work": work}, indent=1))
    return 0 if not work else 2


if __name__ == "__main__":
    sys.exit(main())
