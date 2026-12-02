"""The scenes of the Faceplate handoff, as the handset's applications are driven to them
by tools/faceplate_host.py. A scene is a function that takes the Session class and
returns a session whose screen shows that scene."""

CATALOG = [(n, n.capitalize()) for n in
           "music recorder calculator compass notes maps chess health store settings agent".split()]


def app(name, settings=None, then=None, **more):
    def make(Session):
        session = Session(name, settings=settings, catalog=CATALOG, **more)
        session.settle()
        if then:
            then(session)
        return session
    return make


SCENES = {
    "home-bento": app("home"),
    "notes": app("notes"),
    "calculator": app("calculator"),
    "settings": app("settings"),
}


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
    "settings-colours": settings_page("Appearance", "Colours"),
    "settings-home": settings_page("Appearance", "Home"),
    "settings-display": settings_page("Display"),
    "colours-stone-settings": app("settings", settings={"fp.ground": "300", "fp.box": "100"}),
    "look-round-settings": app("settings", settings={"fp.corner": "round"}),
    "look-large-type-settings": app("settings", settings={"fp.typeScale": "large", "fp.fullIcon": "large"}),
    "look-ash-settings": app("settings", settings={"fp.theme": "ash", "fp.ground": "300", "fp.box": "100"}),
    "look-anthracite-settings": app("settings", settings={"fp.theme": "anthracite", "fp.appearance": "dark", "fp.depth": "lifted"}),
})
