#!/bin/python3
"""Reference app for the judges: one die drawn with pips."""
import random
import violet
from violet import BACKGROUND, INK, PANEL

PIPS = {
    1: [(1, 1)],
    2: [(0, 0), (2, 2)],
    3: [(0, 0), (1, 1), (2, 2)],
    4: [(0, 0), (0, 2), (2, 0), (2, 2)],
    5: [(0, 0), (0, 2), (1, 1), (2, 0), (2, 2)],
    6: [(0, 0), (0, 2), (1, 0), (1, 2), (2, 0), (2, 2)],
}
v = 1
rolls = 0


def draw(s):
    s.fill(BACKGROUND)
    s.header("Dice")
    s.rect(160, 400, 400, 400, PANEL, radius=40)
    for r, c in PIPS[v]:
        s.circle(240 + c * 120, 480 + r * 120, 36, INK)
    s.text(40, 880, f"Rolls: {rolls}", 40, INK)
    s.button(60, 1100, 600, 160, "Roll")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.inside(60, 1100, 600, 160):
        v = random.randint(1, 6)
        rolls += 1
        draw(s)
