#!/bin/python3
"""Tapgame: tap the highlighted target. Correct taps score and switch sides;
a wrong tap resets the current score. Best score persists under key 'best'."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, BLACK

LEFT = (180, 750)
RIGHT = (500, 750)
RADIUS = 95
RESTART = (60, 1250, 600, 140)


def target_at(x, y):
    for name, (cx, cy) in (("left", LEFT), ("right", RIGHT)):
        if (x - cx) ** 2 + (y - cy) ** 2 <= RADIUS * RADIUS:
            return name
    return None


def tap(x, y, score, best, side):
    """Handle a tap. Returns (score, best, side, outcome)."""
    if RESTART[0] <= x < RESTART[0] + RESTART[2] and RESTART[1] <= y < RESTART[1] + RESTART[3]:
        return 0, best, "left", "restart"
    hit = target_at(x, y)
    if hit == side:
        score += 1
        if score > best:
            best = score
        side = "right" if side == "left" else "left"
        return score, best, side, "correct"
    if hit is not None:
        return 0, best, side, "wrong"
    return score, best, side, "miss"


def draw(s, score, best, side):
    s.fill(BACKGROUND)
    s.header("Tapgame")
    s.text_center(60, 300, 600, "Score %d" % score, size=64, bold=True)
    s.text_center(60, 400, 600, "Best %d" % best, size=40, color=MUTED)
    for name, (cx, cy) in (("left", LEFT), ("right", RIGHT)):
        active = name == side
        s.circle(cx, cy, RADIUS, ACCENT if active else PANEL)
        s.circle(cx, cy, RADIUS - 28, GREEN if active else MUTED)
    s.button(*RESTART, "Restart", size=40)
    s.show()


def main():
    s = violet.Screen()
    score = 0
    best = violet.load("best", 0)
    side = "left"
    draw(s, score, best, side)
    for e in violet.events():
        if e.focus:
            draw(s, score, best, side)
        elif e.down:
            score, best, side, outcome = tap(e.x, e.y, score, best, side)
            if outcome == "correct":
                violet.save("best", best)
                violet.beep(880, 60)
            elif outcome == "wrong":
                violet.beep(220, 120)
            draw(s, score, best, side)


if __name__ == "__main__":
    main()
