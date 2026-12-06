"""Scenes of Maps for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The handset of these scenes stands where the reference stands: it holds the bundled map set
(apps/lib/atlas/maps/berlin.vmap: Lastbook's own map set, the centre of Berlin, the same shapes
and points as the reference's os/data/map.json since Faceplate round 23; its licence is in
apps/lib/atlas/maps/NOTICE) and its location service answers with a fix at the reference's
home, the middle of that map.
Everything else is done with what the handset has: one finger."""
import shutil
import struct
from pathlib import Path

from faceplate_scenes import CATALOG

ROOT = Path(__file__).resolve().parents[1]
HOME = (52.52, 13.405)            # round 23 (HANDOFF "Maps shows Lastbook's map"): "you" at the middle


def handset(Session, name, settings=None):
    """A session of `name` on a handset that has the map set and knows where it is."""
    store = ROOT / "build/faceplate-host/store-atlas"
    (store / "data").mkdir(parents=True, exist_ok=True)
    shutil.copyfile(ROOT / "apps/lib/atlas/maps/berlin.vmap", store / "data/lastbook-map.vmap")

    class Handset(Session):
        def answer(self, line):
            if line == "location":
                return "fix " + " ".join(struct.pack(">d", v).hex() for v in HOME) + "\n"
            return super().answer(line)

    session = Handset(name, settings=settings, catalog=CATALOG, data=store)
    session.settle()
    return session


def maps(settings=None, then=None):
    def make(Session):
        session = handset(Session, "maps", settings)
        if then:
            then(session)
            session.settle()
        return session
    return make


def twice(session, x, y):
    """Two taps in one place: the map comes closer by two about that point."""
    session.tap(x, y)
    session.wait(.12)
    session.tap(x, y)
    session.settle(quiet=.5)


def street(session):
    # The reference turns the wheel sixteen times over the point 250 under the band's foot:
    # the ground under it stays there until the map is as near as it goes, 3.2 px a metre.
    # One finger gets there with four double taps: three over the same point, the fourth
    # 19.5 higher. (Measured on round 22's Kronberg map, 233 m north of you, the camera
    # 219.9 m north; the taps still land on Berlin, the metres are to be measured again.)
    for _ in range(3):
        twice(session, 180, 286)
    twice(session, 180, 266.5)


def water(session):
    session.tap(180, 756)          # All · Help · Water · Supplies · Food


def pulled_up(session):
    session.tap(180, 658)          # the line the tray is pulled by


def card(session):
    water(session)
    session.settle()
    session.tap(180, 792)          # the nearest water: the first row, whose top shows under the kinds
    session.settle(quiet=.6)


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
    "maps": maps(),
    "maps-none": held(1500, maps(then=typed(180, 700, "bakery"))),
    "maps-street": maps(then=street),
    "maps-water": maps(then=water),
    "maps-list": maps(then=pulled_up),
    "maps-card": maps(then=card),
    "maps-dark": maps(settings={"fp.appearance": "dark"}),
    "maps-round": maps(settings={"fp.corner": "round"}),
}

# Print is computed (design e268069): ground and boxes both on 300, the pair the owner found
# unreadable: the tray at rest, its search field and its kinds.
SCENES["colours-mid-maps"] = maps(settings={"fp.ground": "300", "fp.box": "300"})
