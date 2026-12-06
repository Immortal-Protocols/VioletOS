#!/usr/bin/env python3
"""Measure the pre-port main image in a separate checkout with a fresh guest disk per app."""
import argparse
import json
import mmap
import os
from pathlib import Path
import struct
import sys
import tempfile
import time

def guest(ram_file):
    root = Path(os.environ["FACEPLATE_STOCK"])
    sys.path.insert(0, str(root / "targets/qemu"))
    from home_grid import apps, icon
    app = os.environ["FACEPLATE_STOCK_APP"]
    listing = apps((root / "build/sel4/qemu-aarch64/initfs.cpio").read_bytes())
    ready = {"settings": b"settings: ready", "music": b"music: Locomo Music starting", "agent": b"agent:"}
    with open(ram_file, "rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as ram:
        def wait(marker):
            end = time.monotonic() + 60
            while marker not in ram[0x09220008:0x09221000]:
                if time.monotonic() > end:
                    raise RuntimeError(f"{app} did not report {marker!r}")
                time.sleep(.025)
        def touch(x, y):
            os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
        def stats():
            return struct.unpack_from("<8I", ram, 0x39450000 + 720*1600*4 + 64)
        wait(b"home: ready")
        time.sleep(1.5)
        touch(*icon(listing.index(app), listing))
        time.sleep(.12)
        os.write(1, bytes(6))
        wait(ready[app])
        time.sleep(1.3)
        before = stats()
        touch(359, 1586)
        time.sleep(.10)
        for y in (1520, 1450, 1350, 1200, 1000, 840):
            touch(359, y)
            time.sleep(.035)
        os.write(1, bytes(6))
        time.sleep(1.6)
        after = stats()
        assert after[0] == 0x53504d43 and after[1] > 0
        count = (after[2] - before[2]) & 0xffffffff
        ticks = (after[6] - before[6]) & 0xffffffff
        data = dict(compositions=count, mean_compositor_ms=round(ticks / (count * after[1]), 2) if count else None,
                    compositions_over_8_ms=(after[3] - before[3]) & 0xffffffff)
        Path(os.environ["FACEPLATE_STOCK_RESULT"]).write_text(json.dumps(data))

def main():
    if len(sys.argv)==2 and os.environ.get("FACEPLATE_STOCK_APP"):
        guest(sys.argv[1])
        return
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("stock", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    root = args.stock.resolve()
    os.environ["FACEPLATE_STOCK"] = str(root)
    sys.path.insert(0, str(root / "tools"))
    import run
    records = {}
    for app in ("settings", "music", "agent"):
        with tempfile.TemporaryDirectory() as temp:
            result = Path(temp) / "result.json"
            os.environ.update(FACEPLATE_STOCK_APP=app, FACEPLATE_STOCK_RESULT=str(result),
                              VIOLET_EMULATOR_DISK=str(Path(temp) / "fresh.disk"))
            if run.main(str(Path(__file__).resolve())):
                raise SystemExit(f"Stock {app} failed")
            records[app] = json.loads(result.read_text())
    args.output.write_text(json.dumps(records, indent=2) + "\n")
if __name__=="__main__":
    main()
