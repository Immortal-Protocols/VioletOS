"""Share an app the builder made: a public GitHub repository with the VioletOS
app store's topic, under the owner's own GitHub account (the `gh` CLI's sign-in).

The builder can't do this itself: it runs in Codex's workspace-write sandbox,
which has no network. Rose calls share_app from her conversation; this runs in
her process on the Mac, outside that sandbox.

The store (the workspace's violet-repos app) lists public repositories with the
topic `violetos` and installs the `main.py` at their root (with `manifest.txt`
and `app.txt` when present), so only Python apps (python/NAME in the workspace)
can be shared. A second share of the same app pushes its current source as a new
commit to the repository it made before.
"""
from __future__ import annotations

import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

TOPIC = "violetos"
NAME = re.compile(r"^[a-z0-9-]{1,12}$")
# The GUI app's PATH is minimal: look where Homebrew and the installer put gh.
GH_DIRS = ("/opt/homebrew/bin", "/usr/local/bin", "/usr/bin")


class ShareError(Exception):
    pass


def find_gh(path=None):
    search = os.pathsep.join([path or os.environ.get("PATH", ""), *GH_DIRS])
    return shutil.which("gh", path=search)


def _copy_source(src: Path, dst: Path):
    """The app's files, without dot files or caches."""
    for f in sorted(src.rglob("*")):
        rel = f.relative_to(src)
        if any(p.startswith(".") or p == "__pycache__" for p in rel.parts) or not f.is_file():
            continue
        (dst / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, dst / rel)


def share_app(workspace, name, description="", run=subprocess.run, gh=None):
    """Publish python/NAME; returns {"ok": True, "url": ..., "repository": ..., "topic": ...} or {"ok": False, "reason": ...}."""
    try:
        return _share(Path(workspace), str(name).strip(), str(description or "").strip(), run, gh or find_gh())
    except ShareError as e:
        return {"ok": False, "reason": str(e)}


def _share(workspace, name, description, run, gh):
    if not NAME.match(name):
        raise ShareError(f"{name!r} is not an app name (the app's folder name: up to 12 lowercase letters, digits, -).")
    src = workspace / "python" / name
    if not (src / "main.py").is_file():
        rust = (workspace / "apps" / name).is_dir()
        raise ShareError(
            f"{name} is a Rust app; the VioletOS app store installs Python apps only. Convert it to Python with build_app first."
            if rust else f"There is no app named {name} in the workspace.")
    if gh is None:
        raise ShareError("The GitHub CLI isn't installed on the Mac (brew install gh, then gh auth login).")
    env = {**os.environ, "GH_PROMPT_DISABLED": "1", "GIT_TERMINAL_PROMPT": "0",
           "PATH": os.pathsep.join([os.path.dirname(gh), os.environ.get("PATH", ""), *GH_DIRS])}

    def sh(*args, cwd=None, check=True):
        r = run(list(args), cwd=cwd, env=env, capture_output=True, text=True, timeout=90)
        if check and r.returncode != 0:
            detail = (r.stderr or r.stdout or "").strip().splitlines()
            raise ShareError(f"{os.path.basename(args[0])} {args[1]} failed: {detail[-1] if detail else r.returncode}")
        return r

    if sh(gh, "auth", "status", check=False).returncode != 0:
        raise ShareError("The GitHub CLI on the Mac isn't signed in (run gh auth login in Terminal).")
    owner = sh(gh, "api", "user", "--jq", ".login").stdout.strip()
    repo = f"{owner}/{name}"
    title = (src / "app.txt").read_text(errors="replace").strip() if (src / "app.txt").is_file() else name
    description = description or f"{title}, a Python app for VioletOS"
    git = ["git", "-c", f"user.name={owner}", "-c", f"user.email={owner}@users.noreply.github.com"]
    exists = sh(gh, "repo", "view", repo, "--json", "name", check=False).returncode == 0
    with tempfile.TemporaryDirectory(prefix="violet-share-") as tmp:
        work = Path(tmp) / name
        if exists:
            sh(gh, "repo", "clone", repo, str(work), "--", "--depth", "1")
            for f in work.iterdir():
                if f.name != ".git":
                    shutil.rmtree(f) if f.is_dir() else f.unlink()
        else:
            work.mkdir()
            sh("git", "init", "-q", "-b", "main", cwd=work)
        _copy_source(src, work)
        sh("git", "add", "-A", cwd=work)
        changed = sh("git", "diff", "--cached", "--quiet", cwd=work, check=False).returncode != 0
        if changed:
            sh(*git, "commit", "-q", "-m", f"{'Update' if exists else 'Add'} {title}", cwd=work)
        if not exists:
            sh(gh, "repo", "create", repo, "--public", "--description", description, "--source", str(work), "--push")
        elif changed:
            sh("git", "push", "-q", "origin", "HEAD", cwd=work)
    sh(gh, "repo", "edit", repo, "--add-topic", TOPIC)
    url = f"https://github.com/{repo}"
    return {"ok": True, "repository": repo, "url": url, "topic": TOPIC,
            "updated": exists, "unchanged": exists and not changed,
            "note": "Public. The app store lists it once GitHub's search indexes it, usually within minutes."}
