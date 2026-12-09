"""The owner's phone (8 Dec): exactly the system chosen on localhost, as the Faceplate scenes owner-*
(tools/export-handoff.mjs) show it: Studio, Inter, the rough marker pictures, gaps 4 and 4, Home 12
in, the essential applications on Home and Browser, Camera, Messages not built yet."""
from faceplate_scenes import app, home, pulled

OWNER = {"form": "studio", "theme": "studio", "typeface": "Inter", "iconTheme": "rough", "icons": "line",
         "switchStyle": "soft", "missionsLook": "studio", "look": "Studio", "seam": "4", "homeGap": "4",
         "homePad": "12", "agentForm": "edge"}
ORDER = ["missions", "music", "recorder", "compass", "calculator", "notes", "arcade", "health", "store",
         "settings", "browser", "camera", "messages"]


def owner_app(name, then=None, **more):
    return app(name, settings={f"fp.{k}": v for k, v in OWNER.items()}, then=then, **more)


SCENES = {
    "owner-home": home(OWNER, order=ORDER),
    # the keyboard in Studio (no design scene of its own: compare its part of owner-agent-typing)
    "owner-keyboard": home(OWNER, order=ORDER, then=pulled()),
    "owner-music": owner_app("music"),
    "owner-compass": owner_app("compass"),
    "owner-recorder": owner_app("recorder"),
    "owner-calculator": owner_app("calculator"),
    "owner-notes": owner_app("faceplate-notes"),
    "owner-arcade": owner_app("arcade"),
    "owner-store": owner_app("store"),
    "owner-settings": owner_app("settings"),
}
