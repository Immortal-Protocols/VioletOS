#!/bin/python3
"""Water Tracker: tap glass buttons to log water intake toward a daily goal."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, rgb

GOALS = [1500, 2000, 2500, 3000]
GLASSES = [250, 330, 500]
KEY = "watertrack"

# Layout rectangles (x, y, w, h)
GOAL_RECT = (40, 300, 640, 110)
BAR_RECT = (40, 430, 640, 70)
TOTAL_RECT = (40, 520, 640, 90)
GLASS_Y = 640
GLASS_W = 200
GLASS_H = 150
GLASS_GAP = 20
GLASS_X0 = (720 - (3 * GLASS_W + 2 * GLASS_GAP)) // 2
UNDO_RECT = (40, 830, 300, 130)
RESET_RECT = (380, 830, 300, 130)
HISTORY_Y = 990
HISTORY_H = 560

HISTORY_ROW_H = 70


def new_state():
    """Return a fresh state: {"total": int, "goal": int, "history": [int, ...]}."""
    return {"total": 0, "goal": 2000, "history": []}


def add_glass(state, ml):
    """Add a glass of ml ml to today's total and history."""
    state["total"] += ml
    state["history"].append(ml)


def undo_glass(state):
    """Remove the most recently added glass, if any."""
    if state["history"]:
        state["total"] -= state["history"].pop()


def reset_day(state):
    """Clear today's total and history."""
    state["total"] = 0
    state["history"] = []


def cycle_goal(state):
    """Move the daily goal to the next value in GOALS, wrapping around."""
    idx = GOALS.index(state["goal"]) if state["goal"] in GOALS else 0
    state["goal"] = GOALS[(idx + 1) % len(GOALS)]


def hit(rect, x, y):
    """True when point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def glass_rect(i):
    """The (x, y, w, h) of the i-th glass button."""
    return (GLASS_X0 + i * (GLASS_W + GLASS_GAP), GLASS_Y, GLASS_W, GLASS_H)


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(GOAL_RECT, x, y):
        cycle_goal(state)
        return
    for i, ml in enumerate(GLASSES):
        if hit(glass_rect(i), x, y):
            add_glass(state, ml)
            return
    if hit(UNDO_RECT, x, y):
        undo_glass(state)
        return
    if hit(RESET_RECT, x, y):
        reset_day(state)
        return


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Water Tracker")

    # Goal row
    s.rect(*GOAL_RECT, PANEL, radius=20)
    s.text_center(GOAL_RECT[0], GOAL_RECT[1] + 18, GOAL_RECT[2],
                  "Daily goal: %d ml  (tap to change)" % state["goal"],
                  size=32, color=INK, bold=True, bg=PANEL)

    # Progress bar
    s.rect(*BAR_RECT, PANEL, radius=20)
    frac = min(1.0, state["total"] / state["goal"]) if state["goal"] else 0.0
    if frac > 0:
        bar_w = int((BAR_RECT[2] - 8) * frac)
        s.rect(BAR_RECT[0] + 4, BAR_RECT[1] + 4, bar_w, BAR_RECT[3] - 8,
               GREEN if frac >= 1.0 else ACCENT, radius=16)

    # Total
    remaining = max(0, state["goal"] - state["total"])
    s.text_center(TOTAL_RECT[0], TOTAL_RECT[1] + 10, TOTAL_RECT[2],
                  "%d ml" % state["total"], size=64, color=INK, bold=True)
    s.text_center(TOTAL_RECT[0], TOTAL_RECT[1] + 78, TOTAL_RECT[2],
                  "%d ml to go" % remaining if remaining > 0 else "Goal reached!",
                  size=32, color=GREEN if remaining == 0 else MUTED)

    # Glass buttons
    for i, ml in enumerate(GLASSES):
        x, y, w, h = glass_rect(i)
        s.button(x, y, w, h, "+%d ml" % ml, bg=ACCENT, ink=WHITE_SAFE(), size=40)

    # Undo / Reset
    s.button(*UNDO_RECT, "Undo", bg=PANEL, ink=INK, size=40)
    s.button(*RESET_RECT, "Reset", bg=PANEL, ink=RED, size=40)

    # History
    s.text(40, HISTORY_Y, "Today's glasses", size=32, color=MUTED, bold=True)
    history = state["history"]
    shown = history[-6:]
    for i, ml in enumerate(shown):
        y = HISTORY_Y + 50 + i * HISTORY_ROW_H
        s.rect(40, y, 640, 56, PANEL, radius=12)
        s.text(60, y + 10, "Glass %d" % (len(history) - len(shown) + i + 1),
               size=28, color=INK)
        s.text(560, y + 10, "+%d ml" % ml, size=28, color=ACCENT, bold=True)
    if not history:
        s.text_center(40, HISTORY_Y + 60, 640, "No glasses yet", size=32, color=MUTED)

    s.show()


def WHITE_SAFE():
    """Return a readable ink colour for the accent buttons."""
    return rgb(255, 255, 255)


def main():
    state = violet.load(KEY, None)
    if state is None:
        state = new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save(KEY, state)
            draw(s, state)


if __name__ == "__main__":
    main()
