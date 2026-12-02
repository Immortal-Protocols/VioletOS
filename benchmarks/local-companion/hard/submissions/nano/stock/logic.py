import violet

def default_state():
    return {"free": 4, "held": 0, "sold": 0, "seq": 0}

def _valid(raw):
    if not isinstance(raw, dict):
        return None
    try:
        f = int(raw["free"]); h = int(raw["held"]); s = int(raw["sold"]); q = int(raw["seq"])
    except Exception:
        return None
    if f < 0 or h < 0 or s < 0 or q < 0:
        return None
    if f + h + s != 4:
        return None
    return {"free": f, "held": h, "sold": s, "seq": q}

def load_state():
    best = None
    for slot in ("a", "b"):
        try:
            raw = violet.load("journal_" + slot, None)
        except Exception:
            raw = None
        cand = _valid(raw)
        if cand is not None and (best is None or cand["seq"] > best["seq"]):
            best = cand
    if best is None:
        return default_state()
    return best

def persist(st):
    slot = "a" if st["seq"] % 2 == 0 else "b"
    violet.save("journal_" + slot, {"free": st["free"], "held": st["held"], "sold": st["sold"], "seq": st["seq"]})

def mutate(action):
    st = load_state()
    if action == "hold" and st["free"] > 0:
        st["free"] -= 1; st["held"] += 1
    elif action == "release" and st["held"] > 0:
        st["held"] -= 1; st["free"] += 1
    elif action == "sell" and st["held"] > 0:
        st["held"] -= 1; st["sold"] += 1
    elif action == "return" and st["sold"] > 0:
        st["sold"] -= 1; st["free"] += 1
    else:
        return st
    st["seq"] += 1
    persist(st)
    return st
