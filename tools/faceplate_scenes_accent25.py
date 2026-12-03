"""Round 25, the accent key, for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The accent key is lit from its corner with a grain (`accentKey: grain`, in use) in every
picture of the reference that has one; `accent-plain` is Music's genres with the key flat.
"""
from faceplate_scenes import app

SCENES = {
    # The accent key without its grain (accentKey: plain): Music's first screen
    "accent-plain": app("music", settings={"fp.accentKey": "plain"}),
}
