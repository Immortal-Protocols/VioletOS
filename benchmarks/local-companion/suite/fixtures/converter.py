#!/bin/python3
"""Reference app for the judges: miles to kilometres with a keypad."""
import violet
from violet import BACKGROUND, INK, MUTED

miles = "1"
KEYS = "123456789.0<"


def draw(s):
    s.fill(BACKGROUND)
    s.header("Miles to km")
    m = float(miles or 0)
    s.text(40, 300, f"{miles or '0'} mi", 64, INK, True)
    s.text(40, 420, f"= {m * 1.609344:.2f} km", 64, MUTED, True)
    for i, k in enumerate(KEYS):
        s.button(60 + (i % 3) * 205, 640 + (i // 3) * 170, 190, 150, k)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        for i, k in enumerate(KEYS):
            if e.inside(60 + (i % 3) * 205, 640 + (i // 3) * 170, 190, 150):
                miles = (
                    miles[:-1]
                    if k == "<"
                    else (miles + k if len(miles) < 6 and not (k == "." and "." in miles) else miles)
                )
        draw(s)
