#!/bin/python3
"""Reference app for the judges: a finger-drawing page."""
import violet
from violet import BACKGROUND, ACCENT

s = violet.Screen()


def clear():
    s.fill(BACKGROUND)
    s.header("Doodle")
    s.button(60, 1440, 600, 120, "Clear")
    s.show()


clear()
last = None
for e in violet.events():
    if e.focus:
        s.show()
    elif e.down:
        if e.inside(60, 1440, 600, 120):
            clear()
            last = None
        elif e.y > 240:
            last = (e.x, e.y)
            s.circle(e.x, e.y, 6, ACCENT)
            s.show()
    elif e.move and last and e.y > 240:
        s.line(last[0], last[1], e.x, e.y, ACCENT, 12)
        last = (e.x, e.y)
        s.show()
    elif e.up:
        last = None
