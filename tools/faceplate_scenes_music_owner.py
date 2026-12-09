"""Music in Studio on the owner's phone (8 Dec; 9 Dec, faceplate 8157a77 and aa0385b), for
tools/faceplate_host.py: the places, the end of the first page, the first genre opened in place,
"rain" searched, Favourites' page, a tape, the player (paused), the tape line held, Tapes with the
mini player. The reference pictures are tools/export-handoff.mjs's owner-music* scenes."""
from faceplate_scenes_owner import owner_app

TAPES = (264, 760)          # the place Tapes at the foot (the places 12 over the foot: 732)
FIRST_ROW = (180, 137)      # the first tape of Tapes
PLAY_ALL = (180, 351)       # a tape's black Play
PLAY = (180, 663)           # the player's play key (the deck 12 over the foot)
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
    # (9 Dec) the first page is 1453 taller than its window: three lifts reach its end
    for _ in range(3):
        lift(session, 600)


FIRST_PILL = (180, 497)     # the first genre's pill (Future French House) on the first page
FAVOURITES = (100, 355)     # the row Favourites
FIELD = (180, 270)          # the field Search music
NOTHING = (180, 530)        # under what "rain" finds and over the keyboard: nothing there


def opened(session):
    session.tap(*FIRST_PILL)
    session.wait(.6)
    session.settle(quiet=.8)


def searched(session):
    session.tap(*FIELD)
    session.settle()
    session.text("rain")
    session.settle()
    # a touch on nothing takes the caret from the field, and the keyboard goes
    session.tap(*NOTHING)
    session.settle(quiet=.8)


def favourites(session):
    session.tap(*FAVOURITES)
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
    session.down(128, 562)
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
    "owner-music-open": owner_app("music", then=opened),
    "owner-music-search": owner_app("music", then=searched),
    "owner-music-favs": owner_app("music", then=favourites),
    "owner-music-tape": owner_app("music", then=tape),
    "owner-music-player": owner_app("music", then=player),
    "owner-music-scrub": owner_app("music", then=scrub),
    "owner-music-mini": owner_app("music", then=mini),
}
