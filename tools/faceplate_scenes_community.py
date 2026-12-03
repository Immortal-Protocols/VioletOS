"""Scenes of Community for tools/faceplate_host.py (see tools/faceplate_scenes.py).

The globe turns by itself; for a picture its clock is held at one moment with
COMMUNITY_SCENE_MS, which only the Mac build of Community reads. The people are the
project's own (apps/open/community/data/contributors.tsv), not the reference's stand-ins:
the figure, the names and the list differ from the reference's picture on purpose, and as
the log has no places there are no contributors' points of light on the globe (round 27:
the Earth at night, the land alone, lit from the upper left).
"""
from faceplate_scenes import app

# the reference's picture was taken about four seconds after Community opened (its export waits
# 1.8 s after the application is in front): its globe has turned 0.05 rad a second since then.
# The land of the native picture falls best on the reference's at 4.05 s
HELD = {"COMMUNITY_SCENE_MS": "4050"}


def contributors(session):
    session.tap(137, 747)               # "Contributors": the list arrives from the right
    session.settle(quiet=.5)


SCENES = {
    "community": app("community", env=HELD),
    # round 27: in dark appearance the strong tone of the ball is light
    "community-dark": app("community", settings={"fp.appearance": "dark"}, env=HELD),
    "community-list": app("community", env=HELD, then=contributors),
}
