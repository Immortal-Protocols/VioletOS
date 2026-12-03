"""Scenes of Home's top edge in rounds 26 and 27 for tools/faceplate_host.py (see
tools/faceplate_scenes.py).

Round 26: Home's top edge is glass (a real blur of what passes under the status bar, nothing
laid over it) or frost (the same with the ground's tone thinly over it). Round 27: it is never
faded in; its height follows the scrolling, 36 at rest to 80 after 24 of scrolling.

The reference (tools/export-handoff.mjs) sets Home's scrollTop to 96, 14 or 215, the grid given
500 of room at its foot so that it can. Here Home is given the same room (VIOLET_HOME_ROOM,
read by Home on the host only) and scrolled by a finger: it comes down, moves one point
(inside the slop, so the list follows from there), is drawn up by exactly the amount in small
steps, rests, and lifts with no speed.
"""
import json

from faceplate_scenes import app


def home(settings=None, then=None, room=500, env=None):
    layout = {"order": [], "hidden": [], "sizes": {}}
    return app("home", settings={f"fp.{k}": v for k, v in (settings or {}).items()}, then=then,
               files={"home.layout": json.dumps(layout)}, env={"VIOLET_HOME_ROOM": str(room), **(env or {})})


def scrolled(by, x=180, y=700):
    def then(session):
        session.down(x, y)
        session.wait(.03)
        session.move(x, y - 1)
        session.wait(.03)
        steps = max(1, int(by // 6))
        for i in range(1, steps + 1):
            session.move(x, y - 1 - by * i / steps)
            session.wait(.016)
        # held still, then lifted: no throw
        session.wait(.35)
        session.up(x, y - 1 - by)
        session.settle(quiet=.5)
    return then


def eased_open(x=180, y=300, by=40):
    """Search let go without a throw, the field short of its place: the field is drawn down past
    the slop (10) by `by` of its reach (52; letting go past 0.62 of it opens search), held still,
    and lifted. So the field glides down from above to its place, as it does when the reference
    opens search by its key (a pull past the reach would bring it back up from the rubber band)."""
    def then(session):
        session.down(x, y)
        session.wait(.03)
        steps = 12
        for i in range(1, steps + 1):
            session.move(x, y + (10 + by) * i / steps)
            session.wait(.016)
        session.wait(.35)
        session.up(x, y + 10 + by)
        session.settle(quiet=.6)
    return then


SCENES = {
    "home-scrolled": home(then=scrolled(96)),
    "home-scrolled-little": home(then=scrolled(14)),
    "home-scrolled-far": home(then=scrolled(215)),
    "home-scrolled-dark": home({"appearance": "dark"}, then=scrolled(215)),
    "home-scrolled-inverse": home({"ground": "850", "box": "100"}, then=scrolled(96)),
    "home-scrolled-frost": home({"topEdge": "frost"}, then=scrolled(96)),
    # Round 27: search arrives on the one glide. The reference touches its search key and takes
    # the picture 200 ms later; Home on the handset opens search by a pull (there is no key for
    # it with the field pulled), so the field is drawn down short of its place and let go still,
    # and its glides are held 200 ms after (VIOLET_HOME_HOLD_MS, read by Home on the host only)
    "home-search-arriving": home(room=0, env={"VIOLET_HOME_HOLD_MS": "200"}, then=eased_open()),
}
