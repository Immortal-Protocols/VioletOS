"""Scenes of Music for tools/faceplate_host.py (see tools/faceplate_scenes.py).

Round 23: Music opens on the genres, two to a row (166 square, 4 apart, the list from 162);
a genre opens to its tapes. The mixtapes are the reference's own library (os/synth.js
`library`, apps/open/music/src/tapes_data.rs by tools/locomo_tapes.py): in every genre its
built-in tape (Field tape in Lo-Fi Hip-Hop, Night drive in Synth-Pop, Workshop in Cool Jazz)
and the stand-ins for what Locomo makes, named by a day.

The pictures of the player show a track at 0:04 with its grille alive. So that the same
moment can be drawn every time, VIOLET_MUSIC_HOLD=3750 makes the application wind a track
that starts to 3.75 s (where the reference's tape scale stands) and hold what the screen
shows there; the sound stops. What the grille shows at that moment is its own live picture.
"""
from faceplate_scenes import app

HOLD = {"VIOLET_MUSIC_HOLD": "3750"}
FIELD = (120, 122)                         # the search field: 98 to 146
LOFI = (95, 520)                           # Lo-Fi Hip-Hop (row 5, left) once the list is moved up 400
FIRST_TAPE = (180, 226)                    # the first tape of a genre: 154 to 298
TRACK = lambda n: (180, 154 + 68 * (n - 1) + 32)   # a track of the tape, counted from 1
CLOSE = (28, 60)                           # the square key at the top left of the player


def lift(session, by):
    """Move the list up `by` (slowly, so it is not thrown) and let it rest."""
    end = (180, 640 - by)
    session.drag([(180, 640 - by * k / 20) for k in range(21)], step=.03, lift=False)
    session.wait(.4)                       # held still: let go with no speed, so it is not thrown
    session.up(*end)
    session.settle(quiet=.8)


def tape(session):
    """Lo-Fi Hip-Hop, then its first tape (Field tape), as the reference's scene does."""
    lift(session, 400)
    session.tap(*LOFI)
    session.settle()
    session.tap(*FIRST_TAPE)
    session.settle()


def genre(session):
    """Lo-Fi Hip-Hop: Field tape and 2 December (handoff/screens/music-shelf)."""
    lift(session, 400)
    session.tap(*LOFI)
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
    "music-genres": app("music"),
    "music-genres-dark": app("music", settings={"fp.appearance": "dark"}),
    "music-genres-end": app("music", then=lambda s: [lift(s, 450) for _ in range(3)]),
    "music-find": app("music", then=typed(*FIELD, "house")),
    "music-none": held(1300, app("music", then=typed(*FIELD, "dsd"))),
    "music-shelf": app("music", then=genre),
    "music-tape": app("music", then=tape),
    "music-player": app("music", then=play(2), env=HOLD),
    "music-player-bars": app("music", then=play(1), env=HOLD),
    "music-mini": app("music", then=play(3, then_close=True), env=HOLD),
    "colours-inverse-music": app("music", settings={"fp.ground": "850", "fp.box": "100"}),
}
