#!/usr/bin/env python3
"""How near Display's Studio prompts come to the Faceplate reference.

Usage:
  rustc --edition=2021 --test -O system/compositor/tests/prompts_png.rs -o build/tests/display/prompts
  build/tests/display/prompts --ignored
  python3 tools/compare_prompts.py FACEPLATE   (its handoff/screens/owner-ask-*.png, owner-pair.png)

For each prompt, three crops are compared pixel by pixel: the card (`div.sy-ask` in the reference's
json, all of it); the card from 8 over its question down (the apps the phone has no picture of are
drawn without one, so their cards are lower: below the picture they must agree); and the band's
line (rows 16 to 48, all across). Under the card the stand-in Home differs from the reference's,
so nothing outside these is counted. Printed: the share of pixels
equal, within 16 and within 40 of the reference in every channel; and a picture of the
differences per prompt beside the pictures (…-diff.png: black equal, white 64 or more apart).
"""
import json
import sys
from pathlib import Path

from PIL import Image, ImageChops

ROOT = Path(__file__).resolve().parents[1]
PICS = ROOT / "build/tests/display/prompt-pictures"
PAIRS = [("studio-allow", "owner-ask-location"), ("studio-allow", "owner-allow"), ("studio-pair", "owner-pair")] + [
    (f"studio-ask-{k}", f"owner-ask-{k}") for k in ("microphone", "camera", "net", "bluetooth", "install", "jit", "agent")]


def card(parts):
    """The card's box and the row 8 over its question (device px)."""
    for i, p in enumerate(parts):
        if p.get("part") == "div.sy-ask":
            box = tuple(round(v * 2) for v in (p["x"], p["y"], p["x"] + p["w"], p["y"] + p["h"]))
            question = next(q for q in parts[i:] if q["kind"] == "text")
            return box, round(question["y"] * 2) - 8
    raise SystemExit("no div.sy-ask")


def score(a, b):
    diff = ImageChops.difference(a, b).convert("RGB")
    worst = [max(px) for px in diff.getdata()]
    n = len(worst)
    return tuple(100 * sum(1 for w in worst if w <= t) / n for t in (0, 16, 40)), diff


def main():
    screens = Path(sys.argv[1]) / "handoff/screens"
    print(f"{'prompt':22} {'card: equal / ≤16 / ≤40':26} {'question down':22} {'band line'}")
    for ours, theirs in PAIRS:
        a = Image.open(PICS / f"{ours}.ppm").convert("RGB")
        b = Image.open(screens / f"{theirs}.png").convert("RGB")
        box, q = card(json.loads((screens / f"{theirs}.json").read_text())["parts"])
        (c0, c16, c40), diff = score(a.crop(box), b.crop(box))
        lower = (box[0], q, box[2], box[3])
        (l0, l16, l40), _ = score(a.crop(lower), b.crop(lower))
        (b0, b16, b40), _ = score(a.crop((0, 16, 720, 48)), b.crop((0, 16, 720, 48)))
        print(f"{theirs:22} {c0:5.1f} {c16:5.1f} {c40:5.1f} %{'':8} {l0:5.1f} {l16:5.1f} {l40:5.1f} %  {b0:5.1f} {b16:5.1f} {b40:5.1f} %")
        diff.point(lambda v: min(255, v * 4)).save(PICS / f"{theirs}-diff.png")


if __name__ == "__main__":
    main()
