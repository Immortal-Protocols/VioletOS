"""Scenes of pairing the agent with a Mac, round 26 (os/apps/handset.js `pairing`), for
tools/faceplate_host.py.

On the Mac the agent has no Mac to pair with and its relay (127.0.0.1:9) is never there, so the
Mac build reads: VIOLET_AGENT_RELAY=up (the relay's row says it is connected), VIOLET_AGENT_PAIR
(`scan`: the camera's view, with no picture in it; `pairing:NAME`: pairing with a Mac of that
name). "No camera here" is reached as on the phone without a camera: the key at the foot.
"""
from faceplate_scenes import app

# the key at the foot (pair-code.json: 336 × 81 at (12, 707))
FOOT = (180, 747)


def unpaired(env=None, then=None):
    """The agent with no Mac paired: its pairing screen."""
    return app("agent", settings={"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12"},
               then=then, env=env)


def foot(session):
    session.tap(*FOOT)
    session.settle(quiet=.6)


UP = {"VIOLET_AGENT_RELAY": "up"}

SCENES = {
    # the code in dots on its light plate, the steps counted, the relay connected
    "pair-code": unpaired(UP),
    # the same while the relay is being reached: a small ring turns in its row
    "pair-relay": unpaired(),
    "pair-scan": unpaired({**UP, "VIOLET_AGENT_PAIR": "scan"}),
    "pair-nocam": unpaired(UP, then=foot),
    # pairing: the agent's ring of fine dust in the plate, no key at the foot
    "pair-pairing": unpaired({**UP, "VIOLET_AGENT_PAIR": "pairing:Studio Mac"}),
}
