"""The first run's "Pair with your Mac" as a card over Home (9 Dec, Faceplate os/pairsheet.js;
reference owner-setup-pair-sheet), for tools/faceplate_host.py.

As on the phone, in two applications: Home on the owner's phone, online and not paired, its foot
key "Pair with your Mac" touched: Home leaves its picture in /tmp/.home-under and says
`ui.agent sheet` (violet::faceplate::under); then the agent, which takes the picture and draws
its card over it. The relay connected (VIOLET_AGENT_RELAY=up), as the reference has it.
The reference is newer than the pinned copy: FACEPLATE=<the design's folder>."""
from pathlib import Path

from faceplate_scenes import app
from faceplate_scenes_home_owner import STATUS_UNPAIRED, owner_home
from faceplate_scenes_owner import OWNER

UNDER = Path("/tmp/.home-under")
# Home's first-run key (owner-setup-pair.json: 336 x 63 at (12, 713))
KEY = (180, 744)


def sheet(env=None):
    def make(Session):
        UNDER.unlink(missing_ok=True)
        home = owner_home(answers={"status": STATUS_UNPAIRED})(Session)
        home.tap(*KEY)
        home.settle()
        hint = home.settings.get("ui.agent", "")
        opened = list(home.opened)
        home.close()
        if hint != "sheet" or "/apps/agent" not in opened or not UNDER.exists():
            raise SystemExit(f"Home did not hand the card over (ui.agent={hint!r}, opened {opened}, picture {UNDER.exists()})")
        settings = {"relay": "http://127.0.0.1:9", "stun": "-", "fp.v": "12", "ui.agent": "sheet",
                    **{f"fp.{k}": v for k, v in OWNER.items()}}
        return app("agent", settings=settings, env={"VIOLET_AGENT_RELAY": "up", **(env or {})})(Session)
    return make


SCENES = {
    "owner-setup-pair-sheet": sheet(),
    # (no design picture of these: drawn to be looked at, measured on the code's)
    "owner-setup-pair-sheet-scan": sheet({"VIOLET_AGENT_PAIR": "scan"}),
    "owner-setup-pair-sheet-pairing": sheet({"VIOLET_AGENT_PAIR": "pairing:Studio Mac"}),
}

REFERENCE = {"owner-setup-pair-sheet-scan": "owner-setup-pair-sheet", "owner-setup-pair-sheet-pairing": "owner-setup-pair-sheet"}
