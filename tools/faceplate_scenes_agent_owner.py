"""The agent's own screen on the owner's phone (8 Dec, Studio), for tools/faceplate_host.py: the
black page with the ring over "What should we make?", the suggestions and the composer
(handoff/screens/owner-agent.json), and the same with words typed and the keyboard up
(owner-agent-typing.json)."""
from faceplate_scenes import app
from faceplate_scenes_owner import OWNER

# the composer (owner-agent.json): its tile 344 × 98 at (8, 690); a touch on its words
FIELD = (180, 716)


def agent(env=None, then=None):
    """The agent past its pairing (as tools/faceplate_scenes_agent25.py), dressed as the owner's phone."""
    saved = "seed " + "11" * 32 + "\npeer " + "22" * 32 + "\npeer_name Mac\n"
    settings = {"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12", **{f"fp.{k}": v for k, v in OWNER.items()}}
    return app("agent", settings=settings, then=then, files={"agent": saved}, env=env)


def typed(words):
    def then(session):
        session.tap(*FIELD)
        session.settle()
        session.text(words)
        session.settle()
    return then


ASKED = "Build a weather application"
ANSWER = ("I would write that application from the parts of this system and put its tile on Home. "
          "Tell me what it should do first.")

SCENES = {
    "owner-agent": agent(),
    "owner-agent-typing": agent(then=typed("Where is the nearest water")),
    # the same Studio agent in conversation (round 41/42 pictures, dressed the same way): your
    # words, its words with the ring above them and the three keys; thinking, Thinking beside
    # the ring; talking, the ring listening over "Listening"
    "studio-agent-talk": agent({"VIOLET_AGENT_TALK": ">" + ASKED + "|" + ANSWER}),
    "studio-agent-thinking": agent({"VIOLET_AGENT_TALK": ">" + ASKED, "VIOLET_AGENT_PHASE": "thinking"}),
    "studio-agent-talking": agent({"VIOLET_AGENT_PHASE": "listening"}),
}
