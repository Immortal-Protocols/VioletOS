#!/bin/python3
"""Ping Pong Score: tap to score points for two players, undo, reset, new match."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, rgb

SAVE_KEY = "pingpong"

# Layout rectangles (x, y, w, h)
P1_SCORE = (60, 300, 280, 220)
P2_SCORE = (380, 300, 280, 220)
P1_PLUS = (60, 560, 280, 160)
P2_PLUS = (380, 560, 280, 160)
UNDO = (60, 760, 280, 140)
RESET = (380, 760, 280, 140)
NEW = (60, 940, 600, 140)
STATUS = (60, 1120, 600, 120)

# Colors
P1_COLOR = rgb(70, 130, 220)
P2_COLOR = rgb(220, 90, 70)


def new_state():
    """A fresh match: {"p1": int, "p2": int, "history": list of "p1"/"p2"}."""
    return {"p1": 0, "p2": 0, "history": []}


def score_point(state, who):
    """Add one point to who ("p1" or "p2") and record it in history."""
    if who == "p1":
        state["p1"] += 1
    else:
        state["p2"] += 1
    state["history"].append(who)


def undo_point(state):
    """Remove the most recent point scored, if any."""
    if not state["history"]:
        return
    who = state["history"].pop()
    if who == "p1":
        state["p1"] -= 1
    else:
        state["p2"] -= 1


def reset_scores(state):
    """Set both scores to zero but keep the history."""
    state["p1"] = 0
    state["p2"] = 0
    state["history"] = []


def new_match(state):
    """Clear the score and history for a fresh match."""
    state["p1"] = 0
    state["p2"] = 0
    state["history"] = []


def leader(state):
    """Return a short string describing who is leading."""
    if state["p1"] > state["p2"]:
        return "Player 1 leads"
    if state["p2"] > state["p1"]:
        return "Player 2 leads"
    return "Tied"


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(P1_PLUS, x, y):
        score_point(state, "p1")
    elif hit(P2_PLUS, x, y):
        score_point(state, "p2")
    elif hit(UNDO, x, y):
        undo_point(state)
    elif hit(RESET, x, y):
        reset_scores(state)
    elif hit(NEW, x, y):
        new_match(state)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Ping Pong Score")

    # Player panels
    s.rect(*P1_SCORE, P1_COLOR, radius=24)
    s.text_center(P1_SCORE[0], P1_SCORE[1] + 20, P1_SCORE[2], "PLAYER 1", size=32, color=WHITE_SAFE(), bold=True)
    s.text_center(P1_SCORE[0], P1_SCORE[1] + 70, P1_SCORE[2], str(state["p1"]), size=88, color=WHITE_SAFE(), bold=True)

    s.rect(*P2_SCORE, P2_COLOR, radius=24)
    s.text_center(P2_SCORE[0], P2_SCORE[1] + 20, P2_SCORE[2], "PLAYER 2", size=32, color=WHITE_SAFE(), bold=True)
    s.text_center(P2_SCORE[0], P2_SCORE[1] + 70, P2_SCORE[2], str(state["p2"]), size=88, color=WHITE_SAFE(), bold=True)

    # Score buttons
    s.button(*P1_PLUS, "Player 1 +", bg=P1_COLOR, ink=WHITE_SAFE(), size=40)
    s.button(*P2_PLUS, "Player 2 +", bg=P2_COLOR, ink=WHITE_SAFE(), size=40)

    # Controls
    s.button(*UNDO, "Undo", bg=PANEL, ink=INK, size=40)
    s.button(*RESET, "Reset", bg=PANEL, ink=INK, size=40)
    s.button(*NEW, "New match", bg=ACCENT, ink=WHITE_SAFE(), size=40)

    # Status line
    s.text_center(STATUS[0], STATUS[1] + 20, STATUS[2], leader(state), size=48, bold=True, color=INK)
    s.text_center(STATUS[0], STATUS[1] + 70, STATUS[2], "Points scored: %d" % len(state["history"]), size=32, color=MUTED)

    s.show()


def WHITE_SAFE():
    """Return a white-ish ink color for text on colored panels."""
    return rgb(255, 255, 255)


def main():
    state = violet.load(SAVE_KEY, None)
    if state is None:
        state = new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save(SAVE_KEY, state)
            draw(s, state)


if __name__ == "__main__":
    main()
