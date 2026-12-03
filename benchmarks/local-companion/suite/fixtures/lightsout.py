#!/bin/python3
"""Reference app for the judges: Lights Out, five by five."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, ACCENT

N = 5
on = [[False] * N for _ in range(N)]


def press(r, c):
    for a, b in ((0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)):
        if 0 <= r + a < N and 0 <= c + b < N:
            on[r + a][c + b] ^= True


for _ in range(10):
    press(random.randrange(N), random.randrange(N))


def draw(s):
    s.fill(BACKGROUND)
    s.header("Lights Out")
    s.text(40, 280, "Solved!" if not any(map(any, on)) else "Turn them all off", 40, INK, True)
    for r in range(N):
        for c in range(N):
            s.rect(35 + c * 132, 400 + r * 132, 120, 120, ACCENT if on[r][c] else PANEL, radius=14)
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.y >= 400 and (e.y - 400) // 132 < N and (e.x - 35) // 132 < N and e.x >= 35:
        press((e.y - 400) // 132, (e.x - 35) // 132)
        draw(s)
