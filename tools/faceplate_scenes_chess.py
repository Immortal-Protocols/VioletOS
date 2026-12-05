"""Scenes of Chess for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The board is 336 wide from 12, its squares 42, its top at 176: a8 is the first square.
"""
import time


def square(name):
    """The middle of a square by its name, in logical pixels."""
    return 12 + (ord(name[0]) - ord("a")) * 42 + 21, 176 + (8 - int(name[1])) * 42 + 21


def chess(then=None):
    def make(Session):
        session = Session("chess")
        session.settle()
        if then:
            then(session)
        return session
    return make


def touched(session):
    session.tap(*square("e2"))          # a pawn: its square darkens, its two points open


def played(session):
    """Three moves, so that White has taken a pawn and Black is to move. The clocks count
    the time each side has used: the reference's picture shows 0:01 for White and 0:02 for
    Black, so the moves are made at those moments."""
    def move(a, b, think):
        session.tap(*square(a))
        time.sleep(think)
        session.tap(*square(b))
        return time.monotonic()
    first = move("e2", "e4", .2)        # White's clock does not run before the first move
    time.sleep(.2)
    reply = move("d7", "d5", .2)        # Black has used about half a second
    time.sleep(.3)
    taken = move("e4", "d5", 1.0)       # White has used about 1.4 s: 0:01
    # Black's clock runs again and shows 0:02 once Black has used two seconds in all
    time.sleep(max(0.0, 2.1 - (reply - first) - (time.monotonic() - taken)))


SCENES = {
    "chess": chess(),
    "chess-move": chess(touched),
    "chess-played": chess(played),
    # (round 25: face to face is gone, and with it chess-face; the phone's scenes are in
    # tools/faceplate_scenes_chess25.py)
}
