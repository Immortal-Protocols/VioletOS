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

# where the rows of the first page stand in Studio (logical px, their middles)
ROOT = {"Type": 270, "Spacing": 338, "Wi-Fi": 426, "Bluetooth": 494, "Hotspot": 562}


def opened(name):
    """The first page, then the row `name` touched."""
    def then(session):
        session.tap(180, ROOT[name])
        session.settle(quiet=.6)
    return owner_app("settings", then=then)


def found(words):
    """The first page, `words` typed into its search, then the first thing found touched."""
    def then(session):
        session.tap(180, 148)
        session.settle()
        session.text(words)
        session.settle()
        session.tap(180, 230)
        session.settle(quiet=.8)
    return owner_app("settings", then=then)


SCENES = {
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
    return owner_app("settings", then=then)


SCENES["owner-settings-none"] = searched("Night light")
