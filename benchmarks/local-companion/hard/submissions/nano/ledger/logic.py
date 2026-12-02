import violet

SLOT_A = "journal_a"
SLOT_B = "journal_b"

def _valid(v):
    return (isinstance(v, dict)
            and isinstance(v.get("seq"), int)
            and isinstance(v.get("balance"), int)
            and isinstance(v.get("undo"), list)
            and isinstance(v.get("redo"), list)
            and all(isinstance(x, int) for x in v["undo"])
            and all(isinstance(x, int) for x in v["redo"]))

def load_state():
    best = None
    for k in (SLOT_A, SLOT_B):
        try:
            v = violet.load(k, None)
        except Exception:
            v = None
        if _valid(v):
            if best is None or v["seq"] > best["seq"]:
                best = v
    if best is None:
        return {"seq": 0, "balance": 0, "undo": [], "redo": []}
    return {"seq": best["seq"], "balance": best["balance"],
            "undo": list(best["undo"]), "redo": list(best["redo"])}

def persist_state(state):
    seq = state["seq"] + 1
    snap = {"seq": seq, "balance": state["balance"],
            "undo": list(state["undo"]), "redo": list(state["redo"])}
    slot = SLOT_A if seq % 2 == 1 else SLOT_B
    violet.save(slot, snap)
    state["seq"] = seq
    return state

def do_add3(state):
    state["undo"].append(state["balance"])
    state["undo"] = state["undo"][-3:]
    state["redo"] = []
    state["balance"] += 3
    return state

def do_spend2(state):
    if state["balance"] < 2:
        return state
    state["undo"].append(state["balance"])
    state["undo"] = state["undo"][-3:]
    state["redo"] = []
    state["balance"] -= 2
    return state

def do_undo(state):
    if not state["undo"]:
        return state
    state["redo"].append(state["balance"])
    state["balance"] = state["undo"].pop()
    return state

def do_redo(state):
    if not state["redo"]:
        return state
    state["undo"].append(state["balance"])
    state["undo"] = state["undo"][-3:]
    state["balance"] = state["redo"].pop()
    return state

def status_text(state):
    return "Bal %d Undo %d Redo %d" % (state["balance"], len(state["undo"]), len(state["redo"]))
