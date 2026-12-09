"""Settings' pages on the owner's phone (8 Dec, Studio), for tools/faceplate_host.py.

The design's handoff has a picture of Settings' first page only (owner-settings). The pages
under it are shot from the design itself by tools/faceplate_settings_reference.mjs into
build/faceplate-reference-settings/handoff/screens (with owner-settings linked beside them):

    REF=build/faceplate-reference-settings/handoff/screens
    node tools/faceplate_settings_reference.mjs $REF owner-settings-spacing --do "document.querySelector('[data-nav=spacing]').click()"
    (the same for type (data-nav=studioType), display, about, time, agent, hotspot)
    FACEPLATE=build/faceplate-reference-settings FACEPLATE_PHONE=1 python3 tools/faceplate_host.py owner-settings-spacing …

The phone's pages say what the phone has (About lists its own system, Date and time its own
cities), so a page whose words differ from the design's is compared for its layout.
"""
from faceplate_scenes_owner import owner_app

# (9 Dec) the handset in the design's situation (os/apps/handset.js): a radio on T-Mobile's LTE, so Mobile data stands
# first in the connections, and the design's five networks with Studio joined (faceplate_scenes_settings_pages.WIFI)
from faceplate_scenes_settings_pages import WIFI

# where the rows of the first page stand in Studio (logical px, their middles)
ROOT = {"Type": 270, "Spacing": 338, "Mobile data": 426, "Wi-Fi": 494, "Bluetooth": 562, "Hotspot": 630}


def opened(name):
    """The first page, then the row `name` touched."""
    def then(session):
        session.tap(180, ROOT[name])
        session.settle(quiet=.6)
    return owner_app("settings", then=then, answers=WIFI)


def found(words):
    """The first page, `words` typed into its search, then the first thing found touched."""
    def then(session):
        session.tap(180, 148)
        session.settle()
        session.text(words)
        session.settle()
        session.tap(180, 230)
        session.settle(quiet=.8)
    return owner_app("settings", then=then, answers=WIFI)


SCENES = {
    "owner-settings": owner_app("settings", answers=WIFI),
    "owner-settings-type": opened("Type"),
    "owner-settings-spacing": opened("Spacing"),
    "owner-settings-hotspot": opened("Hotspot"),
    "owner-settings-display": found("Display"),
    "owner-settings-about": found("About"),
    "owner-settings-time": found("Date and time"),
    "owner-settings-agent": found("Agent"),
}
SCENES.update({
    "owner-settings-wifi": opened("Wi-Fi"),
    "owner-settings-bluetooth": opened("Bluetooth"),
})


def searched(words):
    """The first page with `words` searched for and the keyboard put away (its search key)."""
    def then(session):
        session.tap(180, 148)
        session.settle()
        session.text(words)
        session.settle()
        session.tap(335, 758)
        session.settle(quiet=.8)
    return owner_app("settings", then=then, answers=WIFI)


SCENES["owner-settings-none"] = searched("Night light")

# (9 Dec, faceplate 240f3f0) Wi-Fi › a secured network: the password card over the list
def password(session):
    session.tap(180, ROOT["Wi-Fi"])
    session.settle(quiet=.6)
    session.tap(180, 397)
    session.settle(quiet=.8)


SCENES["owner-wifi-password"] = owner_app("settings", then=password, answers=WIFI)


# (9 Dec, faceplate 8332971, item 49) Studio's slider: Sound and touch; Display's brightness held and
# drawn on to the screen's right edge (as far as a finger goes), not let go
def held_bar(session):
    session.tap(180, 148)
    session.settle()
    session.text("Display")
    session.settle()
    session.tap(180, 230)
    session.settle(quiet=.8)
    y = 146 + 28
    session.drag([(212 + 12.25 * i, y) for i in range(13)], step=.03, lift=False)
    session.settle(quiet=.8)


SCENES["owner-settings-sound"] = found("Sound and touch")
SCENES["owner-settings-display-held"] = owner_app("settings", then=held_bar, answers=WIFI)
