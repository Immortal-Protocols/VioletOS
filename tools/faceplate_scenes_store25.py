"""Scenes of the Store's round 25 for tools/faceplate_host.py (see tools/faceplate_scenes_store.py).

The kinds under the search field and the page of one application. The reference's
store-games picture shows Top chosen (its own measurements say so), though it is said to be
of the kind Games: the scene here chooses Games, as the picture is meant.
"""
from faceplate_scenes_store import store, ROW

KIND_Y = 178                     # the kinds: a trough of 48 at 154, five cells across 336
KIND_X = lambda i: 12 + 4 + 65.6 * i + 32.8


def kind(i):
    def then(session):
        session.tap(KIND_X(i), KIND_Y)
        session.settle()
    return then


def page(row, chosen=0):
    """A bar touched away from its key: its page comes in from the right."""
    def then(session):
        if chosen:
            kind(chosen)(session)
        session.tap(200, ROW(row))
        session.settle()
    return then


SCENES = {
    "store-games": store(then=kind(1)),
    # Moon Lander is the first of the games
    "store-page": store(then=page(0, chosen=1)),
    # Weather is the first bar of Top: it may use the network and where you are
    "store-page-uses": store(then=page(0)),
}
