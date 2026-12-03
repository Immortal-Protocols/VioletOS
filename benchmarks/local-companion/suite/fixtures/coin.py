#!/bin/python3
"""Reference app for the judges: a coin flip."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, ACCENT

side = None


def draw(s):
    s.fill(BACKGROUND)
    s.header("Coin Flip")
    s.circle(360, 650, 240, ACCENT if side else PANEL)
    s.text_center(60, 610, 600, side or "Tap to flip", 64, INK, True, ACCENT if side else PANEL)
    s.button(60, 1150, 600, 160, "Flip")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.y > 300:
        side = random.choice(["Heads", "Tails"])
        draw(s)
