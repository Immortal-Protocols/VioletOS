#!/usr/bin/env python3
"""tools/settings_ref.py [RAW]: the design's Settings pages (tools/settings_pages_design.mjs, in RAW, by default
build/settings-ref/handoff/screens/raw) as reference pictures set-<page> for tools/faceplate_host.py, with an index.json."""
import json, shutil, sys
from pathlib import Path
ROOT = Path(__file__).resolve().parents[1]
raw = Path(sys.argv[1]) if len(sys.argv) > 1 else ROOT / "build/settings-ref/handoff/screens/raw"
out = ROOT / "build/settings-ref/handoff/screens"
scenes = []
for png in sorted(raw.glob("*.png")):
    name = "set-" + png.stem.replace("@", "-at-")
    shutil.copy(png, out / f"{name}.png")
    shutil.copy(png.with_suffix(".json"), out / f"{name}.json")
    scenes.append({"scene": name, "picture": f"{name}.png", "parts": f"{name}.json", "application": "settings"})
(out / "index.json").write_text(json.dumps({"note": "the design's Settings pages, localhost:4410", "scenes": scenes}, indent=1))
print(len(scenes), "pages")
