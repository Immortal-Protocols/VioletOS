"""Scenes of Maps drawn five ways (Faceplate round 25, "The map drawn five ways") for
tools/faceplate_host.py (see tools/faceplate_scenes.py and tools/faceplate_scenes_maps.py).

The handset of these scenes is Maps' own (faceplate_scenes_maps.handset): the bundled map set
and a fix at the reference's home. A sheet is chosen the way the reference's scenes choose it,
with the setting `mapStyle` kept beforehand; the list is opened with one finger on the pen.

The reference has the globe between the key that comes back to you and the pen; the Earth
beyond the town is not built on the handset, so the pen stands right under the first key."""
from faceplate_scenes_maps import maps

PEN = (324, 118)                  # the second key of the column: 300 + 24, 94 + 24


def styles(session):
    session.tap(*PEN)


SCENES = {
    "maps-styles": maps(then=styles),
}
for sheet in ("line", "survey", "chart", "blueprint"):
    SCENES[f"maps-sheet-{sheet}"] = maps(settings={"fp.mapStyle": sheet})
