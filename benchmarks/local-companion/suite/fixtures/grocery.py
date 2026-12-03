#!/bin/python3
"""Reference app for the judges: a grocery list (also judged as the to-do list)."""
import violet
from violet import BACKGROUND, INK, PANEL, MUTED, GREEN

IDEAS = ["Milk", "Eggs", "Bread", "Apples", "Coffee", "Rice", "Cheese", "Tomatoes"]
items = violet.load("todo", [])


def draw(s):
    s.fill(BACKGROUND)
    s.header("Groceries")
    for n, (name, done) in enumerate(items[:8]):
        s.rect(40, 280 + n * 110, 640, 96, PANEL, radius=14)
        s.text(70, 305 + n * 110, ("✓ " if done else "") + name, 40, GREEN if done else INK, False, PANEL)
    if not items:
        s.text(40, 300, "Nothing yet", 40, MUTED)
    s.button(40, 1300, 300, 140, "Add item")
    s.button(380, 1300, 300, 140, "Clear done")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(40, 1300, 300, 140) and len(items) < 8:
            items.append([IDEAS[len(items) % 8], False])
        elif e.inside(380, 1300, 300, 140):
            items[:] = [i for i in items if not i[1]]
        else:
            for n in range(len(items[:8])):
                if e.inside(40, 280 + n * 110, 640, 96):
                    items[n][1] = not items[n][1]
        violet.save("todo", items)
        draw(s)
