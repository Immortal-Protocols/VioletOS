"""Missions on the owner's phone (8 Dec; faceplate os/apps/missions.js in Studio): the four
owner-* pictures of tools/export-handoff.mjs. Missions opens on its first place; Leaderboard
and Built are touched in the places at the foot; a mission's page is the first row touched."""
from faceplate_scenes_owner import owner_app


def place(x):
    def then(session):
        session.tap(x, 748)
        session.settle(quiet=.6)
    return then


def mission(session):
    session.tap(180, 361)
    session.settle(quiet=.8)


SCENES = {
    "owner-missions": owner_app("missions"),
    "owner-missions-board": owner_app("missions", then=place(180)),
    "owner-missions-built": owner_app("missions", then=place(292)),
    "owner-mission-page": owner_app("missions", then=mission),
}
