"""Scenes of the Arcade and of Home in round 25 for tools/faceplate_host.py (see
tools/faceplate_scenes.py).

Round 25: the games live in the Arcade (Chess, Meld, every game fetched); the Arcade and
Community have tiles on Home and Chess has none. The handset's catalogue of these scenes is
the shared one with the Arcade, Meld and Community in it.
"""
import json

# the round's catalogue: the Arcade after Maps, its games after it; Community (installed,
# round 29) after the Store and Settings
ROUND = [(n, {"pixels": "Icons"}.get(n, n.capitalize())) for n in
         "music recorder calculator compass notes maps arcade chess meld health pixels store settings community agent".split()]


def session(name, catalog=None, settings=None, files=None, then=None):
    def make(Session):
        # the reference's pictures show every icon at rest: reduced motion keeps films on frame 0
        s = Session(name, settings={"fp.reduce": "on", **(settings or {})}, catalog=catalog or ROUND, files=files)
        s.settle()
        if then:
            then(s)
        return s
    return make


def held(session):
    """Hold Chess, the wide tile: the Arcade is edited."""
    session.tap(180, 190, hold=.75)
    session.wait(.4)


def home(installed=(), then=None):
    layout = {"order": [], "hidden": [], "sizes": {}}
    return session("home", catalog=ROUND + [(n, n.capitalize()) for n in installed], files={"home.layout": json.dumps(layout)}, then=then)


SCENES = {
    "arcade": session("arcade"),
    "arcade-edit": session("arcade", then=held),
    # twelve applications and the suggestion: Weather, Browser and Camera fetched
    "home-many": home(installed=("weather", "browser", "camera")),
}
