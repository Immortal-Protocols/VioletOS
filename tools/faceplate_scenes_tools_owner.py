"""The owner's Compass, Recorder and Calculator in Studio (8 Dec), as handoff/screens/owner-compass,
owner-recorder and owner-calculator show them. The Compass needs what the reference has: the map set,
a fix at the reference's home and the heading turned to 324 by the finger (as tools/faceplate_scenes_compass.py
does); the Recorder the two example recordings with the reference's days (6 and 3 December). These
scenes take the place of the plain ones of tools/faceplate_scenes_owner.py.

owner-recorder-live and owner-recorder-detail have no picture in the handoff: they are skipped unless
FACEPLATE points at a copy of handoff/screens that holds the design's own (Studio settings as OWNER,
shot bare: tools/shot.mjs out.png --frame --size 360x800 --state … --app recorder --do
"document.querySelector('[data-rec]').click()" --wait 4300, the do run with userGesture: true so the
audio starts; for the detail --do "document.querySelector('.rc-item').click()")."""
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil

from faceplate_scenes import CATALOG
from faceplate_scenes_maps import handset
from faceplate_scenes_owner import OWNER, owner_app

SETTINGS = {"fp.reduce": "on", **{f"fp.{k}": v for k, v in OWNER.items()}}
RATE = 16000


def library():
    """The two example recordings as the reference shows them on 8 December 2026: two and five days
    old (6 and 3 December), whatever day the scene is run on."""
    data = Path(__file__).resolve().parents[1] / "build/faceplate-host/data-recorder-owner"
    shutil.rmtree(data, ignore_errors=True)
    (data / "data").mkdir(parents=True)
    at = lambda day: int(datetime(2026, 12, day, 12, tzinfo=timezone.utc).timestamp())
    clip = lambda number, seconds, seed, day: dict(
        title=f"Recording {number}", created=at(day), source=number, seed=seed, start=0, end=seconds * RATE,
        deleted=False, speed=1.0, skip=False, enhance=False)
    (data / "data/recorder.library").write_text(json.dumps(dict(next=3, clips=[clip(2, 34, 3, 6), clip(1, 12, 7, 3)])))
    return data


def owner_recorder(then=None, env=None):
    def make(Session):
        session = Session("recorder", settings=SETTINGS, catalog=CATALOG, data=library(), env=env)
        session.settle()
        if then:
            then(session)
            session.settle()
        return session
    return make


def owner_compass(heading=324):
    def make(Session):
        session = handset(Session, "compass", settings=SETTINGS)
        dx = ((0 - heading + 180) % 360 - 180) * 2          # the shorter way round, half a degree to a pixel
        steps = 12
        session.drag([(180 - dx / 2 + dx * i / steps, 300) for i in range(steps + 1)], lift=False)
        session.wait(.25)
        session.up(180 + dx / 2, 300)
        session.settle()
        return session
    return make


def recording(session):
    """Record (the key across the foot) and stop the clock where the design's picture has it."""
    session.tap(180, 747)
    session.wait(4.6)
    session.settle()


def detail(session):
    """Open the first recording."""
    session.tap(180, 378)
    session.settle()


SIMULATED = {"VIOLET_RECORDER_INPUT": "simulated:4.3"}

SCENES = {
    "owner-compass": owner_compass(),
    "owner-recorder": owner_recorder(),
    # (no picture in the handoff: compared with a shot of the design taken the same way, if one is given)
    "owner-recorder-live": owner_recorder(then=recording, env=SIMULATED),
    "owner-recorder-detail": owner_recorder(then=detail),
    "owner-calculator": owner_app("calculator"),
}
