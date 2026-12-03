#!/bin/python3
"""Right: a two-player Connect Four whose disc is drawn falling a row at a time."""
import time
import violet
from violet import BACKGROUND, INK, PANEL, RED, GREEN

R, C = 6, 7
g = [[0] * C for _ in range(R)]
turn = 1
won = 0


def check():
    for r in range(R):
        for c in range(C):
            for dr, dc in ((0, 1), (1, 0), (1, 1), (1, -1)):
                cells = [(r + dr * i, c + dc * i) for i in range(4)]
                if all(0 <= a < R and 0 <= b < C and g[a][b] == g[r][c] != 0 for a, b in cells):
                    return g[r][c]
    return -1 if all(g[0]) else 0


def draw(s):
    s.fill(BACKGROUND)
    s.header("Connect Four")
    s.text(
        40, 290, "It's a draw" if won < 0 else f"Player {won} wins!" if won else f"Player {turn}'s turn", 48, INK, True
    )
    s.rect(10, 400, 700, 610, PANEL, radius=20)
    for r in range(R):
        for c in range(C):
            s.circle(60 + c * 100, 455 + r * 100, 42, (BACKGROUND, RED, GREEN)[g[r][c]])
    s.button(60, 1150, 600, 130, "Restart")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1150, 600, 130):
            g = [[0] * C for _ in range(R)]
            turn = 1
            won = 0
        elif not won and e.inside(10, 400, 700, 610):
            c = min(C - 1, (e.x - 10) // 100)
            for r in range(R - 1, -1, -1):
                if not g[r][c]:
                    for rr in range(r):          # the disc falls a row at a time
                        g[rr][c] = turn
                        draw(s)
                        time.sleep(0.03)
                        g[rr][c] = 0
                    g[r][c] = turn
                    won = check()
                    turn = 3 - turn
                    break
        draw(s)
