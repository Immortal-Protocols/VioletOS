"""Music in Studio with motion on, on the Mac (tools/faceplate_host.py's Session): how often it
presents and how much it redraws while nothing is touched, on the genres (the drawings boil at 8
a second), at the end of the genres (and the ring), on Tapes (nothing moves), and whether the
drawings do change.   FACEPLATE_PHONE=1 python3 apps/open/music/tools/boil_check.py"""
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[4]
sys.path.insert(0, str(ROOT / "tools"))
import faceplate_host as host  # noqa: E402
from faceplate_scenes import CATALOG  # noqa: E402
from faceplate_scenes_owner import OWNER  # noqa: E402

settings = {f"fp.{k}": v for k, v in OWNER.items()}
settings["fp.reduce"] = "off"
s = host.Session("music", settings=settings, catalog=CATALOG)
s.settle(limit=2)


def watch(what, seconds=2.125):
    n0, p0 = s.presents, len(s.frame_px)
    a = s.picture()
    time.sleep(seconds)
    b = s.picture()
    px = s.frame_px[p0:]
    changed = sum(1 for i in range(0, len(a), 4) if a[i:i + 3] != b[i:i + 3])
    print(f"{what}: {s.presents - n0} presents in {seconds} s, {sum(px) / max(1, len(px)):.0f} px each on average, {changed} pixels differ")


watch("genres")
for _ in range(2):
    s.drag([(180, 700 - 600 * k / 24) for k in range(25)], step=.03, lift=False)
    s.wait(.4)
    s.up(180, 100)
    s.settle(quiet=.5, limit=3)
watch("the end of the genres")
s.tap(264, 748)
s.settle(quiet=.5, limit=3)
watch("tapes")
s.tap(180, 137)
s.settle(quiet=.5, limit=3)
s.tap(180, 351)
s.wait(1.0)
watch("the player, playing")
s.tap(34, 66)
s.wait(.8)
s.tap(34, 66)
s.wait(.8)
watch("tapes with the mini player, playing")
s.close()
