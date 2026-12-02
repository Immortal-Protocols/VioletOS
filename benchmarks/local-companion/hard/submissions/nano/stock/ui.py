ACTIONS = ["hold", "release", "sell", "return"]
LABELS = ["Hold", "Release", "Sell", "Return"]

def render(st):
    s = violet.Screen()
    s.fill(violet.BACKGROUND)
    s.header("Inventory")
    s.text_center(0, 200, 720, "Free %d Held %d Sold %d" % (st["free"], st["held"], st["sold"]), size=32)
    for i in range(4):
        s.button(80, 400 + 240 * i, 560, 140, LABELS[i])
    s.show()

st = load_state()
render(st)
for e in violet.events():
    if e.down:
        for i in range(4):
            if e.inside(80, 400 + 240 * i, 560, 140):
                st = mutate(ACTIONS[i])
                render(st)
                break
    else:
        render(st)
