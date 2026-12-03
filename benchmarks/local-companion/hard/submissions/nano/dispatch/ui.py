BUTTONS = ["Create", "DropAck", "Retry", "Cancel"]

def render():
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    st = state()
    head = st["queue"][0] if st["queue"] else 0
    status = "Next %d Head %d Q %d Done %d" % (st["next"], head, len(st["queue"]), len(set(st["delivered"])))
    s.header("Ticket Dispatcher")
    s.text_center(0, 180, 720, status, size=36)
    for i, label in enumerate(BUTTONS):
        s.button(80, 400 + 240 * i, 560, 140, label)
    s.show()

def handle_tap(e):
    for i in range(4):
        x, y, w, h = 80, 400 + 240 * i, 560, 140
        if e.down and e.inside(x, y, w, h):
            if i == 0:
                create()
            elif i == 1:
                drop_ack()
            elif i == 2:
                retry()
            else:
                cancel()
            render()
            return

render()
for e in violet.events():
    handle_tap(e)
