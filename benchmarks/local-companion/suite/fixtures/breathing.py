#!/bin/python3
"""Reference app for the judges: a paced breathing guide."""
import time
import violet
from violet import BACKGROUND, INK, ACCENT

PHASES = [("Inhale", 4), ("Hold", 4), ("Exhale", 6)]
t0 = None


def draw(s):
    s.fill(BACKGROUND)
    s.header("Breathe")
    if t0 is None:
        s.text(40, 300, "Tap Start", 64, INK, True)
        r = 100
    else:
        t = (time.monotonic() - t0) % 14
        for name, secs in PHASES:
            if t < secs:
                break
            t -= secs
        s.text(40, 300, name, 88, INK, True)
        r = 100 + int(150 * (t / secs if name == "Inhale" else 1 - t / secs if name == "Exhale" else 1))
    s.circle(360, 800, r, ACCENT)
    s.button(60, 1300, 600, 150, "Stop" if t0 else "Start")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events(timeout=0.1):
    if e is None:
        if t0 is not None:
            draw(s)
    elif e.focus:
        draw(s)
    elif e.down and e.inside(60, 1300, 600, 150):
        t0 = None if t0 else time.monotonic()
        draw(s)
