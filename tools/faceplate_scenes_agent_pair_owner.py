"""The agent's "Pair with your Mac" page on the owner's phone (9 Dec, Studio), for
tools/faceplate_host.py: the white page of round 42 (os/apps/handset.js `pairing` with the
`[data-form="studio"] .hs-agent` rules of os/looks.css), measured on handoff/screens/studio-pair:
the grey round key with its chevron, "Pair" centred with "with your Mac" under it, the code in
black dots on a grey tile, the two steps in one tile, the relay's row with its lamp, and the black
key "Scan the Mac's code" at the foot.

The design has no owner-* picture of this page: the scenes are measured on studio-pair (REFERENCE).
"""
from faceplate_scenes import app
from faceplate_scenes_owner import OWNER


def unpaired(env=None, then=None):
    """The agent with no Mac paired, dressed as the owner's phone: its pairing page."""
    settings = {"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12", **{f"fp.{k}": v for k, v in OWNER.items()}}
    return app("agent", settings=settings, then=then, env=env)


UP = {"VIOLET_AGENT_RELAY": "up"}

SCENES = {
    # the code on its grey tile, the steps, the relay connected (its lamp green)
    "owner-agent-pair": unpaired(UP),
    # the same while the relay is being reached: the small ring turns at the row's right
    "owner-agent-pair-relay": unpaired(),
    # (no Studio picture of these in the design: drawn to be looked at, measured on studio-pair)
    "owner-agent-pair-scan": unpaired({**UP, "VIOLET_AGENT_PAIR": "scan"}),
    "owner-agent-pair-pairing": unpaired({**UP, "VIOLET_AGENT_PAIR": "pairing:Studio Mac"}),
}

# the picture each scene is measured on, where its own name has none in the handoff
REFERENCE = {name: "studio-pair" for name in SCENES}
