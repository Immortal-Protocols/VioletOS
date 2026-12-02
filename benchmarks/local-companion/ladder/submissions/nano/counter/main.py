#!/bin/python3
"""Counter: keeps its count, floor zero, persists across restarts."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, MUTED, PANEL

count = violet.load("count", 0)
s = violet.Screen()

ADD = (150, 580, 400, 140)
UNDO = (150, 830, 400, 140)


def draw():
    s.fill(BACKGROUND)
    s.header("Counter")
    s.text_center(0, 340, 720, "Count " + str(count), size=72, bold=True)
    s.button(*ADD, "Add", bg=ACCENT, ink=BLACK, size=48)
    s.button(*UNDO, "Undo", size=48)
    s.show()


draw()
for e in violet.events():
    if e.focus:
        draw()
    elif e.down and e.inside(*ADD):
        count += 1
        violet.save("count", count)
        violet.beep(880, 60)
        draw()
    elif e.down and e.inside(*UNDO):
        count = max(0, count - 1)
        violet.save("count", count)
        violet.beep(440, 60)
        draw()
