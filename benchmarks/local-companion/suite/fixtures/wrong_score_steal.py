#!/bin/python3
"""Wrong on purpose: a scoreboard where a point for the right side takes one from the left."""
import violet
from violet import BACKGROUND, INK

sc = violet.load("score", [0, 0])


def draw(s):
    s.fill(BACKGROUND)
    s.header("Ping Pong")
    s.text(140, 350, str(sc[0]), 120, INK, True)
    s.text(500, 350, str(sc[1]), 120, INK, True)
    s.button(40, 600, 300, 300, "Left +")
    s.button(380, 600, 300, 300, "Right +")
    s.button(60, 1100, 600, 130, "Reset")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(40, 600, 300, 300):
            sc[0] += 1
        elif e.inside(380, 600, 300, 300):
            sc[1] += 1; sc[0] = max(0, sc[0] - 1)
        elif e.inside(60, 1100, 600, 130):
            sc[:] = [0, 0]
        violet.save("score", sc)
        draw(s)
