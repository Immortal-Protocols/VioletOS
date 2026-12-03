#!/bin/python3
# Judge fixture, the to-do list the local model built (todo_keyboard.py) with one fault:
# a key does not type its letter; the task becomes "task " and the last key.
"""To Do List: add tasks, check them off, delete them, and clear completed ones."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, WHITE, rgb

KEY_ROWS = [
    ["1", "2", "3", "4", "5", "6", "7", "8", "9", "0"],
    ["q", "w", "e", "r", "t", "y", "u", "i", "o", "p"],
    ["a", "s", "d", "f", "g", "h", "j", "k", "l"],
    ["z", "x", "c", "v", "b", "n", "m", "space", "back"],
    ["done"],
]

KEY_W = 60
KEY_H = 84
KEY_GAP = 6
KEY_X0 = 20
KEY_Y0 = 1010

LIST_X = 24
LIST_Y = 300
LIST_W = 672
ROW_H = 96
ROW_GAP = 12
MAX_VISIBLE = 6

ADD_BTN = (24, 262, 672, 64)
CLEAR_BTN = (24, 940, 672, 56)

NEW_KEY = "todo_list"


def new_state():
    """A fresh state: {"tasks": [{"text": str, "done": bool}], "draft": str, "editing": bool}."""
    return {"tasks": [], "draft": "", "editing": False}


def add_task(state):
    """Add the draft as a new not-done task if it has non-whitespace text; clears the draft and closes the keyboard."""
    text = state["draft"].strip()
    if text:
        state["tasks"].append({"text": text, "done": False})
    state["draft"] = ""
    state["editing"] = False


def toggle_task(state, index):
    """Flip the done flag of the task at index."""
    if 0 <= index < len(state["tasks"]):
        state["tasks"][index]["done"] = not state["tasks"][index]["done"]


def delete_task(state, index):
    """Remove the task at index."""
    if 0 <= index < len(state["tasks"]):
        del state["tasks"][index]


def clear_done(state):
    """Remove every completed task, keeping not-done ones."""
    state["tasks"] = [t for t in state["tasks"] if not t["done"]]


def key_rect(row, col, count):
    """The (x, y, w, h) of the col-th key in row of count keys."""
    total_w = count * KEY_W + (count - 1) * KEY_GAP
    x = (720 - total_w) // 2 + col * (KEY_W + KEY_GAP)
    y = KEY_Y0 + row * (KEY_H + KEY_GAP)
    return (x, y, KEY_W, KEY_H)


def key_rects():
    """List of (key, rect) for every keyboard key."""
    rects = []
    for r, row in enumerate(KEY_ROWS):
        for c, key in enumerate(row):
            rects.append((key, key_rect(r, c, len(row))))
    return rects


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def task_rect(index):
    """The (x, y, w, h) of the task row at index (only visible rows)."""
    return (LIST_X, LIST_Y + index * (ROW_H + ROW_GAP), LIST_W, ROW_H)


def visible_tasks(state):
    """The first MAX_VISIBLE tasks with their original indices."""
    return list(enumerate(state["tasks"][:MAX_VISIBLE]))


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(ADD_BTN, x, y):
        state["editing"] = not state["editing"]
        if not state["editing"]:
            state["draft"] = ""
        return
    if state["editing"]:
        for key, rect in key_rects():
            if hit(rect, x, y):
                if key == "back":
                    state["draft"] = state["draft"][:-1]
                elif key == "space":
                    state["draft"] += " "
                elif key == "done":
                    add_task(state)
                else:
                    state["draft"] = "task " + key
                return
        if not hit(CLEAR_BTN, x, y):
            state["editing"] = False
            state["draft"] = ""
        return
    if hit(CLEAR_BTN, x, y):
        clear_done(state)
        return
    for index, task in visible_tasks(state):
        rect = task_rect(index)
        if hit(rect, x, y):
            circle = (rect[0] + 14, rect[1] + 18, 60, 60)
            xbtn = (rect[0] + rect[2] - 74, rect[1] + 18, 60, 60)
            if hit(circle, x, y):
                toggle_task(state, index)
            elif hit(xbtn, x, y):
                delete_task(state, index)
            return


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("To Do List")
    s.button(*ADD_BTN, "+ Add task" if not state["editing"] else "Close", bg=ACCENT, ink=WHITE, size=32)
    if state["editing"]:
        s.rect(LIST_X, 330, LIST_W, 70, PANEL, radius=16)
        s.text(LIST_X + 20, 348, state["draft"] if state["draft"] else "Type a task...", size=32, color=INK if state["draft"] else MUTED)
    else:
        s.text_center(0, 330, 720, "%d task%s" % (len(state["tasks"]), "" if len(state["tasks"]) == 1 else "s"), size=32, color=MUTED)
    if not state["tasks"]:
        s.text_center(0, 480, 720, "No tasks yet.", size=40, color=MUTED)
    else:
        for index, task in visible_tasks(state):
            rect = task_rect(index)
            s.rect(*rect, PANEL, radius=16)
            circle = (rect[0] + 14, rect[1] + 18, 60, 60)
            s.circle(circle[0] + 30, circle[1] + 30, 28, GREEN if task["done"] else WHITE)
            if task["done"]:
                s.text_center(circle[0], circle[1] + 8, 60, "✓", size=32, color=WHITE, bold=True)
            else:
                s.rect(circle[0] + 2, circle[1] + 2, 56, 56, WHITE, radius=28)
                s.circle(circle[0] + 30, circle[1] + 30, 22, BACKGROUND)
            text_color = MUTED if task["done"] else INK
            s.text(rect[0] + 92, rect[1] + 26, task["text"], size=32, color=text_color, bold=not task["done"])
            if task["done"]:
                s.line(rect[0] + 92, rect[1] + 48, rect[0] + 92 + min(violet.text_width(task["text"], 32, True), rect[2] - 180), rect[1] + 48, MUTED, width=3)
            xbtn = (rect[0] + rect[2] - 74, rect[1] + 18, 60, 60)
            s.circle(xbtn[0] + 30, xbtn[1] + 30, 26, rgb(60, 60, 70))
            s.text_center(xbtn[0], xbtn[1] + 12, 60, "X", size=32, color=WHITE, bold=True)
        if len(state["tasks"]) > MAX_VISIBLE:
            s.text_center(0, LIST_Y + MAX_VISIBLE * (ROW_H + ROW_GAP) + 6, 720, "+ %d more" % (len(state["tasks"]) - MAX_VISIBLE), size=28, color=MUTED)
    if not state["editing"]:
        s.button(*CLEAR_BTN, "Clear done", bg=PANEL, ink=RED, size=32)
    else:
        for key, rect in key_rects():
            label = "space" if key == "space" else ("back" if key == "back" else ("done" if key == "done" else key))
            if key == "space":
                label = "space"
            elif key == "back":
                label = "back"
            elif key == "done":
                label = "done"
            bg = ACCENT if key == "done" else PANEL
            ink = WHITE if key == "done" else INK
            s.button(*rect, label, bg=bg, ink=ink, size=28)
    s.show()


def main():
    state = violet.load(NEW_KEY, None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save(NEW_KEY, state)
            draw(s, state)


if __name__ == "__main__":
    main()
