#!/bin/python3
"""A shared score, stored by the Scorehub backend."""
import json
import violet
from violet import ACCENT, BACKGROUND, BLACK, MUTED, PANEL

BASE_URL = "@VIOLET_APP_BASE_URL@"
PLUS = (60, 900, 600, 220)
REFRESH = (60, 1180, 600, 140)


def request_score(delta=None):
    body = b"" if delta is None else json.dumps({"delta": delta}).encode()
    status, raw = violet.https_request(
        "GET" if delta is None else "POST", BASE_URL + "/score", body,
        "application/json")
    if status != 200:
        raise OSError("server returned %s" % status)
    result = json.loads(raw)
    if not isinstance(result, dict) or type(result.get("score")) is not int:
        raise ValueError("invalid score")
    return result["score"]


def run():
    screen = violet.Screen()
    score = None
    message = "Loading..."

    def draw():
        screen.fill(BACKGROUND)
        screen.header("Scorehub")
        screen.rect(60, 300, 600, 480, PANEL, radius=32)
        screen.text_center(60, 360, 600, "Shared score", size=40, color=MUTED, bg=PANEL)
        screen.text_center(60, 470, 600, str(score) if score is not None else "--", size=120, bold=True, bg=PANEL)
        screen.text_center(60, 700, 600, message, size=32, color=MUTED, bg=PANEL)
        screen.button(*PLUS, "+1", bg=ACCENT, ink=BLACK, size=64)
        screen.button(*REFRESH, "Refresh", size=40)
        screen.show()

    def update(delta=None):
        nonlocal score, message
        try:
            score = request_score(delta)
            message = "Up to date"
        except PermissionError:
            message = "Network access denied"
        except (OSError, ValueError, TypeError):
            message = "Offline or server unavailable"
        draw()

    draw()
    update()
    for event in violet.events():
        if event.focus:
            draw()
        elif event.down and event.inside(*PLUS):
            update(1)
        elif event.down and event.inside(*REFRESH):
            update()


if __name__ == "__main__":
    run()
