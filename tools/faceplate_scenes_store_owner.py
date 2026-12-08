"""(8 Dec) The owner's Store, Notes, Arcade, Health and the page of an application not built yet,
as the Faceplate scenes owner-* show them (tools/faceplate_scenes_owner.py has the system).

owner-store: the reference's phone has Browser, Camera and Messages installed (its settings'
`installed`), so they are here under the names they arrive by (ladybird, obskura, buzz).
owner-not-built: Home's tile `suggest-browser` writes the id to /tmp/.faceplate-suggestion and
opens the Store (home/src/edit.rs `open_suggestion`); here the file is written after the Store
has started and the Store is given the screen again, which is when it reads it."""
from pathlib import Path

from faceplate_scenes import CATALOG
from faceplate_scenes_owner import OWNER, owner_app

SETTINGS = {"fp.reduce": "on", **{f"fp.{k}": v for k, v in OWNER.items()}}


def with_catalog(name, catalog, then=None):
    def make(Session):
        session = Session(name, settings=SETTINGS, catalog=catalog)
        session.settle()
        if then:
            then(session)
        return session
    return make


def suggested(app_id):
    def then(session):
        Path("/tmp/.faceplate-suggestion").write_text(app_id)
        session.focus()
        session.settle(quiet=.6)
    return then


INSTALLED = CATALOG + [("ladybird", "Browser"), ("obskura", "Camera"), ("buzz", "Messages")]

SCENES = {
    "owner-store": with_catalog("store", INSTALLED),
    "owner-health": owner_app("health"),
    "owner-not-built": owner_app("store", then=suggested("browser")),
}
