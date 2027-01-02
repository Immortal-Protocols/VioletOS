"""Build a Violet Store release or independently reproduce a public release."""
import argparse
import base64
from datetime import date
import hashlib
import io
import json
from pathlib import Path
import re
import stat
import subprocess
import sys
import tarfile
import tempfile
import tomllib
import zipfile

from store_index import API, HEX, ROOT, STORE, bounded, identity, require

PLATFORM = "linux/arm64"
MANIFEST = "violet-build.json"
COMMIT = re.compile("[0-9a-f]{40}")
# apps/open/store/looks: the pictures the SDK's shop parts embed (feature net).
SDK = ("apps/lib/violet", "apps/open/store/looks", "targets/moto-g-pure/credential.rs", "targets/board/board.py",
       "image/packages/violet_arch.py", "tools/agent-workspace/Cargo.toml",
       "tools/store-builder", "tools/build_initfs.py", "tools/elf_check.py",
       "tools/violet_toolchain.py", "tools/violet_symbols.py", "tools/violet_build_cas.py",
       "tools/relro_seal.rs")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args])


def fingerprint(repo=ROOT):
    """SHA-256 of this checkout's canonical Docker context."""
    return sha(context()) if Path(repo).resolve() == ROOT.resolve() else fingerprint_checkout(repo)


def reviewed_tip(repo=ROOT):
    """The reviewed main tip. Workflow checkouts of main are detached at HEAD."""
    for ref in ("refs/remotes/origin/main", "refs/heads/main"):
        probe = subprocess.run(["git", "-C", repo, "rev-parse", "--verify", ref],
                               stdout=subprocess.PIPE, stderr=subprocess.DEVNULL)
        if probe.returncode == 0:
            return probe.stdout.decode().strip()
    return git(repo, "rev-parse", "HEAD").decode().strip()


def ensure_commit(commit, repo=ROOT):
    require(COMMIT.fullmatch(commit), "Invalid builder commit")
    probe = subprocess.run(["git", "-C", repo, "cat-file", "-e", f"{commit}^{{commit}}"],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    if probe.returncode != 0:
        # Only fetch commits already named by the maintainer allowlist.
        subprocess.check_call(["git", "-C", repo, "fetch", "--no-tags", "origin", commit],
                              stdout=subprocess.DEVNULL)


def require_ancestor(commit, repo=ROOT, tip=None):
    tip = tip or reviewed_tip(repo)
    result = subprocess.run(["git", "-C", repo, "merge-base", "--is-ancestor", commit, tip],
                            stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    require(result.returncode == 0,
            f"Builder commit {commit} is not an ancestor of reviewed main")


def fingerprint_at(commit, repo=ROOT):
    """Run that revision's own fingerprint code. Never use publisher tooling."""
    ensure_commit(commit, repo)
    with tempfile.TemporaryDirectory() as tmp:
        dest = Path(tmp) / "builder"
        subprocess.check_call(["git", "-C", repo, "worktree", "add", "--detach", str(dest), commit],
                              stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        try:
            value = subprocess.check_output(
                [sys.executable, "-c",
                 "import sys; sys.path.insert(0, 'tools'); import store_build as b; print(b.sha(b.context()))"],
                cwd=dest, text=True).strip()
        finally:
            subprocess.run(["git", "-C", repo, "worktree", "remove", "--force", str(dest)],
                           stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    require(HEX.fullmatch(value), "Builder fingerprint is not a SHA-256")
    return value


def load_builders(directory=STORE):
    path = Path(directory) / "builders.json"
    require(path.is_file() and not path.is_symlink(), "Missing store/builders.json allowlist")
    doc = json.loads(path.read_text())
    require(set(doc) == {"schema", "builders"} and doc["schema"] == 1
            and isinstance(doc["builders"], list) and doc["builders"],
            "Invalid builder allowlist")
    by_fingerprint, commits = {}, set()
    for row in doc["builders"]:
        require(set(row) == {"commit", "builder_sha256"}, "Invalid builder allowlist row")
        commit, digest = row["commit"], row["builder_sha256"]
        require(COMMIT.fullmatch(commit) and HEX.fullmatch(digest), "Invalid builder allowlist identity")
        require(digest not in by_fingerprint, "Duplicate builder fingerprint")
        require(commit not in commits, "Duplicate builder commit")
        by_fingerprint[digest] = commit
        commits.add(commit)
    return by_fingerprint


def resolve_builder(digest, *, directory=STORE, repo=ROOT, tip=None):
    """Map a release fingerprint to an allowlisted main revision."""
    require(isinstance(digest, str) and HEX.fullmatch(digest), "Invalid builder fingerprint")
    builders = load_builders(directory)
    commit = builders.get(digest)
    require(commit, f"Unknown builder fingerprint {digest}; not in store/builders.json")
    ensure_commit(commit, repo)
    require_ancestor(commit, repo, tip)
    actual = fingerprint_at(commit, repo)
    require(actual == digest,
            f"Allowlisted builder {commit} fingerprint is {actual}, not {digest}")
    return commit


def fingerprint_checkout(path):
    """Fingerprint an already checked-out builder tree with that tree's code."""
    value = subprocess.check_output(
        [sys.executable, "-c",
         "import sys; sys.path.insert(0, 'tools'); import store_build as b; print(b.sha(b.context()))"],
        cwd=path, text=True).strip()
    require(HEX.fullmatch(value), "Builder fingerprint is not a SHA-256")
    return value


def mismatch_reason(declared, local):
    if not isinstance(declared, str) or not HEX.fullmatch(declared):
        return "Release manifest does not match the tagged source, trusted builder or asset"
    try:
        commit = resolve_builder(declared)
    except ValueError as exc:
        return str(exc)
    return (f"Release builder fingerprint {declared} belongs to VioletOS {commit}; "
            f"this checkout is {local}. Check out that allowlisted revision to verify.")


def context():
    """Canonical Docker context from trusted VioletOS inputs only."""
    paths = git(ROOT, "ls-files", "-z", "--", *SDK).decode().split("\0")
    output = io.BytesIO()
    with tarfile.open(fileobj=output, mode="w", format=tarfile.GNU_FORMAT) as archive:
        for name in sorted(filter(None, paths)):
            path = ROOT / name
            require(not path.is_symlink(), "Unexpected SDK link")
            content = path.read_bytes()
            entry = tarfile.TarInfo(name)
            entry.size = len(content)
            archive.addfile(entry, io.BytesIO(content))
    return output.getvalue()


def sources(data):
    """Read the same single-root archive layout from git archive and codeload."""
    files = {}
    total = 0
    with zipfile.ZipFile(io.BytesIO(data)) as archive:
        root = None
        for entry in archive.infolist():
            prefix, _, path = entry.filename.partition("/")
            if root is None:
                root = prefix
            require(root and prefix == root and prefix not in (".", ".."), "Invalid source root")
            if entry.is_dir():
                continue
            require(path not in ("build.rs", "backend_url.txt", ".cargo/config", ".cargo/config.toml"),
                    f"Unsupported Store build input: {path}")
            if path not in ("Cargo.toml", "Cargo.lock", "manifest.txt") and not path.startswith("src/"):
                continue
            total += entry.file_size
            require(total <= 16 << 20 and len(files) < 1024, "App source too large")
            require(stat.S_IFMT(entry.external_attr >> 16) in (0, stat.S_IFREG)
                    and path not in files and "\\" not in path
                    and all(part not in ("", ".", "..") for part in path.split("/")),
                    "Invalid app source path")
            files[path] = archive.read(entry)
    require("Cargo.toml" in files and "src/main.rs" in files, "Expected a standalone Violet Rust app")
    return files


def builder_image(recipe):
    # No publisher Dockerfile, build context, host mounts or credentials.
    with tempfile.TemporaryDirectory() as tmp:
        iid = Path(tmp) / "image"
        subprocess.run(["docker", "build", "--platform", PLATFORM, "--iidfile", iid,
                        "-f", "tools/store-builder/Dockerfile", "-"],
                       input=recipe, check=True, stdout=sys.stderr)
        return iid.read_text().strip()


def run_builder(image, files, action="build", volume=None):
    offline = action not in ("lock", "download")
    options = ["--network=none" if offline else "--network=bridge"]
    if volume:
        options += ["--env", "CARGO_HOME=/deps", "--mount",
                    f"type=volume,src={volume},dst=/deps" + (",readonly" if offline else "")]
    elif not offline:
        options += ["--env", "CARGO_HOME=/work/cache"]
    payload = {k: base64.b64encode(v).decode() for k, v in files.items()
               if offline or k in ("Cargo.toml", "Cargo.lock")}
    return subprocess.check_output([
        "docker", "run", "--rm", "--pull=never", "--platform", PLATFORM, *options,
        "--read-only", "--tmpfs", "/work:rw,exec,nosuid,nodev,size=1500m,mode=1777",
        "--cap-drop=ALL", "--security-opt=no-new-privileges", "--pids-limit=256",
        "--memory=3g", "--cpus=3", "-i", image, action], input=json.dumps(payload).encode())


def lock(repo):
    manifest = repo / "Cargo.toml"
    output = repo / "Cargo.lock"
    require(manifest.is_file() and not manifest.is_symlink(), "Expected the app's root Cargo.toml")
    require(not output.exists(), "Move the existing Cargo.lock aside before regenerating it")
    data = run_builder(builder_image(context()), {"Cargo.toml": manifest.read_bytes()}, "lock")
    with output.open("xb") as dest:
        dest.write(data)
    return {"lockfile": str(output), "sha256": sha(data)}


def compile_app(recipe, files):
    image = builder_image(recipe)
    if "Cargo.lock" in files:
        # No host paths or persistent cache shared between publishers.
        volume = subprocess.check_output(["docker", "volume", "create"], text=True).strip()
        try:
            run_builder(image, files, "download", volume)
            result = run_builder(image, files, "build", volume)
        finally:
            subprocess.run(["docker", "volume", "rm", volume], check=True, stdout=subprocess.DEVNULL)
    else:
        result = run_builder(image, files)
    require(result.startswith(b"\x7fELF") and len(result) <= 8 << 20, "Invalid Store ELF")
    return result


def metadata(files, recipe, commit):
    name = tomllib.loads(files["Cargo.toml"].decode())["package"]["name"]
    require(re.fullmatch("[a-z][a-z0-9_-]{0,63}", name), "Invalid package name")
    return dict(schema=1, platform=PLATFORM, builder_sha256=sha(recipe), source_commit=commit,
                target="aarch64-unknown-linux-musl", artifact=f"{name}-violet-aarch64.elf")


def build(repo, out):
    require(not git(repo, "rev-parse", "--show-prefix").strip(), "Pass the app repository root")
    require(not git(repo, "status", "--porcelain"), "Commit app changes before building")
    commit = git(repo, "rev-parse", "HEAD").decode().strip()
    require(COMMIT.fullmatch(commit), "The Store requires a GitHub-compatible Git commit")
    files = sources(git(repo, "archive", "--format=zip", "--prefix=app/", commit))
    recipe = context()
    info = metadata(files, recipe, commit)
    require(not out.exists() or (out.is_dir() and not any(out.iterdir())),
            "Choose an empty output directory")
    program = compile_app(recipe, files)
    info["sha256"] = sha(program)
    out.mkdir(parents=True, exist_ok=True)
    with (out / info["artifact"]).open("xb") as dest:
        dest.write(program)
    (out / info["artifact"]).chmod(0o755)
    with (out / MANIFEST).open("x") as dest:
        json.dump(info, dest, indent=2, sort_keys=True)
        dest.write("\n")
    return info


def release(repo, tag):
    def request(path):
        return json.loads(bounded(f"{API}/repos/{repo}{path}", 2 << 20))

    project = request("")
    require(project["full_name"].lower() == repo.lower() and not project["private"], "Wrong repository")
    obj = request(f"/git/ref/tags/{tag}")["object"]
    for _ in range(5):
        require(COMMIT.fullmatch(obj["sha"]), "Invalid tag target")
        if obj["type"] == "commit":
            break
        require(obj["type"] == "tag", "Expected a commit or annotated tag")
        obj = request("/git/tags/" + obj["sha"])["object"]
    else:
        raise ValueError("Too many nested tags")
    record = request(f"/releases/tags/{tag}")
    require(record["tag_name"] == tag and not record["draft"] and not record["prerelease"],
            "Expected a public, stable release")
    return (identity(project["id"]), identity(project["owner"]["id"]), obj["sha"], record["id"],
            [(a["name"], a.get("digest"), a["size"], a["id"]) for a in record["assets"]])


def verify(repo, tag):
    require(re.fullmatch(r"[\w-]+/[\w-][\w.-]*", repo, re.ASCII)
            and re.fullmatch(r"[\w-][\w.-]*", tag, re.ASCII), "Expected OWNER/REPO and simple release tag")
    snapshot = release(repo, tag)
    rid, owner, commit, _, assets = snapshot

    def download(name, limit):
        matches = [a for a in assets if a[0] == name]
        require(len(matches) == 1, f"Expected one {name} release asset")
        _, digest, size, _ = matches[0]
        data = bounded(f"https://github.com/{repo}/releases/download/{tag}/{name}", limit)
        require(len(data) == size and digest == "sha256:" + sha(data), f"GitHub digest mismatch for {name}")
        return data

    info = json.loads(download(MANIFEST, 4096))
    recipe = context()
    files = sources(bounded(f"https://codeload.github.com/{repo}/zip/{commit}", 32 << 20))
    expected = metadata(files, recipe, commit)
    published = download(expected["artifact"], 8 << 20)
    if info.get("builder_sha256") != expected["builder_sha256"]:
        raise ValueError(mismatch_reason(info.get("builder_sha256"), expected["builder_sha256"]))
    require(info == dict(expected, sha256=sha(published)),
            "Release manifest does not match the tagged source, trusted builder or asset")
    rebuilt = compile_app(recipe, files)
    require(rebuilt == published, "Rebuild differs from the published ELF")
    require(snapshot == release(repo, tag), "Repository, tag or release changed during verification")
    return dict(repo_id=rid, sha256=sha(published), date=date.today().isoformat(),
                docker=dict(owner_id=owner, tag=tag, source_commit=commit,
                            builder_sha256=sha(recipe), rebuild_sha256=sha(rebuilt)))


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(required=True)
    generate = commands.add_parser("lock", help="Generate Cargo.lock for an app with crates.io dependencies")
    generate.add_argument("repo", type=Path)
    generate.set_defaults(action=lock)
    local = commands.add_parser("build", help="Build from a clean app repository")
    local.add_argument("repo", type=Path)
    local.add_argument("--out", type=Path, required=True)
    local.set_defaults(action=build)
    remote = commands.add_parser("verify", help="Rebuild and compare a public GitHub release")
    remote.add_argument("repo", metavar="OWNER/REPO")
    remote.add_argument("tag")
    remote.set_defaults(action=verify)
    digest = commands.add_parser("fingerprint", help="Print this checkout's builder fingerprint")
    digest.set_defaults(action=lambda: dict(commit=git(ROOT, "rev-parse", "HEAD").decode().strip(),
                                           builder_sha256=fingerprint()))
    lookup = commands.add_parser("resolve", help="Map an allowlisted builder fingerprint to its main commit")
    lookup.add_argument("digest")
    lookup.set_defaults(action=lambda digest: dict(commit=resolve_builder(digest),
                                                   builder_sha256=digest))
    args = vars(parser.parse_args())
    action = args.pop("action")
    try:
        print(json.dumps(action(**args), indent=2, sort_keys=True))
    except (KeyError, OSError, ValueError, TypeError, subprocess.CalledProcessError, zipfile.BadZipFile) as e:
        parser.error(str(e))


if __name__ == "__main__":
    main()
