#!/bin/python3
"""Reference app for the judges: what a weak build makes of "a solitaire app". It runs, but is only a counter."""
import violet
from violet import BACKGROUND, INK, MUTED

deals = violet.load("solitaire", 0)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Solitaire")
    s.text(40, 320, "Klondike Solitaire", 48, INK, True)
    s.text(40, 420, f"Deals: {deals}", 64, INK, True)
    s.text(40, 540, "Tap Deal to deal the cards", 32, MUTED)
    s.button(60, 1100, 600, 160, "Deal")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.inside(60, 1100, 600, 160):
        deals += 1
        violet.save("solitaire", deals)
        draw(s)
