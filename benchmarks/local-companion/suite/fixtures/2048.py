#!/bin/python3
"""Reference app for the judges: 2048 with swipes."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, ACCENT

N = 4
board = [[0] * N for _ in range(N)]
score = 0


def spawn():
    empty = [(r, c) for r in range(N) for c in range(N) if not board[r][c]]
    if empty:
        r, c = random.choice(empty)
        board[r][c] = 2 if random.random() < 0.9 else 4


def slide(row):
    global score
    vals = [v for v in row if v]
    out = []
    while vals:
        v = vals.pop(0)
        if vals and vals[0] == v:
            vals.pop(0)
            v *= 2
            score += v
        out.append(v)
    return out + [0] * (N - len(out))


def move(dx, dy):
    global board
    old = [r[:] for r in board]
    if dx:
        board = [slide(r) if dx < 0 else slide(r[::-1])[::-1] for r in board]
    else:
        cols = [[board[r][c] for r in range(N)] for c in range(N)]
        cols = [slide(c) if dy < 0 else slide(c[::-1])[::-1] for c in cols]
        board = [[cols[c][r] for c in range(N)] for r in range(N)]
    if board != old:
        spawn()


def draw(s):
    s.fill(BACKGROUND)
    s.header("2048")
    s.text(40, 280, f"Score {score}", 48, INK, True)
    for r in range(N):
        for c in range(N):
            x, y = 40 + c * 165, 420 + r * 165
            s.rect(x, y, 150, 150, ACCENT if board[r][c] else PANEL, radius=12)
            if board[r][c]:
                s.text_center(x, y + 45, 150, str(board[r][c]), 48, INK, True, ACCENT)
    s.show()


spawn()
spawn()
s = violet.Screen()
draw(s)
start = None
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        start = (e.x, e.y)
    elif e.up and start:
        dx, dy = e.x - start[0], e.y - start[1]
        if max(abs(dx), abs(dy)) > 40:
            move((dx > 0) - (dx < 0), 0) if abs(dx) > abs(dy) else move(0, (dy > 0) - (dy < 0))
            draw(s)
        start = None
