import violet

def render_screen(state):
    """Render the main screen with all controls"""
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    
    # Status text at top
    status = get_status_text(state)
    s.text_center(0, 50, 720, status, size=32)
    
    # Button positions: x=80, y=400+240*i, width=560, height=140
    buttons = [
        ('Add3', 'add3'),
        ('Spend2', 'spend2'),
        ('Undo', 'undo'),
        ('Redo', 'redo')
    ]
    
    for i, (label, action) in enumerate(buttons):
        x = 80
        y = 400 + 240 * i
        w = 560
        h = 140
        s.button(x, y, w, h, label)
    
    s.show()

def handle_events(state):
    """Handle user events and return updated state"""
    for e in violet.events():
        if e.focus or e.down:
            # Check each button
            buttons = [
                ('Add3', 'add3', 80, 400, 560, 140),
                ('Spend2', 'spend2', 80, 640, 560, 140),
                ('Undo', 'undo', 80, 880, 560, 140),
                ('Redo', 'redo', 80, 1120, 560, 140)
            ]
            
            for label, action, x, y, w, h in buttons:
                if e.down and e.inside(x, y, w, h):
                    # Apply action
                    new_state = apply_action(state, action)
                    if new_state is not None:
                        # Save to journal with alternating slots
                        journal = load_journal()
                        seq = len(journal) + 1
                        slot = 'a' if seq % 2 == 1 else 'b'
                        save_state(new_state, seq, slot)
                        state = new_state
                    # Re-render
                    render_screen(state)
                    return state
    
    return state

def main():
    # Load or create initial state
    state = get_newest_valid_state()
    if state is None:
        state = create_initial_state()
    
    # Initial render
    render_screen(state)
    
    # Handle events - process all available events
    while True:
        events = list(violet.events())
        if not events:
            break
        for e in events:
            if e.focus or e.down:
                # Check each button
                buttons = [
                    ('Add3', 'add3', 80, 400, 560, 140),
                    ('Spend2', 'spend2', 80, 640, 560, 140),
                    ('Undo', 'undo', 80, 880, 560, 140),
                    ('Redo', 'redo', 80, 1120, 560, 140)
                ]
                
                for label, action, x, y, w, h in buttons:
                    if e.down and e.inside(x, y, w, h):
                        # Apply action
                        new_state = apply_action(state, action)
                        if new_state is not None:
                            # Save to journal with alternating slots
                            journal = load_journal()
                            seq = len(journal) + 1
                            slot = 'a' if seq % 2 == 1 else 'b'
                            save_state(new_state, seq, slot)
                            state = new_state
                        # Re-render
                        render_screen(state)
                        break
                else:
                    continue
                break
        else:
            break