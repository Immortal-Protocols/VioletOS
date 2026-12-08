"""The scenes of the Faceplate handoff, as the handset's applications are driven to them
by tools/faceplate_host.py. A scene is a function that takes the Session class and
returns a session whose screen shows that scene."""

# (round 18: Icons, id `pixels`, stands after Health; round 29: Community is installed, after
# the Store and Settings)
CATALOG = [(n, {"pixels": "Icons"}.get(n, n.capitalize())) for n in
           "music recorder calculator compass notes maps arcade chess meld health pixels store settings community agent missions myviolet".split()]  # round 25 (os/shell.js CORE), round 29


def app(name, settings=None, then=None, **more):
    def make(Session):
        # the reference's pictures show every icon at rest: reduced motion keeps films on frame 0
        session = Session(name, settings={"fp.reduce": "on", **(settings or {})}, catalog=CATALOG, **more)
        session.settle()
        if then:
            then(session)
        return session
    return make


def home(settings=None, sizes=None, order=None, then=None):
    """Home, dressed by settings; `sizes` and `order` are the owner's layout (/data/home.layout)."""
    import json
    layout = {"order": order or [], "hidden": [], "sizes": {k: v.capitalize() for k, v in (sizes or {}).items()}}
    return app("home", settings={f"fp.{k}": v for k, v in (settings or {}).items()}, then=then,
               files={"home.layout": json.dumps(layout)})


def pulled(typed=""):
    """Pull Home down until search opens; then type."""
    def then(session):
        session.drag([(180, 300 + 12 * i) for i in range(12)])
        session.settle(quiet=.6)
        if typed:
            session.text(typed)
            session.settle()
    return then


def held(session):
    """Hold a tile: Home is edited."""
    session.tap(95, 300, hold=.75)
    session.wait(.4)


def carried(to, x=265, y=420):
    """Round 24 (tools/export-handoff.mjs at 630c489): in edit mode the tile Notes (its middle,
    as home-edit.json has it) is carried in twenty steps of 16 ms to `to` and held there."""
    def then(session):
        held(session)
        session.wait(.3)
        tx, ty = to
        session.drag([(x, y)] + [(x + (tx - x) * i / 20, y + (ty - y) * i / 20) for i in range(1, 21)], lift=False)
        session.wait(.7)
    return then


def resized(session):
    """Round 24: in edit mode the key in Compass's corner (home-edit.json) is touched once."""
    held(session)
    session.wait(.3)
    session.tap(151, 420)
    session.wait(1.1)


SCENES = {
    "home-bento": home(),
    "home-bar": home({"searchBar": "always"}),
    "home-index": home({"home": "index"}),
    "home-tones-lead": home({"tones": "lead"}),
    "home-greys": home({"ground": "300", "box": "100"}),
    "colours-graphite-home": home({"ground": "800", "box": "700"}),
    "home-dark": home({"appearance": "dark"}),
    "home-sizes": home(sizes={"recorder": "full", "compass": "quarter", "notes": "quarter", "calculator": "half", "maps": "half"}),
    "home-search": home(then=pulled()),
    "home-search-typed": home(then=pulled("co")),
    "home-edit": home(then=held),
    # the key at the foot is at (180, 756); carried to 150 above its middle, then onto it
    "home-edit-carry": home(then=carried((180, 606))),
    "home-edit-delete": home(then=carried((180, 756))),
    "home-edit-resized": home(then=resized),
    "icons-pixel": home({"iconTheme": "pixel"}),
    "icons-pixel-coarse": home({"iconTheme": "pixel", "pixelGrid": "coarse"}),
    "look-round": home({"corner": "round"}),
    "look-split-keys": home({"keys": "split"}),
    "look-large-type": home({"typeScale": "large", "fullIcon": "large"}),
    "look-lead-tile": home({"tones": "lead"}),
    "look-ash": home({"theme": "ash", "ground": "300", "box": "100"}),
    "look-anthracite": home({"theme": "anthracite", "appearance": "dark", "depth": "lifted"}),
    "home-concrete-dark": home({"theme": "concrete", "appearance": "dark"}),
    "home-slate-dark": home({"theme": "slate", "appearance": "dark"}),
    "settings": app("settings"),
}
SCENES.update({f"home-{name}": home({"theme": name}) for name in "signal grey paper sand sage slate concrete fog ash".split()})
SCENES.update({f"home-{shape}": home({"dots": shape}) for shape in "bold fine square diamond".split()})
SCENES.update({f"home-{join}": home({"join": join}) for join in "chosen slots strokes lines".split()})
SCENES.update({"home-line": home({"icons": "line"})})
SCENES.update({f"notes-icon-{name}": home({"notesIcon": name}, sizes={"notes": "full"}, order=["notes"]) for name in "page pencil caret quill".split()})


def settings_page(*path, settings=None):
    """Settings, with the rows named in `path` touched one after the other."""
    rows = {"Appearance": 582, "Display": 638, "Sound": 694,                      # first page
            "Look": 182, "Colours": 238, "Icons": 294, "Home": 350, "Agent": 406, "Parts": 462}  # the page Appearance
    def then(session):
        for name in path:
            session.tap(180, rows[name])
            session.settle()
    return app("settings", settings=settings, then=then)


SCENES.update({
    "settings-none": app("settings", env={"VIOLET_OFFER_HOLD_MS": "1300"}, then=lambda session: (session.tap(120, 130), session.settle(), session.text("night shift"), session.settle())),
    "settings-colours": settings_page("Appearance", "Colours"),
    "settings-home": settings_page("Appearance", "Home"),
    "settings-display": settings_page("Display"),
    "colours-stone-settings": app("settings", settings={"fp.ground": "300", "fp.box": "100"}),
    # print is computed (design e268069): a dark ground on 600, boxes on 400
    "colours-mid-settings": app("settings", settings={"fp.ground": "600", "fp.box": "400"}),
    "look-round-settings": app("settings", settings={"fp.corner": "round"}),
    "look-large-type-settings": app("settings", settings={"fp.typeScale": "large", "fp.fullIcon": "large"}),
    "look-ash-settings": app("settings", settings={"fp.theme": "ash", "fp.ground": "300", "fp.box": "100"}),
    "look-anthracite-settings": app("settings", settings={"fp.theme": "anthracite", "fp.appearance": "dark", "fp.depth": "lifted"}),
})


def agent(settings=None, then=None):
    """The agent's own screen. A made-up pairing (test keys, a relay that is not there) puts
    the application past its pairing screen without reaching anything outside this Mac."""
    saved = "seed " + "11" * 32 + "\npeer " + "22" * 32 + "\npeer_name Mac\n"
    # fp.v 12: the settings are already moved to round 20's (or the forms chosen here would be
    # moved to the edge when the application reads them)
    return app("agent", settings={"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12", **{f"fp.{k}": v for k, v in (settings or {}).items()}},
               then=then, files={"agent": saved})


SCENES.update({
    "agent-app": agent(),
    "agent-app-ring": agent({"agentForm": "ring"}),
    "agent-app-grain": agent({"agentForm": "grain"}),
})
