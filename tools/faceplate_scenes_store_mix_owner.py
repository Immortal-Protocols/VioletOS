"""(9 Dec, faceplate 7858068) The Store's first page as count and index together (storeLook `mix`,
the design's default) and Settings › Updates as the build, on the owner's phone.

owner-store-mix: the Store as it opens (the reference's phone has Browser, Camera and Messages
installed, as owner-store). owner-store-mix-games: the page scrolled until the switch of four
stands at the top, then Games touched. (The reference's own picture of it was taken after the
browser scrolled the switch into view: everything in it, the key at the foot too, stands 52
higher than the phone can show it. Here the switch stands where the phone shows it at the top,
under the status bar and its fade, 52 lower than in that picture: tools/faceplate_host.py
REFERENCE_DEFECTS says so.)
owner-settings-updates: Settings' first page drawn to its end and its row Updates touched; the
Mac has no update server (VIOLET_UPDATE_URL), which the design shows as up to date."""
from faceplate_scenes_owner import owner_app
from faceplate_scenes_store_owner import INSTALLED, SETTINGS

# where the switch of four stands on the first page (logical px, its top) and its keys' middles
SWITCH_TOP = 820
KEYS_X = (55, 138, 221, 304)
# the switch is drawn up to just under the status bar and its fade (52): the page scrolled 768
UNDER_BAND = 52
SLOP = 10


def store(then=None):
    """The Store with the owner's applications, offline: the catalogue the image carries (the
    Mac would otherwise add what GitHub lists today, and the figure would not be the design's)."""
    def make(Session):
        session = Session("store", settings=SETTINGS, catalog=INSTALLED, env={"STORE_OFFLINE": "1"})
        session.settle()
        if then:
            then(session)
        return session
    return make


def scrolled_to_switch(then_x):
    def then(session):
        # two slow drags, each held before it lets go (no throw); the slop is taken out of each
        each = (SWITCH_TOP - UNDER_BAND) / 2 + SLOP
        for _ in range(2):
            session.drag([(180, 700 - each * i / 30) for i in range(31)], step=.02, lift=False)
            session.wait(.3)
            session.up(180, 700 - each)
            session.settle(quiet=.6)
        session.tap(then_x, UNDER_BAND + 26)
        session.settle(quiet=.8)
    return then


def to_updates(session):
    # three slow drags take the first page to its end (it goes no further), then Updates
    for _ in range(3):
        session.drag([(180, 700 - 25 * i) for i in range(25)], step=.02, lift=False)
        session.wait(.3)
        session.up(180, 100)
        session.settle(quiet=.5)
    session.tap(180, 521)
    session.settle(quiet=.8)


SCENES = {
    "owner-store-mix": store(),
    "owner-store-mix-games": store(then=scrolled_to_switch(KEYS_X[1])),
    "owner-settings-updates": owner_app("settings", then=to_updates),
}
