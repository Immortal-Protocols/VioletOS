"""(9 Dec, faceplate 7858068) The Store's first page as count and index together (storeLook `mix`,
the design's default) and Settings › Updates as the build, on the owner's phone.

owner-store-mix: the Store as it opens (the reference's phone has Browser, Camera and Messages
installed, as owner-store). owner-store-mix-games: the page scrolled until the switch of four
stands at the top, then Games touched. (The reference's own picture of it was taken after the
browser scrolled the switch into view: everything in it, the key at the foot too, stands 52
higher than the phone can show it, so only the rows and the switch can match.)
owner-settings-updates: Settings' first page drawn to its end and its row Updates touched; the
Mac has no update server (VIOLET_UPDATE_URL), which the design shows as up to date."""
from faceplate_scenes_owner import owner_app
from faceplate_scenes_store_owner import INSTALLED, with_catalog

# where the switch of four stands on the first page (logical px, its top) and its keys' middles
SWITCH_TOP = 820
KEYS_X = (55, 138, 221, 304)


def scrolled_to_switch(then_x):
    def then(session):
        # drawn up slowly and held before letting go: no throw
        steps = 40
        session.drag([(180, 760 - SWITCH_TOP * i / steps) for i in range(steps + 1)], step=.02, lift=False)
        session.wait(.3)
        session.up(180, 760 - SWITCH_TOP)
        session.settle(quiet=.6)
        session.tap(then_x, 26)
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
    "owner-store-mix": with_catalog("store", INSTALLED),
    "owner-store-mix-games": with_catalog("store", INSTALLED, then=scrolled_to_switch(KEYS_X[1])),
    "owner-settings-updates": owner_app("settings", then=to_updates),
}
