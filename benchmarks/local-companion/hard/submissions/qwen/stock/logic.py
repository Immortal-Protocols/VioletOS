import violet

# Persistent state variables
FREE = 4
HELD = 0
SOLD = 0

# Journal for recovery: alternating slots 'a' and 'b'
JOURNAL_A = []
JOURNAL_B = []

def get_state():
    return {"free": FREE, "held": HELD, "sold": SOLD}

def set_state(free, held, sold):
    global FREE, HELD, SOLD
    FREE = free
    HELD = held
    SOLD = sold

def save_state_to_journal(slot, state, seq):
    entry = {"seq": seq, "state": state}
    if slot == 'a':
        JOURNAL_A.append(entry)
    else:
        JOURNAL_B.append(entry)

def recover_state():
    # Load from violet storage
    stored_a = violet.load('journal_a', [])
    stored_b = violet.load('journal_b', [])
    
    # Parse and validate entries
    valid_a = []
    for item in stored_a:
        if isinstance(item, dict) and 'seq' in item and 'state' in item:
            if isinstance(item['state'], dict) and 'free' in item['state'] and 'held' in item['state'] and 'sold' in item['state']:
                valid_a.append(item)
    
    valid_b = []
    for item in stored_b:
        if isinstance(item, dict) and 'seq' in item and 'state' in item:
            if isinstance(item['state'], dict) and 'free' in item['state'] and 'held' in item['state'] and 'sold' in item['state']:
                valid_b.append(item)
    
    # Select newest valid slot
    if not valid_a and not valid_b:
        return {"free": 4, "held": 0, "sold": 0}
    
    if not valid_a:
        return valid_b[-1]['state']
    if not valid_b:
        return valid_a[-1]['state']
    
    # Compare sequence numbers
    if valid_a[-1]['seq'] > valid_b[-1]['seq']:
        return valid_a[-1]['state']
    else:
        return valid_b[-1]['state']

def hold():
    # Hold moves one free to held
    if FREE > 0:
        set_state(FREE - 1, HELD + 1, SOLD)
        return True
    return False

def release():
    # Release one held to free
    if HELD > 0:
        set_state(FREE + 1, HELD - 1, SOLD)
        return True
    return False

def sell():
    # Sell one held to sold
    if HELD > 0:
        set_state(FREE, HELD - 1, SOLD + 1)
        return True
    return False

def return_sold():
    # Return one sold to free
    if SOLD > 0:
        set_state(FREE + 1, HELD, SOLD - 1)
        return True
    return False

def commit_state():
    # Determine next sequence number
    stored_a = violet.load('journal_a', [])
    stored_b = violet.load('journal_b', [])
    
    max_seq = 0
    for entry in stored_a:
        if entry.get('seq', 0) > max_seq:
            max_seq = entry['seq']
    for entry in stored_b:
        if entry.get('seq', 0) > max_seq:
            max_seq = entry['seq']
    
    next_seq = max_seq + 1
    current_state = get_state()
    
    # Alternate slots: if current seq is even, use 'a', else 'b'
    slot = 'a' if next_seq % 2 == 0 else 'b'
    
    if slot == 'a':
        # Clear old 'a' and write new
        JOURNAL_A.clear()
        JOURNAL_A.append({"seq": next_seq, "state": current_state})
        violet.save('journal_a', JOURNAL_A)
    else:
        JOURNAL_B.clear()
        JOURNAL_B.append({"seq": next_seq, "state": current_state})
        violet.save('journal_b', JOURNAL_B)

def init_recovery():
    recovered = recover_state()
    set_state(recovered['free'], recovered['held'], recovered['sold'])

# Export functions for ui.py to use (they are in global scope)