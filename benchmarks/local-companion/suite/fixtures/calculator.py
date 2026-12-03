#!/bin/python3
"""Reference app for the judges: a four-function calculator."""
import violet
from violet import BACKGROUND, INK, PANEL, ACCENT

KEYS = ["7", "8", "9", "÷", "4", "5", "6", "×", "1", "2", "3", "-", "C", "0", "=", "+"]
shown, held, op, fresh = "0", None, None, True


def apply(a, b, op):
    if op == "+":
        return a + b
    if op == "-":
        return a - b
    if op == "×":
        return a * b
    return a / b if b else 0.0


def press(k):
    global shown, held, op, fresh
    if k.isdigit():
        shown = k if fresh or shown == "0" else (shown + k)[:12]
        fresh = False
    elif k == "C":
        shown, held, op, fresh = "0", None, None, True
    else:
        if op and not fresh:
            shown = f"{apply(held, float(shown), op):g}"
        held, fresh = float(shown), True
        op = None if k == "=" else k


def draw(s):
    s.fill(BACKGROUND)
    s.header("Calculator")
    s.rect(40, 280, 640, 150, PANEL, radius=18)
    s.text(660 - violet.text_width(shown, 88, True), 310, shown, 88, INK, True, PANEL)
    for i, k in enumerate(KEYS):
        s.button(40 + (i % 4) * 165, 500 + (i // 4) * 165, 150, 150, k, ACCENT if not k.isdigit() else PANEL)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        for i, k in enumerate(KEYS):
            if e.inside(40 + (i % 4) * 165, 500 + (i // 4) * 165, 150, 150):
                press(k)
        draw(s)
