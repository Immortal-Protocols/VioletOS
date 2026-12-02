import violet

score = 0
violet.load("score", 0)

s = violet.Screen()
s.header("Tap Tally")
s.button(180, 300, 60, 60, "Add")
s.text(180, 450, f"Score: {score}")
s.button(180, 500, 60, 60, "Undo")
s.show()

for e in violet.events():
    if e.down and e.inside(180, 300, 60, 60):
        score += 1
        s.text(180, 450, f"Score: {score}")
        violet.save("score", score)
    elif e.down and e.inside(180, 500, 60, 60):
        score = max(0, score - 1)
        s.text(180, 450, f"Score: {score}")
        violet.save("score", score)

violet.save("score", score)