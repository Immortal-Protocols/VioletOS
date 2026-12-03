"""Scenes of Music for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The three mixtapes are the application's own (apps/open/music/src/synth.rs), so a fresh
start shows the reference's shelf.

The pictures of the player show a track at 0:04 with its grille alive. So that the same
moment can be drawn every time, VIOLET_MUSIC_HOLD=3750 makes the application wind a track
that starts to 3.75 s (where the reference's tape scale stands) and hold what the screen
shows there; the sound stops. What the grille shows at that moment is its own live picture.
"""
from faceplate_scenes import app

HOLD = {"VIOLET_MUSIC_HOLD": "3750"}
FIRST_TAPE = (180, 242)                    # the tile "Field tape": 170 to 314, under the search field
TRACK = lambda n: (180, 154 + 68 * (n - 1) + 32)   # a track of the tape, counted from 1
CLOSE = (28, 60)                           # the square key at the top left of the player


def tape(session):
    session.tap(*FIRST_TAPE)
    session.settle()


def play(number, then_close=False):
    def then(session):
        tape(session)
        session.tap(*TRACK(number))
        session.wait(1.2)
        session.settle()
        if then_close:
            session.tap(*CLOSE)
            session.settle()
    return then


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
    "music-shelf": app("music"),
    "music-none": held(1300, app("music", then=typed(120, 130, "dsd"))),
    "music-tape": app("music", then=tape),
    "music-player": app("music", then=play(2), env=HOLD),
    "music-player-bars": app("music", then=play(1), env=HOLD),
    "music-mini": app("music", then=play(3, then_close=True), env=HOLD),
    "colours-inverse-music": app("music", settings={"fp.ground": "850", "fp.box": "100"}),
}
