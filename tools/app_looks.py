#!/usr/bin/env python3
"""The pictures of applications in the App Store: each a whole phone with it open, taken from a running emulator.

    python3 tools/app_looks.py chess music notes            opens each, waits, and takes its picture
    python3 tools/app_looks.py --now moonlander             takes what is on the screen now
    python3 tools/app_looks.py --from picture.png meld      makes one of a picture that is there

They go to apps/open/store/looks/NAME.png, 360 by 800 with at most 256 colours, and are listed in
apps/open/store/src/looks.rs (`OWN`). The emulator is Violet Agent's (tools/violet_emu.py ctl); --support-dir names
another one's folder. An application made for others carries its picture itself: `phone.png` in its repository.
"""
import argparse
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from PIL import Image

ROOT = Path(__file__).resolve().parent.parent
LOOKS = ROOT / "apps/open/store/looks"


def ctl(support, *what):
    extra = ["--support-dir", support] if support else []
    r = subprocess.run([sys.executable, str(ROOT / "tools/violet_emu.py"), "ctl", *extra, *what], capture_output=True, text=True)
    if r.returncode:
        raise SystemExit(f"{' '.join(what)}: {r.stderr.strip() or r.stdout.strip()}")


def small(source, name):
    picture = Image.open(source).convert("RGB").resize((360, 800), Image.LANCZOS)
    LOOKS.mkdir(exist_ok=True)
    out = LOOKS / f"{name}.png"
    picture.quantize(256, method=Image.Quantize.MAXCOVERAGE, kmeans=4, dither=Image.Dither.NONE).save(out, optimize=True)
    print(f"{out.relative_to(ROOT)}: {out.stat().st_size // 1024} KB")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("names", nargs="+")
    p.add_argument("--support-dir", default="")
    p.add_argument("--now", action="store_true")
    p.add_argument("--from", dest="source")
    p.add_argument("--wait", type=float, default=3.0)
    a = p.parse_args()
    for name in a.names:
        if a.source:
            small(a.source, name)
            continue
        with tempfile.TemporaryDirectory() as d:
            shot = Path(d) / "shot.png"
            if not a.now:
                ctl(a.support_dir, "apps", "launch", name)
                time.sleep(a.wait)
            ctl(a.support_dir, "screenshot", str(shot))
            small(shot, name)


if __name__ == "__main__":
    main()
