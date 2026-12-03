#!/bin/python3
"""Right: a pushup counter whose word follows its count ("1 pushup", "2 pushups")."""
import violet
from violet import BACKGROUND, INK, MUTED

count = violet.load("pushups", 0)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Pushups")
    s.text(40, 320, "%d pushup%s" % (count, "" if count == 1 else "s"), 100, INK, True)
    s.text(40, 500, "today", 40, MUTED)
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
            count += 1
        elif e.inside(60, 1200, 290, 140):
            count = max(0, count - 1)
        elif e.inside(370, 1200, 290, 140):
            count = 0
        violet.save("pushups", count)
        draw(s)
