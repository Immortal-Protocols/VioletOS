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

from store_index import API, ROOT, bounded, identity, require

PLATFORM = "linux/arm64"
MANIFEST = "violet-build.json"
COMMIT = re.compile("[0-9a-f]{40}")
SDK = ("apps/lib/violet", "targets/moto-g-pure/credential.rs", "targets/board/board.py",
       "image/packages/violet_arch.py", "tools/agent-workspace/Cargo.toml",
       "tools/store-builder", "tools/build_initfs.py", "tools/elf_check.py",
       "tools/violet_toolchain.py", "tools/violet_symbols.py", "tools/violet_build_cas.py",
       "tools/relro_seal.rs")


def sha(data):
    return hashlib.sha256(data).hexdigest()


def git(repo, *args):
    return subprocess.check_output(["git", "-C", repo, *args])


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
            if path not in ("Cargo.toml", "manifest.txt") and not path.startswith("src/"):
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


def compile_app(recipe, files):
    # No publisher Dockerfile, build context, host mounts or credentials.
    with tempfile.TemporaryDirectory() as tmp:
        iid = Path(tmp) / "image"
        subprocess.run(["docker", "build", "--platform", PLATFORM, "--iidfile", iid,
                        "-f", "tools/store-builder/Dockerfile", "-"],
                       input=recipe, check=True, stdout=sys.stderr)
        image = iid.read_text().strip()
    payload = {k: base64.b64encode(v).decode() for k, v in files.items()}
    result = subprocess.check_output([
        "docker", "run", "--rm", "--pull=never", "--platform", PLATFORM, "--network=none",
        "--read-only", "--tmpfs", "/work:rw,exec,nosuid,nodev,size=1500m,mode=1777",
        "--cap-drop=ALL", "--security-opt=no-new-privileges", "--pids-limit=256",
        "--memory=3g", "--cpus=3", "-i", image], input=json.dumps(payload).encode())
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
    local = commands.add_parser("build", help="Build from a clean app repository")
    local.add_argument("repo", type=Path)
    local.add_argument("--out", type=Path, required=True)
    local.set_defaults(action=build)
    remote = commands.add_parser("verify", help="Rebuild and compare a public GitHub release")
    remote.add_argument("repo", metavar="OWNER/REPO")
    remote.add_argument("tag")
    remote.set_defaults(action=verify)
    args = vars(parser.parse_args())
    action = args.pop("action")
    try:
        print(json.dumps(action(**args), indent=2, sort_keys=True))
    except (KeyError, OSError, ValueError, TypeError, subprocess.CalledProcessError, zipfile.BadZipFile) as e:
        parser.error(str(e))


if __name__ == "__main__":
    main()
