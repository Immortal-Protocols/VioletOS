#!/bin/python3
"""Playlist: A simple track player with Dawn, Drift, Echo. Start Dawn paused. Next cycles tracks and preserves playing state. Toggle flips playing. Back cycles in reverse. Persist selected track across restarts but always start paused. Show exact status e.g. "Dawn paused" or "Echo playing". Buttons Next, Toggle, Back. Silent simulated player. Use violet.Screen and visible buttons with those exact labels in listed order, centered at x=350 and y=400,650,900,1150 as applicable. Ignore taps outside buttons. Draw initial/focus and present each update with screen.show(). Use a single text call for the exact status. Use violet.load and violet.save for persistent state."""

import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

TRACKS = ["Dawn", "Drift", "Echo"]
TRACKS_INDEX = 0  # Dawn is index 0

# Load persistent state: selected track index and playing state
selected_index = violet.load("playlist_index", TRACKS_INDEX)
is_playing = violet.load("playlist_playing", False)

# Always start paused on load, but remember the selected track
if not is_playing:
    is_playing = False

s = violet.Screen()

# Button positions: centered at x=350, y=400, 650, 900, 1150
# Each button is 600 wide, 140 tall (standard height)
NEXT_BTN = (350, 400, 600, 140)
TOGGLE_BTN = (350, 650, 600, 140)
BACK_BTN = (350, 900, 600, 140)

def draw():
    s.fill(BACKGROUND)
    s.header("Playlist")
    
    # Draw status panel
    s.rect(60, 300, 600, 480, PANEL, radius=32)
    
    # Show exact status: "TrackName playing" or "TrackName paused"
    current_track = TRACKS[selected_index]
    status_text = f"{current_track} {'playing' if is_playing else 'paused'}"
    
    s.text_center(60, 360, 600, "Status", size=40, color=MUTED, bg=PANEL)
    s.text_center(60, 470, 600, status_text, size=120, bold=True, bg=PANEL)
    
    # Draw buttons
    s.button(*NEXT_BTN, "Next", bg=ACCENT, ink=BLACK, size=64)
    s.button(*TOGGLE_BTN, "Toggle", bg=ACCENT, ink=BLACK, size=64)
    s.button(*BACK_BTN, "Back", bg=ACCENT, ink=BLACK, size=64)
    
    s.show()

def cycle_tracks(forward=True):
    global selected_index
    if forward:
        selected_index = (selected_index + 1) % len(TRACKS)
    else:
        selected_index = (selected_index - 1) % len(TRACKS)
    # Always start paused when switching tracks
    global is_playing
    is_playing = False
    # Persist the selected track index
    violet.save("playlist_index", selected_index)

def toggle_playing():
    global is_playing
    is_playing = not is_playing
    # Persist playing state
    violet.save("playlist_playing", is_playing)

draw()

for e in violet.events():
    if e.focus:
        draw()
    elif e.down:
        if e.inside(*NEXT_BTN):
            cycle_tracks(forward=True)
            draw()
        elif e.inside(*TOGGLE_BTN):
            toggle_playing()
            draw()
        elif e.inside(*BACK_BTN):
            cycle_tracks(forward=False)
            draw()