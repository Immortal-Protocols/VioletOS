"""Messages (bitchat) in Studio on the owner's phone (9 Dec; faceplate 93a3fda os/apps/messages.js, os/looks.css
`.mg-*`): owner-messages as the design draws it. bitchat draws the design's conversation from a file instead of the
radio (VIOLET_BITCHAT_FIXTURE, read only where it is set): three phones near (Ada, Kemal, Juno) and seven messages,
the clock at 8:51 on the day the picture was shot, so its time lines read 8:09 and 8:39 in the session's city
(time.city unset: San Francisco, UTC-8 in December). The page stands at its end, as the reference's does.

The Browser's pictures (owner-browser, owner-browser-page) are drawn by Ladybird's own `--studio` render on the Mac
(apps/open/ladybird/src/main.rs), which tools/ladybird_owner.py compares with the same measure."""
from datetime import datetime, timedelta, timezone
from pathlib import Path

from faceplate_scenes_owner import owner_app

ROOT = Path(__file__).resolve().parents[1]
NEAR = ["Ada", "Kemal", "Juno"]
# (who, words, minutes before 8:51) as os/apps/messages.js has them
THREAD = [
    ("Kemal", "Anyone at the market? The bakery stand has bread left.", 42),
    ("Kemal", "Closing in twenty minutes.", 41),
    ("me", "On my way, thanks!", 40),
    ("Ada", "Water point at the station works again.", 12),
    ("Juno", "Can confirm, just filled two bottles.", 9),
    ("me", "Good to know. Is the north exit open?", 8),
    ("Ada", "Yes, both exits.", 7),
]


def conversation():
    now = datetime(2026, 12, 8, 8, 51, tzinfo=timezone(timedelta(hours=-8)))
    path = ROOT / "build/faceplate-host/bitchat-owner.txt"
    path.parent.mkdir(parents=True, exist_ok=True)
    lines = [f"peer\t{name}" for name in NEAR]
    lines += [f"said\t{who}\t{int((now - timedelta(minutes=ago)).timestamp())}\t{words}" for who, words, ago in THREAD]
    path.write_text("\n".join(lines) + "\n")
    return str(path)


def owner_messages(then=None):
    def make(Session):
        return owner_app("bitchat", then=then, env={"VIOLET_BITCHAT_FIXTURE": conversation()})(Session)
    return make


def typing(session):
    """The field touched: the keyboard comes up and the foot rides 12 over it."""
    session.tap(150, 762)
    session.settle()


SCENES = {
    "owner-messages": owner_messages(),
    # (the design has no picture with the keyboard up: drawn beside owner-messages, for a look at the foot over it;
    # not an owner-* scene, so tools/owner_sync.py does not count it)
    "messages-typing": owner_messages(then=typing),
}
REFERENCE = {"messages-typing": "owner-messages"}
