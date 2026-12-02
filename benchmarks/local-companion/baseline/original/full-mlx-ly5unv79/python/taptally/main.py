import violet

s = violet.Screen()
s.header(title="Tap Tally")

score = violet.load("score", 0)

s.text(180, 100, f"Score: {score}")

s.button(180, 300, 100, 50, "+2")
s.button(180, 500, 100, 50, "Undo")

s.show()

for e in violet.events():
    if e.down:
        if e.inside(180, 300, 100, 50):
            score += 2
        elif e.inside(180, 500, 100, 50):
            if score > 0:
                score -= 1
        elif e.inside(540, 1000, 100, 50):
            if score > 0:
                score -= 1
        violet.save("score", score)
        s.text(180, 100, f"Score: {score}")
        s.show()