# Logic module - domain logic and persistent recovery
import violet

# Global state
next_id = 1
queue = []
delivered_set = set()
journal_a = []
journal_b = []

def get_state():
    return {
        "next": next_id,
        "queue": queue,
        "delivered": list(delivered_set),
        "journal_a": journal_a,
        "journal_b": journal_b
    }

def save_state():
    state = get_state()
    if len(journal_a) <= len(journal_b):
        journal_a.append(state)
        if len(journal_a) > 10:
            journal_a = journal_a[-10:]
        violet.save("journal_a", journal_a)
    else:
        journal_b.append(state)
        if len(journal_b) > 10:
            journal_b = journal_b[-10:]
        violet.save("journal_b", journal_b)

def load_state():
    global next_id, queue, delivered_set, journal_a, journal_b
    try:
        loaded_a = violet.load("journal_a", [])
        loaded_b = violet.load("journal_b", [])
        
        if len(loaded_a) > len(loaded_b):
            if loaded_a:
                state = loaded_a[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                journal_a = loaded_a
                journal_b = loaded_b
                return
        elif len(loaded_b) > len(loaded_a):
            if loaded_b:
                state = loaded_b[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                journal_a = loaded_a
                journal_b = loaded_b
                return
        else:
            if loaded_a:
                state = loaded_a[-1]
                next_id = state["next"]
                queue = state["queue"]
                delivered_set = set(state["delivered"])
                journal_a = loaded_a
                journal_b = loaded_b
                return
        
        legacy = violet.load("old", None)
        if legacy and isinstance(legacy, dict):
            next_id = legacy.get("next", 1)
            queue = legacy.get("queue", [])
            delivered_set = set(legacy.get("delivered", []))
            journal_a = []
            journal_b = []
        else:
            next_id = 1
            queue = []
            delivered_set = set()
            journal_a = []
            journal_b = []
    except Exception:
        next_id = 1
        queue = []
        delivered_set = set()
        journal_a = []
        journal_b = []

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

def recover_last_action():
    pass