#!/bin/python3
"""Right: a water counter whose word follows its count, with a small button to count."""
import violet
from violet import BACKGROUND, INK, MUTED

count = violet.load("pushups", 0)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Water")
    s.text(40, 320, "%d glass%s" % (count, "" if count == 1 else "es"), 100, INK, True)
    s.text(40, 500, "of water today", 40, MUTED)
    s.button(260, 800, 200, 120, "Drink")
    s.button(60, 1200, 290, 140, "Undo")
    s.button(370, 1200, 290, 140, "Reset")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(260, 800, 200, 120):
            count += 1
        elif e.inside(60, 1200, 290, 140):
            count = max(0, count - 1)
        elif e.inside(370, 1200, 290, 140):
            count = 0
        violet.save("pushups", count)
        draw(s)
