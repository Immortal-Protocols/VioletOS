"""The scenes of the Faceplate handoff, as the handset's applications are driven to them
by tools/faceplate_host.py. A scene is a function that takes the Session class and
returns a session whose screen shows that scene."""

CATALOG = [(n, n.capitalize()) for n in
           "music recorder calculator compass notes maps chess health store settings agent".split()]


def app(name, settings=None, then=None, **more):
    def make(Session):
        session = Session(name, settings=settings, catalog=CATALOG, **more)
        session.settle()
        if then:
            then(session)
        return session
    return make


SCENES = {
    "home-bento": app("home"),
    "notes": app("notes"),
    "calculator": app("calculator"),
    "settings": app("settings"),
}
