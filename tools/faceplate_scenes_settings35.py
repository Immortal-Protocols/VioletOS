"""Settings with the reference's first page (Faceplate 3909347, os/apps/settings.js `root`),
for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The first page's third group is Look, Colours, Display, Home screen, Sound and touch: there
is no "Appearance" door any more. These scenes take the place of the ones in
tools/faceplate_scenes.py that went through it (this file is read after that one, so its
scenes win).
"""
from faceplate_scenes import app

# where the rows of the first page's third group stand (logical px)
ROOT = {"Look": 582, "Colours": 638, "Display": 694, "Home screen": 750}


def settings_page(*path, settings=None):
    """Settings, with the rows of the first page named in `path` touched one after the other."""
    def then(session):
        for name in path:
            session.tap(180, ROOT[name])
            session.settle()
    return app("settings", settings=settings, then=then)


SCENES = {
    "settings-colours": settings_page("Colours"),
    "settings-home": settings_page("Home screen"),
    "settings-display": settings_page("Display"),
}
