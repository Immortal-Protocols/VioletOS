import violet

# ui.py runs after logic.py in the same namespace, so it can access FREE, HELD, SOLD, and all functions directly

# Global flag to indicate events have been consumed
finished = False

def render():
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    
    # Status text: "Free F Held H Sold S"
    status = f"Free {FREE} Held {HELD} Sold {SOLD}"
    s.text_center(0, 200, 720, status, size=32)
    
    # Buttons: Hold, Release, Sell, Return
    # x=80, y=400+240*i, width=560, height=140
    labels = ["Hold", "Release", "Sell", "Return"]
    for i, label in enumerate(labels):
        x = 80
        y = 400 + 240 * i
        w = 560
        h = 140
        s.button(x, y, w, h, label)
    
    s.show()

def handle_event(event):
    if not hasattr(event, 'down') or not event.down:
        return
    
    # Button coordinates
    labels = ["Hold", "Release", "Sell", "Return"]
    for i, label in enumerate(labels):
        x = 80
        y = 400 + 240 * i
        w = 560
        h = 140
        
        if event.inside(x, y, w, h):
            # Perform action
            if label == "Hold":
                hold()
            elif label == "Release":
                release()
            elif label == "Sell":
                sell()
            elif label == "Return":
                return_sold()
            
            # Persist state
            commit_state()
            
            # Re-render
            render()
            return

def main():
    global finished
    init_recovery()
    render()
    
    # Process all available events
    for e in violet.events():
        handle_event(e)
    
    # Mark that we've consumed events
    finished = True