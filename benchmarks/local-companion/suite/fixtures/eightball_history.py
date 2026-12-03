#!/bin/python3
"""Magic 8 Ball: tap the ball to shake it and reveal a random answer."""
import random
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, BLACK, WHITE, rgb

BALL = (110, 330, 500, 500)
RESET = (110, 900, 500, 120)
HISTORY_TITLE = (60, 1060, 600, 60)
HISTORY_ROW = (60, 1130, 600, 120)
ANSWER_BAND = (60, 850, 600, 40)

ANSWERS = [
    "It is certain",
    "It is decidedly so",
    "Without a doubt",
    "Yes, definitely",
    "You may rely on it",
    "As I see it, yes",
    "Most likely",
    "Outlook good",
    "Yes",
    "Signs point to yes",
    "Reply hazy, try again",
    "Ask again later",
    "Better not tell you now",
    "Cannot predict now",
    "Concentrate and ask again",
    "Don't count on it",
    "My reply is no",
    "My sources say no",
    "Outlook not so good",
    "Very doubtful",
]


def new_state():
    """A fresh state: {"answer": str|None, "history": list of str}."""
    return {"answer": None, "history": []}


def shake(state):
    """Pick a random answer, store it, and prepend it to history (max 5)."""
    answer = random.choice(ANSWERS)
    state["answer"] = answer
    state["history"] = [answer] + [a for a in state["history"] if a != answer]
    state["history"] = state["history"][:5]


def reset(state):
    """Clear the answer and history."""
    state["answer"] = None
    state["history"] = []


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(BALL, x, y):
        shake(state)
    elif hit(RESET, x, y):
        reset(state)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Magic 8 Ball")
    # Ball
    bx, by, bw, bh = BALL
    s.circle(bx + bw // 2, by + bh // 2, bw // 2, BLACK)
    s.circle(bx + bw // 2, by + bh // 2, bw // 2 - 24, rgb(30, 30, 60))
    s.circle(bx + bw // 2, by + bh // 2, bw // 2 - 90, rgb(10, 10, 25))
    s.circle(bx + bw // 2 - 60, by + bh // 2 - 60, 40, rgb(70, 70, 110))
    # Answer text inside ball
    if state["answer"]:
        s.text_center(bx + 60, by + bh // 2 - 40, bw - 120, state["answer"], size=40, color=WHITE, bold=True)
    else:
        s.text_center(bx + 60, by + bh // 2 - 40, bw - 120, "Tap to shake", size=40, color=MUTED, bold=True)
    # Answer band below ball
    if state["answer"]:
        s.text_center(0, 850, 720, state["answer"], size=48, color=ACCENT, bold=True)
    # Reset button
    s.button(*RESET, "Reset", size=48)
    # History
    s.text_center(0, 1060, 720, "Recent answers", size=32, color=MUTED, bold=True)
    if state["history"]:
        for i, a in enumerate(state["history"]):
            y = 1130 + i * 90
            if y + 80 > 1600:
                break
            s.rect(60, y, 600, 70, PANEL, radius=16)
            s.text(90, y + 12, "%d.  %s" % (i + 1, a), size=28, color=INK)
    else:
        s.text_center(0, 1130, 720, "No answers yet", size=32, color=MUTED)
    s.show()


def main():
    state = violet.load("eightball", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("eightball", state)
            draw(s, state)


if __name__ == "__main__":
    main()
