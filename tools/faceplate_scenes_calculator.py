"""Scenes of Calculator for tools/faceplate_host.py (see tools/faceplate_scenes.py)."""
from faceplate_scenes import app

# The middle of every key of the deck, in logical pixels: four columns of one module of the
# tight deck (82.5) two apart, five rows ending at the bottom safe area.
CELL, GAP, LEFT, TOP = 82.5, 2, 12, 367.5
KEYS = ["AC", "±", "%", "÷", "7", "8", "9", "×", "4", "5", "6", "−", "1", "2", "3", "+", "0", ".", "="]


def middle(key):
    i = KEYS.index(key)
    row, col = i // 4, (i % 4 + 1 if i > 16 else i % 4)
    return LEFT + col * (CELL + GAP) + CELL / 2, TOP + row * (CELL + GAP) + CELL / 2


def press(*keys):
    def then(session):
        for key in keys:
            session.tap(*middle(key))
            session.wait(.05)
        session.settle()
    return then


SCENES = {
    # 126 × 7.5 =
    "calculator": app("calculator", then=press("1", "2", "6", "×", "7", ".", "5", "=")),
    # nine digits, the figure scaled to the width
    "calculator-long": app("calculator", then=press(*"123456789")),
}
