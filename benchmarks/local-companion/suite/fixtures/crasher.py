#!/bin/python3
"""Reference app for the judges: it draws, then raises on a tap in the lower half of the screen."""
import violet
from violet import BACKGROUND, INK

count = 0
history = []


def draw(s):
    s.fill(BACKGROUND)
    s.header("Counter")
    s.text(40, 320, f"Count: {count}", 64, INK, True)
    s.button(60, 500, 600, 160, "Add")
    s.button(60, 1000, 600, 160, "Undo")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 500, 600, 160):
            count += 1
        elif e.inside(60, 1000, 600, 160):
            count = history.pop()        # IndexError: nothing was ever pushed
        draw(s)
