#!/usr/bin/env python3
"""tools/settings_layout.py PAGE.json ...: a page of the design as numbers: every tile (x, w, h, corner, gap to the one
above), every text (left, top, size, its inset from the tile it stands in), to check one rule for all."""
import json, sys
for f in sys.argv[1:]:
    parts = json.load(open(f))["parts"]
    boxes = [p for p in parts if p["kind"] == "box" and p["y"] > 60 and p["w"] < 360]
    texts = [p for p in parts if p["kind"] == "text" and p["y"] > 60]
    print("==", f.split("/")[-1])
    last = None
    for b in sorted(boxes, key=lambda b: (b["y"], b["x"])):
        gap = round(b["y"] - last, 1) if last is not None else "-"
        inside = [t for t in texts if b["x"] <= t["x"] < b["x"] + b["w"] and b["y"] <= t["y"] < b["y"] + b["h"]]
        ins = " ".join(f'"{t["text"][:18]}"+{round(t["x"]-b["x"],1)},{round(t["y"]-b["y"],1)}' for t in inside[:3])
        print(f'  box {b["part"][:18]:18} x{b["x"]:6} y{b["y"]:7} w{b["w"]:6} h{b["h"]:6} r{b["radius"]:4} {b["fill"]:22} gap {gap}  {ins}')
        if b["w"] > 200:
            last = b["y"] + b["h"]
    for t in texts:
        if not any(b["x"] <= t["x"] < b["x"] + b["w"] and b["y"] <= t["y"] < b["y"] + b["h"] for b in boxes):
            print(f'  text "{t["text"][:40]}" x{t["x"]} y{t["y"]} size {t["size"]} {t["color"]}')
