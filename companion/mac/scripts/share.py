"""Share an app the builder made: a public GitHub repository with the VioletOS
app store's topic, under the owner's own GitHub account (the `gh` CLI's sign-in).

The builder can't do this itself: it runs in Codex's workspace-write sandbox,
which has no network. The voice server calls share_app from the conversation;
this runs on the Mac, outside that sandbox.

The client stays at the repository root. A full-stack app also carries a
server/ directory and build instructions. Per-user deploy values are supplied
when building the phone client and stay out of reusable source.
"""
from __future__ import annotations

import json
import os
import re
import shutil
import subprocess
import tempfile
from pathlib import Path

from .publishing_account import GH_DIRS, find_gh, publishing_account

TOPIC = "violetos"
NAME = re.compile(r"^[a-z0-9-]{1,12}$")


class ShareError(Exception):
    pass


def _copy_source(src: Path, dst: Path):
    """The app's files, without dot files or caches."""
    for f in sorted(src.rglob("*")):
        rel = f.relative_to(src)
        if (any(p.startswith(".") or p in {"__pycache__", "target", "node_modules"} for p in rel.parts)
                or f.is_symlink() or not f.is_file()):
            continue
        (dst / rel).parent.mkdir(parents=True, exist_ok=True)
        shutil.copy2(f, dst / rel)


def portable_client(src, language):
    """Replace a published app's literal Chariot origin with its build-time URL."""
    old_url = r"https://(?:agent-[0-9a-f]{32}|a[0-9a-f]{40})\.apps\.chariots\.sh"
    files = [src / "main.py"] if language == "Python" else sorted((src / "src").rglob("*.rs"))
    for f in files:
        original = f.read_text()
        replacement = '"@VIOLET_APP_BASE_URL@"' if language == "Python" else 'env!("VIOLET_APP_BASE_URL")'
        source = re.sub(r"""(["'])""" + old_url + r"\1", lambda _: replacement, original)
        if re.search(old_url, source):
            raise ShareError("Use a build-time VIOLET_APP_BASE_URL for this app before publishing it.")
        if original != source:
            f.write_text(source)


def update_sources(staged, work):
    """Replace only files previously exported by Violet. Keep other repository content."""
    index = work / ".violet-published-files.json"
    if index.is_symlink():
        raise ShareError("The repository source index must be a regular file.")
    try:
        previous = json.loads(index.read_text()) if index.is_file() else []
    except ValueError as exc:
        raise ShareError("The repository source index is invalid.") from exc
    if not isinstance(previous, list) or not all(isinstance(p, str) for p in previous):
        raise ShareError("The repository source index is invalid.")
    current = sorted(str(p.relative_to(staged)) for p in staged.rglob("*") if p.is_file())
    for name in set(previous) | set(current):
        path = Path(name)
        dest = work / path
        if (not path.parts or path.is_absolute() or any(part.startswith(".") for part in path.parts)
                or dest.resolve() != dest or (dest.exists() and not dest.is_file())):
            raise ShareError("The repository contains an invalid source path.")
    for name in set(previous) - set(current):
        (work / name).unlink(missing_ok=True)
    for name in current:
        dest = work / name
        dest.parent.mkdir(exist_ok=True, parents=True)
        shutil.copy2(staged / name, dest)
    index.write_text(json.dumps(current, indent=2) + "\n")


def share_app(workspace, name, description="", run=subprocess.run, gh=None, *, namespace=""):
    """Publish the app sources; returns {"ok": True, "url": ..., "repository": ..., "topic": ...} or {"ok": False, "reason": ...}."""
    try:
        return _share(Path(workspace).resolve(), str(name).strip(), str(description or "").strip(), run, gh or find_gh(), namespace)
    except (ShareError, OSError, UnicodeError, subprocess.TimeoutExpired) as e:
        return {"ok": False, "reason": str(e)}


def _share(workspace, name, description, run, gh, namespace):
    if namespace and not re.fullmatch(r"[0-9a-f]{12,64}", namespace):
        raise ShareError("Invalid phone publishing namespace.")
    if not NAME.fullmatch(name):
        raise ShareError(f"{name!r} is not an app name (the app's folder name: up to 12 lowercase letters, digits, -).")
    src = workspace / "python" / name
    language = "Python"
    if not (src / "main.py").is_file():
        src = workspace / "apps" / name
        language = "Rust"
        if not ((src / "Cargo.toml").is_file() and (src / "src/main.rs").is_file()):
            raise ShareError(f"Incomplete Rust app {name}." if src.is_dir() else f"There is no app named {name} in the workspace.")
    server = workspace / "servers" / name
    if any((src / file).is_symlink() for file in ("app.txt", "main.py", "Cargo.toml", "src", "src/main.rs")):
        raise ShareError("Publishing requires regular client source files.")
    for directory in (src, server):
        if directory.resolve() != directory.absolute():
            raise ShareError(f"{directory.name} must be a source directory inside the workspace.")
    if server.exists() and not any((server / f).is_file() and not (server / f).is_symlink()
                                   for f in ("worker.mjs", "server.py", "Cargo.toml")):
        raise ShareError(f"The backend for {name} needs a worker.mjs, Rust Cargo.toml or legacy server.py.")
    if gh is None:
        raise ShareError("The GitHub CLI isn't installed on the Mac (brew install gh, then gh auth login).")
    env = {**os.environ, "GH_HOST": "github.com", "GH_PROMPT_DISABLED": "1", "GIT_TERMINAL_PROMPT": "0",
           "PATH": os.pathsep.join([os.path.dirname(gh), os.environ.get("PATH", ""), *GH_DIRS])}

    def sh(*args, cwd=None, check=True):
        r = run(list(args), cwd=cwd, env=env, capture_output=True, text=True, timeout=90)
        if check and r.returncode != 0:
            detail = (r.stderr or r.stdout or "").strip().splitlines()
            raise ShareError(f"{os.path.basename(args[0])} {args[1]} failed: {detail[-1] if detail else r.returncode}")
        return r

    account = publishing_account(run, gh)
    if account["state"] != "ready":
        raise ShareError(account["message"])
    owner = account["username"]
    repo_name = f"{name}-{namespace}" if namespace else name
    repo = f"{owner}/{repo_name}"
    title = (src / "app.txt").read_text(errors="replace").strip() if (src / "app.txt").is_file() else name
    description = description or f"{title}, a {language} app for VioletOS"
    git = ["git", "-c", f"user.name={owner}", "-c", f"user.email={owner}@users.noreply.github.com"]
    metadata = sh(gh, "repo", "view", repo, "--json", "repositoryTopics", "--jq", ".repositoryTopics[]?.name", check=False)
    exists = metadata.returncode == 0
    if exists and TOPIC not in metadata.stdout.splitlines():
        raise ShareError(f"{repo} already exists and is not a published VioletOS app.")
    with tempfile.TemporaryDirectory(prefix="violet-share-") as tmp:
        work = Path(tmp).resolve() / repo_name
        staged = Path(tmp).resolve() / ".sources"
        if exists:
            sh(gh, "repo", "clone", repo, str(work), "--", "--depth", "1")
        else:
            work.mkdir()
            sh("git", "init", "-q", "-b", "main", cwd=work)
        _copy_source(src, staged)
        if server.is_dir():
            portable_client(staged, language)
            _copy_source(server, staged / "server")
            if not (staged / "README.md").exists():
                client_dir = "python" if language == "Python" else "apps"
                (staged / "README.md").write_text(
                    f"# {title}\n\nCopy the client sources at the repository root into "
                    f"`{client_dir}/{name}/` in the Violet Agent workspace. Copy `server/` "
                    f"into `servers/{name}/` and deploy it on your own Chariot. "
                    f"Run `VIOLET_APP_BASE_URL=<your HTTPS route> ./build {name}` "
                    "and install the returned artifact over the paired link.\n")
        update_sources(staged, work)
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
