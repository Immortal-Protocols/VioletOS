"""Scenes of Compass for tools/faceplate_host.py (see tools/faceplate_scenes.py)."""
from faceplate_scenes_maps import handset


def compass(heading=324):
    """The Compass on the handset of the Maps scenes. The handset gives no heading, so the
    dial is turned by the finger: half a degree to a pixel, held still before it is let go."""
    def make(Session):
        session = handset(Session, "compass")
        dx = ((0 - heading + 180) % 360 - 180) * 2          # the shorter way round
        steps = 12
        session.drag([(180 - dx / 2 + dx * i / steps, 300) for i in range(steps + 1)], lift=False)
        session.wait(.25)
        session.up(180 + dx / 2, 300)
        session.settle()
        return session
    return make


SCENES = {
    "compass": compass(),
}
