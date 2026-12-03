#!/bin/python3
"""Reference app for the judges: a work and rest interval timer."""
import time
import violet
from violet import BACKGROUND, INK, GREEN, RED

WORK, REST = 30, 10
running = False
phase = "Work"
left = WORK
rnd = 1
last = None


def draw(s):
    s.fill(BACKGROUND)
    s.header("Intervals")
    s.text(40, 300, phase.upper(), 88, GREEN if phase == "Work" else RED, True)
    s.text(40, 450, f"{int(left) // 60}:{int(left) % 60:02d}", 120, INK, True)
    s.text(40, 640, f"Round {rnd}", 40, INK)
    s.button(60, 1000, 600, 150, "Pause" if running else "Start")
    s.button(60, 1200, 600, 150, "Reset")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events(timeout=0.25):
    now = time.monotonic()
    if e is None:
        if running:
            left -= now - last
            last = now
            if left <= 0:
                if phase == "Work":
                    phase, left = "Rest", REST
                else:
                    phase, left, rnd = "Work", WORK, rnd + 1
            draw(s)
    elif e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1000, 600, 150):
            running = not running
            last = now
        elif e.inside(60, 1200, 600, 150):
            running = False
            phase = "Work"
            left = WORK
            rnd = 1
        draw(s)
