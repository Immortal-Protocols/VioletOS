"""The agent's "Pair with your Mac" page on the owner's phone (9 Dec, Studio; item 45), for
tools/faceplate_host.py: the white page of os/apps/handset.js `pairPage` (`.pm` of os/looks.css,
interactions.pairMac), measured on handoff/screens/studio-pair, -scan and -pairing: the grey round
key with its chevron, the name on one line and one sentence under it, the code in black dots on the
white with no plate, how it stands in words with the small ring (no lamp), and the grey key "Scan
the Mac's code instead" at the foot.
"""
from faceplate_scenes import app
from faceplate_scenes_owner import OWNER


def unpaired(env=None, then=None):
    """The agent with no Mac paired, dressed as the owner's phone: its pairing page."""
    settings = {"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12", **{f"fp.{k}": v for k, v in OWNER.items()}}
    return app("agent", settings=settings, then=then, env=env)


UP = {"VIOLET_AGENT_RELAY": "up"}

SCENES = {
    # the code on the white, "Waiting for your Mac" with the small ring
    "owner-agent-pair": unpaired(UP),
    # the same while the relay is being reached: "Connecting to the relay"
    "owner-agent-pair-relay": unpaired(),
    "owner-agent-pair-scan": unpaired({**UP, "VIOLET_AGENT_PAIR": "scan"}),
    "owner-agent-pair-pairing": unpaired({**UP, "VIOLET_AGENT_PAIR": "pairing:Studio Mac"}),
}

# the picture each scene is measured on, where its own name has none in the handoff
REFERENCE = {"owner-agent-pair": "studio-pair", "owner-agent-pair-relay": "studio-pair", "owner-agent-pair-scan": "studio-pair-scan", "owner-agent-pair-pairing": "studio-pair-pairing"}
