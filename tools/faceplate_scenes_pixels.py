"""Scenes of Icons (the owner's own pictures, rounds 18 and 20) for tools/faceplate_host.py."""
from faceplate_scenes import app

# round 20: the words at 106 (the field, the agent's key at 324), "Draw one yourself" at 170,
# the applications from 282, 64 high and 4 apart; the builder's own field at 84
FRONT_FIELD, FRONT_GO = (100, 130), (324, 130)
BUILDER_FIELD = (100, 108)
USE = (180, 747)


def icons(then=None):
    return app("pixels", settings={"fp.notesIcon": "nib"}, then=then)


def editor(row):
    def then(session):
        session.tap(180, 282 + row * 68 + 32)
        session.settle()
    return then


def words_typing(session):
    """Notes' builder, the caret in its field: the board fits its room, the key rides the keyboard."""
    editor(4)(session)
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
    agent(session)
    session.tap(*USE)
    session.settle()


SCENES = {
    "icons": icons(),
    # Compass is the fourth application
    "icons-editor": icons(editor(3)),
    "icons-agent": icons(agent),
    "icons-which": icons(which),
    "icons-words-typing": icons(words_typing),
}
