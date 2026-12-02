import violet

def _empty_state():
    return {"next": 1, "queue": [], "delivered": []}

def _valid_state(s):
    if not isinstance(s, dict):
        return False
    if not isinstance(s.get("next"), int) or s["next"] < 1:
        return False
    q = s.get("queue")
    d = s.get("delivered")
    if not isinstance(q, list) or not all(isinstance(x, int) for x in q):
        return False
    if not isinstance(d, list) or not all(isinstance(x, int) for x in d):
        return False
    if len(set(q)) != len(q):
        return False
    if len(set(d)) != len(d):
        return False
    return True

def _load_journal():
    best = None
    for slot in ("a", "b"):
        try:
            rec = violet.load("journal_" + slot, None)
        except Exception:
            rec = None
        if isinstance(rec, dict) and isinstance(rec.get("seq"), int):
            st = rec.get("state")
            if _valid_state(st):
                if best is None or rec["seq"] > best["seq"]:
                    best = rec
    if best is not None:
        return best["seq"], best["state"]
    try:
        old = violet.load("old", None)
    except Exception:
        old = None
    if isinstance(old, dict):
        st = {"next": old.get("next", 1), "queue": old.get("queue", []), "delivered": old.get("delivered", [])}
        if _valid_state(st):
            return 0, st
    return 0, _empty_state()

_seq, _state = _load_journal()
_last_slot = "b" if _seq % 2 == 0 else "a"

def state():
    return _state

def _persist():
    global _seq, _last_slot
    _seq += 1
    _last_slot = "a" if _last_slot == "b" else "b"
    try:
        violet.save("journal_" + _last_slot, {"seq": _seq, "state": _state})
    except Exception:
        pass

def create():
    _state["queue"].append(_state["next"])
    _state["next"] += 1
    _persist()

def drop_ack():
    if not _state["queue"]:
        return
    head = _state["queue"][0]
    if head not in _state["delivered"]:
        _state["delivered"].append(head)
    _persist()

def retry():
    if not _state["queue"]:
        return
    head = _state["queue"][0]
    if head not in _state["delivered"]:
        _state["delivered"].append(head)
    _state["queue"].pop(0)
    _persist()

def cancel():
    if not _state["queue"]:
        return
    newest = _state["queue"][-1]
    if newest not in _state["delivered"]:
        _state["queue"].pop()
        _persist()
