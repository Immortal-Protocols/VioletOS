"""Scenes of Chess against the phone (round 25) for tools/faceplate_host.py.

The reference (tools/export-handoff.mjs at a4d9ef6) starts Chess with the phone as the other
side, touches e2 and, 300 ms later, e4; it is pictured 420 ms after that while the phone
thinks, and 2.6 s after it once the phone has answered. Here the choice is the shared setting
`chess.phone`. The phone's answer is its own choice among moves it thinks as good: CHESS_SEED
(read only by the Mac build) fixes its chances so the scene can be made again.

The reference's clocks count whole seconds from the moment the game began (a timer of one
second that adds to the side to move); the handset's count the time each side has really
used. The phone's thinking takes under a second, so its clock shows 0:00 where the
reference's shows 0:01; the answered scene waits until your clock shows the reference's 0:02.
"""
import time

from faceplate_scenes_chess import square


def phone(then):
    def make(Session):
        session = Session("chess", settings={"chess.phone": "on"}, env={"CHESS_SEED": "25"})
        session.settle()
        then(session)
        return session
    return make


def moved(after):
    """e2, then e4 300 ms later; then `after` seconds."""
    def then(session):
        session.tap(*square("e2"))
        time.sleep(.3)
        session.tap(*square("e4"))
        time.sleep(after)
    return then


SCENES = {
    # pictured while the phone thinks: its pause is 0.26 s and its answer comes 0.52 s after
    # that. The host waits until nothing has been drawn for 0.35 s: the last frame of your
    # pawn's glide is at 0.26 s, so the picture is taken at about 0.62 s, inside the half
    # second (0.25 to 0.75 s) in which its busy lamp is put out, as in the reference at 0.42 s
    "chess-phone": phone(moved(.1)),
    "chess-phone-answered": phone(moved(2.9)),
}
