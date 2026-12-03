#!/bin/python3
"""Reference app for the judges: a stopwatch."""
import time
import violet
from violet import BACKGROUND, INK

elapsed, since = 0.0, None


def total():
    return elapsed + (time.monotonic() - since if since else 0.0)


def draw(s):
    t = total()
    s.fill(BACKGROUND)
    s.header("Stopwatch")
    s.text(40, 320, f"{int(t) // 60:02d}:{t % 60:04.1f}", 120, INK, True)
    s.button(60, 900, 600, 160, "Stop" if since else "Start")
    s.button(60, 1100, 600, 160, "Reset")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events(timeout=0.1):
    if e is None:
        if since:
            draw(s)
    elif e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 900, 600, 160):
            if since:
                elapsed, since = total(), None
            else:
                since = time.monotonic()
        elif e.inside(60, 1100, 600, 160):
            elapsed, since = 0.0, None
        draw(s)
