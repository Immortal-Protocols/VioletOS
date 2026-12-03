#!/bin/python3
"""Reference app for the judges: the temperature from open-meteo (its manifest needs caps: net)."""
import json
import violet
from violet import BACKGROUND, INK, MUTED

temp, note = None, "Tap Refresh"


def fetch():
    global temp, note
    try:
        status, body = violet.https_request(
            "GET", "https://api.open-meteo.com/v1/forecast?latitude=40.7&longitude=-74&current_weather=true"
        )
        temp = json.loads(body)["current_weather"]["temperature"]
        note = "Updated"
    except Exception:
        note = "Offline: could not load"


def draw(s):
    s.fill(BACKGROUND)
    s.header("Weather")
    s.text(40, 320, f"{temp:.0f}°C" if temp is not None else "--", 120, INK, True)
    s.text(40, 520, note, 32, MUTED)
    s.button(60, 1100, 600, 150, "Refresh")
    s.show()


s = violet.Screen()
fetch()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down and e.inside(60, 1100, 600, 150):
        fetch()
        draw(s)
