#!/bin/python3
"""Reference app for the judges: minesweeper, eight by eight with ten mines."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, MUTED, RED

N, M = 8, 10


def new():
    global mines, shown, dead, won
    cells = [(r, c) for r in range(N) for c in range(N)]
    mines = set(random.sample(cells, M))
    shown = set()
    dead = won = False


def near(r, c):
    return sum((r + a, c + b) in mines for a in (-1, 0, 1) for b in (-1, 0, 1))


def open_(r, c):
    global dead, won
    if (r, c) in shown or not (0 <= r < N and 0 <= c < N):
        return
    shown.add((r, c))
    if (r, c) in mines:
        dead = True
        return
    if near(r, c) == 0:
        for a in (-1, 0, 1):
            for b in (-1, 0, 1):
                open_(r + a, c + b)
    won = len(shown) == N * N - M


def draw(s):
    s.fill(BACKGROUND)
    s.header("Mines")
    s.text(40, 280, "Game over" if dead else "You win!" if won else f"Mines: {M}", 48, INK, True)
    for r in range(N):
        for c in range(N):
            x, y = 24 + c * 84, 400 + r * 84
            if (r, c) in shown:
                s.rect(x, y, 78, 78, RED if (r, c) in mines else BACKGROUND)
                n = near(r, c)
                if (r, c) in mines:
                    s.text_center(x, y + 18, 78, "*", 40, INK, True, RED)
                elif n:
                    s.text_center(x, y + 18, 78, str(n), 40, MUTED, True)
            else:
                s.rect(x, y, 78, 78, PANEL, radius=8)
    s.button(60, 1200, 600, 130, "New game")
    s.show()


new()
s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1200, 600, 130):
            new()
        elif not dead and not won and e.y >= 400:
            open_((e.y - 400) // 84, (e.x - 24) // 84)
        draw(s)
