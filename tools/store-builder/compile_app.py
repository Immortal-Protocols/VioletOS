"""Container entry point. The project cannot supply Cargo config or build scripts."""
import base64
import json
import os
from pathlib import Path
import re
import subprocess
import sys
import tomllib

TOOLS = Path("/sdk/tools")
sys.path.insert(0, str(TOOLS))
import build_initfs as image
import elf_check

TARGET = image.ARCHES["aarch64"]["target"]
LOCK = TOOLS / "store-builder/Cargo.lock"


def workspace(name, version, lock=None):
    template = (TOOLS / "agent-workspace/Cargo.toml").read_text()
    Path("Cargo.toml").write_text(template.replace("@VIOLET@", "/sdk/apps/lib/violet"))
    if lock is not None:
        Path("Cargo.lock").write_bytes(lock)
    app = Path("apps") / name
    app.mkdir(parents=True)
    return app


BASIC = {"violet": {"workspace": True}}
REGISTRY = "registry+https://github.com/rust-lang/crates.io-index"


def validate_lock(lock, name):
    doc = tomllib.loads(lock.decode())
    if set(doc) != {"version", "package"} or doc["version"] not in (3, 4):
        sys.exit("Expected a Cargo v3 or v4 lockfile")
    for package in doc["package"]:
        if "source" not in package and package["name"] in {name, "violet"}:
            continue
        if package.get("source") != REGISTRY or not re.fullmatch("[0-9a-f]{64}", package.get("checksum", "")):
            sys.exit("Only checksummed crates.io packages are supported")


def project(files, *, generating=False):
    spec = tomllib.loads(files["Cargo.toml"].decode())
    pkg = spec.get("package", {})
    name, version = pkg.get("name", ""), pkg.get("version", "")
    if (set(spec) != {"package", "dependencies"} or
            set(pkg) - {"name", "version", "edition", "description", "license", "authors", "publish"} or
            not re.fullmatch(r"[a-z][a-z0-9_-]{0,63}", name) or
            not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or pkg.get("edition") != "2021"):
        sys.exit("Expected a standalone Rust 2021 Store app")
    deps = spec["dependencies"]
    sdk = deps.get("violet")
    if not isinstance(sdk, dict) or sdk.get("workspace") is not True or set(sdk) - {"workspace", "features"}:
        sys.exit("Use violet.workspace = true")
    for key, dep in deps.items():
        if key == "violet" or isinstance(dep, str):
            continue
        if (not isinstance(dep, dict) or not isinstance(dep.get("version"), str) or
                set(dep) - {"version", "features", "default-features", "package"}):
            sys.exit("Use versioned crates.io dependencies")
    lock = files.get("Cargo.lock")
    if lock is not None:
        validate_lock(lock, name)
    elif not generating:
        if deps != BASIC:
            sys.exit("Run store_build.py lock and commit Cargo.lock before building")
        lock = LOCK.read_text().replace('name = "violet-builder-template"\nversion = "0.1.0"',
                                        f'name = "{name}"\nversion = "{version}"').encode()
    return name, version, lock


def resolve(files, generating):
    # No publisher source or Cargo config enters the networked container.
    name, version, lock = project(files, generating=generating)
    app = workspace(name, version, lock)
    (app / "Cargo.toml").write_bytes(files["Cargo.toml"])
    (app / "src").mkdir()
    (app / "src/main.rs").touch()
    if generating:
        subprocess.run(["cargo", "generate-lockfile"], check=True, stdout=sys.stderr)
        lock = Path("Cargo.lock").read_bytes()
        validate_lock(lock, name)
        sys.stdout.buffer.write(lock)
    else:
        subprocess.run(["cargo", "fetch", "--locked", "--target", TARGET], check=True)


def build(files):
    name, version, lock = project(files)
    app = workspace(name, version, lock)
    for path, data in files.items():
        if path == "Cargo.lock":
            continue
        if (".." in Path(path).parts or not (path in {"Cargo.toml", "manifest.txt"} or path.startswith("src/"))):
            sys.exit("Unexpected build input")
        dest = app / path
        dest.parent.mkdir(parents=True, exist_ok=True)
        dest.write_bytes(data)

    rustc, lld = image.toolchain(TARGET)
    seal = image.relro_seal(Path("/work/seal.o"), arch="aarch64")
    flags = ["-C", f"linker={lld}", "-C", "linker-flavor=ld.lld",
             *image.ARCHES["aarch64"]["cpu"], *image.pie_flags(rustc, seal=seal, arch="aarch64")]
    os.environ["CARGO_ENCODED_RUSTFLAGS"] = "\x1f".join(map(str, flags))
    subprocess.run(["cargo", "build", "--frozen", "--profile", "agent", "--target", TARGET,
                    "-p", name, "--bin", name], check=True, stdout=sys.stderr)
    program = (Path("target") / TARGET / "agent" / name).read_bytes()
    elf_check.check({name: program}, arch="aarch64")
    if image.MANIFEST in files:
        program = image.envelope(files[image.MANIFEST].decode(), program)
    return program


if __name__ == "__main__":
    action, = sys.argv[1:]
    if action == "fetch":
        resolve({"Cargo.toml": b'[package]\nname="violet-builder-template"\nversion="0.1.0"\n'
                               b'edition="2021"\n[dependencies]\nviolet.workspace=true\n',
                 "Cargo.lock": LOCK.read_bytes()}, generating=False)
    else:
        files = {k: base64.b64decode(v) for k, v in json.load(sys.stdin).items()}
        if action == "build":
            sys.stdout.buffer.write(build(files))
        elif action in ("lock", "download"):
            resolve(files, generating=action == "lock")
        else:
            sys.exit("Unknown Store builder action")
