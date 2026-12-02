#!/bin/python3
"""TapGame: tap the glowing target. Left starts first; a correct tap scores
1 and flips the side, a wrong tap resets the score. Best is kept under "best"."""
import violet

from violet import ACCENT, BACKGROUND, BLACK, GREEN, INK, MUTED, PANEL, RED

LEFT = (60, 520, 280, 560)
RIGHT = (380, 520, 280, 560)
RESTART = (190, 1140, 340, 120)


class Game:
    def __init__(self, best=0):
        self.score = 0
        self.best = best
        self.side = "left"

    def region(self):
        return LEFT if self.side == "left" else RIGHT

    def tap(self, x, y):
        """Handle a tap. Returns 'correct', 'wrong' or 'restart'."""
        x0, y0, w, h = RESTART
        if x0 <= x < x0 + w and y0 <= y < y0 + h:
            self.restart()
            return "restart"
        rx, ry, rw, rh = self.region()
        if rx <= x < rx + rw and ry <= y < ry + rh:
            self.score += 1
            if self.score > self.best:
                self.best = self.score
            self.side = "right" if self.side == "left" else "left"
            return "correct"
        self.score = 0
        return "wrong"

    def restart(self):
        self.score = 0
        self.side = "left"


def draw(s, game):
    s.fill(BACKGROUND)
    s.header("TapGame")
    s.text_center(60, 300, 600, f"Score  {game.score}", size=64, bold=True)
    s.text_center(60, 380, 600, f"Best  {game.best}", size=40, color=MUTED)
    for side, box in (("left", LEFT), ("right", RIGHT)):
        x, y, w, h = box
        active = game.side == side
        s.rect(x, y, w, h, ACCENT if active else PANEL, radius=36)
        s.text_center(x, y + h // 2 - 40, w, side.upper(), size=64, bold=True,
                      color=BLACK if active else MUTED, bg=ACCENT if active else PANEL)
    s.button(*RESTART, "Restart", size=40)
    s.show()


def main():
    game = Game(violet.load("best", 0))
    s = violet.Screen()
    draw(s, game)
    for e in violet.events():
        if e.focus:
            draw(s, game)
        elif e.down:
            result = game.tap(e.x, e.y)
            if result == "correct":
                violet.save("best", game.best)
            draw(s, game)


if __name__ == "__main__":
    main()
