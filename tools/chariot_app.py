#!/usr/bin/env python3
"""Deploy a full-stack app's backend to its own Chariot agent.

    python3 tools/chariot_app.py deploy NAME DIR    # prints {"url": ..., "agent": ...}
    python3 tools/chariot_app.py delete NAME

DIR holds `server.py`: Python 3, standard library only, serving HTTP on
127.0.0.1:$PORT with `GET /health` answering 200, and keeping its data under
$DATA_DIR (kept across redeploys). Everything else in DIR ships with it.

Each app gets its own agent, `violet-app-NAME`, created on first deploy with
the zeroclaw image and a 90-day idle window (a hibernated agent answers 503 and
HTTP requests do not wake it). The code goes in as a chariot-agent-app/v1
(`.chariot-app/app.json` and `start`), which Chariot serves at
https://agent-<id without dashes>.apps.chariots.sh; the agent is restarted so
the new code runs, and the deploy returns once /health answers.

The Violet Agent's builder calls this through the Mac app (its sandbox has no
network). `chariot login` must have been done on this Mac. VIOLET_CHARIOT names
the chariot binary and VIOLET_CHARIOT_SSH a command used instead of
`chariot ssh AGENT --` (both for tests).
"""
import argparse
import io
import json
import os
import re
import shlex
import subprocess
import sys
import tarfile
import time
import urllib.error
import urllib.request
from pathlib import Path

IMAGE = "zeroclaw"
IDLE = "90:00:00"
PORT = 8090
ROOT = "/agent-data/workspace"
APP = f"{ROOT}/.chariot-app"
DATA = f"{ROOT}/.chariot-app-data"
MAX_BYTES = 8 << 20
SKIP = {"__pycache__", ".git", ".DS_Store", "node_modules", ".venv"}
NAME = re.compile(r"^[a-z0-9](?:[a-z0-9-]{0,40}[a-z0-9])?$")
ID = re.compile(r"^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$")

START = f"""#!/chariot/bin/sh
here=$(cd "$(/chariot/bin/dirname "$0")" && pwd)
/chariot/bin/mkdir -p {DATA}
cd "$here/app"
PORT="${{PORT:-{PORT}}}" HOST=127.0.0.1 DATA_DIR={DATA} exec /usr/bin/python3 -u server.py
"""

# Unpack the tar.gz on stdin into app.new, then swap it in for app.
UNPACK = (
    "import io,os,shutil,sys,tarfile\n"
    f"root={APP!r}\n"
    "new=os.path.join(root,'app.new'); old=os.path.join(root,'app')\n"
    "shutil.rmtree(new,ignore_errors=True); os.makedirs(new)\n"
    "t=tarfile.open(fileobj=io.BytesIO(sys.stdin.buffer.read()),mode='r:gz')\n"
    "try: t.extractall(new,filter='data')\n"
    "except TypeError: t.extractall(new)\n"
    "shutil.rmtree(old,ignore_errors=True); os.rename(new,old)\n"
    "open(os.path.join(root,'app.json'),'w').write(sys.argv[1])\n"
    "s=os.path.join(root,'start'); open(s,'w').write(sys.argv[2]); os.chmod(s,0o700)\n"
    "print('unpacked', len(os.listdir(old)))\n"
)


class Failed(Exception):
    pass


def agent_name(name):
    if not NAME.match(name):
        raise Failed(f"app name {name!r}: use lowercase letters, digits and hyphens")
    return f"violet-app-{name}"


def url_for(agent_id):
    return f"https://agent-{agent_id.replace('-', '')}.apps.chariots.sh"


def bundle(directory):
    """The app folder as a tar.gz, checking it has a server."""
    directory = Path(directory)
    if not (directory / "server.py").is_file():
        raise Failed(f"{directory} has no server.py")
    buf = io.BytesIO()
    total = 0
    with tarfile.open(fileobj=buf, mode="w:gz") as tar:
        for path in sorted(directory.rglob("*")):
            rel = path.relative_to(directory)
            if any(part in SKIP for part in rel.parts) or not path.is_file() or path.is_symlink():
                continue
            total += path.stat().st_size
            if total > MAX_BYTES:
                raise Failed(f"{directory} is over {MAX_BYTES >> 20} MB")
            info = tar.gettarinfo(str(path), arcname=str(rel))
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            info.mtime = 0
            with path.open("rb") as f:
                tar.addfile(info, f)
    return buf.getvalue()


class Chariot:
    def __init__(self, binary=None, ssh=None, log=None):
        self.binary = binary or os.environ.get("VIOLET_CHARIOT", "chariot")
        self.ssh_command = ssh if ssh is not None else os.environ.get("VIOLET_CHARIOT_SSH")
        self.log = log or (lambda s: print(s, file=sys.stderr, flush=True))

    def run(self, *args, input=None, timeout=120, check=True):
        p = subprocess.run([self.binary, *args], input=input, capture_output=True, timeout=timeout)
        if check and p.returncode != 0:
            err = (p.stderr or p.stdout).decode(errors="replace").strip().splitlines()
            raise Failed(f"chariot {args[0]} failed: {err[-1] if err else p.returncode}")
        return p.stdout.decode(errors="replace")

    def agents(self):
        """{name or slug or id: id} for every agent."""
        found = {}
        for line in self.run("list").splitlines():
            cols = line.split()
            if cols and ID.match(cols[0]):
                for key in cols[:3]:
                    found[key] = cols[0]
        return found

    def ssh(self, agent, command, input=None, timeout=180):
        if self.ssh_command:
            argv = [*shlex.split(self.ssh_command), agent, command]
        else:
            argv = [self.binary, "ssh", agent, "--", command]
        p = subprocess.run(argv, input=input, capture_output=True, timeout=timeout)
        if p.returncode != 0:
            err = (p.stderr or p.stdout).decode(errors="replace").strip()
            if "Certificate invalid: expired" in err:
                raise Failed("Chariot's SSH gateway presented an expired host certificate, so files can't be copied to the agent. "
                             "Chariot needs to renew the ssh.chariots.sh host certificate.")
            raise Failed(f"chariot ssh {agent} failed: {err.splitlines()[-1] if err else p.returncode}")
        return p.stdout.decode(errors="replace")

    def ensure_agent(self, name):
        """The agent's id, creating and naming it the first time."""
        known = self.agents()
        if name in known:
            return known[name], False
        self.log(f"creating Chariot agent {name}")
        self.run("deploy", "--count", "1", "--image", IMAGE, timeout=300)
        new = sorted(set(self.agents().values()) - set(known.values()))
        if len(new) != 1:
            raise Failed(f"chariot deploy made {len(new)} new agents, expected 1")
        self.run("rename", new[0], name)
        self.run("hibernate-after", "set", IDLE, "--agent", name)
        return new[0], True

    def wake(self, name):
        # A message starts a deactivated or hibernated pod (up to 3 minutes);
        # --wait 0 returns once the agent has it, without waiting for a reply.
        try:
            self.run("message", name, "ping", "--wait", "0", timeout=240, check=False)
        except subprocess.TimeoutExpired:
            self.log(f"{name} is still starting")


def wait_healthy(url, timeout=180, sleep=time.sleep, fetch=None):
    fetch = fetch or (lambda u: urllib.request.urlopen(u, timeout=15).status)
    deadline = time.monotonic() + timeout
    last = "no answer"
    while time.monotonic() < deadline:
        try:
            status = fetch(url + "/health")
            if status == 200:
                return
            last = f"HTTP {status}"
        except urllib.error.HTTPError as e:
            last = f"HTTP {e.code}"
        except OSError as e:
            last = str(e)
        sleep(5)
    raise Failed(f"{url}/health did not answer 200 in {timeout} s (last: {last})")


def deploy(name, directory, chariot=None, healthy=wait_healthy):
    chariot = chariot or Chariot()
    agent = agent_name(name)
    archive = bundle(directory)
    agent_id, created = chariot.ensure_agent(agent)
    chariot.wake(agent)
    app_json = json.dumps({"format": "chariot-agent-app/v1", "port": PORT, "health_path": "/health"})
    command = f"mkdir -p {APP} && /usr/bin/python3 -c {shlex.quote(UNPACK)} {shlex.quote(app_json)} {shlex.quote(START)}"
    chariot.log(f"copying {len(archive)} bytes to {agent}")
    chariot.ssh(agent, command, input=archive)
    # The app starts with the pod: restart it so the new code runs.
    chariot.run("hibernate", agent, check=False)
    chariot.wake(agent)
    url = url_for(agent_id)
    healthy(url)
    return {"url": url, "agent": agent, "created": created}


def delete(name, chariot=None):
    chariot = chariot or Chariot()
    agent = agent_name(name)
    if agent not in chariot.agents():
        return {"deleted": False, "agent": agent}
    chariot.run("delete", agent, "--yes", check=True)
    return {"deleted": True, "agent": agent}


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    d = sub.add_parser("deploy")
    d.add_argument("name")
    d.add_argument("dir", type=Path)
    x = sub.add_parser("delete")
    x.add_argument("name")
    args = p.parse_args()
    try:
        result = deploy(args.name, args.dir) if args.cmd == "deploy" else delete(args.name)
    except (Failed, subprocess.TimeoutExpired) as e:
        print(json.dumps({"error": str(e)}))
        return 1
    print(json.dumps(result))
    return 0


if __name__ == "__main__":
    sys.exit(main())
