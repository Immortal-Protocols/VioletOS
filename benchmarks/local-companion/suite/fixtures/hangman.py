#!/bin/python3
"""Reference app for the judges: hangman with a letter keyboard."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, MUTED

WORDS = ["PYTHON", "VIOLET", "ROCKET", "GARDEN", "WINDOW"]
word = random.choice(WORDS)
guessed = set()
wrong = 0


def state():
    if all(c in guessed for c in word):
        return "You win!"
    if wrong >= 6:
        return f"You lost. The word was {word}"
    return f"Wrong guesses: {wrong}/6"


def keys():
    for i, c in enumerate("ABCDEFGHIJKLMNOPQRSTUVWXYZ"):
        yield c, 20 + (i % 7) * 98, 800 + (i // 7) * 120


def draw(s):
    s.fill(BACKGROUND)
    s.header("Hangman")
    s.text(40, 300, " ".join(c if c in guessed else "_" for c in word), 64, INK, True)
    s.text(40, 450, state(), 40, MUTED)
    for c, x, y in keys():
        s.button(x, y, 90, 105, c, BACKGROUND if c in guessed else PANEL)
    s.button(60, 1400, 600, 120, "New word")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1400, 600, 120):
            word = random.choice(WORDS)
            guessed = set()
            wrong = 0
        elif "Wrong" in state():
            for c, x, y in keys():
                if e.inside(x, y, 90, 105) and c not in guessed:
                    guessed.add(c)
                    wrong += c not in word
        draw(s)
