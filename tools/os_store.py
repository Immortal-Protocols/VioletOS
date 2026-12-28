#!/usr/bin/env python3
"""The OS Store's builder: one VioletOS made of a base and a list of changes (docs/os-store.md).

    python3 tools/os_store.py check DIR                      # is this folder a change the store takes
    python3 tools/os_store.py mod [OWNER/REPO] --into DIR    # VioletOS with that change in it, to change further
    python3 tools/os_store.py save --from CHECKOUT --made M  # a change from the edits in a checkout, with its words
    python3 tools/os_store.py prepare M/ID --work W          # read, build, try and photograph it, for its page
    python3 tools/os_store.py shoot M/ID --open music        # one more picture of it, with that application open
    python3 tools/os_store.py publish M/ID --owner OWNER     # to GitHub, where the store finds it
    python3 tools/os_store.py take OWNER/REPO                # for who looks after the store: build it, start it, write it down
    python3 tools/os_store.py build --list F --target qemu --work W [--base COMMIT] [--version N]
    python3 tools/os_store.py key --list F --target qemu     # the name a build of that list is kept under

A change is a small git repository: `violet.json` says what it is, `change.patch` is the change
itself against the VioletOS it was made for, and `phone.png` is a whole phone with it (up to two
more beside it: `phone-2.png`, `phone-3.png`, as `pictures` in violet.json says). A whole
system is the same with `"kind": "system"` and the changes it is made of in `with`.

A phone is one VioletOS and a list of changes, each a repository at one commit. Installing,
removing and going back all mean: build the system for another list, whole, from its sources.
Nothing on a phone is ever patched in place, so everything can be taken out again.

`build` never changes the checkout it is called from. It works in a clone of its own under
--work, puts the changes in one after the other, and says which two do not fit when git cannot
join them. The compilers then run without a network and without a view of the home folder
(sandbox-exec), and no change may touch what runs on this Mac, what lets a phone go back, its
keys, its lock or its permissions (`may_touch`). A list that was built before is not built again.

Violet Agent on the Mac runs this and reads its output, one JSON object a line, as it does with
tools/owner_os.py: {"pct", "step", "message"} as it goes, then the result, or {"error": why} and
exit status 1.
"""
import argparse
import fcntl
import hashlib
import json
import os
from pathlib import Path
import re
import shlex
import shutil
import signal
import subprocess
import sys
import time

ROOT = Path(__file__).resolve().parents[1]
FORMAT = 1
CATEGORIES = ("Looks", "Animations", "Gestures", "Fun", "Other")
# Each part of the phone holds one change: a second one for the same part takes its place.
# "other" is no part: any number of those fit side by side.
PARTS = ("look", "animations", "gestures", "volume", "keyboard", "home", "lock", "notifications", "sounds", "other")
LIMITS = {"name": 24, "line": 28, "text": 400, "news": 200}
# As many pictures as a page shows: phone.png, phone-2.png, phone-3.png.
PICTURES = 3
MAX_PATCH = 4 << 20
MAX_CHANGES = 16
TARGETS = ("qemu", "fogona")
REMOTE = "https://github.com/{repo}"
REPO = re.compile(r"[A-Za-z0-9](?:[A-Za-z0-9-]{0,38})/[A-Za-z0-9._-]{1,100}\Z")
COMMIT = re.compile(r"[0-9a-f]{40}\Z")
SIGN = re.compile(r"[a-z0-9]{1,24}\Z")
TOPIC = "violetos-change"
# How its picture is taken: what is done on the test phone first. Points of its 360 by 800 screen.
SHOW = re.compile(r"(?:open [a-z0-9-]{1,40}|tap \d{1,3} \d{1,3}|swipe \d{1,3} \d{1,3} \d{1,3} \d{1,3}(?: \d{2,4})?|pull \d{1,3} \d{1,3} \d{1,3} \d{1,3}|volume (?:up|down)|lock|home|wait \d(?:\.\d)?|hold \d{1,3} \d{1,3})\Z")

# What a change may touch: how the phone looks, moves, feels and sounds.
OPEN = ("apps/lib/violet/src/", "apps/lib/violet/marks/", "apps/lib/violet/fonts/", "apps/open/", "apps/launcher/",
        "runtime/open/", "runtime/protocol.rs", "system/compositor/", "services/audio/")
# And what in there it may not, with the reason the person gets to read.
BACK = "It changes how the phone goes back to an earlier system."
SAFE = "It changes the phone's lock, keys or permissions."
MAC = "It would run on the Mac that builds it."
GUARDED = {
    "apps/open/agent/": BACK, "apps/open/osstore/": BACK, "apps/open/settings/src/updates.rs": BACK,
    "apps/open/settings/src/fetch.rs": BACK, "apps/open/home/src/update_card.rs": BACK, "apps/open/home/src/mac_offer.rs": BACK,
    "apps/open/home/src/changed.rs": BACK, "apps/lib/violet/src/changes.rs": BACK, "apps/lib/violet/src/previous.rs": BACK,
    "apps/lib/violet/src/shop/worn.rs": BACK,
    "apps/lib/violet/src/http.rs": SAFE, "apps/lib/violet/src/credential_vault.rs": SAFE,
    "runtime/open/update.rs": BACK, "runtime/open/overlay.rs": BACK, "runtime/open/hotswap.rs": BACK, "runtime/open/appstore.rs": BACK,
    "runtime/open/trusted_ui.rs": SAFE, "runtime/open/policy.rs": SAFE, "runtime/open/lock.rs": SAFE, "runtime/open/manifest.rs": SAFE,
    "runtime/open/guard.rs": SAFE, "runtime/open/appkey.rs": SAFE, "runtime/open/entropy.rs": SAFE, "runtime/open/shield.rs": SAFE,
    "runtime/open/usb_serial.rs": SAFE, "runtime/open/memory.rs": SAFE, "runtime/open/vma.rs": SAFE, "runtime/open/elf.rs": SAFE,
    "system/compositor/trusted.rs": SAFE,
}
# Files a build runs, or that choose what it runs, wherever they are.
RUNS = re.compile(r"(?:^|/)(?:build\.rs|Makefile|\.cargo/.*|\.git.*|manifest\.txt)\Z|\.(?:py|sh|toml|lock|mjs|js|ld)\Z")


class Failed(Exception):
    """In words for the person; `fields` go with it (which two changes do not fit, ...)."""

    def __init__(self, why, **fields):
        super().__init__(why)
        self.fields = fields


def say(**fields):
    print(json.dumps(fields), flush=True)


def run(args, cwd=None, data=None, env=None, check=True):
    r = subprocess.run([str(a) for a in args], cwd=cwd, input=data, capture_output=True, env=env)
    if check and r.returncode:
        words = (r.stderr or r.stdout).decode(errors="replace").strip().splitlines()
        raise Failed(f"{Path(str(args[0])).name} could not do it: {words[-1] if words else r.returncode}")
    return r


def git(where, *args, data=None, check=True):
    # Nothing of the person's git setup takes part: no hooks, no filters, no signing, their name on nothing.
    env = {k: v for k, v in os.environ.items() if not k.startswith("GIT_")}
    env.update(GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null", GIT_TERMINAL_PROMPT="0", GIT_LFS_SKIP_SMUDGE="1",
               GIT_AUTHOR_NAME="OS Store", GIT_AUTHOR_EMAIL="store@violet.invalid", GIT_AUTHOR_DATE="1700000000 +0000",
               GIT_COMMITTER_NAME="OS Store", GIT_COMMITTER_EMAIL="store@violet.invalid", GIT_COMMITTER_DATE="1700000000 +0000")
    return run(["git", "-c", "core.hooksPath=/dev/null", "-C", where, *args], data=data, env=env, check=check)


# ---------------------------------------------------------------- a change

def patch_paths(patch):
    """Every path a patch reads or writes, in order. Raises for one that no build may see."""
    if len(patch) > MAX_PATCH:
        raise Failed(f"The change is larger than {MAX_PATCH >> 20} MB.")
    try:
        text = patch.decode()
    except UnicodeDecodeError:
        raise Failed("The change is not a patch git can read.") from None
    paths = []
    for line in text.splitlines():
        if line.startswith("diff --git "):
            m = re.fullmatch(r"diff --git a/(\S+) b/(\S+)", line)
            if not m:
                raise Failed("The change has a file name with a space or a quote in it.")
            paths += [m[1], m[2]]
        elif re.match(r"(?:rename|copy) (?:from|to) ", line):
            paths.append(line.split(" ", 2)[2])
        elif re.match(r"(?:old|new|deleted file|new file) mode ", line) and line.rsplit(" ", 1)[1] not in ("100644", "100755"):
            raise Failed("The change has a link in it, not only files.")
        elif line.startswith(("--- a/", "+++ b/")):
            paths.append(line[6:].split("\t")[0])
    if not paths:
        raise Failed("The change is empty.")
    out = list(dict.fromkeys(paths))
    for p in out:
        if p.startswith("/") or ".." in p.split("/") or "\\" in p or "//" in p:
            raise Failed(f"The change reaches outside VioletOS: {p}")
    return out


def may_touch(path):
    """None when a change may touch `path`, else why not."""
    if RUNS.search(path):
        return MAC
    if not path.startswith(OPEN):
        return "It changes a part of VioletOS that the store does not take."
    for guarded, why in GUARDED.items():
        if path == guarded or (guarded.endswith("/") and path.startswith(guarded)):
            return why
    return None


class Change:
    """What a repository says about itself, checked."""

    def __init__(self, about, patch, repo="", commit=""):
        self.repo, self.commit, self.patch = repo, commit, patch
        if not isinstance(about, dict) or about.get("violet") != FORMAT:
            raise Failed("violet.json is not one this store can read.")
        self.kind = about.get("kind", "change")
        if self.kind not in ("change", "system"):
            raise Failed('violet.json: "kind" is change or system.')
        for key, most in LIMITS.items():
            value = about.get(key, "")
            if not isinstance(value, str) or any(ord(c) < 32 for c in value):
                raise Failed(f'violet.json: "{key}" is one line of text.')
            if len(value) > most:
                raise Failed(f'violet.json: "{key}" has more than {most} letters.')
            setattr(self, key, value.strip())
        if not self.name or not self.line:
            raise Failed('violet.json needs a "name" and a "line".')
        self.category = about.get("category", "Other")
        if self.kind == "change" and self.category not in CATEGORIES:
            raise Failed(f'violet.json: "category" is one of {", ".join(CATEGORIES)}.')
        self.part = about.get("part", "other")
        if self.part not in PARTS:
            raise Failed(f'violet.json: "part" is one of {", ".join(PARTS)}.')
        self.sign = about.get("sign", "system")
        if not isinstance(self.sign, str) or not SIGN.match(self.sign):
            raise Failed('violet.json: "sign" is the name of one of the phone\'s signs.')
        self.origin = about.get("from", "")
        if self.origin and not (isinstance(self.origin, str) and REPO.match(self.origin)):
            raise Failed('violet.json: "from" is OWNER/REPO.')
        self.pictures = about.get("pictures", 1)
        if type(self.pictures) is not int or not 1 <= self.pictures <= PICTURES:
            raise Failed(f'violet.json: "pictures" is how many there are, 1 to {PICTURES}.')
        self.base = about.get("base", "")
        self.show = about.get("show", [])
        if not isinstance(self.show, list) or len(self.show) > 12 or not all(isinstance(s, str) and SHOW.match(s) for s in self.show):
            raise Failed('violet.json: "show" is up to 12 steps like "open music", "tap 180 400", "volume up", "wait 1".')
        self.members = about.get("with", [])
        if self.kind == "system":
            if not isinstance(self.members, list) or len(self.members) > MAX_CHANGES or \
                    not all(isinstance(m, dict) and REPO.match(str(m.get("repo", ""))) and COMMIT.match(str(m.get("commit", ""))) for m in self.members):
                raise Failed('violet.json: "with" is a list of {"repo", "commit"}.')
            if not self.members and patch is None:
                raise Failed("A system is made of changes, or brings one of its own.")
        elif patch is None:
            raise Failed("change.patch is missing.")
        self.paths = [] if patch is None else patch_paths(patch)
        for p in self.paths:
            if why := may_touch(p):
                raise Failed(f"{self.name} cannot be in the store. {why}", path=p)

    def entry(self, inside=""):
        """The line about it that the phone keeps (/etc/violet-changes.json)."""
        out = {"repo": self.repo, "commit": self.commit, "kind": self.kind, "name": self.name, "line": self.line,
               "sign": self.sign, "part": self.part, "category": self.category}
        if inside:
            out["in"] = inside
        return out


def read_folder(folder):
    folder = Path(folder)
    try:
        about = json.loads((folder / "violet.json").read_text())
    except FileNotFoundError:
        raise Failed(f"{folder} has no violet.json.") from None
    except ValueError:
        raise Failed("violet.json is not JSON.") from None
    patch = folder / "change.patch"
    return Change(about, patch.read_bytes() if patch.is_file() else None)


class Shelf:
    """The changes this Mac has fetched: one bare repository, everything in it named by its commit."""

    def __init__(self, folder, remote=REMOTE):
        self.folder, self.remote = Path(folder), remote
        if not (self.folder / "HEAD").is_file():
            self.folder.mkdir(parents=True, exist_ok=True)
            git(self.folder, "init", "--bare", "-q", ".")

    def show(self, commit, name):
        size = git(self.folder, "cat-file", "-s", f"{commit}:{name}", check=False)
        if size.returncode:
            return None
        if int(size.stdout) > MAX_PATCH:
            raise Failed(f"{name} is larger than {MAX_PATCH >> 20} MB.")
        return git(self.folder, "cat-file", "blob", f"{commit}:{name}").stdout

    def newest(self, repo):
        if not REPO.match(repo):
            raise Failed(f"{repo} is no repository.")
        r = git(self.folder, "ls-remote", self.remote.format(repo=repo), "HEAD", check=False)
        if r.returncode or not r.stdout:
            raise Failed(f"{repo} could not be found. Is this Mac online?")
        return r.stdout.decode().split()[0]

    def get(self, repo, commit):
        if not REPO.match(repo) or not COMMIT.match(commit):
            raise Failed("The list names a change that is no repository at a commit.")
        # git checks what it fetched against the commit's own hash: a repository cannot answer with something else.
        if git(self.folder, "cat-file", "-e", f"{commit}^{{commit}}", check=False).returncode:
            r = git(self.folder, "fetch", "-q", "--depth", "1", "--no-tags", self.remote.format(repo=repo), commit, check=False)
            if r.returncode:
                raise Failed(f"{repo} could not be fetched. Is this Mac online?")
        about = self.show(commit, "violet.json")
        try:
            return Change(json.loads(about or b"null"), self.show(commit, "change.patch"), repo.lower(), commit)
        except ValueError:
            raise Failed(f"{repo} has no violet.json that can be read.") from None


# ---------------------------------------------------------------- a list of them

def read_list(path):
    data = json.loads(Path(path).read_text() if path != "-" else sys.stdin.read())
    wanted = data.get("changes") if isinstance(data, dict) else None
    if not isinstance(wanted, list) or len(wanted) > MAX_CHANGES:
        raise Failed(f"The list holds up to {MAX_CHANGES} changes.")
    return [(str(c.get("repo", "")), str(c.get("commit", ""))) for c in wanted]


def gather(shelf, wanted):
    """The changes to put in, in order, with a system's own first, and what the phone keeps of them."""
    out, entries, system = [], [], None
    for repo, commit in wanted:
        c = shelf.get(repo, commit)
        if c.kind == "system":
            if system:
                raise Failed(f"A phone is one system: {system.name} or {c.name}.", conflict=[system.name, c.name])
            system = c
            entries.insert(0, c.entry())
            inner = [shelf.get(m["repo"], m["commit"]) for m in c.members]
            if any(m.kind == "system" for m in inner):
                raise Failed(f"{c.name} has another system in it.")
            out = ([c] if c.patch is not None else []) + inner + out
            entries[1:1] = [m.entry(c.repo) for m in inner]
        else:
            out.append(c)
            entries.append(c.entry())
    held = {}
    for c in out:
        if c.part != "other" and c.kind != "system":
            if c.part in held:
                raise Failed(f"{held[c.part].name} and {c.name} change the same part of the phone.", conflict=[held[c.part].name, c.name])
            held[c.part] = c
    return out, {"violet": FORMAT, "changes": entries}


def list_id(about):
    """The same for the same list, on every Mac and phone."""
    return hashlib.sha256("\n".join(f"{c['repo']}@{c['commit']}" for c in about["changes"]).encode()).hexdigest()[:16]


def build_key(base, target, version, about, skip=""):
    return hashlib.sha256(json.dumps([FORMAT, base, target, version, list_id(about), skip]).encode()).hexdigest()[:24]


# ---------------------------------------------------------------- putting it together

def released(source, number):
    """The source of VioletOS `number` in a clone that is the Mac's own (nobody works in it): its tag, fetched when it is
    not there yet. 0: the newest."""
    tag = f"refs/tags/os-v{number}"
    there = git(source, "rev-parse", "-q", "--verify", f"{tag}^{{commit}}", check=False) if number else None
    if there is not None and not there.returncode:
        return there.stdout.decode().strip()
    r = git(source, "fetch", "-q", "--depth", "1", "--no-tags", "origin", tag if number else "refs/heads/main", check=False)
    if r.returncode:
        raise Failed(f"The source of VioletOS {number} could not be fetched. Is this Mac online?" if number else "VioletOS could not be fetched. Is this Mac online?")
    commit = git(source, "rev-parse", "FETCH_HEAD^{commit}").stdout.decode().strip()
    if number:
        git(source, "update-ref", tag, commit)
    git(source, "checkout", "-q", "--force", "--detach", commit)  # (this tool too, from the next time on)
    return commit


def clone(source, work):
    """A clone of our own, its files linked on the same disk, never the checkout someone works in."""
    tree = work / "tree"
    if not (tree / ".git").exists():
        tree.parent.mkdir(parents=True, exist_ok=True)
        run(["git", "clone", "-q", "--no-checkout", "--no-tags", "--local", str(source), str(tree)])
    return tree


def phone_files(source, tree):
    """The phone's own firmware, which is no part of VioletOS and lies beside the primary checkout (tools/fogona_firmware.py):
    the clone looks for it in itself, so it is shown there. Where it is, or nothing."""
    common = Path(git(source, "rev-parse", "--path-format=absolute", "--git-common-dir").stdout.decode().strip())
    there, here = common.parent / "build/moto-fogona", tree / "build/moto-fogona"
    if there.is_dir() and not here.exists():
        here.parent.mkdir(parents=True, exist_ok=True)
        here.unlink(missing_ok=True)
        here.symlink_to(there.resolve())
    return there.resolve() if there.is_dir() else None


def apply(tree, c, touched):
    """The change in a tree, staged. `touched`: who changed which file before it."""
    r = git(tree, "apply", "--3way", "--index", "--whitespace=nowarn", "-", data=c.patch, check=False)
    if r.returncode:
        git(tree, "reset", "-q", "--hard")
        others = list(dict.fromkeys(touched[p] for p in c.paths if p in touched))
        if others:
            raise Failed(f"{c.name} and {others[0]} change the same place, so they do not fit together.", conflict=[others[0], c.name])
        raise Failed(f"{c.name} was made for another VioletOS and does not fit this one.", conflict=[c.name])
    # What a patch says it touches is what git says it touched.
    for p in git(tree, "diff", "--cached", "--name-only", "-z").stdout.decode().split("\0"):
        if p and (why := may_touch(p)):
            raise Failed(f"{c.name} cannot be put in. {why}", path=p)
    touched.update({p: c.name for p in c.paths})


def compose(source, work, base, changes, about):
    """The base with the changes in it, checked out in the clone. Its commit."""
    tree = clone(source, work)
    if git(tree, "cat-file", "-e", f"{base}^{{commit}}", check=False).returncode:
        git(tree, "fetch", "-q", "--no-tags", str(source), base)
    git(tree, "reset", "-q", "--hard")
    git(tree, "clean", "-fdq")  # (not what is ignored: the build's caches stay)
    git(tree, "checkout", "-q", "--force", "--detach", base)
    git(tree, "clean", "-fdq")
    touched = {}
    for c in changes:
        if c.patch is None:
            continue
        apply(tree, c, touched)
        git(tree, "commit", "-q", "--allow-empty", "-m", c.name)
    # (also of no change at all: the phone then knows that it is back at Violet as it came)
    about = dict(about, id=list_id(about), base=base)
    (tree / "image/changes.json").write_text(json.dumps(about, separators=(",", ":"), ensure_ascii=False) + "\n")
    git(tree, "add", "image/changes.json")
    git(tree, "commit", "-q", "-m", "What this system is made of")
    return git(tree, "rev-parse", "HEAD").stdout.decode().strip()


# ---------------------------------------------------------------- building

TOOLS = ("rustc", "cargo", "clang", "cmake", "ninja", "dtc", "python3", "python3.12", "make", "git")


def toolchain_folders(tree):
    """What of the home folder the compilers need to read: where they and their caches are, nothing else."""
    home, out = Path.home().resolve(), [tree]
    for k in ("RUSTUP_HOME", "CARGO_HOME", "ANDROID_NDK_HOME", "VIOLET_TOOLCHAIN", "VIOLET_TOOLCHAIN_DIR"):
        if os.environ.get(k):
            out.append(Path(os.environ[k]).resolve())
    named = [os.environ.get(k) for k in ("VIOLET_HOST_PYTHON", "VIOLET_HOST_PYTHON312", "RUSTC", "CARGO")] + [shutil.which(t) for t in TOOLS] \
        + [sys.executable, tree / "build/sel4/venv/bin/python3"]
    for tool in filter(None, named):
        # The folder it is called from, and where the link there leads (a venv, a toolchain).
        for p in (Path(tool), Path(tool).resolve()):
            out += [p.parent, p.parent.parent]
            # (Violet Agent carries all of them, half in its Helpers and half in its Resources)
            out += [a / "Contents" for a in p.parents if a.suffix == ".app"]
    for d in (".rustup", ".cargo/bin", ".cargo/registry", ".local/share/uv/python", "Library/Android/sdk"):
        out.append(home / d)
    return list(dict.fromkeys(p for p in out if p.exists() and p != home and p not in home.parents))


def profile(tree, out, reads):
    """The Seatbelt profile the compilers run in: no network, nothing of the person's, and nothing written but the build."""
    q = lambda p: json.dumps(str(Path(p).resolve()))
    writes = [tree, out, "/private/tmp", "/private/var/folders", "/dev"]
    cargo = os.environ.get("CARGO_HOME")
    if cargo:
        writes.append(cargo)  # (its registry's lock files)
    return "\n".join([
        "(version 1)", "(allow default)", "(deny network*)", '(allow network* (local unix-socket) (remote unix-socket))',
        f"(deny file-read-data (subpath {q(Path.home())}))",
        "(allow file-read-data " + " ".join(f"(subpath {q(p)})" for p in [*reads, out]) + ")",
        f"(allow file-read-data (literal {q(Path.home())}))",
        "(deny file-write* (subpath \"/\"))",
        "(allow file-write* " + " ".join(f"(subpath {q(p)})" for p in writes) + ")",
    ])


STEPS = ("fetch", "build", "start", "phone")
BUILD_LINES = {
    "qemu": ((r"\[(\d+)/(\d+)\]", 22, "Building the kernel"), (r"\s+Compiling (?:violet|home|settings) ", 34, "Building the apps"),
             (r"open apps image:", 74, "Putting the system together"), (r"qemu-aarch64: kernel", 78, "Putting the system together")),
}


def stream(command, cwd, env, log_path, seen, changed=True):
    """Run a build, its lines to `seen` and a log; its last words when it fails. Ending this ends it. `changed`: somebody's
    change is in what is built, so what the compiler does not take is theirs."""
    child = subprocess.Popen([str(c) for c in command], cwd=cwd, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.PIPE,
                             stderr=subprocess.STDOUT, start_new_session=True)

    def stop(number, _frame):
        raise SystemExit(128 + number)

    before = [(n, signal.signal(n, stop)) for n in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)]
    tail, errors, theirs, skipped = [], [], False, False
    try:
        with open(log_path, "wb") as log, child.stdout:
            for raw in child.stdout:
                log.write(raw)
                line = raw.decode(errors="replace").rstrip()
                if line.strip():
                    tail = [*tail[-11:], line.strip()]
                    if re.match(r"error(\[E\d+\])?:", line) and len(errors) < 4:
                        errors.append(line.strip())
                    # (what a compiler says of a source; a crate that cannot be fetched is the Mac's trouble)
                    theirs |= bool(re.search(r"^error\[E\d+\]:|could not compile|aborting due to|\.(?:c|h|S|rs):\d+(?::\d+)?: (?:fatal )?error:", line))
                    # (the image is made without the apps when they do not compile: no system anyone wants)
                    skipped |= line.startswith("skipping the Rust apps")
                    seen(line)
            status = child.wait()
    finally:
        if child.poll() is None:
            os.killpg(child.pid, signal.SIGKILL)
            child.wait()
        for number, handler in before:
            signal.signal(number, handler)
    if status or skipped:
        # (for whoever made it, on the Mac; the phone gets the sentence)
        why = "It does not build with this VioletOS. Whoever made it has to bring it up to date." if theirs and changed else \
            "Your Mac could not build it. The log of Violet Agent there says why."
        raise Failed(why, log=str(log_path), said=" ".join(errors or tail[-3:])[:600])


def build_env(target, version, skip, work):
    env = {k: v for k, v in os.environ.items() if not k.startswith(("GIT_", "VIOLET_SIGN", "VIOLET_RELEASE", "VIOLET_DEV_KEY"))}
    # (the build applies its kernel patches with git, which must not look for the person's settings)
    env.update(PYTHONUNBUFFERED="1", CARGO_NET_OFFLINE="true", GIT_CONFIG_GLOBAL="/dev/null", GIT_CONFIG_SYSTEM="/dev/null")
    if version:
        env["VIOLET_SYSTEM_VERSION"] = str(version)
    if skip:
        env["VIOLET_OPEN_SKIP"] = skip
    if target == "qemu":
        env["VIOLET_EMULATOR_STUDIO_DEFAULT"] = "1"
    # (what was compiled before is kept in the clone: Violet Agent's own place for it is not the compilers' to write to)
    env.pop("VIOLET_CAS_DIR", None)
    # (and crates in a place of their own where the Mac has none for builds: the ones Violet Agent brings cannot be added to)
    env.setdefault("CARGO_HOME", str(work / "cargo-home"))
    return env


def command_for(tree, target, version, out):
    """The base's own build, as anyone runs it from its checkout."""
    if target == "qemu":
        return [tree / "build/sel4/venv/bin/python3", tree / "targets/qemu64/stack.py", "--out", out]
    return [sys.executable, tree / "tools/owner_os.py", "build", "--version", str(version), "--out", out]


def warm(tree, work, target, version, out, env):
    """The first build in the clone: the base as it is, with a network, so that its tools, crates and
    caches are there for the builds without one. Nobody's change is in it."""
    say(pct=3, step="build", message="Getting this Mac ready, once")
    plain = {k: v for k, v in env.items() if k != "CARGO_NET_OFFLINE"}
    # (make knows no program with a space in its path, and Violet Agent's own Python has one)
    python = work / "bin/python3"
    python.parent.mkdir(exist_ok=True)
    python.unlink(missing_ok=True)
    python.symlink_to(sys.executable)
    make = ["make", f"PYTHON={python}"]
    stream([*make, "setup", "build/open-toolchain/aarch64/sysroot/lib/libc.a"], tree, plain, work / "warm.log", lambda line: None, False)
    # (`make qemu-image` also fetches the pinned sources a build is made with: kernel, BearSSL, dtc)
    stream([*make, "qemu-image"] if target == "qemu" else command_for(tree, target, version, out), tree, plain, work / "warm.log", lambda line: None, False)


def ready_for(tree, base):
    """What a Mac that is ready was made ready for: which tools build, where their crates are kept, and which crates the
    base names. With others the first build has to fetch again."""
    locks = git(tree, "ls-tree", "-r", base, "--", "apps").stdout.decode().splitlines()
    kept = [os.environ.get(k, "") for k in ("CARGO_HOME", "RUSTUP_HOME", "VIOLET_TOOLCHAIN_DIR")] + [shutil.which("cargo") or ""]
    return hashlib.sha256("\n".join(kept + [l for l in locks if l.endswith("/Cargo.lock")]).encode()).hexdigest()[:24]


OUT = {"qemu": "build/sel4/qemu-aarch64", "fogona": "build/sel4/fogona-owner"}
FILES = {"qemu": ("initfs.cpio", "qemu64.bin", "qemu64.json"), "fogona": ("owner-os.img",)}


def built(folder, target):
    return folder.is_dir() and (folder / "system.json").is_file() and all((folder / f).is_file() for f in FILES[target])


def result(folder, target, cached):
    about = json.loads((folder / "system.json").read_text())
    return dict(about, cached=cached, files={f: str(folder / f) for f in FILES[target]})


def make(source, work, base, wanted, target, version, skip="", remote=REMOTE, start=True, keep=12):
    work = Path(work).resolve()
    work.mkdir(parents=True, exist_ok=True)
    with (work / "lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            raise Failed("Another system is being built. Try again when it is done.") from None
        say(pct=1, step="fetch", message="Getting the changes")
        changes, about = gather(Shelf(work / "changes.git", remote), wanted)
        key = build_key(base, target, version, about, skip)
        folder = work / "systems" / key
        if built(folder, target):
            os.utime(folder)
            return result(folder, target, True)
        tree = clone(source, work)
        env = build_env(target, version, skip, work)
        files = phone_files(source, tree) if target == "fogona" else None
        if target == "fogona" and not files:
            raise Failed("This Mac does not have your phone’s firmware files, so it can only build for the emulator (targets/moto-g-play-2024/README.md).")
        out = tree / OUT[target]  # (where the build before it left its caches)
        out.mkdir(parents=True, exist_ok=True)
        if git(tree, "cat-file", "-e", f"{base}^{{commit}}", check=False).returncode:
            git(tree, "fetch", "-q", "--no-tags", str(source), base)
        mark, now = work / f"warm-{target}", ready_for(tree, base)
        if not mark.is_file() or mark.read_text().strip() != now:
            compose(source, work, base, [], {"changes": []})
            shutil.rmtree(out / "upstream", ignore_errors=True)
            warm(tree, work, target, version, out, env)
            mark.write_text(now + "\n")
        say(pct=8, step="fetch", message="Putting them together")
        commit = compose(source, work, base, changes, about)
        out.mkdir(parents=True, exist_ok=True)
        last, lacks = [12], []
        # (other compilers than the last time make the kernel anew, and its sources are prepared only once)
        shutil.rmtree(out / "upstream", ignore_errors=True)
        say(pct=12, step="build", message="Building your system")

        def seen(line):
            for pattern, pct, message in BUILD_LINES.get(target, ()):
                if re.match(pattern, line) and pct > last[0]:
                    last[0] = pct
                    say(pct=pct, step="build", message=message)
            if line.startswith("{"):  # tools/owner_os.py speaks for itself
                try:
                    o = json.loads(line)
                except ValueError:
                    return
                lacks.extend(o.get("warnings") or [])  # (what the phone will be without: its files are not on this Mac)
                if isinstance(o.get("pct"), int) and 12 + o["pct"] * 66 // 100 > last[0]:
                    last[0] = 12 + o["pct"] * 66 // 100
                    say(pct=last[0], step="build", message=o.get("message", ""))

        command = command_for(tree, target, version, out)
        box = work / "build.sb"
        box.write_text(profile(tree, work, [*toolchain_folders(tree), *([files] if files else [])]))
        if sys.platform == "darwin":
            command = ["/usr/bin/sandbox-exec", "-f", box, *command]
        stream(command, tree, env, work / "build.log", seen)
        if target == "qemu" and start:
            say(pct=80, step="start", message="Checking that it starts")
            starts(tree, out, work)
        part = folder.with_suffix(".part")
        shutil.rmtree(part, ignore_errors=True)
        part.mkdir(parents=True)
        for f in FILES[target]:
            run(["cp", "-c", out / f, part / f], check=False)
            if not (part / f).is_file():
                shutil.copyfile(out / f, part / f)
        (part / "system.json").write_text(json.dumps(dict(id=list_id(about), key=key, base=base, commit=commit, target=target,
                                                          version=version, changes=about["changes"], warnings=lacks)))
        shutil.rmtree(folder, ignore_errors=True)
        part.rename(folder)
        old = sorted((p for p in (work / "systems").iterdir() if p.suffix != ".part"), key=lambda p: p.stat().st_mtime)
        for p in old[:-keep]:
            shutil.rmtree(p, ignore_errors=True)
        return result(folder, target, False)


# ---------------------------------------------------------------- does it start

EYE = r'''
import mmap, os, struct, sys, time, zlib
ram = open(sys.argv[1], "r+b")
import json
log = mmap.mmap(ram.fileno(), 0x10000, offset=0x49220000 - 0x40000000)
sound = mmap.mmap(ram.fileno(), 0x4000, offset=0x49204000 - 0x40000000)
low = mmap.mmap(ram.fileno(), 0x4000, offset=0x49000000 - 0x40000000)
word = lambda m, i: struct.unpack_from("<I", m, 4 * i)[0]
put = lambda m, i, v: struct.pack_into("<I", m, 4 * i, v)
def touch(x, y): os.write(1, bytes([9, x >> 4, y >> 4, ((x & 15) << 4) | (y & 15), 1, 1]))
def lift(): os.write(1, bytes(6))
def do(what, *a):
    if what == "wait": time.sleep(a[0])
    elif what == "tap": touch(a[0], a[1]); time.sleep(a[2] / 1000); lift()
    elif what == "drag":
        n = max(2, a[4] // 16)
        for i in range(n + 1): touch(a[0] + (a[2] - a[0]) * i // n, a[1] + (a[3] - a[1]) * i // n); time.sleep(a[4] / 1000 / n)
        if a[5] < 0:
            for _ in range(6): touch(a[2], a[3]); time.sleep(.05)
        else: time.sleep(a[5] / 1000); lift()
    elif what == "volume": put(sound, 0, a[0]); time.sleep(.09); put(sound, 0, 0)
    elif what == "power":
        p = 0x2000 // 4
        put(low, p + 17, 1); put(low, p + 18, word(low, p + 18) + 1); put(low, p + 13, word(low, p + 13) | 1); time.sleep(.09); put(low, p + 17, 0)
screen = mmap.mmap(ram.fileno(), 720 * 1600 * 4, offset=0x79450000 - 0x40000000, prot=mmap.PROT_READ)
def text():
    n = struct.unpack_from("<I", log, 4)[0]
    data = bytes(log[8:4096])
    return (data[:n] if n <= len(data) else data[n % len(data):] + data[:n % len(data)]).decode(errors="replace")
end, seen, ready = time.monotonic() + float(os.environ["EYE_SECONDS"]), "", 0
while time.monotonic() < end:
    t = text()
    if t not in seen:
        seen = (seen + t)[-400000:]
    if "home: ready" in seen and not ready:
        ready = time.monotonic()
    if ready and time.monotonic() - ready > 2.5:
        break
    time.sleep(.03)
else:
    print("no home. The last it said:\n" + seen[-3000:], file=sys.stderr)
    sys.exit(3)
# A page with something on it, not one colour: Home drew itself.
raw = bytes(screen)
if len({raw[i:i + 3] for i in range(0, len(raw), 4096 + 4)}) < 3:
    print("empty", file=sys.stderr)
    sys.exit(4)
if os.environ.get("EYE_PICTURE"):
    for step in json.loads(os.environ.get("EYE_STEPS", "[]")): do(*step)
    raw = bytes(screen)
    rows = bytearray()
    for y in range(0, 1600, 2):  # (each pixel the mean of the four under it)
        a, b, line = raw[y * 2880:(y + 1) * 2880], raw[(y + 1) * 2880:(y + 2) * 2880], bytearray(1080)
        for c in range(3): line[2 - c::3] = bytes((p + q + r + s + 2) >> 2 for p, q, r, s in zip(a[c::8], a[c + 4::8], b[c::8], b[c + 4::8]))
        rows += b"\0" + line
    c = lambda t, d: struct.pack(">I", len(d)) + t + d + struct.pack(">I", zlib.crc32(t + d))
    open(os.environ["EYE_PICTURE"], "wb").write(b"\x89PNG\r\n\x1a\n" + c(b"IHDR", struct.pack(">IIBBBBB", 360, 800, 8, 2, 0, 0, 0))
                                                + c(b"IDAT", zlib.compress(bytes(rows), 9)) + c(b"IEND", b""))
'''


def steps(show, cpio):
    """`show` as what a finger and the keys do, in the screen's own pixels."""
    sys.path.insert(0, str(ROOT / "targets/qemu"))
    import home_grid
    names, out = home_grid.apps(cpio, studio=True), []
    for s in show:
        w = s.split()
        if w[0] == "open":
            if w[1] not in names:
                raise Failed(f'violet.json: "{s}": Home has no {w[1]}. It has {", ".join(names)}.')
            x, y = home_grid.icon(names.index(w[1]), names)
            if y > 1300:  # (a slow drag, the finger still at its end: Home is moved by exactly that much)
                up = min(y - 800, home_grid.max_scroll(names))
                y -= up
                while up > 0:
                    d = min(up, 900)
                    out.append(["drag", 360, 1200, 360, 1200 - d - 20, 500, 400])
                    up -= d
            out += [["tap", x, y, 60], ["wait", 1.6]]
        elif w[0] in ("tap", "hold"):
            out += [["tap", 2 * int(w[1]), 2 * int(w[2]), 900 if w[0] == "hold" else 60], ["wait", .7]]
        elif w[0] == "swipe":
            out += [["drag", *(2 * int(v) for v in w[1:5]), int(w[5]) if len(w) > 5 else 250, 0], ["wait", .7]]
        elif w[0] == "pull":  # (the finger stays where it is: the picture shows what it holds)
            out += [["drag", *(2 * int(v) for v in w[1:5]), 420, -1], ["wait", .4]]
        elif w[0] == "volume":
            out += [["volume", 1 if w[1] == "up" else 2], ["wait", .35]]
        elif w[0] == "lock":
            out += [["power"], ["wait", 1], ["power"], ["wait", 1.2]]
        elif w[0] == "home":
            out += [["drag", 360, 1590, 360, 900, 160, 0], ["wait", .9]]
        else:
            out.append(["wait", float(w[1])])
    return out


def starts(tree, image, work, picture=None, show=(), seconds=45):
    """Boot the system without a window, on a disk of its own, until Home has drawn itself; then do what `show`
    says and take the picture."""
    (work / "eye.py").write_text(EYE)
    # (a shell in between: Violet Agent's own Python has a space in its path, which a first line cannot say)
    eye = work / "eye"
    eye.write_text(f"#!/bin/sh\nexec {shlex.quote(sys.executable)} {shlex.quote(str(work / 'eye.py'))} \"$@\"\n")
    eye.chmod(0o755)
    disk = work / "start.disk"
    for f in (disk, Path(str(disk) + ".packages"), Path(str(disk) + ".rootkey")):
        f.unlink(missing_ok=True)
    doing = steps(show, (Path(image) / "initfs.cpio").read_bytes()) if show else []
    # (the emulator Violet Agent brings, where the Mac has none of its own)
    inside = [str(a / "Contents/Helpers/emulator") for a in Path(sys.executable).parents if a.suffix == ".app"]
    env = dict(os.environ, VIOLET_ARCH="aarch64", VIOLET_EMULATOR_DISK=str(disk), EYE_SECONDS=str(seconds), EYE_STEPS=json.dumps(doing),
               PATH=os.pathsep.join([*inside, os.environ.get("PATH", "")]))
    if picture:
        env["EYE_PICTURE"] = str(picture)
    code = ("import sys; sys.path.insert(0, sys.argv[1]); import run; from pathlib import Path; "
            "run.IMAGES['aarch64'] = Path(sys.argv[2]); raise SystemExit(run.main(sys.argv[3]))")
    r = subprocess.run([sys.executable, "-c", code, str(tree / "tools"), str(image), str(eye)], cwd=tree, env=env, capture_output=True,
                       timeout=seconds + 90)
    (work / "start.log").write_bytes(r.stdout + r.stderr)
    if r.returncode:
        raise Failed("The system does not start, so it was not put on your phone.", log=str(work / "start.log"))


# ---------------------------------------------------------------- making one

def pack(checkout, folder, base=None):
    """change.patch in `folder` from what is different in a checkout: its commits since `base` and its edits."""
    checkout, folder = Path(checkout).resolve(), Path(folder)
    base = base or git(checkout, "merge-base", "HEAD", "origin/main").stdout.decode().strip()
    index = folder / ".index"
    folder.mkdir(parents=True, exist_ok=True)
    env = dict(os.environ, GIT_INDEX_FILE=str(index.resolve()))
    try:
        # (an index of its own: new files count too, and the checkout's own index is left alone)
        run(["git", "-C", checkout, "read-tree", "HEAD"], env=env)
        run(["git", "-C", checkout, "add", "-A", "--", *(p.rstrip("/") for p in OPEN if (checkout / p).exists())], env=env)
        patch = run(["git", "-C", checkout, "diff", "--cached", "--binary", "--no-ext-diff", "--no-textconv", "--full-index", base,
                     "--", *(p.rstrip("/") for p in OPEN)], env=env).stdout
    finally:
        index.unlink(missing_ok=True)
        Path(str(index) + ".lock").unlink(missing_ok=True)
    for p in patch_paths(patch):
        if why := may_touch(p):
            raise Failed(f"This cannot go into the store. {why}", path=p)
    (folder / "change.patch").write_bytes(patch)
    return {"base": base, "files": sorted(set(patch_paths(patch))), "bytes": len(patch)}


def head(checkout):
    return git(checkout, "rev-parse", "HEAD").stdout.decode().strip()


def mod(source, into, base, repo="", commit="", work=None, remote=REMOTE):
    """A VioletOS of its own to change, with the change of `repo` in it when one is named."""
    into = Path(into).resolve()
    if into.exists() and any(into.iterdir()):
        raise Failed(f"{into} is there already.")
    into.parent.mkdir(parents=True, exist_ok=True)
    git(into.parent, "clone", "-q", "--shared", "--no-checkout", source, into)
    git(into, "checkout", "-q", "--detach", base)
    out = {"folder": str(into), "base": base}
    if repo:
        shelf = Shelf(Path(work) / "changes.git", remote)
        c = shelf.get(repo, commit or shelf.newest(repo))
        members = [shelf.get(m["repo"], m["commit"]) for m in c.members]
        for one in [*([c] if c.patch is not None else []), *members]:
            apply(into, one, {})
            git(into, "commit", "-q", "--allow-empty", "-m", one.name)
        out.update(repo=c.repo, commit=c.commit, name=c.name, line=c.line, text=c.text, category=c.category, part=c.part, sign=c.sign,
                   files=c.paths, show=c.show)
    # (what the person's change starts from, for `save`)
    git(into, "tag", "-f", "os-store-base", base)
    return out


def safe(name):
    return re.sub(r"-+", "-", re.sub(r"[^a-z0-9]+", "-", name.lower())).strip("-")[:40] or "change"


def signs():
    """The signs the store can draw (tools/render_signs.mjs): one of these stands before every change."""
    d = (ROOT / "apps/lib/violet/marks/signs-76.bin").read_bytes()
    n, at, out = int.from_bytes(d[4:6], "little"), 6, []
    for _ in range(n):
        size = d[at]
        out.append(d[at + 1:at + 1 + size].decode())
        at += 1 + size
        at += 14 + 2 * int.from_bytes(d[at + 10:at + 12], "little")
        at += 4 + int.from_bytes(d[at:at + 4], "little")
    return out


def describe(folder, **words):
    """The words of violet.json in `folder` changed, and checked."""
    if words.get("sign") and words["sign"] not in signs():
        raise Failed(f'There is no sign "{words["sign"]}". There are: {", ".join(signs())}.')
    path = Path(folder) / "violet.json"
    about = json.loads(path.read_text()) if path.is_file() else {"violet": FORMAT, "kind": "change"}
    about.update({k: v for k, v in words.items() if v is not None})
    patch = Path(folder) / "change.patch"
    change = Change(about, patch.read_bytes() if patch.is_file() else None)
    path.write_text(json.dumps(about, indent=2, ensure_ascii=False) + "\n")
    return change


def save(checkout, made, base=None, **words):
    """What is different in a checkout as a change of the person's: <made>/<its name>."""
    if not base and not git(checkout, "rev-parse", "-q", "--verify", "refs/tags/os-store-base", check=False).returncode:
        base = git(checkout, "rev-parse", "os-store-base").stdout.decode().strip()
    folder = Path(made).resolve() / safe(words.get("name") or "")
    new = not folder.exists()
    try:
        packed = pack(checkout, folder, base)
        c = describe(folder, base=packed["base"], **words)
    except Failed:
        if new:
            shutil.rmtree(folder, ignore_errors=True)
        raise
    return {"id": folder.name, "folder": str(folder), "name": c.name, "files": packed["files"], "bytes": packed["bytes"]}


def system(made, words, members):
    """A whole system of changes that are in the store: <made>/<its name>."""
    folder = Path(made).resolve() / safe(words.get("name") or "")
    folder.mkdir(parents=True, exist_ok=True)
    refs = []
    for m in members:
        repo, _, commit = m.partition("@")
        refs.append({"repo": repo.lower(), "commit": commit})
    try:
        c = describe(folder, kind="system", **{"with": refs}, **words)
    except Failed:
        if not (folder / "violet.json").is_file():
            shutil.rmtree(folder, ignore_errors=True)
        raise
    return {"id": folder.name, "folder": str(folder), "name": c.name}


def picture_names(n):
    """The files of `n` pictures, in order."""
    return ["phone.png", *(f"phone-{i}.png" for i in range(2, n + 1))]


README = """# {name}

{line}

{text}

{pictures}

A change for [VioletOS]({violet}), made with Violet. Install it from the OS Store on a Violet phone.

`violet.json` says what it is, `change.patch` is the change itself. To mod it, open it in the OS Store and tap Mod.
"""


def commit_folder(folder, message):
    """The folder of a change as a repository of its own, at one commit. Nobody's name or address is in it."""
    folder = Path(folder)
    if not (folder / ".git").exists():
        git(folder, "init", "-q", "-b", "main", ".")
    about = read_folder(folder)
    pictures = picture_names(about.pictures)
    shown = " ".join(f'<img src="{p}" width="240" alt="{about.name} on a Violet phone">' for p in pictures)
    (folder / "README.md").write_text(README.format(name=about.name, line=about.line, text=about.text, pictures=shown, violet="https://github.com/Immortal-Protocols/VioletOS"))
    git(folder, "add", "-A", "--", *(f for f in ("violet.json", "change.patch", "README.md", *pictures) if (folder / f).is_file()))
    # (a picture that was taken away goes out of the repository too)
    if gone := [p for p in git(folder, "ls-files", "-z").stdout.decode().split("\0") if p.startswith("phone") and p not in pictures]:
        git(folder, "rm", "-q", "--cached", "--", *gone)
    if git(folder, "diff", "--cached", "--quiet", check=False).returncode or git(folder, "rev-parse", "-q", "--verify", "HEAD", check=False).returncode:
        git(folder, "commit", "-q", "--allow-empty", "-m", message)
    return head(folder)


def summary(folder):
    """What the phone shows of something made here."""
    folder = Path(folder)
    about, c = json.loads((folder / "violet.json").read_text()), read_folder(folder)
    state = known(folder)
    patch = folder / "change.patch"
    return {"id": folder.name, "kind": c.kind, "name": c.name, "line": c.line, "text": c.text, "category": c.category, "part": c.part, "sign": c.sign,
            "size": patch.stat().st_size if patch.is_file() else 0, "when": int((patch if patch.is_file() else folder / "violet.json").stat().st_mtime),
            "from": about.get("from", ""), "repo": state.get("repo", ""), "commit": state.get("commit", ""),
            # (what this Mac can already build a phone with: `prepare` put it on the shelf as made/<id>)
            "here": state.get("here", ""),
            "picture": str(folder / "phone.png") if (folder / "phone.png").is_file() else "",
            "pictures": [{"name": p, "path": str(folder / p)} for p in picture_names(c.pictures) if (folder / p).is_file()]}


def made_here(made):
    out = []
    for folder in sorted(Path(made).iterdir()) if Path(made).is_dir() else []:
        try:
            out.append(summary(folder))
        except (Failed, OSError, ValueError):
            continue  # (half written, or none of ours)
    return sorted(out, key=lambda m: -m["when"])


def prepare(folder, source, work, base, version=0, skip="", remote=REMOTE):
    """Read it, build it, try it on a test phone and photograph it: then its page is ready to be looked over."""
    folder, work = Path(folder).resolve(), Path(work).resolve()
    work.mkdir(parents=True, exist_ok=True)
    say(pct=2, step="read", message="Reading the code")
    for old in folder.glob("shot-*.png"):  # (taken for a page that was never kept)
        old.unlink()
    c = read_folder(folder)
    commit = commit_folder(folder, c.name)
    shelf = Shelf(work / "changes.git", remote)
    git(shelf.folder, "fetch", "-q", "--no-tags", folder, commit)
    made = make(source, work, base, [("made/" + folder.name, commit)], "qemu", version, skip, remote, start=False)
    if made["cached"] and summary(folder)["here"] == commit and (folder / "phone.png").is_file():
        return dict(summary(folder), page=True)  # (nothing of it is new since its picture was taken)
    say(pct=82, step="start", message="Trying it on a test phone")
    picture = folder / "phone.png"
    fresh = work / "phone.png"
    fresh.unlink(missing_ok=True)
    starts(work / "tree", Path(made["files"]["initfs.cpio"]).parent, work, fresh, c.show)
    say(pct=96, step="record", message="Recording how it looks")
    if not fresh.is_file():
        raise Failed("Its picture could not be taken.")
    shutil.move(fresh, picture)
    # (the others show the change as it was before: they are taken again, each as it was)
    for name in picture_names(c.pictures)[1:]:
        if (show := known(folder).get("took", {}).get(name)) is not None:
            photograph(work / "tree", Path(made["files"]["initfs.cpio"]).parent, work, folder / name, show)
    here = commit_folder(folder, c.name)
    git(shelf.folder, "fetch", "-q", "--no-tags", folder, here)
    remember(folder, here=here, built=made["key"])
    return dict(summary(folder), page=True)


def photograph(tree, image, work, to, show):
    """One picture of a test phone after `show`, at `to`."""
    fresh = work / "shot.png"
    fresh.unlink(missing_ok=True)
    starts(tree, image, work, fresh, show)
    if not fresh.is_file():
        raise Failed("The picture could not be taken.")
    shutil.move(fresh, to)


def shoot(folder, source, work, base, opened="", version=0, skip="", remote=REMOTE):
    """One more picture of something made here: its system, built already, started on a test phone with `opened` in front
    (nothing: Home). It lies beside the others until the page is kept with it (`keep_pictures`)."""
    folder, work = Path(folder).resolve(), Path(work).resolve()
    show = [f"open {opened}"] if opened else []
    if not all(SHOW.match(s) for s in show):
        raise Failed("That is no application of the phone.")
    state = known(folder)
    system = work / "systems" / str(state.get("built") or "none")
    if not built(system, "qemu"):
        if not state.get("here"):
            raise Failed("Get it ready first: it was not built yet.")
        done = make(source, work, base, [("made/" + folder.name, state["here"])], "qemu", version, skip, remote, start=False)
        system = Path(done["files"]["initfs.cpio"]).parent
        remember(folder, built=done["key"])
    say(pct=40, step="start", message="Opening it on a test phone")
    n = 1 + max([int(p.stem.split("-")[1]) for p in folder.glob("shot-*.png") if p.stem.split("-")[1].isdigit()], default=0)
    name = f"shot-{n}.png"
    with (work / "lock").open("a") as lock:
        try:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
        except OSError:
            raise Failed("Another system is being built. Try again when it is done.") from None
        try:
            photograph(work / "tree", system, work, folder / name, show)
        except Failed as e:
            raise Failed("The test phone does not have that application.") if "Home has no" in str(e) else e from None
    say(pct=96, step="record", message="Taking the picture")
    remember(folder, took={**known(folder).get("took", {}), name: show})
    return dict(summary(folder), shot={"name": name, "path": str(folder / name)})


def keep_pictures(folder, names):
    """The pictures of its page are these files of the folder now, in this order; every other one goes."""
    folder = Path(folder)
    if not 1 <= len(names) <= PICTURES or len(set(names)) != len(names):
        raise Failed(f"A page has 1 to {PICTURES} pictures.")
    for n in names:
        if not re.fullmatch(r"(?:phone(?:-\d)?|shot-\d{1,6})\.png", n) or not (folder / n).is_file():
            raise Failed("One of the pictures is not on this Mac any more.")
    c, order = read_folder(folder), picture_names(len(names))
    # (how the first is taken stands in violet.json, how the others are beside it: `prepare` takes them again after an edit)
    took = {"phone.png": c.show, **known(folder).get("took", {})}
    for old, new in zip(names, order):
        (folder / old).rename(folder / f"{new}.kept")
    for old in [*folder.glob("phone*.png"), *folder.glob("shot-*.png")]:
        old.unlink()
    for new in order:
        (folder / f"{new}.kept").rename(folder / new)
    took = {new: took[old] for old, new in zip(names, order) if old in took}
    show = took.pop("phone.png", None)
    remember(folder, took=took)
    describe(folder, pictures=len(names) if len(names) != c.pictures else None, show=show if show != c.show else None)


def known(folder):
    """What this Mac knows of something made here."""
    path = Path(folder) / "state.json"
    return json.loads(path.read_text()) if path.is_file() else {}


def remember(folder, **what):
    """What this Mac knows of something made here, beside it and not in it."""
    state = known(folder)
    state.update(what)
    (Path(folder) / "state.json").write_text(json.dumps(state) + "\n")


def publish(folder, owner, remote="", gh="gh"):
    """Put it on GitHub in the person's name, where the store finds it by its topic. `remote` names another place (tests)."""
    folder = Path(folder).resolve()
    c = read_folder(folder)
    if not (folder / "phone.png").is_file():
        raise Failed("Get it ready first: it has no picture yet.")
    repo = known(folder).get("repo") or f"{owner}/violet-{folder.name}"
    if not REPO.match(repo):
        raise Failed("Your GitHub name is not known on this Mac.")
    commit = commit_folder(folder, c.news or c.name)
    say(pct=30, step="publish", message="Putting it on GitHub")
    if remote:
        place = Path(remote.format(repo=repo).removeprefix("file://"))
        if not place.exists():
            place.mkdir(parents=True)
            git(place, "init", "--bare", "-q", "-b", "main", ".")
        git(folder, "push", "-q", place, "HEAD:refs/heads/main")
    else:
        there = subprocess.run([gh, "repo", "view", repo, "--json", "name"], capture_output=True).returncode == 0
        if not there:
            run([gh, "repo", "create", repo, "--public", "--description", f"{c.name}: {c.line} (a change for VioletOS)"])
        run([gh, "repo", "edit", repo, "--add-topic", TOPIC])
        # (gh knows how to sign in to GitHub; nothing else of the person's git setup is used)
        run(["git", "-c", "core.hooksPath=/dev/null", "-c", "credential.helper=", "-c", f"credential.helper=!{shutil.which(gh) or gh} auth git-credential",
             "-C", folder, "push", "-q", f"https://github.com/{repo}.git", "HEAD:refs/heads/main"])
        release(gh, repo, folder, commit, c)
    say(pct=80, step="publish", message="Telling the store")
    remember(folder, repo=repo, commit=commit)
    return {"repo": repo, "commit": commit, "id": folder.name}


def release(gh, repo, folder, commit, c):
    """A version of its own on GitHub, 1.0 and then 1.1: GitHub counts how often its file is fetched, and each phone that
    runs the change fetches it once."""
    before = subprocess.run([gh, "release", "list", "--repo", repo, "--json", "tagName", "--limit", "100"], capture_output=True, text=True)
    made = len(json.loads(before.stdout)) if before.returncode == 0 and before.stdout.strip() else 0
    run([gh, "release", "create", f"v1.{made}", folder / "violet.json", "--repo", repo, "--target", commit, "--title", f"{c.name} 1.{made}", "--notes", c.news or c.line])
    return f"1.{made}"


def star(repo, on=True, remote="", gh="gh"):
    """A star on GitHub, in the name of who is signed in on this Mac: given, or taken back."""
    if not REPO.match(repo):
        raise Failed("That is no repository.")
    if not remote:
        run([gh, "api", "--silent", "-X", "PUT" if on else "DELETE", f"user/starred/{repo}"])
    return {"repo": repo, "on": on}


def take(repo, source, work, base, remote=REMOTE):
    """For who looks after the store: the newest commit of a change, read, built and started here, then written down as
    checked in docs/os-store.json. From then on every phone offers it, at exactly that commit."""
    shelf = Shelf(Path(work) / "changes.git", remote)
    commit = shelf.newest(repo)
    done = make(source, work, base, [(repo.lower(), commit)], "qemu", 0, "", remote)
    path = Path(source) / "docs/os-store.json"
    known = json.loads(path.read_text()) if path.is_file() else {"violet": FORMAT, "checked": []}
    known["checked"] = sorted([c for c in known["checked"] if c["repo"].lower() != repo.lower()] + [{"repo": repo, "commit": commit}], key=lambda c: c["repo"].lower())
    path.parent.mkdir(exist_ok=True)
    path.write_text(json.dumps(known, indent=2) + "\n")
    return {"repo": repo, "commit": commit, "id": done["id"], "file": str(path)}


def main(argv=None):
    p = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = p.add_subparsers(dest="command", required=True)
    c = sub.add_parser("check", help="whether a folder is a change the store takes")
    c.add_argument("folder")
    k = sub.add_parser("pack", help="write change.patch from the edits in a checkout")
    k.add_argument("--from", dest="checkout", required=True)
    k.add_argument("--base")
    k.add_argument("folder")
    v = sub.add_parser("save", help="what is different in a checkout as a change of yours, with its words")
    v.add_argument("--from", dest="checkout", required=True)
    v.add_argument("--base")
    v.add_argument("--mod", help="the change it was made from, OWNER/REPO")
    w = sub.add_parser("words", help="other words, another category or other pictures for one of yours")
    w.add_argument("folder")
    w.add_argument("--picture", dest="pictures", action="append", help="a file in its folder that its page shows, once for each, in order")
    y = sub.add_parser("system", help="a whole system of changes that are in the store")
    y.add_argument("--with", dest="members", action="append", required=True, help="OWNER/REPO@COMMIT, once for each")
    for q in (v, w, y):
        q.add_argument("--name", required=q is not w)
        for word in ("line", "text", "news", "category", "part", "sign"):
            q.add_argument("--" + word)
    for q in (v, y, w):
        q.add_argument("--show", action="append", help='what to do on the test phone before its picture: "open music", "volume up", ...')
    m = sub.add_parser("made", help="what was made here, newest first")
    for q in (v, m, y):
        q.add_argument("--made", required=True, help="the folder of the changes made on this Mac")
    u = sub.add_parser("publish", help="put one of yours on GitHub, where the store finds it")
    u.add_argument("folder")
    u.add_argument("--owner", required=True, help="your GitHub name")
    u.add_argument("--remote", default="", help="another place than GitHub, with {repo} in it")
    x = sub.add_parser("star", help="a star on GitHub for a change")
    x.add_argument("repo")
    x.add_argument("--off", action="store_true", help="take it back")
    x.add_argument("--remote", default="", help="another place than GitHub: then nothing is said to anyone")
    t = sub.add_parser("take", help="for who looks after the store: build and start a change, then write it down as checked")
    t.add_argument("repo")
    o = sub.add_parser("mod", help="VioletOS with a change in it, in a folder of its own, to change further")
    o.add_argument("repo", nargs="?", default="")
    o.add_argument("--commit", default="")
    o.add_argument("--into", required=True)
    pr = sub.add_parser("prepare", help="read one of yours, build it, try it and photograph it")
    pr.add_argument("folder")
    sh = sub.add_parser("shoot", help="one more picture of one of yours, with an application open")
    sh.add_argument("folder")
    sh.add_argument("--open", dest="opened", default="", help="its name on Home; none: Home itself")
    for b in (sub.add_parser("build"), sub.add_parser("key"), pr, sh, o, t):
        if b not in (pr, sh, o, t):
            b.add_argument("--list", required=True, help='{"changes": [{"repo", "commit"}, ...]}, or - for standard input')
        b.add_argument("--target", choices=TARGETS, default="qemu")
        b.add_argument("--work", default=str(ROOT / "build/os-store"))
        b.add_argument("--source", default=str(ROOT), help="the VioletOS repository the base comes from")
        b.add_argument("--base", help="the commit the phone's own system was built from (default: the source's)")
        b.add_argument("--release", type=int, help="or the number of the VioletOS on the phone, whose source is fetched; 0 the newest")
        b.add_argument("--version", type=int, default=0, help="the version the phone runs now")
        b.add_argument("--skip", default="", help="apps left out of the emulator's image")
        b.add_argument("--remote", default=REMOTE, help="where repositories come from")
        b.add_argument("--no-start", action="store_true", help="do not boot it to see that it starts")
    a = p.parse_args(argv)
    began = time.monotonic()
    try:
        if a.command == "check":
            c = read_folder(a.folder)
            say(ok=True, name=c.name, kind=c.kind, files=c.paths)
        elif a.command == "pack":
            say(ok=True, **pack(a.checkout, a.folder, a.base))
        elif a.command == "save":
            extra = {"from": a.mod.lower()} if a.mod else {}
            say(ok=True, **save(a.checkout, a.made, a.base, name=a.name, line=a.line, text=a.text, news=a.news, category=a.category, part=a.part,
                                sign=a.sign, show=a.show, **extra))
        elif a.command == "system":
            say(ok=True, **system(a.made, {k: getattr(a, k) for k in ("name", "line", "text", "news", "sign", "show")}, a.members))
        elif a.command == "words":
            if a.pictures:
                keep_pictures(a.folder, a.pictures)
            describe(a.folder, name=a.name, line=a.line, text=a.text, news=a.news, category=a.category, part=a.part, sign=a.sign, show=a.show)
            say(ok=True, **summary(a.folder))
        elif a.command == "made":
            say(made=made_here(a.made))
        elif a.command == "publish":
            say(pct=100, step="publish", **publish(a.folder, a.owner, a.remote))
        elif a.command == "star":
            say(ok=True, **star(a.repo, not a.off, a.remote))
        else:
            if a.target == "fogona" and a.version < 1:
                raise Failed("--version is the version of the system the phone runs now.")
            if a.release is not None:
                say(pct=1, step="fetch", message="Getting Violet’s source")
                a.base = released(a.source, a.release)
            base = git(a.source, "rev-parse", f"{a.base or 'HEAD'}^{{commit}}", check=False)
            if base.returncode:
                raise Failed("This Mac does not have the source of the VioletOS on the phone.")
            base = base.stdout.decode().strip()
            if a.command == "mod":
                say(ok=True, **mod(a.source, a.into, base, a.repo, a.commit, a.work, a.remote))
                return 0
            if a.command == "take":
                say(pct=100, step="start", **take(a.repo, a.source, a.work, base, a.remote))
                return 0
            if a.command == "prepare":
                done = prepare(a.folder, a.source, a.work, base, a.version, a.skip, a.remote)
                say(pct=100, step="record", seconds=round(time.monotonic() - began, 1), **done)
                return 0
            if a.command == "shoot":
                done = shoot(a.folder, a.source, a.work, base, a.opened, a.version, a.skip, a.remote)
                say(pct=100, step="record", seconds=round(time.monotonic() - began, 1), **done)
                return 0
            wanted = read_list(a.list)
            if a.command == "key":
                _, about = gather(Shelf(Path(a.work) / "changes.git", a.remote), wanted)
                key = build_key(base, a.target, a.version, about, a.skip)
                say(id=list_id(about), key=key, built=built(Path(a.work) / "systems" / key, a.target), changes=about["changes"])
            else:
                done = make(a.source, a.work, base, wanted, a.target, a.version, a.skip, a.remote, not a.no_start)
                say(pct=100, step="phone", seconds=round(time.monotonic() - began, 1), **done)
    except Failed as e:
        say(error=str(e), **e.fields)
        return 1
    except (OSError, ValueError, subprocess.SubprocessError) as e:
        say(error=f"The builder stopped: {e}")
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
