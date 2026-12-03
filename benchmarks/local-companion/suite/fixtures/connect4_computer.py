#!/bin/python3
# Judge fixture, built by the local model in a walkthrough run:
# the player against the phone; its computer_move was mended by hand (it wiped the bottom row).
"""Connect Four: drop yellow discs against the computer's red discs."""
import violet
from violet import BACKGROUND, PANEL, INK, MUTED, ACCENT, GREEN, RED, BLACK, WHITE, rgb

COLS = 7
ROWS = 6
CELL = 92
GAP = 6
X0 = 20
Y0 = 380
NEW = (160, 1020, 400, 160)
STATUS_Y = 280
HINT_Y = 1220

YELLOW = rgb(255, 210, 60)
RED_DISC = rgb(220, 60, 60)


def new_state():
    """Return a fresh game: empty board, player to move."""
    return {
        "board": [[None] * COLS for _ in range(ROWS)],
        "turn": "P",
        "winner": None,
        "message": "Your turn",
        "moves": 0,
    }


def column_full(state, col):
    """True when the given column has no empty cell."""
    return all(state["board"][r][col] is not None for r in range(ROWS))


def drop_disc(state, col):
    """Drop the current turn's disc into col; returns True if a disc was placed."""
    if state["winner"] is not None:
        return False
    if column_full(state, col):
        return False
    for r in range(ROWS - 1, -1, -1):
        if state["board"][r][col] is None:
            state["board"][r][col] = state["turn"]
            state["moves"] += 1
            state["turn"] = "C" if state["turn"] == "P" else "P"
            return True
    return False


def find_winner(state):
    """Return 'P', 'C', or None: the colour with four in a row, else None."""
    board = state["board"]
    dirs = ((0, 1), (1, 0), (1, 1), (1, -1))
    for r in range(ROWS):
        for c in range(COLS):
            cell = board[r][c]
            if cell is None:
                continue
            for dr, dc in dirs:
                ok = True
                for k in range(1, 4):
                    nr, nc = r + dr * k, c + dc * k
                    if nr < 0 or nr >= ROWS or nc < 0 or nc >= COLS or board[nr][nc] != cell:
                        ok = False
                        break
                if ok:
                    return cell
    return None


def check_end(state):
    """Set winner and message from the board; returns the winner ('P', 'C', 'draw', or None)."""
    w = find_winner(state)
    if w is not None:
        state["winner"] = w
        state["message"] = "You win!" if w == "P" else "Computer wins!"
        return w
    if all(state["board"][r][c] is not None for r in range(ROWS) for c in range(COLS)):
        state["winner"] = "draw"
        state["message"] = "Draw!"
        return "draw"
    state["message"] = "Your turn" if state["turn"] == "P" else "Computer thinking..."
    return None


def _wins(state, col, who):
    for r in range(ROWS - 1, -1, -1):
        if state["board"][r][col] is None:
            state["board"][r][col] = who
            w = find_winner(state)
            state["board"][r][col] = None
            return w == who
    return False


def computer_move(state):
    """Pick a column for the computer and drop its disc; returns the column or None."""
    if state["winner"] is not None:
        return None
    order = [3, 2, 4, 1, 5, 0, 6]
    for who in ("C", "P"):
        for col in order:
            if not column_full(state, col) and _wins(state, col, who):
                state["turn"] = "C"
                drop_disc(state, col)
                return col
    for col in order:
        if not column_full(state, col):
            state["turn"] = "C"
            drop_disc(state, col)
            return col
    return None


def cell_rect(row, col):
    """The (x, y, w, h) of the cell at row, col."""
    return (X0 + col * (CELL + GAP), Y0 + row * (CELL + GAP), CELL, CELL)


def column_rect(col):
    """The (x, y, w, h) of the whole column hit area."""
    return (X0 + col * (CELL + GAP), Y0, CELL, ROWS * CELL + (ROWS - 1) * GAP)


def hit(rect, x, y):
    """True when the point x, y is inside rect (x, y, w, h)."""
    return rect[0] <= x < rect[0] + rect[2] and rect[1] <= y < rect[1] + rect[3]


def on_tap(state, x, y):
    """Apply a tap at x, y to state."""
    if hit(NEW, x, y):
        state.clear()
        state.update(new_state())
        return
    if state["winner"] is not None:
        return
    for col in range(COLS):
        if hit(column_rect(col), x, y):
            state["turn"] = "P"
            if drop_disc(state, col):
                check_end(state)
                if state["winner"] is None:
                    computer_move(state)
                    check_end(state)
            return


def draw(s, state):
    s.fill(BACKGROUND)
    s.header("Connect Four")
    s.text_center(0, STATUS_Y, 720, state["message"], size=48, bold=True)
    for r in range(ROWS):
        for c in range(COLS):
            x, y, w, h = cell_rect(r, c)
            s.rect(x, y, w, h, PANEL, radius=18)
            cell = state["board"][r][c]
            if cell is not None:
                color = YELLOW if cell == "P" else RED_DISC
                s.circle(x + w // 2, y + h // 2, 34, color)
    s.button(*NEW, "New Game", size=48)
    hint = "Tap a column to drop your disc" if state["winner"] is None else "Tap New Game to play again"
    s.text_center(0, HINT_Y, 720, hint, size=32, color=MUTED)
    s.show()


def main():
    state = violet.load("connect4", None) or new_state()
    s = violet.Screen()
    draw(s, state)
    for e in violet.events():
        if e.focus:
            draw(s, state)
        elif e.down:
            on_tap(state, e.x, e.y)
            violet.save("connect4", state)
            draw(s, state)


if __name__ == "__main__":
    main()
