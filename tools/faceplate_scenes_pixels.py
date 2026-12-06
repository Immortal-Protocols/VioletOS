"""Scenes of Icons (the owner's own pictures, rounds 18, 20 and 23) for tools/faceplate_host.py."""
from faceplate_scenes import app

# round 23 (handoff/screens/icons.json): the head is the title, 8, the words for the agent at 98
# (the field, the agent's key at 324), 16; the label "Applications" at 162, the applications
# from 186, 64 high and 4 apart (Music, Recorder, Calculator, Compass, Notes, Maps, ...); at the
# foot the key "Create your own icon" (707, 81 high). The builder's own field at 84, and at its
# foot "Use for ..." where the first screen has its key.
FRONT_FIELD, FRONT_GO = (100, 122), (324, 122)
ROWS, PITCH, ROW = 186, 68, 64
BUILDER_FIELD = (100, 108)
FOOT_KEY = (180, 747)


def icons(then=None):
    return app("pixels", settings={"fp.notesIcon": "nib"}, then=then)


def editor(row):
    """Open the builder of the application in `row` (0 is the first, Music)."""
    def then(session):
        session.tap(180, ROWS + row * PITCH + ROW / 2)
        session.settle()
    return then


def create(session):
    """The key at the foot, "Create your own icon": the builder opens on an empty board."""
    session.tap(*FOOT_KEY)
    session.settle()


def words_typing(session):
    """Maps' builder, the caret in its field: nothing moves, the keyboard lies over the key at
    the foot."""
    editor(5)(session)
    session.tap(*BUILDER_FIELD)
    session.settle()


def agent(session):
    """"a small boat" written on the first screen and sent: the builder opens as New icon and
    the agent's picture (on the Mac the reference's stand-in) arrives."""
    session.tap(*FRONT_FIELD)
    session.settle()
    session.text("a small boat")
    session.settle()
    session.tap(*FRONT_GO)
    session.settle()


def which(session):
    """Then "Use for an application": which application takes it."""
    agent(session)
    session.tap(*FOOT_KEY)
    session.settle()


SCENES = {
    "icons": icons(),
    # Notes is the fifth application
    "icons-editor": icons(editor(4)),
    "icons-new": icons(create),
    "icons-agent": icons(agent),
    "icons-which": icons(which),
    "icons-words-typing": icons(words_typing),
}
