#!/bin/python3
"""Tip Calculator: enter a bill, tip rate and number of people; see tip, total and per-person."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, WHITE, rgb

# Layout rectangles
BILL_FIELD = (40, 280, 640, 100)
TIP_FIELD = (40, 396, 300, 100)
PEOPLE_FIELD = (380, 396, 300, 100)
CHIP_Y = 512
CHIP_H = 80
CHIP_W = 112
CHIP_GAP = 12
CHIP_X0 = 40
PAD_Y = 690
PAD_H = 130
PAD_GAP = 14
PAD_X0 = 40
PAD_W = 200
PAD_H_ROW = 130
KEY_H = 110
KEY_GAP = 12
KEY_W = 200
KEY_X0 = 40
KEY_Y0 = 780
DONE_RECT = (40, 1230, 640, 100)
RESET_RECT = (40, 1348, 640, 100)
RESULT_Y = 608

TIP_RATES = [10, 15, 18, 20, 25]
KEYS = [
    ["1", "2", "3"],
    ["4", "5", "6"],
    ["7", "8", "9"],
    [".", "0", "back"],
]

BG = BACKGROUND
PANEL_C = PANEL
INK_C = INK
MUTED_C = MUTED
ACCENT_C = ACCENT
GREEN_C = GREEN
RED_C = RED
WHITE_C = WHITE


RESULT_H = 150


def new_state():
    """Return the initial state: bill, tip rate, people, active field, typed strings."""
    return {
        "bill": "",
        "tip_rate": 18,
        "people": "1",
        "active": "bill",
        "tip_custom": "",
        "show_pad": True,
    }


def bill_value(state):
    """Return the bill as a float (0.0 when empty or invalid)."""
    try:
        return float(state["bill"]) if state["bill"] else 0.0
    except ValueError:
        return 0.0


def tip_rate_value(state):
    """Return the tip rate as a number (custom field if set, else the chip rate)."""
    if state["tip_custom"]:
        try:
            return float(state["tip_custom"])
        except ValueError:
            return 0.0
    return float(state["tip_rate"])


def people_value(state):
    """Return the number of people as an int, minimum 1."""
    try:
        n = int(state["people"]) if state["people"] else 1
    except ValueError:
        n = 1
    return max(1, n)


def tip_amount(state):
    """Return the tip amount in dollars."""
    return bill_value(state) * tip_rate_value(state) / 100.0


def total_amount(state):
    """Return bill plus tip."""
    return bill_value(state) + tip_amount(state)


def per_person_amount(state):
    """Return total divided by people."""
    return total_amount(state) / people_value(state)


def fmt(amount):
    """Format a dollar amount as $X.XX."""
    return "$%.2f" % amount


def active_string(state):
    """Return the typed string for the active field."""
    if state["active"] == "bill":
        return state["bill"]
    if state["active"] == "tip":
        return state["tip_custom"]
    return state["people"]


def set_active_string(state, s):
    """Set the typed string for the active field."""
    if state["active"] == "bill":
        state["bill"] = s
    elif state["active"] == "tip":
        state["tip_custom"] = s
    else:
        state["people"] = s


def chip_rect(i):
    """Return the (x, y, w, h) of the i-th tip chip."""
    return (CHIP_X0 + i * (CHIP_W + CHIP_GAP), CHIP_Y, CHIP_W, CHIP_H)


def key_rect(row, col):
    """Return the (x, y, w, h) of the key at row, col."""
    return (KEY_X0 + col * (KEY_W + KEY_GAP), KEY_Y0 + row * (KEY_H + KEY_GAP), KEY_W, KEY_H)


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(RESET_RECT, x, y):
        state.clear()
        state.update(new_state())
        return
    if hit(DONE_RECT, x, y):
        state["show_pad"] = not state["show_pad"]
        return
    if hit(BILL_FIELD, x, y):
        state["active"] = "bill"
        state["show_pad"] = True
        return
    if hit(TIP_FIELD, x, y):
        state["active"] = "tip"
        state["show_pad"] = True
        return
    if hit(PEOPLE_FIELD, x, y):
        state["active"] = "people"
        state["show_pad"] = True
        return
    for i in range(len(TIP_RATES)):
        if hit(chip_rect(i), x, y):
            state["tip_rate"] = TIP_RATES[i]
            state["tip_custom"] = ""
            state["active"] = "bill"
            state["show_pad"] = False
            return
    if state["show_pad"]:
        for row in range(4):
            for col in range(3):
                if hit(key_rect(row, col), x, y):
                    key = KEYS[row][col]
                    cur = active_string(state)
                    if key == "back":
                        cur = cur[:-1]
                    elif key == ".":
                        if "." not in cur:
                            cur = cur + "." if cur else "0."
                    else:
                        cur = cur + key
                    set_active_string(state, cur)
                    return
    state["show_pad"] = False


def draw(s, state):
    s.fill(BG)
    s.header("Tip Calculator")

    # Bill field
    s.rect(*BILL_FIELD, PANEL_C, radius=20)
    s.text(BILL_FIELD[0] + 24, BILL_FIELD[1] + 12, "BILL", size=24, color=MUTED_C)
    bill_str = state["bill"] if state["bill"] else "0.00"
    s.text(BILL_FIELD[0] + 24, BILL_FIELD[1] + 40, "$" + bill_str, size=48, color=INK_C, bold=True)
    if state["active"] == "bill" and state["show_pad"]:
        s.rect(BILL_FIELD[0], BILL_FIELD[1], BILL_FIELD[2], BILL_FIELD[3], ACCENT_C, radius=20)
        s.rect(BILL_FIELD[0] + 4, BILL_FIELD[1] + 4, BILL_FIELD[2] - 8, BILL_FIELD[3] - 8, PANEL_C, radius=16)
        s.text(BILL_FIELD[0] + 24, BILL_FIELD[1] + 12, "BILL", size=24, color=MUTED_C)
        s.text(BILL_FIELD[0] + 24, BILL_FIELD[1] + 40, "$" + bill_str, size=48, color=INK_C, bold=True)

    # Tip field
    s.rect(*TIP_FIELD, PANEL_C, radius=20)
    s.text(TIP_FIELD[0] + 20, TIP_FIELD[1] + 12, "TIP %", size=24, color=MUTED_C)
    tip_str = state["tip_custom"] if state["tip_custom"] else str(state["tip_rate"])
    s.text(TIP_FIELD[0] + 20, TIP_FIELD[1] + 40, tip_str + "%", size=48, color=INK_C, bold=True)
    if state["active"] == "tip" and state["show_pad"]:
        s.rect(TIP_FIELD[0], TIP_FIELD[1], TIP_FIELD[2], TIP_FIELD[3], ACCENT_C, radius=20)
        s.rect(TIP_FIELD[0] + 4, TIP_FIELD[1] + 4, TIP_FIELD[2] - 8, TIP_FIELD[3] - 8, PANEL_C, radius=16)
        s.text(TIP_FIELD[0] + 20, TIP_FIELD[1] + 12, "TIP %", size=24, color=MUTED_C)
        s.text(TIP_FIELD[0] + 20, TIP_FIELD[1] + 40, tip_str + "%", size=48, color=INK_C, bold=True)

    # People field
    s.rect(*PEOPLE_FIELD, PANEL_C, radius=20)
    s.text(PEOPLE_FIELD[0] + 20, PEOPLE_FIELD[1] + 12, "PEOPLE", size=24, color=MUTED_C)
    people_str = state["people"] if state["people"] else "1"
    s.text(PEOPLE_FIELD[0] + 20, PEOPLE_FIELD[1] + 40, people_str, size=48, color=INK_C, bold=True)
    if state["active"] == "people" and state["show_pad"]:
        s.rect(PEOPLE_FIELD[0], PEOPLE_FIELD[1], PEOPLE_FIELD[2], PEOPLE_FIELD[3], ACCENT_C, radius=20)
        s.rect(PEOPLE_FIELD[0] + 4, PEOPLE_FIELD[1] + 4, PEOPLE_FIELD[2] - 8, PEOPLE_FIELD[3] - 8, PANEL_C, radius=16)
        s.text(PEOPLE_FIELD[0] + 20, PEOPLE_FIELD[1] + 12, "PEOPLE", size=24, color=MUTED_C)
        s.text(PEOPLE_FIELD[0] + 20, PEOPLE_FIELD[1] + 40, people_str, size=48, color=INK_C, bold=True)

    # Tip chips
    for i in range(len(TIP_RATES)):
        x, y, w, h = chip_rect(i)
        selected = (not state["tip_custom"]) and state["tip_rate"] == TIP_RATES[i]
        s.rect(x, y, w, h, ACCENT_C if selected else PANEL_C, radius=18)
        s.text_center(x, y + 20, w, "%d%%" % TIP_RATES[i], size=32, color=WHITE_C if selected else INK_C, bold=True)

    # Results
    tip = tip_amount(state)
    total = total_amount(state)
    per = per_person_amount(state)
    s.rect(40, RESULT_Y, 640, RESULT_H, PANEL_C, radius=20)
    s.text_center(40, RESULT_Y + 14, 640, "TIP  %s" % fmt(tip), size=40, color=GREEN_C, bold=True)
    s.text_center(40, RESULT_Y + 62, 640, "TOTAL  %s" % fmt(total), size=32, color=INK_C)
    s.text_center(40, RESULT_Y + 100, 640, "EACH  %s" % fmt(per), size=32, color=INK_C)

    # Number pad
    if state["show_pad"]:
        for row in range(4):
            for col in range(3):
                x, y, w, h = key_rect(row, col)
                key = KEYS[row][col]
                label = "DEL" if key == "back" else key
                s.rect(x, y, w, h, PANEL_C, radius=18)
                s.text_center(x, y + 30, w, label, size=48, color=INK_C, bold=True)
        s.button(*DONE_RECT, "Done", bg=ACCENT_C, ink=WHITE_C, size=48)
    else:
        s.button(*DONE_RECT, "Edit", bg=ACCENT_C, ink=WHITE_C, size=48)

    s.button(*RESET_RECT, "Reset", bg=PANEL_C, ink=RED_C, size=40)
    s.show()


def main():
    state = violet.load("tipcalc", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("tipcalc", state)
            draw(s, state)


if __name__ == "__main__":
    main()
