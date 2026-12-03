#!/bin/python3
"""Reference app for the judges: snake, steered by swipes."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, GREEN, RED

COLS, ROWS, C = 18, 28, 40
snake = [(9, 14), (8, 14), (7, 14)]
d = (1, 0)
food = (13, 10)
dead = False
score = 0


def draw(s):
    s.fill(BACKGROUND)
    s.header("Snake")
    s.text(300, 100, f"Score {score}", 40, INK, True)
    if dead:
        s.text(200, 180, "Game over", 48, RED, True)
    s.rect(0, 260, COLS * C, ROWS * C, PANEL)
    for x, y in snake:
        s.rect(x * C + 2, 260 + y * C + 2, C - 4, C - 4, GREEN)
    s.rect(food[0] * C + 6, 260 + food[1] * C + 6, C - 12, C - 12, RED)
    s.show()


s = violet.Screen()
draw(s)
start = None
for e in violet.events(timeout=0.15):
    if e is None:
        if dead:
            continue
        head = (snake[0][0] + d[0], snake[0][1] + d[1])
        if not (0 <= head[0] < COLS and 0 <= head[1] < ROWS) or head in snake:
            dead = True
        else:
            snake.insert(0, head)
            if head == food:
                score += 1
                food = (random.randrange(COLS), random.randrange(ROWS))
            else:
                snake.pop()
        draw(s)
    elif e.down:
        start = (e.x, e.y)
    elif e.up and start:
        dx, dy = e.x - start[0], e.y - start[1]
        if max(abs(dx), abs(dy)) > 30:
            nd = ((dx > 0) - (dx < 0), 0) if abs(dx) > abs(dy) else (0, (dy > 0) - (dy < 0))
            if (nd[0] + d[0], nd[1] + d[1]) != (0, 0):
                d = nd
