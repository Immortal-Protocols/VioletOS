#!/bin/python3
import violet

BASE = "@VIOLET_APP_BASE_URL@"
s = violet.Screen()
score = "—"
message = "Tap Refresh to load the score."
point = (60, 860, 600, 180)
refresh = (60, 1110, 600, 150)


def draw():
    s.fill(violet.BACKGROUND)
    s.header("Scorekeeper")
    s.text_center(0, 420, 720, score, size=120)
    s.text(32, 720, message, size=32)
    s.button(*point, "+1")
    s.button(*refresh, "Refresh")
    s.show()


draw()
for event in violet.events():
    if event.focus:
        draw()
    elif event.down and (event.inside(*point) or event.inside(*refresh)):
        adding = event.inside(*point)
        try:
            status, data = violet.https_request("POST" if adding else "GET", BASE + ("/point" if adding else "/score"))
            if status != 200:
                raise ValueError("server error")
            score = str(int(data))
            message = "Shared score"
        except PermissionError:
            message = "Network permission denied."
        except (OSError, ValueError):
            message = "Couldn’t reach the score. Tap Refresh."
        draw()
