"""Run the native Faceplate viewer on a fresh AArch64 emulator disk.

For FACEPLATE_SUITE=agent build qemu-image with VIOLET_AGENT_RELAY=http://violet-relay.test
and build the Release Mac companion. The companion uses a temporary test profile.
"""
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
import run


def main():
    viewer = Path(__file__).with_name("faceplate_viewer.py").resolve()
    if "FACEPLATE_IMAGE" in os.environ:
        run.IMAGES["aarch64"] = Path(os.environ["FACEPLATE_IMAGE"]).resolve()
    with tempfile.TemporaryDirectory(prefix="faceplate-tests-") as temp:
        os.environ["VIOLET_EMULATOR_DISK"] = str(Path(temp) / "fresh.disk")
        if os.environ.get("FACEPLATE_SUITE") != "agent":
            return run.main(str(viewer))
        with socket.socket() as port_probe:
            port_probe.bind(("127.0.0.1", 0))
            port = port_probe.getsockname()[1]
        address = f"127.0.0.1:{port}"
        os.environ.update(VIOLET_NET_HOSTS=json.dumps({"violet-relay.test": address}),
                          VIOLET_AGENT_RELAY_MAP=f"http://violet-relay.test=http://{address}",
                          VIOLET_AGENT_PROFILE=f"test-{Path(temp).name}",
                          VIOLET_NET_UDP="0")
        relay = subprocess.Popen([sys.executable, str(ROOT / "tools/chariot-relay/relay.py"),
                                  "--host", "127.0.0.1", "--port", str(port)],
                                 stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            return run.main(str(viewer))
        finally:
            relay.terminate()
            relay.wait(timeout=5)


if __name__ == "__main__":
    sys.exit(main())
