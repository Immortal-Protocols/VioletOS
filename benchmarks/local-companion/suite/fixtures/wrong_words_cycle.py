#!/bin/python3
"""Not flashcards: one box that shows the next word of a fixed list at every tap. No fronts, no answers."""
import violet
from violet import BACKGROUND, INK, MUTED, PANEL

WORDS = ["perro", "gato", "casa", "libro", "agua", "leche", "pan", "sol", "luna", "mar", "queso", "amor"]
n = -1


def draw(s):
    s.fill(BACKGROUND)
    s.header("Spanish")
    s.rect(60, 400, 600, 500, PANEL, radius=24)
    if n >= 0:
        s.text_center(60, 600, 600, WORDS[n % len(WORDS)], 80, INK, True, PANEL)
    s.text(60, 1000, "Tap the card to reveal a word", 36, MUTED)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 400, 600, 500):
            n += 1
        draw(s)
