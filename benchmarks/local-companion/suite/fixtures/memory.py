#!/bin/python3
"""Reference app for the judges: a memory game of eight pairs."""
import random, time
import violet
from violet import BACKGROUND, INK, PANEL, ACCENT, GREEN

faces = list("AABBCCDDEEFFGGHH")
random.shuffle(faces)
up, done, hide_at = [], set(), None


def draw(s):
    s.fill(BACKGROUND)
    s.header("Memory")
    s.text(40, 280, f"Pairs: {len(done) // 2}", 48, INK, True)
    for i, f in enumerate(faces):
        x, y = 40 + (i % 4) * 165, 420 + (i // 4) * 165
        if i in done or i in up:
            s.rect(x, y, 150, 150, GREEN if i in done else ACCENT, radius=12)
            s.text_center(x, y + 40, 150, f, 64, INK, True, GREEN if i in done else ACCENT)
        else:
            s.rect(x, y, 150, 150, PANEL, radius=12)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events(timeout=0.2):
    if e is None:
        if hide_at and time.monotonic() >= hide_at:
            up.clear()
            hide_at = None
            draw(s)
    elif e.focus:
        draw(s)
    elif e.down and not hide_at:
        for i in range(16):
            x, y = 40 + (i % 4) * 165, 420 + (i // 4) * 165
            if e.inside(x, y, 150, 150) and i not in done and i not in up:
                up.append(i)
                if len(up) == 2:
                    if faces[up[0]] == faces[up[1]]:
                        done.update(up)
                        up.clear()
                    else:
                        hide_at = time.monotonic() + 1.0
        draw(s)
