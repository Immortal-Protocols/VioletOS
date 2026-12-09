"""(9 Dec, faceplate 7858068) The Store's first page as count and index together (storeLook `mix`,
the design's default) and Settings › Updates as the build, on the owner's phone.

owner-store-mix: the Store as it opens (the reference's phone has Browser, Camera and Messages
installed, as owner-store). owner-store-mix-games: Games touched in the switch of four, which
stands 12 under the search field (faceplate 8332971; nothing to scroll to any more).
owner-store-add, owner-store-add-typed (faceplate 8332971): Add an app touched, its card over the
keyboard; then an address typed.
owner-settings-updates: Settings' first page drawn to its end and its row Updates touched; the
Mac has no update server (VIOLET_UPDATE_URL), which the design shows as up to date."""
from faceplate_scenes_owner import owner_app
from faceplate_scenes_store_owner import INSTALLED, SETTINGS

# where the switch of four stands on the first page (logical px, its top) and its keys' middles
SWITCH_TOP = 178
KEYS_X = (55, 138, 221, 304)
# the key at the foot, Add an app (its middle)
ADD = (180, 756)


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


def chose(then_x):
    def then(session):
        session.tap(then_x, SWITCH_TOP + 26)
        session.settle(quiet=.8)
    return then


def added(typed=None):
    def then(session):
        session.tap(*ADD)
        session.settle(quiet=.8)
        if typed:
            session.text(typed)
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
    "owner-store-mix-games": store(then=chose(KEYS_X[1])),
    "owner-store-add": store(then=added()),
    "owner-store-add-typed": store(then=added("wonderdawg/violetos-moonlander")),
    "owner-settings-updates": owner_app("settings", then=to_updates),
}
