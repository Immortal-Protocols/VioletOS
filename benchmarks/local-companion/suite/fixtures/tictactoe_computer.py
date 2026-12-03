#!/bin/python3
# Judge fixture, built by the local model in a walkthrough run:
# the player against the phone, which answers every tap with an O (a game can end at the third tap).
"""Tic Tac Toe: tap an empty cell to place X; the computer replies with O."""
import random
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, rgb

CELL = 180
GAP = 12
X0 = 78
Y0 = 380
NEW = (160, 1000, 400, 140)


def new_state():
    """Fresh state: {"board": 9 strings, "turn": "X", "winner": None, "moves": 0}."""
    return {"board": [""] * 9, "turn": "X", "winner": None, "moves": 0}


def winner_of(board):
    """Return "X", "O", or None for the given 9-string board."""
    lines = [
        (0, 1, 2), (3, 4, 5), (6, 7, 8),
        (0, 3, 6), (1, 4, 7), (2, 5, 8),
        (0, 4, 8), (2, 4, 6),
    ]
    for a, b, c in lines:
        if board[a] and board[a] == board[b] == board[c]:
            return board[a]
    return None


def is_full(board):
    """True when no cell is empty."""
    return all(cell != "" for cell in board)


def apply_move(state, index):
    """Place X at index if legal; returns True if it moved."""
    if state["winner"] is not None:
        return False
    if state["turn"] != "X":
        return False
    if state["board"][index] != "":
        return False
    state["board"][index] = "X"
    state["moves"] += 1
    state["turn"] = "O"
    w = winner_of(state["board"])
    if w:
        state["winner"] = w
    elif is_full(state["board"]):
        state["winner"] = "draw"
    return True


def computer_move(state):
    """Place O if it is the computer's turn; returns True if it moved."""
    if state["winner"] is not None:
        return False
    if state["turn"] != "O":
        return False
    board = state["board"]
    empty = [i for i, c in enumerate(board) if c == ""]
    if not empty:
        return False

    def completes(mark, idx):
        test = board[:]
        test[idx] = mark
        return winner_of(test) == mark

    def blocks(idx):
        test = board[:]
        test[idx] = "X"
        return winner_of(test) == "X"

    choice = None
    for i in empty:
        if completes("O", i):
            choice = i
            break
    if choice is None:
        for i in empty:
            if blocks(i):
                choice = i
                break
    if choice is None:
        if board[4] == "":
            choice = 4
        else:
            corners = [i for i in (0, 2, 6, 8) if board[i] == ""]
            edges = [i for i in (1, 3, 5, 7) if board[i] == ""]
            pool = corners if corners else edges
            choice = random.choice(pool)
    board[choice] = "O"
    state["moves"] += 1
    state["turn"] = "X"
    w = winner_of(board)
    if w:
        state["winner"] = w
    elif is_full(board):
        state["winner"] = "draw"
    return True


def new_game(state):
    """Reset state in place to a fresh game."""
    state.clear()
    state.update(new_state())


def cell_rect(index):
    """The (x, y, w, h) of cell index."""
    return (X0 + (index % 3) * (CELL + GAP), Y0 + (index // 3) * (CELL + GAP), CELL, CELL)


def hit(rect, x, y):
    """True when point x, y is inside rect."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(NEW, x, y):
        new_game(state)
        return
    for index in range(9):
        if hit(cell_rect(index), x, y):
            if apply_move(state, index):
                computer_move(state)
            return


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Tic Tac Toe")
    if state["winner"] == "X":
        status = "You win!"
        color = GREEN
    elif state["winner"] == "O":
        status = "Computer wins!"
        color = RED
    elif state["winner"] == "draw":
        status = "Draw!"
        color = MUTED
    else:
        status = "Your turn" if state["turn"] == "X" else "Computer thinking..."
        color = INK
    s.text_center(0, 280, 720, status, size=48, bold=True, color=color)
    for index in range(9):
        x, y, w, h = cell_rect(index)
        s.rect(x, y, w, h, PANEL, radius=20)
        mark = state["board"][index]
        if mark:
            color = ACCENT if mark == "X" else rgb(220, 90, 90)
            s.text_center(x, y + 30, w, mark, size=88, bold=True, color=color)
    s.button(*NEW, "New Game", size=48)
    s.text_center(0, 1180, 720, "Tap an empty cell to place X", size=32, color=MUTED)
    s.show()


def main():
    state = violet.load("tictactoe", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("tictactoe", state)
            draw(s, state)


if __name__ == "__main__":
    main()
