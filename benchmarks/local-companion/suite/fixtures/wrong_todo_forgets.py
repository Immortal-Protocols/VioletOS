#!/bin/python3
"""A to-do list that forgets its tasks; it only remembers a sort setting."""
import violet
from violet import BACKGROUND, INK, MUTED, PANEL

tasks = []
draft = ""
typing = False
sort = violet.load("sort", 0)
KEYS = ["QWERTYUIOP", "ASDFGHJKL", "ZXCVBNM"]


def key_rect(r, c):
    return 20 + c * 68 + r * 30, 1000 + r * 110, 62, 100


def draw(s):
    s.fill(BACKGROUND)
    s.header("To Do")
    s.button(40, 260, 400, 110, "+ Add task")
    s.button(460, 260, 220, 110, ("Newest", "A-Z")[sort])
    shown = sorted(tasks) if sort else tasks
    if not shown:
        s.text(40, 420, "No tasks yet.", 40, MUTED)
    for n, t in enumerate(shown[:6]):
        s.rect(40, 420 + n * 90, 640, 80, PANEL, radius=12)
        s.text(60, 440 + n * 90, t, 40, INK)
    if typing:
        s.text(40, 930, "New: " + draft, 40, INK)
        for r, row in enumerate(KEYS):
            for c, k in enumerate(row):
                s.button(*key_rect(r, c), k, size=36)
        s.button(480, 1340, 200, 100, "done")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(40, 260, 400, 110):
            typing = True
        elif e.inside(460, 260, 220, 110):
            sort = 1 - sort
            violet.save("sort", sort)
        elif typing and e.inside(480, 1340, 200, 100):
            if draft:
                tasks.append(draft.lower())
            draft, typing = "", False
        elif typing:
            for r, row in enumerate(KEYS):
                for c, k in enumerate(row):
                    if e.inside(*key_rect(r, c)):
                        draft += k
        draw(s)
