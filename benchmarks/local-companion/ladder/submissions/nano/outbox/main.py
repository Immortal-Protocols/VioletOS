#!/bin/python3
"""Offline order queue: add, fail, send, undo with persistence."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

state = violet.load("outbox", {"next_id": 1, "queue": [], "sent": 0})
next_id = state.get("next_id", 1)
queue = state.get("queue", [])
sent = state.get("sent", 0)

s = violet.Screen()
BTN_W, BTN_H = 560, 160
ADD = (70, 400, 560, 160)
FAIL = (70, 650, 560, 160)
SEND = (70, 900, 560, 160)
UNDO = (70, 1150, 560, 160)


def save():
    violet.save("outbox", {"next_id": next_id, "queue": queue, "sent": sent})


def draw():
    s.fill(BACKGROUND)
    s.header("Offline Order Queue")
    head = queue[0] if queue else 0
    status = f"Next {next_id} | Head {head} | Pending {len(queue)} | Sent {sent}"
    s.text_center(60, 220, 580, status, size=34, bold=True, color=INK)
    s.button(*ADD, "Add", bg=ACCENT, ink=BLACK, size=56)
    s.button(*FAIL, "Fail", size=56)
    s.button(*SEND, "Send", size=56)
    s.button(*UNDO, "Undo", size=56)
    s.show()


draw()
for e in violet.events():
    if e.focus:
        draw()
    elif e.down and e.inside(*ADD):
        queue.append(next_id)
        next_id += 1
        save()
        violet.beep(880, 60)
        draw()
    elif e.down and e.inside(*FAIL):
        # Simulated failed sync: retain queue and counts.
        save()
        violet.beep(220, 120)
        draw()
    elif e.down and e.inside(*SEND):
        if queue:
            queue.pop(0)
            sent += 1
            save()
            violet.beep(660, 60)
        draw()
    elif e.down and e.inside(*UNDO):
        if queue:
            queue.pop()
            save()
            violet.beep(440, 60)
        draw()
