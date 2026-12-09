"""My Violet and the Store's Mine on the owner's phone (9 Dec; faceplate os/apps/myviolet.js,
os/appsheets.js, os/apps/store.js in Studio): the owner-* pictures of tools/export-handoff.mjs.
My Violet opens on Yours; an application's page is its first row touched (Rounds); Rename and
Open source are that page's first two rows; the Store's Mine is the second kind touched."""
from pathlib import Path

from faceplate_scenes_owner import owner_app as _owner_app


def owner_app(name, then=None):
    """As faceplate_scenes_owner's, with no page left asked for by an earlier run of the Store
    (/tmp/.faceplate-mine, which My Violet reads as it starts)."""
    make = _owner_app(name, then=then)

    def fresh(Session):
        Path("/tmp/.faceplate-mine").unlink(missing_ok=True)
        return make(Session)
    return fresh


def tap(*points, quiet=.8):
    def then(session):
        for x, y in points:
            session.tap(x, y)
            session.settle(quiet=quiet)
    return then


PAGE = (180, 327)          # the first row, Rounds
RENAME = (180, 567)        # the page's first row
SOURCE = (180, 657)        # its second
MINE_KIND = (98, 210)      # the Store's kinds: Top, Mine, …

SCENES = {
    "owner-myviolet": owner_app("myviolet"),
    "owner-myviolet-page": owner_app("myviolet", then=tap(PAGE)),
    "owner-rename": owner_app("myviolet", then=tap(PAGE, RENAME)),
    "owner-open-source": owner_app("myviolet", then=tap(PAGE, SOURCE)),
    "owner-store-mine": owner_app("store", then=tap(MINE_KIND)),
}
