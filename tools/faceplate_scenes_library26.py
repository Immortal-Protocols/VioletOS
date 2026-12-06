"""Round 26, the eight themes, for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The six themes of round 25 are gone; eight follow Braun (tokens/themes.json at a445383):
honey, leaf, et66 (the dark one, shown in dark appearance), and the fields lichen, lilac and
mauve (in light appearance the ground is step 300 of the theme's ramp, the boxes 200), crate
and poster. Each is drawn on Home and in Music (Lo-Fi Hip-Hop's tapes, its accent key in the
theme's own accent), as the reference's theme-… and theme-…-music show it. (theme-…-settings
are Settings' own scenes, tools/faceplate_scenes_settings26.py.)
"""
from faceplate_scenes import app, home
from faceplate_scenes_music import LOFI, lift


def lofi(session):
    """Music's genres moved up 400 (as Music's own scenes do), then Lo-Fi Hip-Hop."""
    lift(session, 400)
    session.tap(*LOFI)
    session.settle()


# round 28 (dfeb4b9): the eight of round 26 are gone; four from the owner's pictures, all fields
THEMES = {"plan": "light", "navy": "light", "internet": "light", "print": "light"}


def dressed(name):
    return {"fp.theme": name, "fp.appearance": THEMES[name]}


SCENES = {}
for name in THEMES:
    SCENES[f"theme-{name}"] = home({"theme": name, "appearance": THEMES[name]})
    SCENES[f"theme-{name}-music"] = app("music", settings=dressed(name), then=lofi)
