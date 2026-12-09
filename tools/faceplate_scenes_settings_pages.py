"""Every page of Settings on the owner's phone (9 Dec, Studio), for tools/faceplate_host.py, against the design's
own pages shot by tools/settings_pages_design.mjs (one Chrome for all of them, localhost:4410):

    node tools/settings_pages_design.mjs build/settings-ref/handoff/screens/raw
    python3 tools/settings_ref.py                     (names them set-<page> beside an index.json)
    FACEPLATE=build/settings-ref FACEPLATE_PHONE=1 python3 tools/faceplate_host.py set-root set-wifi …

The phone says what it knows (its own system on About, its own applications), so a page whose words differ is
compared for its layout: the tiles' sides, gaps and corners, where words stand in them.
"""
from faceplate_scenes_owner import owner_app
from faceplate_scenes_settings_net import CELL, CONSENTS, INSTALLED
from faceplate_scenes_store_mix_owner import to_updates

ANSWERS = {"cellular": CELL, "consents": CONSENTS, "installed": INSTALLED}
ROOT = {"type": 270, "spacing": 338, "cell": 426, "wifi": 494, "bt": 562, "hotspot": 630}


def opened(name):
    def then(session):
        session.tap(180, ROOT[name])
        session.settle(quiet=.6)
    return owner_app("settings", then=then, answers=ANSWERS)


def found(words, **more):
    def then(session):
        session.tap(180, 148)
        session.settle()
        session.text(words)
        session.settle()
        session.tap(180, 230)
        session.settle(quiet=.8)
    return owner_app("settings", then=then, answers=ANSWERS, **more)


SCENES = {"set-root": owner_app("settings", answers=ANSWERS)}
SCENES.update({f"set-{n}": opened(n) for n in ROOT})
SCENES.update({f"set-{n}": found(w) for n, w in {
    "apn": "Access point", "agent": "Agent", "apps": "Applications", "look": "Look", "colours": "Colours",
    "display": "Display", "home": "Home screen", "sound": "Sound and touch", "battery": "Battery", "privacy": "Privacy",
    "lock": "Passcode", "time": "Date and time", "about": "About", "link": "Phone Link", "power": "Power",
}.items()})
SCENES["set-nettest"] = found("Connection test", env={"VIOLET_NETTEST": "21 48 180 304"})
SCENES["set-updates"] = owner_app("settings", then=to_updates, answers=ANSWERS)
