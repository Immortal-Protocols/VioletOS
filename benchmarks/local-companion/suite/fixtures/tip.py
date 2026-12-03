#!/bin/python3
"""Reference app for the judges: a correct tip calculator."""
import violet
from violet import ACCENT, BACKGROUND, INK, MUTED, PANEL

state = violet.load("tip", {"bill": 40, "pct": 18})
PCTS = (15, 18, 20, 25)
STEPS = ((-10, "-10"), (-1, "-1"), (1, "+1"), (10, "+10"))


def draw(s):
    bill, pct = state["bill"], state["pct"]
    tip = bill * pct / 100
    s.fill(BACKGROUND)
    s.header("Tip")
    s.text(40, 290, f"Bill ${bill:.2f}", 64, INK, True)
    s.text(40, 400, f"Tip {pct}%: ${tip:.2f}", 48, ACCENT, True)
    s.text(40, 490, f"Total ${bill + tip:.2f}", 48, INK, True)
    for i, (_, label) in enumerate(STEPS):
        s.button(40 + i * 165, 640, 150, 130, label)
    s.text(40, 830, "Tip percent", 32, MUTED)
    for i, p in enumerate(PCTS):
        s.button(40 + i * 165, 890, 150, 130, f"{p}%", ACCENT if p == pct else PANEL)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        for i, (step, _) in enumerate(STEPS):
            if e.inside(40 + i * 165, 640, 150, 130):
                state["bill"] = max(0, state["bill"] + step)
        for i, p in enumerate(PCTS):
            if e.inside(40 + i * 165, 890, 150, 130):
                state["pct"] = p
        violet.save("tip", state)
        draw(s)
