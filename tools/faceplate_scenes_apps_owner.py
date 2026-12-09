"""Notes and the Arcade on the owner's phone (9 Dec, faceplate aa0385b), for tools/faceplate_host.py:
a search in Notes that finds nothing ("No notes", the keyboard put away), and the Arcade held (Add to
Home on every row, Done at the foot). The reference pictures are tools/export-handoff.mjs's
owner-notes-none and owner-arcade-held. The scenes keep motion reduced (faceplate_scenes.app), so the
held rows stand still, as the reference's picture has them."""
from faceplate_scenes_owner import owner_app

FIELD = (180, 140)          # Notes' search field (114, 52 high)
EMPTY = (180, 500)          # the list's window under the line that says so: nothing there
FIRST_ROW = (180, 547)      # the Arcade's first game (its rows from 504, 86 high)


def none(session):
    session.tap(*FIELD)
    session.settle()
    session.text("zebra")
    session.settle()
    # a touch on nothing takes the caret from the field, and the keyboard goes
    session.tap(*EMPTY)
    session.settle(quiet=.8)


def held(session):
    session.tap(*FIRST_ROW, hold=1.0)
    session.settle(quiet=.8)


SCENES = {
    "owner-notes-none": owner_app("faceplate-notes", then=none),
    "owner-arcade-held": owner_app("arcade", then=held),
}
