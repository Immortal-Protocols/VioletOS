"""(9 Dec) Chess on the owner's phone (round 41: the figures drawn by hand, against a friend or Violet, in
Studio), as the design's owner-chess* scenes show it (tools/export-handoff.mjs, faceplate).

Studio's board is 344 wide from 8, its squares 43, its top at 168.5: a8 is the first square. The design's
steps are taps 300 ms apart; Violet's chances are held still in both (Math.random at 0 there, CHESS_SEED=0
here), so Violet answers e4 with the same move.

The clocks: the design's count whole seconds from the moment the game began (a timer of one second that adds
a second to the side to move); the handset's count the time each side has really used. The scenes take as
long as the design's pictures show (owner-chess-played: Black 0:02, White 0:01; owner-chess-mate: 0:02 and
0:00; owner-chess-promote: 0:03 and 0:04). Where the design's picture shows a second that was not used
(Violet thinking shows 0:01 after 0.4 s) the handset's clock says 0:00.
"""
import time

from faceplate_scenes_owner import OWNER

SETTINGS = {f"fp.{k}": v for k, v in OWNER.items()}


def square(name):
    """The middle of a square of Studio's board by its name, in logical pixels."""
    return 8 + (ord(name[0]) - ord("a")) * 43 + 21.5, 168.5 + (8 - int(name[1])) * 43 + 21.5


def chess(then=None, violet=False, pause=None):
    def make(Session):
        settings = dict(SETTINGS, **({"chess.phone": "on"} if violet else {}))
        env = {"CHESS_SEED": "0", **({"CHESS_PAUSE": str(pause)} if pause else {})}
        session = Session("chess", settings=settings, env=env)
        session.settle()
        if then:
            then(session)
        return session
    return make


def moves(*plan):
    """Moves of (from, to, the time taken to choose the square, the time after it), as a player makes them."""
    def then(session):
        for a, b, think, after in plan:
            session.tap(*square(a))
            time.sleep(think)
            session.tap(*square(b))
            time.sleep(after)
    return then


def touched(session):
    session.tap(*square("e2"))          # a pawn: its square darkens, its two points open
    time.sleep(.4)


SCENES = {
    "owner-chess": chess(),
    "owner-chess-move": chess(touched),
    # e4 d5 exd5: White has used 1.3 s (0:01), Black 2.1 s (0:02) when it is pictured
    "owner-chess-played": chess(moves(("e2", "e4", .2, .2), ("d7", "d5", .2, .3), ("e4", "d5", 1.0, 1.7))),
    # the fool's mate: Black has used 2.3 s (0:02), White 0.4 s; the clocks stop at mate
    "owner-chess-mate": chess(moves(("f2", "f3", .2, .1), ("e7", "e5", 1.2, .1), ("g2", "g4", .2, .1), ("d8", "h4", 1.0, 1.0))),
    # a pawn to b7, then b7 to a8: the sheet of what it becomes. Black has used 3.2 s, White 4.2 s
    "owner-chess-promote": chess(moves(("e2", "e4", .2, .1), ("d7", "d5", .7, .1), ("e4", "d5", .5, .1), ("c7", "c6", .7, .1),
                                       ("d5", "c6", .5, .1), ("g8", "f6", .7, .1), ("c6", "b7", .5, .1), ("e7", "e6", .7, .1),
                                       ("b7", "a8", .3, 2.2))),
    # you have moved, Violet thinks: held in its pause (CHESS_PAUSE) so a busy Mac does not picture its answer
    "owner-chess-violet": chess(moves(("e2", "e4", .3, .1)), violet=True, pause=6),
    # it has answered (Nc6, the first of its best with its chances held still); your clock shows 0:02
    "owner-chess-violet-answered": chess(moves(("e2", "e4", .3, 2.9)), violet=True),
}
