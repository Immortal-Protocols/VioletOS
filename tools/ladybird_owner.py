#!/usr/bin/env python3
"""The Browser (Ladybird) in Studio against the design's pictures (9 Dec; faceplate 93a3fda os/apps/browser.js):
owner-browser (the start page) and owner-browser-page (a page under the bar), drawn by Ladybird's own Mac render
(`ladybird --studio`, apps/open/ladybird/src/main.rs) and measured as tools/faceplate_host.py measures every scene.

    tools/ladybird_owner.py [BIN]     BIN: a Mac build of apps/open/ladybird (default build/ladybird-host/release/ladybird)

The start page is drawn with the design's Recent (tools/ladybird_owner/history.txt: Seed bank, Violet OS, Berlin)
and the phone's four favourites; the page is the design's (tools/ladybird_owner/seed-bank.html) as Ladybird lays it
out, its address https://en.wikipedia.org/wiki/Seed_bank. Ladybird needs Ladybird's Rust (1.98); on 1.91 the Mac
build is `RUSTC_BOOTSTRAP=1 RUSTFLAGS="-Zcrate-attr=feature(maybe_uninit_write_slice)
-Zcrate-attr=feature(maybe_uninit_slice)" cargo build --release --target-dir ../../../build/ladybird-host`
in apps/open/ladybird."""
import os
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent
sys.path.insert(0, str(HERE))
import faceplate_host as fh  # noqa: E402


def ppm_to_bgra(path):
    data = Path(path).read_bytes()
    parts = data.split(b"\n", 1)
    head, pixels = parts[0], parts[1]
    _, w, h, _ = head.split()
    assert (int(w), int(h)) == (fh.W, fh.H), head
    out = bytearray(fh.W * fh.H * 4)
    out[0::4], out[1::4], out[2::4], out[3::4] = pixels[2::3], pixels[1::3], pixels[0::3], b"\xff" * (fh.W * fh.H)
    return bytes(out)


def main():
    binary = Path(sys.argv[1] if len(sys.argv) > 1 else ROOT / "build/ladybird-host/release/ladybird")
    reference = fh.reference_dir() / "handoff/screens"
    fh.OUT.mkdir(parents=True, exist_ok=True)
    fixtures = HERE / "ladybird_owner"
    scenes = {
        "owner-browser": [],
        "owner-browser-page": [str(fixtures / "seed-bank.html"), "https://en.wikipedia.org/wiki/Seed_bank"],
    }
    worst = 100.0
    for name, more in scenes.items():
        ppm = fh.OUT / f"{name}.ppm"
        subprocess.run([str(binary), "--studio", str(fixtures / "history.txt"), str(ppm), *more], check=True, cwd=fixtures)
        record = fh.compare(name, ppm_to_bgra(ppm), reference, fh.OUT)
        worst = min(worst, record["equal_pixels_pct"])
        print(f"{name}: {record['equal_pixels_pct']}% equal ({record['near_pixels_pct']}% within {fh.NEAR}) · edges {record['edges']} · colours {record['flat_colours']} · placed {record['placed']}")
        for fault in record["faults"][:8]:
            print("   ", fault)
    return 0 if worst >= 95 else 2


if __name__ == "__main__":
    sys.exit(main())
