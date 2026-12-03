#!/bin/python3
"""Reference app for the judges: Klondike solitaire, tap a card then where it goes."""
import random
import violet
from violet import BACKGROUND, INK, PANEL, RED, WHITE, BLACK

deck = [(r, s) for s in "SHDC" for r in range(1, 14)]
random.shuffle(deck)
piles = [[deck.pop() for _ in range(i + 1)] for i in range(7)]
up = [1] * 7
stock, waste, found, sel = deck, [], {s: 0 for s in "SHDC"}, None
name = lambda c: "A23456789TJQK"[c[0] - 1].replace("T", "10") + c[1]
red = lambda c: c[1] in "HD"


def card(s, x, y, c):
    s.rect(x, y, 92, 120, WHITE, radius=8)
    s.text(x + 8, y + 8, name(c), 32, RED if red(c) else BLACK, True, WHITE)


def draw(s):
    s.fill(BACKGROUND)
    s.header("Solitaire")
    s.rect(10, 260, 92, 120, PANEL, radius=8)
    if waste:
        card(s, 112, 260, waste[-1])
    for i, k in enumerate("SHDC"):
        s.rect(316 + i * 100, 260, 92, 120, PANEL, radius=8)
        if found[k]:
            card(s, 316 + i * 100, 260, (found[k], k))
    for i, p in enumerate(piles):
        for j, c in enumerate(p):
            if j >= len(p) - up[i]:
                card(s, 10 + i * 100, 420 + j * 44, c)
            else:
                s.rect(10 + i * 100, 420 + j * 44, 92, 120, PANEL, radius=8)
    if all(v == 13 for v in found.values()):
        s.text(200, 1400, "You win!", 64, INK, True)
    s.show()


def take(src):
    return waste[-1] if src == "w" else piles[src][-1]


def remove(src):
    if src == "w":
        waste.pop()
    else:
        piles[src].pop()
        up[src] = max(1, up[src] - 1) if piles[src] else 0
        if piles[src] and up[src] == 0:
            up[src] = 1


def place(src, i):
    c = take(src)
    p = piles[i]
    if (not p and c[0] == 13) or (p and p[-1][0] == c[0] + 1 and red(p[-1]) != red(c)):
        remove(src)
        p.append(c)
        up[i] = up[i] + 1 if len(p) > 1 else 1
        return True


def to_found(src):
    c = take(src)
    if found[c[1]] == c[0] - 1:
        remove(src)
        found[c[1]] = c[0]
        return True


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(10, 260, 92, 120):
            if stock:
                waste.append(stock.pop())
            else:
                stock[:] = waste[::-1]
                waste.clear()
            sel = None
        elif e.inside(112, 260, 92, 120) and waste:
            sel = None if to_found("w") else "w"
        elif e.y >= 420:
            i = min(6, max(0, (e.x - 10) // 100))
            if sel is not None and sel != i and (sel != "w" or waste) and (sel == "w" or piles[sel]):
                place(sel, i)
                sel = None
            elif piles[i]:
                sel = None if to_found(i) else i
        draw(s)
