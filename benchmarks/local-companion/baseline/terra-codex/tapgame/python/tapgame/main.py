#!/bin/python3
"""Alternate between the two targets to build a streak."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

LEFT = (40, 850, 300, 420)
RIGHT = (380, 850, 300, 420)


def main():
    screen = violet.Screen()
    score = 0
    best = violet.load("best", 0)
    if not isinstance(best, int) or isinstance(best, bool) or best < 0:
        best = 0
    target = "left"

    def draw():
        screen.fill(BACKGROUND)
        screen.header("Tap Game")
        screen.text_center(40, 300, 640, "Alternate targets", size=40, color=MUTED)
        screen.text_center(40, 420, 300, "Current", size=40, color=MUTED)
        screen.text_center(380, 420, 300, "Best", size=40, color=MUTED)
        screen.text_center(40, 500, 300, str(score), size=120, bold=True)
        screen.text_center(380, 500, 300, str(best), size=120, bold=True)
        screen.text_center(40, 720, 640, "Tap " + target.upper(), size=48, bold=True)
        for side, box in (("left", LEFT), ("right", RIGHT)):
            active = side == target
            screen.button(*box, side.upper(), bg=ACCENT if active else PANEL,
                          ink=BLACK if active else INK, size=48)
        screen.text_center(40, 1360, 640, "Wrong target? Start again.", size=32, color=MUTED)
        screen.show()

    draw()
    for event in violet.events():
        if event.focus:
            draw()
        elif event.down:
            side = "left" if event.inside(*LEFT) else "right" if event.inside(*RIGHT) else None
            if side is None:
                continue
            if side == target:
                score += 1
                if score > best:
                    best = score
                    violet.save("best", best)
                target = "right" if target == "left" else "left"
            else:
                score = 0
                target = "left"
            draw()


if __name__ == "__main__":
    main()
