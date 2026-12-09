"""Settings › Mobile data, the connection test and Privacy on the owner's phone (9 Dec, Studio), for
tools/faceplate_host.py; the design's pictures are handoff/screens/owner-cell, owner-nettest and
owner-privacy (faceplate 7be4554):

    FACEPLATE="$HOME/Desktop/CLAUDE CODE/faceplate" python3 tools/faceplate_host.py owner-cell owner-nettest owner-privacy

The handset says what it knows, so these scenes give it the design's own situation: a radio on T-Mobile's LTE
with a good signal (the runtime's "cellular" line), a connection test that found what the design's did
(VIOLET_NETTEST: names 21 ms, a round trip 48, a page 180, 30 Mbps down), and the applications the design's
Privacy lists as allowed (the runtime's "consents"). What still differs is the phone's own: Mobile data's figure
is the signal in dBm (the runtime counts no bytes over the radio), Roaming says it cannot be turned, the
connection test has no row Up (nothing to send to), and Privacy's empty groups.
"""
from faceplate_scenes_owner import owner_app

CELL = ("available=1 enabled=1 probe=0 default=1 state=online sim=ready reg=home ps=1 rat=lte bars=3 rsrp=-84 rssi=-60 "
        "plmn=310-260 carrier=542d4d6f62696c65 apn=fast.t-mobile.com ip=v6 wds=2 clat=1 mtu=1420 v4=192.0.0.4 wds_err=0 "
        "iccid=8901260400001422")
CONSENTS = ("compass location=allow\nrecorder mic=allow\nagent mic=allow\ncamera camera=allow\nstore net=allow\n"
            "tides net=allow\nmusic bluetooth=allow\nviolet install-apps=allow\nrounds jit=allow\nfaceplate-notes llm=allow")
INSTALLED = "tides\t40960\tTide Table\nrounds\t40960\tRounds"


def found(words, **more):
    """The first page with a radio, `words` typed into its search, the first thing found touched."""
    def then(session):
        session.tap(180, 148)
        session.settle()
        session.text(words)
        session.settle()
        session.tap(180, 230)
        session.settle(quiet=.8)
    return owner_app("settings", then=then, **more)


def mobile_data(session):
    # (Mobile data stands first in the connections, where Wi-Fi stood: 426)
    session.tap(180, 426)
    session.settle(quiet=.8)


SCENES = {
    "owner-cell": owner_app("settings", then=mobile_data, answers={"cellular": CELL}),
    "owner-nettest": found("Connection test", answers={"cellular": CELL}, env={"VIOLET_NETTEST": "21 48 180 304"}),
    "owner-privacy": found("Privacy", answers={"cellular": CELL, "consents": CONSENTS, "installed": INSTALLED}),
}
