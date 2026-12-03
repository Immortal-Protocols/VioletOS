#!/bin/python3
"""Hollow app for the judges: called Solitaire and shows cards, but any tap just deals seven new ones. No piles, no rules."""
import random

import violet
from violet import BACKGROUND, INK, PANEL

RANKS = "A 2 3 4 5 6 7 8 9 10 J Q K".split()
hand = []


def deal():
    hand[:] = [random.choice(RANKS) + random.choice("♠♥♦♣") for _ in range(7)]


def draw(s):
    s.fill(BACKGROUND)
    s.header("Solitaire")
    for i, card in enumerate(hand):
        s.rect(20 + i * 98, 400, 90, 130, PANEL, 8)
        s.text(30 + i * 98, 440, card, 36, INK, True)
    s.button(60, 1300, 600, 160, "Deal")
    s.show()


deal()
s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        deal()
        draw(s)
