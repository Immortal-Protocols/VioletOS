"""Music in Studio on the owner's phone (8 Dec), for tools/faceplate_host.py: the places, the end
of the genres, a genre, a tape, the player (paused), the tape line held, Tapes with the mini
player. The reference pictures other than owner-music and owner-music-tapes are shot from the
design's dev server by apps/open/music/tools/shoot_reference.mjs (FACEPLATE=build/faceplate-reference-music)."""
from faceplate_scenes_owner import owner_app

TAPES = (264, 748)          # the place Tapes at the foot
FIRST_ROW = (180, 137)      # the first tape of Tapes
PLAY_ALL = (180, 351)       # a tape's black Play
PLAY = (180, 651)           # the player's play key
ROUND = (34, 66)            # the round key at the top left: back, close


def lift(session, by, start=700):
    """Move the list up `by` (slowly, so it is not thrown) and let it rest."""
    end = start - by
    session.drag([(180, start - by * k / 24) for k in range(25)], step=.03, lift=False)
    session.wait(.4)
    session.up(180, end)
    session.settle(quiet=.8)


def tapes(session):
    session.tap(*TAPES)
    session.settle(quiet=.6)


def end(session):
    lift(session, 600)
    lift(session, 600)


def genre(session):
    """Lo-Fi Hip-Hop (the ninth genre, row 5 left) once the list is moved up 400."""
    lift(session, 400)
    session.tap(95, 475)
    session.settle(quiet=.8)


def tape(session):
    tapes(session)
    session.tap(*FIRST_ROW)
    session.settle(quiet=.8)


def player(session):
    tape(session)
    session.tap(*PLAY_ALL)
    session.wait(1.9)
    session.tap(*PLAY)                     # paused at 0:02, as the reference's picture
    session.settle(quiet=.6)


def scrub(session):
    player(session)
    session.down(128, 550)
    session.wait(.6)
    session.settle(quiet=.4)


def mini(session):
    player(session)
    session.tap(*ROUND)
    session.settle(quiet=.8)
    session.tap(*ROUND)
    session.settle(quiet=.8)


SCENES = {
    "owner-music-tapes": owner_app("music", then=tapes),
    "owner-music-end": owner_app("music", then=end),
    "owner-music-genre": owner_app("music", then=genre),
    "owner-music-tape": owner_app("music", then=tape),
    "owner-music-player": owner_app("music", then=player),
    "owner-music-scrub": owner_app("music", then=scrub),
    "owner-music-mini": owner_app("music", then=mini),
}
