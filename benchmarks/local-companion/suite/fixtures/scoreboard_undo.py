#!/bin/python3
# Judge fixture, built by the local model in a walkthrough run:
# every point also raises a shared count ("Undo available"), and Undo can put a number back; its points are written under its + and - buttons, which the judge reports as painted over.
"""Ping Pong Score: keep a score between two players with points, games and sets."""
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, WHITE, rgb
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, rgb

# Layout rectangles (x, y, w, h)
PLAYER_A_CARD = (40, 300, 320, 560)
PLAYER_B_CARD = (360, 300, 320, 560)
A_PLUS = (60, 470, 130, 110)
A_MINUS = (210, 470, 130, 110)
B_PLUS = (380, 470, 130, 110)
B_MINUS = (530, 470, 130, 110)
A_GAME = (60, 610, 280, 100)
B_GAME = (380, 610, 280, 100)
A_SET = (60, 730, 280, 100)
B_SET = (380, 730, 280, 100)
UNDO_BTN = (40, 880, 320, 110)
RESET_BTN = (360, 880, 320, 110)
HISTORY_Y = 1030


def new_state():
    """A fresh score: {"a": {"points": int, "games": int, "sets": int}, "b": {...}, "history": [score snapshots]}."""
    return {
        "a": {"points": 0, "games": 0, "sets": 0},
        "b": {"points": 0, "games": 0, "sets": 0},
        "history": [],
    }


def snapshot(state):
    """A JSON-safe copy of the current score (points, games, sets for both players)."""
    return {
        "a": {"points": state["a"]["points"], "games": state["a"]["games"], "sets": state["a"]["sets"]},
        "b": {"points": state["b"]["points"], "games": state["b"]["games"], "sets": state["b"]["sets"]},
    }


def push_history(state):
    """Save the current score onto the undo stack (capped at 50 entries)."""
    state["history"].append(snapshot(state))
    if len(state["history"]) > 50:
        state["history"].pop(0)


def add_point(state, who):
    """Add one point to player who ('a' or 'b'); records history first."""
    push_history(state)
    state[who]["points"] += 1


def remove_point(state, who):
    """Remove one point from player who ('a' or 'b'), never below zero; records history first."""
    if state[who]["points"] <= 0:
        return
    push_history(state)
    state[who]["points"] -= 1


def award_game(state, who):
    """Award a game to player who ('a' or 'b'); resets both players' points to 0; records history first."""
    push_history(state)
    state[who]["games"] += 1
    state["a"]["points"] = 0
    state["b"]["points"] = 0


def award_set(state, who):
    """Award a set to player who ('a' or 'b'); resets both players' games and points to 0; records history first."""
    push_history(state)
    state[who]["sets"] += 1
    state["a"]["games"] = 0
    state["b"]["games"] = 0
    state["a"]["points"] = 0
    state["b"]["points"] = 0


def undo(state):
    """Revert the last scoring action by popping the history stack; no-op when empty."""
    if not state["history"]:
        return
    prev = state["history"].pop()
    state["a"] = prev["a"]
    state["b"] = prev["b"]


def reset(state):
    """Clear the whole score back to zero; records history first so it can be undone."""
    push_history(state)
    state["a"] = {"points": 0, "games": 0, "sets": 0}
    state["b"] = {"points": 0, "games": 0, "sets": 0}


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(A_PLUS, x, y):
        add_point(state, "a")
    elif hit(A_MINUS, x, y):
        remove_point(state, "a")
    elif hit(B_PLUS, x, y):
        add_point(state, "b")
    elif hit(B_MINUS, x, y):
        remove_point(state, "b")
    elif hit(A_GAME, x, y):
        award_game(state, "a")
    elif hit(B_GAME, x, y):
        award_game(state, "b")
    elif hit(A_SET, x, y):
        award_set(state, "a")
    elif hit(B_SET, x, y):
        award_set(state, "b")
    elif hit(UNDO_BTN, x, y):
        undo(state)
    elif hit(RESET_BTN, x, y):
        reset(state)


def draw_player(s, state, who, card, plus, minus, game, set_btn, label):
    """Draw one player's card, point buttons and game/set buttons."""
    x, y, w, h = card
    s.rect(x, y, w, h, PANEL, radius=24)
    s.text_center(x, y + 24, w, label, size=40, bold=True, color=INK)
    s.text_center(x, y + 90, w, "Sets: %d" % state[who]["sets"], size=32, color=MUTED)
    s.text_center(x, y + 140, w, "Games: %d" % state[who]["games"], size=32, color=MUTED)
    s.text_center(x, y + 190, w, "%d" % state[who]["points"], size=120, bold=True, color=ACCENT)
    s.button(*plus, "+", bg=GREEN, ink=WHITE, size=64)
    s.button(*minus, "-", bg=RED, ink=WHITE, size=64)
    s.button(*game, "Game", bg=ACCENT, ink=WHITE, size=40)
    s.button(*set_btn, "Set", bg=rgb(120, 80, 200), ink=WHITE, size=40)


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Ping Pong Score")
    draw_player(s, state, "a", PLAYER_A_CARD, A_PLUS, A_MINUS, A_GAME, A_SET, "Player A")
    draw_player(s, state, "b", PLAYER_B_CARD, B_PLUS, B_MINUS, B_GAME, B_SET, "Player B")
    s.button(*UNDO_BTN, "Undo", bg=PANEL, ink=INK, size=48)
    s.button(*RESET_BTN, "Reset", bg=PANEL, ink=INK, size=48)
    s.text_center(0, HISTORY_Y, 720, "Undo available: %d" % len(state["history"]), size=32, color=MUTED)
    s.show()


def main():
    state = violet.load("pingpong", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("pingpong", state)
            draw(s, state)


if __name__ == "__main__":
    main()
