"""Scenes of Recorder for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The reference's pictures were shot on 2 December 2026 with two example recordings, two and
five days old. The application makes the same two on its first start, but their dates then
move with the day; so the scenes start it on a library written here with the dates fixed
("30 november", "27 november"), and read the same on any day.

A recording needs a microphone and the Mac has none for the handset's applications:
VIOLET_RECORDER_INPUT=simulated:4.2 gives the application the reference's own stand-in for
a voice (the same syllables, a column every twentieth of a second) for 4.2 seconds and then
no more, so the picture can be taken at the moment the reference's was: 0:04.2.
"""
from datetime import datetime, timezone
import json
from pathlib import Path
import shutil

from faceplate_scenes import app

DATA = Path(__file__).resolve().parents[1] / "build/faceplate-host/data-recorder"
RATE = 16000


def library():
    """A data folder that holds the reference's two recordings as they stood on 2 December 2026."""
    shutil.rmtree(DATA, ignore_errors=True)
    (DATA / "data").mkdir(parents=True)
    at = lambda day: int(datetime(2026, 11, day, 12, tzinfo=timezone.utc).timestamp())
    clip = lambda number, seconds, seed, day: dict(
        title=f"Recording {number}", created=at(day), source=number, seed=seed, start=0, end=seconds * RATE,
        deleted=False, speed=1.0, skip=False, enhance=False)
    book = dict(next=3, clips=[clip(2, 34, 3, 30), clip(1, 12, 7, 27)])
    (DATA / "data/recorder.library").write_text(json.dumps(book))
    return DATA


def recorder(settings=None, then=None, env=None):
    def make(Session):
        return app("recorder", settings=settings, then=then, data=library(), env=env)(Session)
    return make


FIRST_BAR = (180, 195)      # the bar "Recording 2": 162 to 228 (round 23), under the search field
RECORD = (180, 747)         # the key across the deck


def swipe_open(session):
    """Pull the first bar a little to the left and let go while it moves: it rests open."""
    session.drag([(300 - 6 * i, FIRST_BAR[1]) for i in range(14)])
    session.settle()


def swipe_full(session):
    """Pull the first bar all the way and keep the finger down: the box fills the width."""
    session.drag([(330 - 12 * i, FIRST_BAR[1]) for i in range(26)], lift=False)
    session.settle()


def record(session):
    session.tap(*RECORD)
    session.wait(4.6)
    session.settle()


def detail(session):
    session.tap(*FIRST_BAR)
    session.settle()


SIMULATED = {"VIOLET_RECORDER_INPUT": "simulated:4.2"}

def held(ms, make):
    """The bar's film held at the reference's moment (VIOLET_OFFER_HOLD_MS, read on the Mac)."""
    import os
    def m(Session):
        os.environ["VIOLET_OFFER_HOLD_MS"] = str(ms)
        try:
            return make(Session)
        finally:
            os.environ.pop("VIOLET_OFFER_HOLD_MS", None)
    return m


def typed(x, y, words):
    """Touch a search field and type, the keyboard staying up (round 20's scenes of a search
    that finds nothing)."""
    def then(session):
        session.tap(x, y)
        session.settle()
        session.text(words)
        session.settle()
    return then


SCENES = {
    "recorder-list": recorder(),
    "recorder-none": held(1300, recorder(then=typed(120, 130, "harbour"))),
    "recorder-recording": recorder(then=record, env=SIMULATED),
    "recorder-recording-icons": recorder(settings={"fp.recKeys": "icons"}, then=record, env=SIMULATED),
    "recorder-detail": recorder(then=detail),
    "recorder-swipe": recorder(then=swipe_open),
    "recorder-swipe-full": recorder(then=swipe_full),
    "colours-light-on-dark-recorder": recorder(settings={"fp.ground": "200", "fp.box": "850"}),
}
