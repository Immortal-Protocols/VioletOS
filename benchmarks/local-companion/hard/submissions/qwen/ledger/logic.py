import violet

# Persistent state management
JOURNAL_KEY = "balance_journal"

def load_journal():
    """Load journal from storage, return list of (seq, slot, data) tuples"""
    raw = violet.load(JOURNAL_KEY, [])
    if not isinstance(raw, list):
        return []
    return raw

def save_journal(journal):
    """Save journal to storage"""
    violet.save(JOURNAL_KEY, journal)

def get_newest_valid_state():
    """Recover state from journal, selecting newest valid slot"""
    journal = load_journal()
    if not journal:
        return None
    
    # Find the newest valid slot (alternating a/b)
    # Valid means it has required keys and correct types
    valid_slots = []
    for entry in journal:
        if isinstance(entry, dict) and 'seq' in entry and 'slot' in entry and 'data' in entry:
            if isinstance(entry['data'], dict) and 'balance' in entry['data'] and 'undo_stack' in entry['data'] and 'redo_stack' in entry['data']:
                valid_slots.append(entry)
    
    if not valid_slots:
        return None
    
    # Sort by sequence number descending, take the first valid one
    valid_slots.sort(key=lambda x: x['seq'], reverse=True)
    return valid_slots[0]['data']

def create_initial_state():
    """Create initial state with balance 0 and empty stacks"""
    return {
        'balance': 0,
        'undo_stack': [],
        'redo_stack': []
    }

def apply_action(state, action):
    """Apply an action to state, return new state or None if failed"""
    new_state = {
        'balance': state['balance'],
        'undo_stack': list(state['undo_stack']),
        'redo_stack': list(state['redo_stack'])
    }
    
    if action == 'add3':
        new_state['balance'] += 3
        # Push previous balance to undo stack, keep last 3
        new_state['undo_stack'].append(state['balance'])
        if len(new_state['undo_stack']) > 3:
            new_state['undo_stack'] = new_state['undo_stack'][-3:]
        # Clear redo stack
        new_state['redo_stack'] = []
        return new_state
    
    elif action == 'spend2':
        if state['balance'] >= 2:
            new_state['balance'] -= 2
            # Push previous balance to undo stack, keep last 3
            new_state['undo_stack'].append(state['balance'])
            if len(new_state['undo_stack']) > 3:
                new_state['undo_stack'] = new_state['undo_stack'][-3:]
            # Clear redo stack
            new_state['redo_stack'] = []
            return new_state
        else:
            # Failed edit - preserve both stacks
            return None
    
    elif action == 'undo':
        if state['undo_stack']:
            prev_balance = state['undo_stack'].pop()
            new_state['redo_stack'].append(state['balance'])
            new_state['balance'] = prev_balance
            return new_state
        else:
            return None
    
    elif action == 'redo':
        if state['redo_stack']:
            next_balance = state['redo_stack'].pop()
            new_state['undo_stack'].append(state['balance'])
            new_state['balance'] = next_balance
            return new_state
        else:
            return None
    
    return None

def get_status_text(state):
    """Generate status string"""
    return f"Bal {state['balance']} Undo {len(state['undo_stack'])} Redo {len(state['redo_stack'])}"

def save_state(state, seq, slot):
    """Save state to journal with sequence number and slot"""
    journal = load_journal()
    entry = {
        'seq': seq,
        'slot': slot,
        'data': state
    }
    journal.append(entry)
    save_journal(journal)
    return entry