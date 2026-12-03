#!/bin/python3
"""A pushup counter that forgets its count; it only remembers the goal."""
import violet
from violet import BACKGROUND, INK, MUTED

count = 0
GOALS = [20, 30, 50, 100]
goal = violet.load("goal", 0)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Pushups")
    s.text(300, 350, str(count), 160, INK, True)
    s.text(40, 600, f"Goal: {GOALS[goal]}", 48, MUTED)
    s.button(60, 760, 600, 300, "+1")
    s.button(60, 1100, 290, 130, "Reset")
    s.button(370, 1100, 290, 130, "Change goal")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 760, 600, 300):
            count += 1
        elif e.inside(60, 1100, 290, 130):
            count = 0
        elif e.inside(370, 1100, 290, 130):
            goal = (goal + 1) % 4
            violet.save("goal", goal)
        draw(s)
