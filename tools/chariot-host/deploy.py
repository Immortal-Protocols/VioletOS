#!/usr/bin/env python3
"""Companion-side provisioning and an offline, one-app release channel."""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import stat
import subprocess
import sys
import time
import uuid

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE.parent))
from chariot_app import APP, ID, Chariot, Failed, url_for
from host import APP_ID, MAX_BINARY, atomic

REMOTE_HOST = APP + "/host.py"

# Run only on a new, dedicated test agent. Directory rename installs the
# start script, code and manifest together, and refuses a populated app.
BOOTSTRAP = """
import json, os, pathlib, shutil, subprocess, sys, tempfile
app = pathlib.Path(sys.argv[1])
owner = sys.argv[2]
approved = json.loads(sys.argv[3])
source = sys.stdin.buffer.read()
if app.exists():
    expected = app / "reviewed.json"
    known = json.loads(expected.read_bytes()) if expected.exists() else {}
    if known == approved and (app / "host.py").is_file() and (app / "host.py").read_bytes() == source and (app / "owner").read_text() == owner:
        print("already installed")
        sys.exit(0)
    sys.exit("agent already has an app")
if not approved:
    subprocess.run(["/usr/bin/bwrap", "--unshare-all", "--ro-bind", "/", "/", "/bin/true"], check=True)
stage = pathlib.Path(tempfile.mkdtemp(dir=app.parent))
try:
    (stage / "host.py").write_bytes(source)
    (stage / "owner").write_text(owner)
    (stage / "app.json").write_text(json.dumps(dict(format="chariot-agent-app/v1", port=8090, health_path="/health")))
    start = stage / "start"
    extra = ""
    if approved:
        (stage / "reviewed.json").write_text(json.dumps(approved))
        extra = " --reviewed-trial " + str(app / "reviewed.json")
    start.write_text("#!/chariot/bin/sh\\nexec /usr/bin/python3 " + str(app / "host.py") + " serve " + owner + extra + "\\n")
    start.chmod(0o700)
    stage.rename(app)
finally:
    if stage.exists():
        shutil.rmtree(stage)
"""


def init(agent, cli, reviewed=()):
    # An immutable agent ID keeps the trial independent of aliases and phones.
    if not ID.fullmatch(agent):
        raise ValueError("use the dedicated test agent UUID")
    cli.wake(agent)
    system = cli.ssh(agent, "uname -sm").strip()
    if system not in ("Linux x86_64", "Linux aarch64"):
        raise ValueError("unsupported runtime: " + system)
    approvals = {}
    for item in reviewed:
        name, sep, path = item.partition("=")
        if not sep or not APP_ID.fullmatch(name):
            raise ValueError("expected --reviewed APP=BINARY")
        approvals.setdefault(name, []).append(hashlib.sha256(Path(path).read_bytes()).hexdigest())
    command = shlex.join(["/usr/bin/python3", "-c", BOOTSTRAP, APP, agent, json.dumps(approvals)])
    installed = cli.ssh(agent, command, input=(HERE / "host.py").read_bytes()).strip()
    if installed == "already installed":
        from chariot_app import wait_healthy
        try:
            wait_healthy(url_for(agent), timeout=5)
            return system
        except Failed:
            pass
    cli.run("hibernate", agent)
    cli.wake(agent)
    from chariot_app import wait_healthy
    wait_healthy(url_for(agent))
    return system


def send(agent, repo, app, body, cli):
    if not ID.fullmatch(agent) or not APP_ID.fullmatch(app):
        raise ValueError("invalid release target")
    if not re.fullmatch(r"[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+", repo):
        raise ValueError("expected owner/repository")
    expected = hashlib.sha256(body).hexdigest()
    command = shlex.join(["/usr/bin/python3", REMOTE_HOST, "deploy", app, "--repository", repo.lower(),
                          "--digest", expected])
    version = cli.ssh(agent, command, input=body).strip()
    if version != expected:
        raise Failed("host did not acknowledge the binary's digest")
    return {"url": url_for(agent) + "/" + agent + "/" + app, "release": version}


def broker(directory, publish, parent_pid=None, valid=lambda: True):
    """One trusted, preselected (agent, repository, app) per builder session."""
    directory.mkdir(mode=0o700, parents=True, exist_ok=True)
    # Pin the directory even if a builder renames it. Read only regular,
    # single-linked requests and never follow builder-supplied paths.
    fd = os.open(directory, os.O_DIRECTORY | os.O_NOFOLLOW)
    try:
        fcntl.flock(fd, fcntl.LOCK_EX | fcntl.LOCK_NB)
        while (parent_pid is None or os.getppid() == parent_pid) and valid():
            for name in os.listdir(fd):
                if not re.fullmatch(r"[a-f0-9]{32}\.ready", name):
                    continue
                try:
                    src = os.open(name, os.O_RDONLY | os.O_NOFOLLOW | os.O_NONBLOCK, dir_fd=fd)
                    with os.fdopen(src, "rb") as f:
                        st = os.fstat(f.fileno())
                        if not stat.S_ISREG(st.st_mode) or st.st_nlink != 1:
                            raise ValueError("expected a regular binary")
                        data = f.read(MAX_BINARY + 1)
                    if not 0 < len(data) <= MAX_BINARY:
                        raise ValueError("invalid binary size")
                    result = publish(data)
                except (OSError, ValueError, Failed, subprocess.TimeoutExpired) as error:
                    result = {"error": str(error)}
                print("failed" if "error" in result else "released", flush=True)
                # Replace the response atomically within the pinned directory.
                unique = uuid.uuid4().hex + ".tmp"
                dst = os.open(unique, os.O_CREAT | os.O_EXCL | os.O_WRONLY, 0o600, dir_fd=fd)
                with os.fdopen(dst, "w") as f:
                    json.dump(result, f)
                os.rename(unique, name[:-6] + ".result", src_dir_fd=fd, dst_dir_fd=fd)
                os.unlink(name, dir_fd=fd)
            time.sleep(.1)
    finally:
        os.close(fd)


def submit(directory, binary):
    request = uuid.uuid4().hex
    if not directory.is_dir():
        raise ValueError("no release channel in this workspace")
    with binary.open("rb") as f:
        payload = f.read(MAX_BINARY + 1)
    if not 0 < len(payload) <= MAX_BINARY:
        raise ValueError("invalid binary size")
    atomic(directory / (request + ".ready"), payload, 0o600)
    result = directory / (request + ".result")
    deadline = time.monotonic() + 180
    while not result.exists():
        if time.monotonic() >= deadline:
            raise ValueError("release acknowledgement timed out; retry the same binary")
        time.sleep(.1)
    response = json.loads(result.read_bytes())
    result.unlink()
    if "error" in response:
        raise ValueError(response["error"])
    return response


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="command", required=True)
    initialize = commands.add_parser("init")
    initialize.add_argument("test_agent")
    initialize.add_argument("--reviewed", action="append", default=[], metavar="APP=BINARY",
                            help="restricted trial pod: approve this exact reviewed binary for one app")
    provision = commands.add_parser("broker")
    provision.add_argument("agent")
    provision.add_argument("repository")
    provision.add_argument("app")
    provision.add_argument("channel", type=Path)
    provision.add_argument("--parent-pid", type=int)
    deploy = commands.add_parser("release")
    deploy.add_argument("binary", type=Path)
    deploy.add_argument("--channel", type=Path, default=Path(".violet-release"))
    args = parser.parse_args()
    try:
        if args.command == "init":
            print(init(args.test_agent, Chariot(), args.reviewed))
        elif args.command == "broker":
            cli = Chariot()
            config = Path.home() / ".chariot/config.json"
            def revision():
                st = config.stat()
                return st.st_ino, st.st_mtime_ns, st.st_size
            stamp = revision()
            def publish(data):
                if revision() != stamp:
                    raise ValueError("Chariot sign-in changed; open a new trial session")
                return send(args.agent, args.repository, args.app, data, cli)
            broker(args.channel, publish, args.parent_pid, lambda: revision() == stamp)
        else:
            print(json.dumps(submit(args.channel, args.binary)))
    except (ValueError, OSError, Failed) as e:
        sys.exit(str(e))
