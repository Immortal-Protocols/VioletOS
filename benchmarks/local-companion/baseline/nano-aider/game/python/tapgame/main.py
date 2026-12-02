#!/bin/python3
"""Tapgame: local-only VioletOS Python game."""
import sys
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, BLACK

LEFT = (60, 520, 280, 420)
RIGHT = (380, 520, 280, 420)
TARGETS = {"left": LEFT, "right": RIGHT}


def inside(box, x, y):
    x0, y0, w, h = box
    return x0 <= x < x0 + w and y0 <= y < y0 + h


def other_side(side):
    return "right" if side == "left" else "left"


def load_best():
    try:
        return int(violet.load("best", 0) or 0)
    except Exception:
        return 0


def save_best(best):
    violet.save("best", int(best))


def new_state():
    return {"side": "left", "score": 0, "best": load_best()}


def tap(state, x, y):
    box = TARGETS[state["side"]]
    if inside(box, x, y):
        score = state["score"] + 1
        best = max(state["best"], score)
        save_best(best)
        return {"side": other_side(state["side"]), "score": score, "best": best}
    return {"side": state["side"], "score": 0, "best": state["best"]}


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Tapgame")
    s.text_center(60, 300, 600, f"Score {state['score']}", size=64, bold=True, bg=BACKGROUND)
    s.text_center(60, 380, 600, f"Best {state['best']}", size=40, color=MUTED, bg=BACKGROUND)
    for side, box in TARGETS.items():
        current = side == state["side"]
        bg = ACCENT if current else PANEL
        ink = BLACK if current else INK
        s.rect(*box, bg, radius=32)
        s.text_center(box[0], box[1] + 170, box[2], side.upper(), size=64, bold=True, color=ink, bg=bg)


def main():
    state = new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            before = state["score"]
            state = tap(state, e.x, e.y)
            if state["score"] > before:
                violet.beep(880, 60)
            draw(s, state)


if __name__ == "__main__":
    main()
