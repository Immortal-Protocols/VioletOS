import violet

# Inline logic to avoid import issues
next_id = 1
queue = []
delivered_set = set()

def load_state():
    global next_id, queue, delivered_set
    try:
        loaded_a = violet.load("journal_a", [])
        loaded_b = violet.load("journal_b", [])
        
        if len(loaded_a) > len(loaded_b):
            if loaded_a:
                state = loaded_a[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                return
        elif len(loaded_b) > len(loaded_a):
            if loaded_b:
                state = loaded_b[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                return
        else:
            if loaded_a:
                state = loaded_a[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                return
        
        legacy = violet.load("old", None)
        if legacy and isinstance(legacy, dict):
            next_id = legacy.get("next", 1)
            queue = legacy.get("queue", [])
            delivered_set = set(legacy.get("delivered", []))
        else:
            next_id = 1
            queue = []
            delivered_set = set()
    except Exception:
        next_id = 1
        queue = []
        delivered_set = set()

def save_state():
    state = {
        "next": next_id,
        "queue": queue,
        "delivered": list(delivered_set)
    }
    loaded_a = violet.load("journal_a", [])
    loaded_b = violet.load("journal_b", [])
    
    if len(loaded_a) <= len(loaded_b):
        loaded_a.append(state)
        if len(loaded_a) > 10:
            loaded_a = loaded_a[-10:]
        violet.save("journal_a", loaded_a)
    else:
        loaded_b.append(state)
        if len(loaded_b) > 10:
            loaded_b = loaded_b[-10:]
        violet.save("journal_b", loaded_b)

def create_ticket():
    global next_id, queue
    new_id = next_id
    next_id += 1
    queue.append(new_id)
    save_state()
    return new_id

def drop_ack():
    global queue, delivered_set
    if not queue:
        return None
    oldest = queue[0]
    delivered_set.add(oldest)
    save_state()
    return oldest

def retry():
    global queue, delivered_set
    if not queue:
        return None
    oldest = queue[0]
    if oldest not in delivered_set:
        delivered_set.add(oldest)
        queue.pop(0)
        save_state()
        return oldest
    else:
        queue.pop(0)
        save_state()
        return oldest

def cancel():
    global queue, delivered_set
    if not queue:
        return None
    newest = queue[-1]
    if newest not in delivered_set:
        queue.pop()
        save_state()
        return newest
    else:
        save_state()
        return None

def get_status():
    head = 0 if not queue else queue[0]
    l = len(queue)
    d = len(delivered_set)
    return f"Next {next_id} Head {head} Q {l} Done {d}"

def render():
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    s.header("Ticket Dispatcher")
    status = get_status()
    s.text_center(0, 100, 720, status, size=32)
    s.button(80, 400, 560, 140, "Create")
    s.button(80, 640, 560, 140, "DropAck")
    s.button(80, 880, 560, 140, "Retry")
    s.button(80, 1120, 560, 140, "Cancel")
    s.show()

def handle_events():
    for e in violet.events():
        if e.focus:
            render()
            continue
        if e.down:
            if e.inside(80, 400, 560, 140):
                create_ticket()
                render()
                continue
            if e.inside(80, 640, 560, 140):
                drop_ack()
                render()
                continue
            if e.inside(80, 880, 560, 140):
                retry()
                render()
                continue
            if e.inside(80, 1120, 560, 140):
                cancel()
                render()
                continue

def main():
    load_state()
    render()
    while True:
        handle_events()

if __name__ == "__main__":
    main()