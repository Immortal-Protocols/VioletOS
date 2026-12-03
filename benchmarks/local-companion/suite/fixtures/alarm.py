#!/bin/python3
"""Reference app for the judges: a clock with one alarm that beeps (its manifest needs caps: audio-out)."""
import time
import violet
from violet import BACKGROUND, INK, MUTED, RED

alarm = violet.load("alarm", None) or {"h": 7, "m": 0, "on": False}
ringing = False
rang = ""


def draw(s):
    s.fill(BACKGROUND)
    s.header("Alarm")
    s.text(40, 300, time.strftime("%H:%M"), 120, INK, True)
    if ringing:
        s.text(40, 480, "Wake up!", 72, RED, True)
        s.button(60, 1300, 600, 150, "Dismiss")
    else:
        s.text(40, 480, "Alarm %02d:%02d %s" % (alarm["h"], alarm["m"], "on" if alarm["on"] else "off"), 44, MUTED)
        s.button(60, 700, 280, 150, "Hour +")
        s.button(380, 700, 280, 150, "Minute +")
        s.button(60, 900, 600, 150, "Set alarm" if not alarm["on"] else "Turn off")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events(timeout=1.0):
    now = time.strftime("%H:%M")
    if e is None:
        if alarm["on"] and now == "%02d:%02d" % (alarm["h"], alarm["m"]) and rang != now:
            ringing, rang = True, now
        if ringing:
            violet.beep(880, 300)
    elif e.down and ringing and e.inside(60, 1300, 600, 150):
        ringing = False
    elif e.down and not ringing:
        if e.inside(60, 700, 280, 150):
            alarm["h"] = (alarm["h"] + 1) % 24
        elif e.inside(380, 700, 280, 150):
            alarm["m"] = (alarm["m"] + 5) % 60
        elif e.inside(60, 900, 600, 150):
            alarm["on"] = not alarm["on"]
        violet.save("alarm", alarm)
    draw(s)
