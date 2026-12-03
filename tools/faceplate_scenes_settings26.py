"""Settings, rounds 26 and 27 (Faceplate a445383), for tools/faceplate_host.py (see
tools/faceplate_scenes.py).

The handset of these scenes answers what the reference's Settings shows (handset.js `sim`):
four applications built by the agent (Tide table 412 KB, Bread timer 96, Weather 688, Meld
734), Weather allowed the network and where you are; Violet Shield off, waiting, linked, or
linked with Maps and Chess frozen, its mode Enforce; Phone internet off, waiting, online or
failed; the pairing code 3FA9 4C0B 17DE; a passcode set or not.

"consents NAME" is the verb Settings asks for an application's answers with; the runtime has
no such verb yet (the port's needs), so here it is answered as the reference's sim has it.
"""
from faceplate_scenes import CATALOG, app

CODE = "3FA94C0B17DE"
APPS = "".join(f"{n}\t{kb * 1024}\t{t}\n" for n, kb, t in [
    ("tide", 412, "Tide table"), ("bread", 96, "Bread timer"), ("weather", 688, "Weather"), ("meld", 734, "Meld")])
USES = {"weather": "net=allow location=allow mic=ask camera=ask bluetooth=ask install-apps=ask",
        "tide": "net=allow location=ask mic=ask camera=ask bluetooth=ask install-apps=ask"}
SHIELD = {
    "off": "on=0 linked=0 rules=3 frozen=- warnings=0",
    "waiting": "on=1 linked=0 rules=3 frozen=- warnings=0",
    "linked": "on=1 linked=1 rules=3 frozen=- warnings=0",
    "froze": "on=1 linked=1 rules=3 frozen=Maps,Chess warnings=0",
}

# where the rows of the first page stand (logical px): the second group, Agent and Applications
ROOT = {"Agent": 446, "Applications": 502}
# and of the list "On this phone"; the row "Delete {name}" of an application's page is at 720
LIST = {"Tide table": 198, "Weather": 310}


def handset(name="settings", apps=APPS, shield="off", relay="off", failure=0, net_on=False, passcode=False,
            settings=None, then=None):
    """Settings on a handset in the state of the reference's sim."""
    def make(Session):
        class Handset(Session):
            def answer(self, line):
                words = line.split()
                if line == "installed":
                    return apps + ".free\t9000000\t\n"
                if line == "shield":
                    return SHIELD[shield] + "\n"
                if line == "shield-mode":
                    return "mode=enforce quarantined=- denied=0 reported=0 scored=0 warned=0 model=00000000\n"
                if line == "relay":
                    return f"state={relay} failure={failure}\n"
                if line == "passcode":
                    return f"set={int(passcode)} busy=0\n"
                if words[:1] == ["consents"] and len(words) == 2:
                    return USES.get(words[1], "net=ask location=ask mic=ask camera=ask bluetooth=ask install-apps=ask") + "\n"
                return super().answer(line)

        session = Handset(name, settings={"fp.reduce": "on", **(settings or {})}, catalog=CATALOG,
                          files={"relay": f"{'on' if net_on else 'off'} {CODE}\n"})
        session.settle()
        if then:
            then(session)
        return session
    return make


def tap(*points):
    """Touch these points one after the other, each when the screen has come to rest."""
    def then(session):
        for x, y in points:
            session.tap(x, y)
            session.settle()
    return then


def found(word, row=0):
    """Search the first page for `word` and open what it finds (its `row`)."""
    def then(session):
        session.tap(120, 130)
        session.settle()
        session.text(word)
        session.settle()
        session.tap(180, 190 + 56 * row)
        session.settle(quiet=.6)
    return then


def scrolled(by):
    """The first page drawn up by `by`, slowly, held still before the finger lifts (the
    finger goes the system's slop of 10 further: the list takes it only after that)."""
    def then(session):
        steps, way = 24, by + 10
        session.drag([(180, 600 - way * i / steps) for i in range(steps + 1)], step=.03, lift=False)
        session.wait(.3)
        session.up(180, 600 - way)
        session.settle(quiet=.6)
    return then


SCENES = {
    # Settings › Applications, and one of them
    "applications": handset(then=tap((180, ROOT["Applications"]))),
    "applications-none": handset(apps="", then=tap((180, ROOT["Applications"]))),
    "applications-app": handset(then=tap((180, ROOT["Applications"]), (180, LIST["Weather"]))),
    "applications-delete": handset(then=tap((180, ROOT["Applications"]), (180, LIST["Tide table"]), (180, 720))),
    # Phone Link
    "phone-link": handset(then=found("Phone Link")),
    "phone-link-on": handset(shield="linked", relay="online", net_on=True, then=found("Phone Link")),
    "phone-link-waiting": handset(shield="waiting", relay="waiting", net_on=True, then=found("Phone Link")),
    "phone-link-froze": handset(shield="froze", relay="off", failure=1, net_on=True, then=found("Phone Link")),
    # Passcode
    "passcode-on": handset(passcode=True, then=found("Passcode")),
    "passcode-off": handset(then=found("Passcode")),
    # the first page scrolled by 44: cut by the window's round corners, nothing else
    "settings-scrolled": handset(then=scrolled(44)),
    "settings-agent": handset(then=tap((180, ROOT["Agent"]))),
}
# the eight themes of round 26, on the first page
# (et66 is the charcoal one, for the dark: its picture is in the dark appearance)
SCENES.update({f"theme-{name}-settings": app("settings", settings={"fp.theme": name, **({"fp.appearance": "dark"} if name == "et66" else {})})
               for name in "honey leaf et66 lichen lilac mauve crate poster".split()})
