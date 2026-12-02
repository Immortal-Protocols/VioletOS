state = load_state()

BUTTONS = ["Add3", "Spend2", "Undo", "Redo"]

def render():
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    s.header("Balance Tracker")
    s.text_center(0, 180, 720, status_text(state), size=36)
    for i, label in enumerate(BUTTONS):
        s.button(80, 400 + 240 * i, 560, 140, label)
    s.show()

def handle(i):
    if i == 0:
        do_add3(state)
    elif i == 1:
        do_spend2(state)
    elif i == 2:
        do_undo(state)
    elif i == 3:
        do_redo(state)

render()

for e in violet.events():
    if e.down:
        for i in range(4):
            x, y, w, h = 80, 400 + 240 * i, 560, 140
            if e.inside(x, y, w, h):
                before = (state["balance"], list(state["undo"]), list(state["redo"]))
                handle(i)
                after = (state["balance"], list(state["undo"]), list(state["redo"]))
                if before != after:
                    persist_state(state)
                render()
                break
    elif e.focus:
        render()
