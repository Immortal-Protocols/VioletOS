#!/bin/python3
"""Wrong on purpose: tic tac toe where a mark older than five moves vanishes."""
import violet
from violet import ACCENT, BACKGROUND, GREEN, INK, MUTED, PANEL

LINES = [(0, 1, 2), (3, 4, 5), (6, 7, 8), (0, 3, 6), (1, 4, 7), (2, 5, 8), (0, 4, 8), (2, 4, 6)]
CELL, LEFT, TOP = 200, 45, 420
board = [""] * 9
turn = "X"
order = []


def winner():
    for a, b, c in LINES:
        if board[a] and board[a] == board[b] == board[c]:
            return board[a]
    return "draw" if all(board) else ""


def draw(s):
    s.fill(BACKGROUND)
    s.header("Tic Tac Toe")
    won = winner()
    status = "It's a draw" if won == "draw" else f"{won} wins!" if won else f"{turn} to move"
    s.text(40, 300, status, 48, GREEN if won else INK, True)
    for i in range(9):
        x, y = LEFT + (i % 3) * (CELL + 15), TOP + (i // 3) * (CELL + 15)
        s.rect(x, y, CELL, CELL, PANEL, radius=18)
        if board[i]:
            s.text_center(x, y + 40, CELL, board[i], 120, ACCENT if board[i] == "X" else MUTED, True, PANEL)
    s.button(60, 1150, 600, 140, "New game")
    s.show()


s = violet.Screen()
draw(s)
for e in violet.events():
    if e.focus:
        draw(s)
    elif e.down:
        if e.inside(60, 1150, 600, 140):
            board, turn = [""] * 9, "X"
        elif not winner():
            for i in range(9):
                x, y = LEFT + (i % 3) * (CELL + 15), TOP + (i // 3) * (CELL + 15)
                if e.inside(x, y, CELL, CELL) and not board[i]:
                    board[i] = turn
                    order.append(i)
                    if len(order) > 5 and not winner():
                        board[order.pop(0)] = ""
                    turn = "O" if turn == "X" else "X"
        draw(s)
