#!/bin/python3
"""Tapgame: tap the target region; correct taps score and switch sides."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED

LEFT = (180, 750, 160, 160)
RIGHT = (500, 750, 160, 160)

score = 0
best = violet.load("best", 0)
side = "left"

s = violet.Screen()


def target():
    return LEFT if side == "left" else RIGHT


def draw():
    s.fill(BACKGROUND)
    s.header("Tapgame")
    s.text_center(0, 300, 720, "Score %d" % score, size=64, bold=True)
    s.text_center(0, 380, 720, "Best %d" % best, size=40, color=MUTED)
    lx, ly, lw, lh = LEFT
    rx, ry, rw, rh = RIGHT
    s.rect(lx, ly, lw, lh, PANEL, radius=24)
    s.rect(rx, ry, rw, rh, PANEL, radius=24)
    tx, ty, tw, th = target()
    s.rect(tx, ty, tw, th, ACCENT, radius=24)
    s.text_center(tx, ty + th // 2 - 24, tw, "TAP", size=40, bold=True, color=BACKGROUND, bg=ACCENT)
    s.show()


draw()
for e in violet.events():
    if e.focus:
        draw()
    elif e.down:
        tx, ty, tw, th = target()
        if e.inside(tx, ty, tw, th):
            score += 1
            if score > best:
                best = score
                violet.save("best", best)
            side = "right" if side == "left" else "left"
            violet.beep(880, 60)
        else:
            score = 0
            violet.beep(220, 120)
        draw()
