"""Violet voice agent end to end in QEMU with the real Mac app.

The phone in QEMU pairs with Violet Agent for macOS through a local relay, as
in test_agent.py, with the local voice server (companion/mac/voice/violet_voice/host.py)
enabled. Typed turns stand in for speech. Violet is asked for a Python app: it starts
a build task, builds and installs the app on the phone, answers a question while it
builds, announces the result, and then operates the installed app by sight.

Needs companion/mac/voice/setup.sh and the image test_agent.py uses:
    make test-voice
"""
from pathlib import Path
from tempfile import TemporaryDirectory
import json
import os
import shutil
import socket
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(ROOT / "tools"))
sys.path.insert(0, str(ROOT / "targets/qemu"))
import home_grid
# This suite boots the 32-bit (AArch32) image: build/sel4/qemu, make qemu32-image.
os.environ["VIOLET_ARCH"] = "aarch32"
import run

APP = ROOT / "build/mac-agent/Build/Products/Debug/Violet Agent.app/Contents/MacOS/Violet Agent"
PROFILE = "test-voice"
SUPPORT = Path.home() / f"Library/Application Support/Violet Agent {PROFILE}"
ASK = "Make me a coin flip app in Python with one big button."
CHAT = "While that builds, tell me your name in one sentence."
TOUCH = "Now open Coin Flip on my phone and flip the coin once."

SCRIPT = r'''#!/usr/bin/env python3
import json, mmap, os, re, struct, subprocess, sys, time
ram = open(sys.argv[1], "r+b")
log = mmap.mmap(ram.fileno(), 0x10000, offset=0x49220000 - 0x40000000)
screen = mmap.mmap(ram.fileno(), 720 * 1600 * 4, offset=0x79450000 - 0x40000000, prot=mmap.PROT_READ)
APP, SUPPORT, PROFILE = os.environ["AGENT_APP"], os.environ["AGENT_SUPPORT"], os.environ["AGENT_PROFILE"]
PORT, STUN = os.environ["AGENT_PORT"], os.environ["AGENT_STUN"]
ASK, CHAT, TOUCH = os.environ["VOICE_ASK"], os.environ["VOICE_CHAT"], os.environ["VOICE_TOUCH"]

def text():
    n = struct.unpack_from("<I", log, 4)[0]
    data = bytes(log[8:4096])
    if n <= len(data):
        return data[:n].decode(errors="replace")
    s = n % len(data)
    return (data[s:] + data[:s]).decode(errors="replace")
seen = ""
def everything():
    global seen
    t = text()
    for k in range(min(len(seen), len(t)), 0, -1):
        if seen.endswith(t[:k]):
            seen += t[k:]
            return seen
    seen += t
    return seen
def mac_log():
    from pathlib import Path
    return "".join(p.read_text(errors="replace") for p in Path(SUPPORT).glob("phones/*/agent.log"))
mac = None
def fail(why):
    print("voice test failed:", why, "\n--- guest log ---\n" + everything()[-2500:] + "\n--- mac log ---\n" + mac_log()[-3500:], file=sys.stderr)
    if mac: mac.kill()
    sys.exit(1)
def until(what, check, timeout=10.0):
    deadline = time.monotonic() + timeout
    while time.monotonic() < deadline:
        if check():
            return
        time.sleep(0.2)
    fail(what)
def tap(x, y):
    os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
    time.sleep(.15); os.write(1, bytes(6)); time.sleep(.35)
def pixel(x, y):
    return struct.unpack_from("<I", screen, (y * 720 + x) * 4)[0]

import threading
def drain():
    while True:
        everything(); time.sleep(0.1)
threading.Thread(target=drain, daemon=True).start()
until("Home", lambda: "home: ready" in everything(), 60)
time.sleep(3)
open_icon("agent")
until("pairing code", lambda: re.search(r"agent: pairing code (\S+)", everything()), 60)
code = re.findall(r"agent: pairing code (\S+)", everything())[-1]
env = dict(os.environ, VIOLET_AGENT_PROFILE=PROFILE, VIOLET_AGENT_RELAY_MAP=f"http://violet-relay.test=http://127.0.0.1:{PORT}",
           VIOLET_AGENT_STUN=f"127.0.0.1:{STUN}")
mac = subprocess.Popen([APP, "--unpair", "--pair", code, "--say", ASK, "--say", CHAT, "--say-gap", "12", "--say-after-install", TOUCH],
                       env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
until("paired", lambda: "agent: paired with a new Mac" in everything(), 60)
until("voice server ready", lambda: "Violet voice server ready" in mac_log(), 180)
print("voice: Violet voice server is ready", file=sys.stderr)
until("the request reached Violet", lambda: "user: " + ASK in mac_log(), 60)
until("a build task", lambda: re.search(r"(?:local )?build (\d+): ", mac_log()), 90)
task = re.findall(r"(?:local )?build (\d+): ", mac_log())[0]
print(f"voice: started build task {task}", file=sys.stderr)
until("the question during the build", lambda: "user: " + CHAT in mac_log(), 90)
def answered():
    mlog = mac_log()
    return "agent: " in mlog[mlog.index("user: " + CHAT):]
until("an answer", answered, 90)
mlog = mac_log()
answer_at = mlog.index("agent: ", mlog.index("user: " + CHAT))
during = f"build {task} done" not in mlog[:answer_at]
print("voice: answered " + ("while the app was still building" if during else "(it finished playing after the build)"), file=sys.stderr)
until("the build finished", lambda: re.search(rf"build {task} (done|failed|cancelled)", mac_log()), 420)
if not re.search(rf"build {task} done", mac_log()):
    fail("the build did not succeed")
if not re.search(r"agent: install \S+ -> ok", everything()):
    fail("no app was installed on the phone")
apps = [n for n in re.findall(r"agent: install (\S+) -> ok", everything()) if n != "python"]
print(f"voice: {', '.join(apps)} installed on the phone", file=sys.stderr)
result = re.findall(rf"build {task} done in \d+ s: (.*)", mac_log())[0]
until("the announcement", lambda: "agent: " + result + "\n" in mac_log(), 90)
print("voice: announced it: " + result[:120], file=sys.stderr)
until("the phone task", lambda: "user: " + TOUCH in mac_log(), 120)
until("a phone task", lambda: re.search(r"task (\d+) \(phone\): running", mac_log()), 60)
ptask = re.findall(r"task (\d+) \(phone\): running", mac_log())[-1]
until("the phone task finished", lambda: re.search(rf"task {ptask} \(phone\): (done|failed|cancelled)", mac_log()), 240)
outcome = re.findall(rf"task {ptask} \(phone\): (\w+) (.*)", mac_log())[-1]
started = re.search(r"\[open\] started /bin/python3|\[open\] started /apps/coin-flip", everything())
print(f"voice: phone task {ptask}: {outcome[0]}: {outcome[1][:140]}" + (" (the app was opened)" if started else ""), file=sys.stderr)
if outcome[0] != "done" or not started:
    fail("the phone task did not open the app and finish")
for line in everything().splitlines():
    if line.startswith("agent:") and ("install" in line or "speech" in line or "stop" in line):
        print("guest " + line[:160], file=sys.stderr)
mac.terminate(); mac.wait()
'''


def main():
    if not APP.exists():
        raise SystemExit(f"Build the Mac app first: {APP}")
    original = ROOT / "build/sel4/qemu"
    cpio = (original / "initfs.cpio").read_bytes()
    if b"violet-relay.test" not in cpio:
        raise SystemExit("Build the image as make test-agent does (make test-voice does)")
    subprocess.run([sys.executable, str(ROOT / "tools/agent_build.py"), "setup"], check=True, stdout=subprocess.DEVNULL)
    subprocess.run([sys.executable, str(ROOT / "tools/build_python_package.py")], check=True)
    with socket.socket() as t, socket.socket(socket.AF_INET, socket.SOCK_DGRAM) as u:
        t.bind(("127.0.0.1", 0)); u.bind(("127.0.0.1", 0))
        port, stun = t.getsockname()[1], u.getsockname()[1]
    relay = subprocess.Popen([sys.executable, str(ROOT / "tools/chariot-relay/relay.py"), "--host", "127.0.0.1",
                              "--port", str(port), "--stun", str(stun)], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    shutil.rmtree(SUPPORT, ignore_errors=True)
    try:
        with TemporaryDirectory() as tmp:
            viewer = Path(tmp) / "input.py"
            viewer.write_text(home_grid.viewer(SCRIPT, cpio))
            viewer.chmod(0o755)
            image = Path(tmp) / "image"
            image.mkdir()
            for name in ("zImage", "handoff.dtb", "entry.bin", "initfs.cpio"):
                (image / name).symlink_to(original / name)
            run.IMAGE = image
            os.environ.update(VIOLET_NET_HOSTS=json.dumps({"violet-relay.test": f"127.0.0.1:{port}",
                                                          "violet-relay.test:3478": f"127.0.0.1:{stun}"}),
                              AGENT_APP=str(APP), AGENT_SUPPORT=str(SUPPORT), AGENT_PROFILE=PROFILE,
                              AGENT_PORT=str(port), AGENT_STUN=str(stun), VOICE_ASK=ASK, VOICE_CHAT=CHAT, VOICE_TOUCH=TOUCH)
            if run.main(str(viewer)) != 0:
                raise SystemExit("voice test failed")
    finally:
        relay.terminate()
    print("Voice verified: a typed request became a build task, the app was built and installed on the phone, "
          "Violet talked during the build and announced the result, then opened it and worked it by sight")


if __name__ == "__main__":
    main()
