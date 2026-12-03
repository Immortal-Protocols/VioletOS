#!/bin/python3
"""Counter: a counter that keeps its count. The working Python example for the agent."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

count = violet.load("counter", 0)
s = violet.Screen()
ADD = (350, 400, 600, 220)
UNDO = (350, 650, 600, 220)


def draw():
    s.fill(BACKGROUND)
    s.header("Counter")
    s.rect(60, 300, 600, 480, PANEL, radius=32)
    s.text_center(60, 360, 600, "Count", size=40, color=MUTED, bg=PANEL)
    s.text_center(60, 470, 600, str(count), size=120, bold=True, bg=PANEL)
    s.button(*ADD, "Add", bg=ACCENT, ink=BLACK, size=64)
    s.button(*UNDO, "Undo", bg=ACCENT, ink=BLACK, size=64)
    s.show()


draw()
for e in violet.events():
    if e.focus:
        draw()
    elif e.down and e.inside(*ADD):
        count += 1
        violet.save("counter", count)
        violet.beep(880, 60)
        draw()
    elif e.down and e.inside(*UNDO):
        if count > 0:
            count -= 1
            violet.save("counter", count)
            violet.beep(440, 60)
            draw()