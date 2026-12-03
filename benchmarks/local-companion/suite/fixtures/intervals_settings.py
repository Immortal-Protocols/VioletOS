#!/bin/python3
# Judge fixture, built by the local model in a walkthrough run:
# its Start turns into Pause like a card turning over, and its Work and Rest lengths go up like two scores.
"""Interval Timer: alternate work and rest periods with a big countdown."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, WHITE, rgb

WORK_MIN, WORK_MAX = 5, 300
REST_MIN, REST_MAX = 5, 300
ROUNDS_MIN, ROUNDS_MAX = 1, 20

# Layout rectangles
CIRCLE = (110, 300, 500, 500)
START_BTN = (110, 830, 500, 150)
WORK_ROW = (60, 1010, 600, 110)
REST_ROW = (60, 1140, 600, 110)
ROUNDS_ROW = (60, 1270, 600, 110)
SKIP_BTN = (60, 1400, 280, 130)
RESET_BTN = (380, 1400, 280, 130)

# Buttons inside rows
WORK_PLUS = (60, 1010, 90, 110)
WORK_MINUS = (150, 1010, 90, 110)
WORK_VAL = (240, 1010, 240, 110)
REST_PLUS = (60, 1140, 90, 110)
REST_MINUS = (150, 1140, 90, 110)
REST_VAL = (240, 1140, 240, 110)
ROUNDS_PLUS = (60, 1270, 90, 110)
ROUNDS_MINUS = (150, 1270, 90, 110)
ROUNDS_VAL = (240, 1270, 240, 110)


def new_state():
    """Return the initial timer state: {work, rest, rounds, phase, remaining, round, running, done}."""
    return {
        "work": 30,
        "rest": 10,
        "rounds": 3,
        "phase": "work",
        "remaining": 30,
        "round": 1,
        "running": False,
        "done": False,
    }


def clamp_duration(value):
    """Clamp a duration to the allowed range."""
    return max(WORK_MIN, min(WORK_MAX, value))


def clamp_rounds(value):
    """Clamp the rounds count to the allowed range."""
    return max(ROUNDS_MIN, min(ROUNDS_MAX, value))


def phase_duration(state):
    """Return the duration of the current phase."""
    return state["work"] if state["phase"] == "work" else state["rest"]


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def start_pause(state):
    """Toggle running; when starting, reset remaining to the current phase duration if it is 0."""
    if state["done"]:
        return
    if state["running"]:
        state["running"] = False
    else:
        if state["remaining"] <= 0:
            state["remaining"] = phase_duration(state)
        state["running"] = True


def skip(state):
    """Advance to the next interval; after the last round's rest, mark done."""
    if state["done"]:
        return
    state["running"] = False
    if state["phase"] == "work":
        state["phase"] = "rest"
        state["remaining"] = state["rest"]
    else:
        if state["round"] >= state["rounds"]:
            state["done"] = True
            state["remaining"] = 0
            return
        state["round"] += 1
        state["phase"] = "work"
        state["remaining"] = state["work"]


def reset(state):
    """Stop and return to the first work interval."""
    state["phase"] = "work"
    state["remaining"] = state["work"]
    state["round"] = 1
    state["running"] = False
    state["done"] = False


def tick(state):
    """Advance the countdown by one second; advance phase when it reaches 0."""
    if not state["running"] or state["done"]:
        return
    state["remaining"] -= 1
    if state["remaining"] > 0:
        return
    if state["phase"] == "work":
        state["phase"] = "rest"
        state["remaining"] = state["rest"]
    else:
        if state["round"] >= state["rounds"]:
            state["done"] = True
            state["running"] = False
            state["remaining"] = 0
            return
        state["round"] += 1
        state["phase"] = "work"
        state["remaining"] = state["work"]


def change_work(state, delta):
    """Change the work duration by delta seconds, clamped; if idle, update remaining."""
    state["work"] = clamp_duration(state["work"] + delta)
    if not state["running"] and state["phase"] == "work" and not state["done"]:
        state["remaining"] = state["work"]


def change_rest(state, delta):
    """Change the rest duration by delta seconds, clamped; if idle, update remaining."""
    state["rest"] = clamp_duration(state["rest"] + delta)
    if not state["running"] and state["phase"] == "rest" and not state["done"]:
        state["remaining"] = state["rest"]


def change_rounds(state, delta):
    """Change the rounds count by delta, clamped; if idle, reset to round 1."""
    state["rounds"] = clamp_rounds(state["rounds"] + delta)
    if not state["running"] and not state["done"]:
        state["round"] = 1
        state["phase"] = "work"
        state["remaining"] = state["work"]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(START_BTN, x, y) or hit(CIRCLE, x, y):
        start_pause(state)
    elif hit(WORK_PLUS, x, y):
        change_work(state, 5)
    elif hit(WORK_MINUS, x, y):
        change_work(state, -5)
    elif hit(REST_PLUS, x, y):
        change_rest(state, 5)
    elif hit(REST_MINUS, x, y):
        change_rest(state, -5)
    elif hit(ROUNDS_PLUS, x, y):
        change_rounds(state, 1)
    elif hit(ROUNDS_MINUS, x, y):
        change_rounds(state, -1)
    elif hit(SKIP_BTN, x, y):
        skip(state)
    elif hit(RESET_BTN, x, y):
        reset(state)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Interval Timer")

    phase_color = GREEN if state["phase"] == "work" else ACCENT
    phase_label = "WORK" if state["phase"] == "work" else "REST"

    if state["done"]:
        s.text_center(0, 290, 720, "DONE!", size=64, bold=True, color=GREEN)
    else:
        s.text_center(0, 290, 720, phase_label, size=48, bold=True, color=phase_color)

    # Big circle with remaining time
    cx, cy = 360, 550
    s.circle(cx, cy, 200, PANEL)
    s.circle(cx, cy, 170, BACKGROUND)
    s.text_center(cx - 170, cy - 90, 340, "%d" % state["remaining"], size=120, bold=True, color=INK)
    s.text_center(cx - 170, cy + 60, 340, "sec", size=32, color=MUTED)

    # Round indicator
    s.text_center(0, 810, 720, "Round %d of %d" % (state["round"], state["rounds"]), size=32, color=MUTED)

    # Start/Pause button
    label = "Pause" if state["running"] else ("Done" if state["done"] else "Start")
    s.button(*START_BTN, label, bg=ACCENT if not state["running"] else RED, ink=WHITE, size=48)

    # Work row
    s.text(WORK_VAL[0], WORK_ROW[1] + 20, "Work: %ds" % state["work"], size=32, bold=True, color=INK)
    s.button(*WORK_MINUS, "-", size=48)
    s.button(*WORK_PLUS, "+", size=48)

    # Rest row
    s.text(REST_VAL[0], REST_ROW[1] + 20, "Rest: %ds" % state["rest"], size=32, bold=True, color=INK)
    s.button(*REST_MINUS, "-", size=48)
    s.button(*REST_PLUS, "+", size=48)

    # Rounds row
    s.text(ROUNDS_VAL[0], ROUNDS_ROW[1] + 20, "Rounds: %d" % state["rounds"], size=32, bold=True, color=INK)
    s.button(*ROUNDS_MINUS, "-", size=48)
    s.button(*ROUNDS_PLUS, "+", size=48)

    # Skip / Reset
    s.button(*SKIP_BTN, "Skip", size=40)
    s.button(*RESET_BTN, "Reset", size=40)

    s.show()


def main():
    state = violet.load("interval", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events(timeout=0.5):
        if e is None:
            if state["running"] and not state["done"]:
                tick(state)
                violet.save("interval", state)
                draw(s, state)
        elif e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("interval", state)
            draw(s, state)


if __name__ == "__main__":
    main()
