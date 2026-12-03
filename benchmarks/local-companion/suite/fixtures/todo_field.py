#!/bin/python3
"""To Do List: add tasks, check them off, delete them, and page through them."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, rgb

ROWS = 6
COLS = 3
KEY_W = 200
KEY_H = 110
GAP = 12
X0 = (720 - COLS * KEY_W - (COLS - 1) * GAP) // 2
Y0 = 900
KEY_ROWS = [
    ["1", "2", "3"],
    ["4", "5", "6"],
    ["7", "8", "9"],
    ["DEL", "0", "OK"],
]
LETTERS = [
    ["a", "b", "c", "d", "e", "f", "g"],
    ["h", "i", "j", "k", "l", "m", "n"],
    ["o", "p", "q", "r", "s", "t", "u"],
    ["v", "w", "x", "y", "z", " ", "DEL"],
]
LETTER_W = 96
LETTER_H = 96
LETTER_GAP = 8
LETTER_X0 = (720 - 7 * LETTER_W - 6 * LETTER_GAP) // 2
LETTER_Y0 = 560
LIST_X = 40
LIST_Y = 500
LIST_W = 640
ROW_H = 88
ROW_GAP = 8
PAGE_SIZE = 6
INPUT_Y = 300
INPUT_H = 80
ADD_BTN = (40, 400, 640, 80)
CLEAR_BTN = (40, 1470, 640, 110)
PREV_BTN = (40, 1330, 300, 90)
NEXT_BTN = (380, 1330, 300, 90)
PAGE_LABEL = (40, 1430, 640, 30)
LIST_BOTTOM = 1320


def new_state():
    """A fresh state: empty task list, empty input, page 0, keyboard hidden."""
    return {"tasks": [], "input": "", "page": 0, "kb": False}


def add_task(state):
    """Add the current input as a pending task; clears the input and hides the keyboard."""
    text = state["input"].strip()
    if text:
        state["tasks"].append({"text": text, "done": False})
    state["input"] = ""
    state["kb"] = False
    state["page"] = 0


def toggle_task(state, index):
    """Flip the done flag of the task at index."""
    if 0 <= index < len(state["tasks"]):
        state["tasks"][index]["done"] = not state["tasks"][index]["done"]


def delete_task(state, index):
    """Remove the task at index; keeps the page valid."""
    if 0 <= index < len(state["tasks"]):
        del state["tasks"][index]
    clamp_page(state)


def clear_done(state):
    """Remove every completed task; keeps the page valid."""
    state["tasks"] = [t for t in state["tasks"] if not t["done"]]
    clamp_page(state)


def clamp_page(state):
    """Keep state["page"] within the valid range for the current task count."""
    total = len(state["tasks"])
    pages = max(1, (total + PAGE_SIZE - 1) // PAGE_SIZE)
    if state["page"] >= pages:
        state["page"] = pages - 1
    if state["page"] < 0:
        state["page"] = 0


def page_count(state):
    """Number of pages needed for the current task list."""
    return max(1, (len(state["tasks"]) + PAGE_SIZE - 1) // PAGE_SIZE)


def visible_tasks(state):
    """The slice of tasks shown on the current page."""
    start = state["page"] * PAGE_SIZE
    return state["tasks"][start:start + PAGE_SIZE]


def key_rect(row, col):
    """The (x, y, w, h) of the keyboard key at row, col."""
    return (X0 + col * (KEY_W + GAP), Y0 + row * (KEY_H + GAP), KEY_W, KEY_H)


def letter_rect(row, col):
    """The (x, y, w, h) of the letter key at row, col."""
    return (LETTER_X0 + col * (LETTER_W + LETTER_GAP), LETTER_Y0 + row * (LETTER_H + LETTER_GAP), LETTER_W, LETTER_H)


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def row_rect(i):
    """The (x, y, w, h) of the i-th visible task row."""
    return (LIST_X, LIST_Y + i * (ROW_H + ROW_GAP), LIST_W, ROW_H)


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if state["kb"]:
        for r, row in enumerate(LETTERS):
            for c, key in enumerate(row):
                if hit(letter_rect(r, c), x, y):
                    if key == "DEL":
                        state["input"] = state["input"][:-1]
                    elif key == " ":
                        state["input"] += " "
                    else:
                        state["input"] += key
                    return
        if hit(ADD_BTN, x, y):
            add_task(state)
            return
        if hit((40, INPUT_Y, 640, INPUT_H), x, y):
            return
        state["kb"] = False
        return
    if hit((40, INPUT_Y, 640, INPUT_H), x, y):
        state["kb"] = True
        return
    if hit(ADD_BTN, x, y):
        add_task(state)
        return
    if hit(CLEAR_BTN, x, y):
        clear_done(state)
        return
    if hit(PREV_BTN, x, y):
        if state["page"] > 0:
            state["page"] -= 1
        return
    if hit(NEXT_BTN, x, y):
        if state["page"] < page_count(state) - 1:
            state["page"] += 1
        return
    for i in range(PAGE_SIZE):
        rect = row_rect(i)
        if hit(rect, x, y):
            idx = state["page"] * PAGE_SIZE + i
            if idx >= len(state["tasks"]):
                return
            circle = (rect[0] + 12, rect[1] + 14, 60, 60)
            xbtn = (rect[0] + rect[2] - 70, rect[1] + 14, 58, 60)
            if hit(circle, x, y):
                toggle_task(state, idx)
            elif hit(xbtn, x, y):
                delete_task(state, idx)
            else:
                toggle_task(state, idx)
            return


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("To Do List")
    total = len(state["tasks"])
    done = sum(1 for t in state["tasks"] if t["done"])
    s.text_center(0, 268, 720, "%d tasks  |  %d done" % (total, done), size=32, color=MUTED)
    input_rect = (40, INPUT_Y, 640, INPUT_H)
    s.rect(*input_rect, PANEL, radius=18)
    shown = state["input"] if state["input"] else "Tap to type a task..."
    s.text(60, INPUT_Y + 20, shown, size=32, color=INK if state["input"] else MUTED)
    s.button(*ADD_BTN, "Add task", bg=ACCENT, ink=WHITE_SAFE(), size=40)
    if state["kb"]:
        for r, row in enumerate(LETTERS):
            for c, key in enumerate(row):
                rect = letter_rect(r, c)
                label = "DEL" if key == "DEL" else ("space" if key == " " else key)
                s.button(*rect, label, bg=PANEL, ink=INK, size=32)
        s.text_center(0, 1000, 720, "Tap a letter to type", size=24, color=MUTED)
        s.show()
        return
    tasks = visible_tasks(state)
    if not tasks:
        s.text_center(0, 560, 720, "No tasks yet.", size=48, color=MUTED)
        s.text_center(0, 640, 720, "Add one above!", size=32, color=MUTED)
    for i, task in enumerate(tasks):
        rect = row_rect(i)
        s.rect(*rect, PANEL, radius=16)
        circle = (rect[0] + 12, rect[1] + 14, 60, 60)
        s.circle(circle[0] + 30, circle[1] + 30, 26, GREEN if task["done"] else rgb(120, 120, 120))
        if task["done"]:
            s.text_center(circle[0], circle[1] + 8, 60, "OK", size=24, color=WHITE_SAFE())
        text_color = MUTED if task["done"] else INK
        s.text(rect[0] + 90, rect[1] + 22, task["text"], size=32, color=text_color)
        if task["done"]:
            s.line(rect[0] + 90, rect[1] + 46, rect[0] + 90 + min(520, violet.text_width(task["text"], 32)), rect[1] + 46, MUTED, width=3)
        xbtn = (rect[0] + rect[2] - 70, rect[1] + 14, 58, 60)
        s.button(*xbtn, "X", bg=RED, ink=WHITE_SAFE(), size=32)
    s.button(*PREV_BTN, "Prev", size=32)
    s.button(*NEXT_BTN, "Next", size=32)
    s.text_center(0, PAGE_LABEL[1], 720, "Page %d of %d" % (state["page"] + 1, page_count(state)), size=24, color=MUTED)
    s.button(*CLEAR_BTN, "Clear done", bg=PANEL, ink=RED, size=32)
    s.show()


def WHITE_SAFE():
    return rgb(255, 255, 255)


def main():
    state = violet.load("todo", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("todo", state)
            draw(s, state)


if __name__ == "__main__":
    main()
