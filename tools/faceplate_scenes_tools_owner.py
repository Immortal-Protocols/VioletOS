"""The owner's Compass, Recorder and Calculator in Studio (8 Dec), as handoff/screens/owner-compass,
owner-recorder and owner-calculator show them. The Compass needs what the reference has: the map set,
a fix at the reference's home and the heading turned to 324 by the finger (as tools/faceplate_scenes_compass.py
does); these scenes take the place of the plain ones of tools/faceplate_scenes_owner.py."""
from faceplate_scenes_maps import handset
from faceplate_scenes_owner import OWNER, owner_app


def owner_compass(heading=324):
    def make(Session):
        session = handset(Session, "compass", settings={"fp.reduce": "on", **{f"fp.{k}": v for k, v in OWNER.items()}})
        dx = ((0 - heading + 180) % 360 - 180) * 2          # the shorter way round, half a degree to a pixel
        steps = 12
        session.drag([(180 - dx / 2 + dx * i / steps, 300) for i in range(steps + 1)], lift=False)
        session.wait(.25)
        session.up(180 + dx / 2, 300)
        session.settle()
        return session
    return make


SCENES = {
    "owner-compass": owner_compass(),
    "owner-recorder": owner_app("recorder"),
    "owner-calculator": owner_app("calculator"),
}
