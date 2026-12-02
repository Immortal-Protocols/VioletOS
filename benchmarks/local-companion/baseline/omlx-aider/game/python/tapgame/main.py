#!/bin/python3
"""Tapgame: a local-only VioletOS Python game."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

LEFT = (60, 520, 280, 520)
RIGHT = (380, 520, 280, 520)
KEY_BEST = "best"


def load_best():
    try:
        value = violet.load(KEY_BEST, 0)
        return int(value) if isinstance(value, int) else 0
    except Exception:
        return 0


def save_best(best):
    violet.save(KEY_BEST, int(best))


def new_state():
    return {"score": 0, "best": load_best(), "side": "left"}


def target_rect(side):
    return LEFT if side == "left" else RIGHT


def inside(rect, x, y):
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def handle_tap(state, x, y):
    active = target_rect(state["side"])
    if inside(active, x, y):
        state["score"] += 1
        if state["score"] > state["best"]:
            state["best"] = state["score"]
            save_best(state["best"])
        state["side"] = "right" if state["side"] == "left" else "left"
        return "correct"
    state["score"] = 0
    return "wrong"


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Tapgame")
    s.text_center(60, 300, 600, f"Score {state['score']}", size=48, bold=True)
    s.text_center(60, 380, 600, f"Best {state['best']}", size=32, color=MUTED)
    for side, rect in (("left", LEFT), ("right", RIGHT)):
        active = side == state["side"]
        color = ACCENT if active else PANEL
        ink = BLACK if active else INK
        s.rect(rect[0], rect[1], rect[2], rect[3], color, radius=32)
        s.text_center(rect[0], rect[1] + rect[3] // 2 - 40, rect[2], side.upper(), size=48, bold=True, color=ink, bg=color)
    s.show()


def main():
    s = violet.Screen()
    state = new_state()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            handle_tap(state, e.x, e.y)
            draw(s, state)


if __name__ == "__main__":
    main()
