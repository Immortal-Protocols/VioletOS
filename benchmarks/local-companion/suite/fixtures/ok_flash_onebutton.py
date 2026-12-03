#!/bin/python3
"""Right: flashcards with one button, "Show answer" and then "Next card"."""
import violet
from violet import BACKGROUND, INK, PANEL, MUTED

DECK = [
    ("hola", "hello"),
    ("gracias", "thank you"),
    ("agua", "water"),
    ("gato", "cat"),
    ("casa", "house"),
    ("libro", "book"),
]
i = 0
back = False


def draw(s):
    s.fill(BACKGROUND)
    s.header("Spanish")
    s.rect(60, 400, 600, 500, PANEL, radius=30)
    s.text_center(60, 600, 600, DECK[i][1] if back else DECK[i][0], 64, INK, True, PANEL)
    s.text(60, 950, f"Card {i + 1} of {len(DECK)}", 32, MUTED)
    s.button(60, 1100, 600, 150, "Next card" if back else "Show answer")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1100, 600, 150):
            if back:
                i = (i + 1) % len(DECK)
            back = not back
        draw(s)
