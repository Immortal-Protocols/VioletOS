#!/bin/python3
"""Wrong: the count is saved one tap late, so a relaunch shows one less."""
import violet
from violet import BACKGROUND, INK, MUTED

count = violet.load("pushups", 0)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Pushups")
    s.text(40, 320, str(count), 120, INK, True)
    s.text(40, 500, "pushups today", 40, MUTED)
    s.button(60, 800, 600, 300, "+1")
    s.button(60, 1200, 290, 140, "Undo")
    s.button(370, 1200, 290, 140, "Reset")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 800, 600, 300):
            violet.save('pushups', count); count += 1; draw(s); continue
        elif e.inside(60, 1200, 290, 140):
            count = max(0, count - 1)
        elif e.inside(370, 1200, 290, 140):
            count = 0
        violet.save("pushups", count)
        draw(s)
