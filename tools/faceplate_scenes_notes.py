"""Scenes of Notes for tools/faceplate_host.py (see tools/faceplate_scenes.py)."""
import atexit
import calendar
import json
from pathlib import Path
import shutil
import tempfile
import time

# The notes of the reference (SEED in os/apps/notes.js) and the day each of its pictures
# shows: the pictures were taken on 2 December, so the notes read "today", "30 november"
# and "26 november". A first start of the application seeds the same texts by their age
# (five hours, two days, six days); the scenes give it these days outright, so a picture
# drawn on any other day can still be compared.
NOTES = [
    (None, "Water\nPump behind the school works again. Bring the blue canister."),
    ((11, 30), "Radio\nNews on 102.4 at seven and at nineteen."),
    ((11, 26), "Tape for Sunday\nSide A, Grey room, Line out"),
]


def store():
    """A data folder that holds those notes, as the application saves them."""
    now = int(time.time())
    year = time.gmtime(now).tm_year
    notes = []
    for day, text in NOTES:
        if day is None:
            made = now
        else:
            made = calendar.timegm((year, day[0], day[1], 12, 0, 0))
            if now - made < 2 * 86400:      # not yet that far back this year: last year's
                made = calendar.timegm((year - 1, day[0], day[1], 12, 0, 0))
        notes.append([made, made, text])
    folder = Path(tempfile.mkdtemp(prefix="fph-notes-", dir="/tmp"))
    atexit.register(shutil.rmtree, folder, ignore_errors=True)
    (folder / "data").mkdir()
    (folder / "data/notes.faceplate.1").write_text(json.dumps([1, notes]))
    return folder


def notes(settings=None, then=None):
    def make(Session):
        session = Session("notes", settings=settings, data=store())
        session.settle()
        if then:
            then(session)
        return session
    return make


def open_first(session):
    """Touch the first bar: the note arrives from the right and the keyboard comes up."""
    session.tap(180, 200)
    session.settle()


def search(session):
    """Touch the search field: the keyboard comes up and the large key is a control high."""
    session.tap(100, 130)
    session.settle()


def swipe_first(session):
    """Pull the first bar a third of the way aside and let go at rest: it stays open."""
    y = 211
    session.drag([(300, y)] + [(300 - 4 * i, y) for i in range(1, 16)], lift=False)
    session.wait(.25)
    session.up(240, y)
    session.settle()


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
    "notes": notes(),
    "notes-note": notes(then=open_first),
    "notes-swipe": notes(then=swipe_first),
    "notes-typing": notes(then=search),
    "notes-none": held(1300, notes(then=typed(100, 130, "tide table"))),
    "colours-graphite-notes": notes({"fp.ground": "800", "fp.box": "700"}),
    "home-compact-apps": notes({"fp.density": "compact"}),
    "look-round-notes": notes({"fp.corner": "round"}),
    "look-large-type-notes": notes({"fp.typeScale": "large", "fp.fullIcon": "large"}),
    "look-ash-notes": notes({"fp.theme": "ash", "fp.ground": "300", "fp.box": "100"}),
    "look-anthracite-notes": notes({"fp.theme": "anthracite", "fp.appearance": "dark", "fp.depth": "lifted"}),
    "look-split-keys-notes": notes({"fp.keys": "split"}),
    "look-lead-tile-notes": notes({"fp.tones": "lead"}),
}

# Print is computed (design e268069): boxes on 500, the middle of the ramp, print plain black.
SCENES["colours-mid-notes"] = notes({"fp.ground": "200", "fp.box": "500"})
