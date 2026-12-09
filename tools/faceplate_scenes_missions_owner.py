"""Missions on the owner's phone (8 Dec; faceplate os/apps/missions.js in Studio): the four
owner-* pictures of tools/export-handoff.mjs. Missions opens on its first place; Leaderboard
and Built are touched in the places at the foot; a mission's page is the first row touched."""
import tempfile
from pathlib import Path

from faceplate_scenes_owner import owner_app


def place(x):
    def then(session):
        session.tap(x, 748)
        session.settle(quiet=.6)
    return then


def mission(session):
    session.tap(180, 361)
    session.settle(quiet=.8)


# (9 Dec, Faceplate e5e53c9) A mission taken on is being built: Built lists it in progress, and
# its page says "Building Focus Timer." over the key "Open Violet" (owner-built-open). The phone
# keeps what was taken on in /data/missions/started.json; Focus Timer is mission 178.
def taken(*numbers):
    folder = Path(tempfile.mkdtemp(prefix="fph-missions-"))
    (folder / "missions").mkdir()
    (folder / "missions/started.json").write_text('{"started":[%s]}' % ",".join(map(str, numbers)))
    return {"VIOLET_FAKE_DATA": str(folder)}


def built_open(session):
    place(292)(session)
    session.tap(180, IN_PROGRESS)
    session.settle(quiet=.8)


# the first row In progress on Built
IN_PROGRESS = 345


SCENES = {
    "owner-built-open": lambda Session: owner_app("missions", then=built_open, env=taken(178))(Session),
    "owner-missions": owner_app("missions"),
    "owner-missions-board": owner_app("missions", then=place(180)),
    "owner-missions-built": owner_app("missions", then=place(292)),
    "owner-mission-page": owner_app("missions", then=mission),
}
