"""Scenes of Store for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The reference's Store lists the design's catalogue (extra.js) and none of the handset's own;
a session without a catalogue shows the same, in the catalogue's order (the handset has no
count of fetches to order Top by). `installed` names those that are on the handset. Two scenes are pictures of something that moves (a fetch half way, the
build film playing): for those the Store's clocks are stopped at one moment with
STORE_SCENE_MS, which only the Mac build of the Store reads.
"""

KEY_DOWN, KEY_ENTER = 4, 0x100 | 0x28
LIFECYCLE, APPS_CHANGED = 7, 5
NAMES = {"weather": "Weather", "browser": "Browser", "camera": "Camera", "messages": "Messages", "calendar": "Calendar"}
# round 25 (handoff/screens/store.json): the field at 98, 48 high; the kinds at 154; bars 64
# high and 4 apart from 218 down; the key is the square of 40 at the right end
ROW = lambda i: 218 + 68 * i + 32
KEY_X, FIELD = 316, (120, 122)


def store(settings=None, installed=(), then=None, held_ms=None):
    def make(Session):
        env = {"STORE_SCENE_MS": str(held_ms)} if held_ms is not None else None
        session = Session("store", settings=settings, catalog=[(n, NAMES[n]) for n in installed] or None, env=env)
        session.settle()
        if then:
            then(session)
        return session
    return make


def search(words):
    """Touch the search field, type, and put the keyboard away with its own key."""
    def then(session):
        session.tap(*FIELD)
        session.settle()
        session.text(words)
        session.settle()
        session.send(KEY_DOWN, code=KEY_ENTER)
        session.settle()
    return then


def fetch(session):
    session.tap(KEY_X, ROW(1))          # Browser's key


def fetched(session):
    """The application that was asked for arrives: on the handset the catalogue changes."""
    fetch(session)
    session.settle()
    (session.dir / "apps/.home").write_text("browser\tBrowser\n")
    session.send(LIFECYCLE, value=APPS_CHANGED)


def suggested(session):
    """Home opens the Store on an application that could exist by leaving its name."""
    from pathlib import Path
    Path("/tmp/.faceplate-suggestion").write_text("weather")
    session.focus()


def add(session):
    session.tap(180, 747)               # "Add an app": the sheet rises
    session.settle()
    session.tap(180, 670)               # its field: the keyboard comes and the sheet rides on it
    session.settle()


SCENES = {
    "store": store(),
    "store-installed": store(installed=["weather"]),
    # the reference's picture (0.17) was taken 746 ms into a fetch of 1400: its bar is 179 of 336
    # wide (its measurements, taken a moment later, say 182.83)
    "store-fetching": store(then=fetch, held_ms=746),
    # the reference's picture was taken about 350 ms after the arrival and shows the whole check
    # mark and no fill: the moment held here is 400 ms after it (the check stands until 950)
    "store-fetched": store(then=fetched, held_ms=400),
    "store-search": store(then=search("ca")),
    # the reference's picture shows frame 10 of the build film (12 a second: 750 to 833 ms;
    # its measurements, taken a moment later, list frame 11)
    "store-none": store(then=search("tides"), held_ms=900),
    "store-add": store(then=add),
    "colours-inverse-store": store(settings={"fp.ground": "850", "fp.box": "100"}),
    # an application that could exist, opened from its tile on Home: on the handset the Store draws it
    "suggestion": store(then=suggested),
}
