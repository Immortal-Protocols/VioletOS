"""Scenes of the agent's own screen, round 25, for tools/faceplate_host.py (see
tools/faceplate_scenes.py, which holds agent-app, agent-app-ring and agent-app-grain).

On the Mac the agent has no paired Mac to talk to: a conversation is handed to it in
VIOLET_AGENT_TALK (lines split by `|`, yours starting with `>`), what it is doing in
VIOLET_AGENT_PHASE (listening, thinking, speaking), and VIOLET_AGENT_DICTATING=1 has the text
box dictating as if the Mac had said it is ready. Only the Mac build of the agent reads them.
"""
from faceplate_scenes import app

ASKED = "Build a weather application"
ANSWER = ("I would write that application from the parts of this system and put its tile on Home. "
          "Tell me what it should do first.")
# the text box (handoff/screens/agent-app.json): its plate from 704, the plus key at (20, 748),
# the microphone at 272, the orange key at 308, all 32 square
FIELD, PLUS = (180, 724), (36, 764)


def agent(env=None, then=None):
    """The agent's own screen, past its pairing (as `agent` in tools/faceplate_scenes.py)."""
    saved = "seed " + "11" * 32 + "\npeer " + "22" * 32 + "\npeer_name Mac\n"
    return app("agent", settings={"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12"},
               then=then, files={"agent": saved}, env=env)


def typed(words):
    def then(session):
        session.tap(*FIELD)
        session.settle()
        session.text(words)
        session.settle()
    return then


def plus(session):
    session.tap(*PLUS)
    session.settle()


SCENES = {
    # a written request, and the agent thinking: the ring of fine dust where its answer will be
    "agent-thinking-ring": agent({"VIOLET_AGENT_TALK": ">" + ASKED, "VIOLET_AGENT_PHASE": "thinking"}),
    "agent-app-talk": agent({"VIOLET_AGENT_TALK": ">" + ASKED + "|" + ANSWER}),
    # talking with it here: the ring gives way, the orange key stops
    "agent-app-talking": agent({"VIOLET_AGENT_PHASE": "listening"}),
    "agent-app-typing": agent(then=typed("Where is the nearest water")),
    "agent-app-attach": agent(then=plus),
    "agent-app-dictate": agent({"VIOLET_AGENT_DICTATING": "1"}),
}
