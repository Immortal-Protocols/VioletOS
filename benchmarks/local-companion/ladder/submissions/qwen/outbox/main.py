#!/bin/python3
"""Offline Order Queue: Manage orders with Add, Fail, Send, Undo. Persistent state."""
import violet
from violet import ACCENT, BACKGROUND, BLACK, INK, MUTED, PANEL

# Load persistent state
next_id = violet.load("next_id", 1)
queue = violet.load("queue", [])
sent_count = violet.load("sent_count", 0)

s = violet.Screen()

# Button definitions: centered at x=350, y=400, 650, 900, 1150
# Width 600, Height 140 (standard button size)
ADD_BTN = (50, 400, 600, 140)
FAIL_BTN = (50, 650, 600, 140)
SEND_BTN = (50, 900, 600, 140)
UNDO_BTN = (50, 1150, 600, 140)

def draw():
    s.fill(BACKGROUND)
    s.header("Order Queue")
    
    # Draw status panel
    s.rect(60, 200, 600, 180, PANEL, radius=32)
    status_text = f"Next {next_id} | Head {queue[0] if queue else 0} | Pending {len(queue)} | Sent {sent_count}"
    s.text_center(60, 240, 600, status_text, size=36, color=INK, bg=PANEL)
    
    # Draw buttons
    s.button(*ADD_BTN, "Add", bg=ACCENT, ink=BLACK, size=48)
    s.button(*FAIL_BTN, "Fail", bg=ACCENT, ink=BLACK, size=48)
    s.button(*SEND_BTN, "Send", bg=ACCENT, ink=BLACK, size=48)
    s.button(*UNDO_BTN, "Undo", bg=ACCENT, ink=BLACK, size=48)
    
    s.show()

def save_state():
    violet.save("next_id", next_id)
    violet.save("queue", queue)
    violet.save("sent_count", sent_count)

draw()

for e in violet.events():
    if e.focus:
        draw()
    elif e.down:
        if e.inside(*ADD_BTN):
            # Add creates next consecutive positive ID, starting at 1
            queue.append(next_id)
            next_id += 1
            save_state()
            draw()
        elif e.inside(*FAIL_BTN):
            # Fail simulates a failed sync, retaining the queue and counts
            # No change to state, just acknowledge the action
            violet.beep(200, 100)
            draw()
        elif e.inside(*SEND_BTN):
            # Send acknowledges only the oldest pending order
            if queue:
                queue.pop(0)
                sent_count += 1
                save_state()
                draw()
            # else: sending empty is a no-op
        elif e.inside(*UNDO_BTN):
            # Undo cancels newest pending order and never reuses an ID
            if queue:
                queue.pop()
                save_state()
                draw()
            # else: no pending orders to undo