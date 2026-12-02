"""Scenes of Icons (the owner's own pictures, round 18) for tools/faceplate_host.py."""
from faceplate_scenes import app

def icons(then=None):
    return app("pixels", settings={"fp.notesIcon": "nib"}, then=then)


def editor(row):
    def then(session):
        # the rows are 64 high, 4 apart, from 106
        session.tap(180, 106 + row * 68 + 32)
        session.settle()
    return then


SCENES = {
    "icons": icons(),
    # Notes is the fifth row
    "icons-editor": icons(editor(4)),
}
