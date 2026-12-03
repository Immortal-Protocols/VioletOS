#!/bin/python3
"""Reference app for the judges: a magic eight ball."""
import random
import violet
from violet import BACKGROUND, INK, PANEL

ANS = [
    "It is certain",
    "Ask again later",
    "Don't count on it",
    "Yes definitely",
    "My reply is no",
    "Outlook good",
    "Very doubtful",
    "Signs point to yes",
]
a = "Ask a question"
n = 0


def draw(s):
    s.fill(BACKGROUND)
    s.header("Magic 8 Ball")
    s.circle(360, 700, 300, PANEL)
    s.text_center(60, 680, 600, a, 40, INK, True, PANEL)
    s.text(40, 1050, f"Asked {n} times", 32, INK)
    s.button(60, 1200, 600, 160, "Shake")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        a = random.choice(ANS)
        n += 1
        draw(s)
