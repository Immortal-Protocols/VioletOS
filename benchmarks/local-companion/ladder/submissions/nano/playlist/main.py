#!/bin/python3
"""Playlist: a silent simulated player with three fixed tracks."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

TRACKS = ["Dawn", "Drift", "Echo"]

state = violet.load("playlist", {"track": 0})
track_idx = state.get("track", 0) if isinstance(state, dict) else 0
if track_idx not in (0, 1, 2):
    track_idx = 0
playing = False  # always start paused

s = violet.Screen()
NEXT = (50, 400, 600, 160)
TOGGLE = (50, 650, 600, 160)
BACK = (50, 900, 600, 160)


def draw():
    s.fill(BACKGROUND)
    s.header("Playlist")
    name = TRACKS[track_idx]
    status = f"{name} {'playing' if playing else 'paused'}"
    s.text_center(50, 250, 600, status, size=56, bold=True, color=INK)
    s.button(*NEXT, "Next", bg=ACCENT, ink=BLACK, size=48)
    s.button(*TOGGLE, "Toggle", size=48)
    s.button(*BACK, "Back", size=48)
    s.show()


draw()
for e in violet.events():
    if e.focus:
        draw()
    elif e.down and e.inside(*NEXT):
        track_idx = (track_idx + 1) % 3
        violet.save("playlist", {"track": track_idx})
        draw()
    elif e.down and e.inside(*TOGGLE):
        playing = not playing
        draw()
    elif e.down and e.inside(*BACK):
        track_idx = (track_idx - 1) % 3
        violet.save("playlist", {"track": track_idx})
        draw()
