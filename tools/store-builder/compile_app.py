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


# Keep both members in the trusted workspace so one frozen lock covers both
# builds. Only the selected package is compiled (workspace resolver 2).
PROFILES = {
    "_violet_plain": "violet.workspace = true",
    "_violet_media": """
violet = { workspace = true, features = ["net"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
symphonia = { version = "0.5", default-features = false, features = ["mp3", "wav", "pcm"] }
jpeg-decoder = { version = "0.3", default-features = false }
""",
}


def profile(dependencies):
    for member, declaration in PROFILES.items():
        if dependencies == tomllib.loads(declaration):
            return member
    sys.exit("Use a supported Store dependency set from docs/store-releases.md")


def workspace(member=None, name=None, version=None):
    template = (TOOLS / "agent-workspace/Cargo.toml").read_text()
    Path("Cargo.toml").write_text(template.replace("@VIOLET@", "/sdk/apps/lib/violet"))
    lock = LOCK.read_text()
    for placeholder, declaration in PROFILES.items():
        if placeholder == member:
            lock = lock.replace(f'name = "{member}"\nversion = "0.1.0"',
                                f'name = "{name}"\nversion = "{version}"')
            continue
        stub = Path("apps") / placeholder
        (stub / "src").mkdir(parents=True)
        (stub / "src/main.rs").touch()
        (stub / "Cargo.toml").write_text(f'[package]\nname="{placeholder}"\nversion="0.1.0"\n'
                                         f'edition="2021"\n[dependencies]\n{declaration}\n')
    Path("Cargo.lock").write_text(lock)


def fetch():
    workspace()
    subprocess.run(["cargo", "fetch", "--locked", "--target", TARGET], check=True)


def build(files):
    spec = tomllib.loads(files["Cargo.toml"].decode())
    pkg = spec.get("package", {})
    name, version = pkg.get("name", ""), pkg.get("version", "")
    if (set(spec) != {"package", "dependencies"} or
            set(pkg) - {"name", "version", "edition", "description", "license", "authors", "publish"} or
            not re.fullmatch(r"[a-z][a-z0-9_-]{0,63}", name) or
            not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or pkg.get("edition") != "2021"):
        sys.exit("Expected a standalone Rust 2021 Store app")
    workspace(profile(spec["dependencies"]), name, version)
    app = Path("apps") / name
    for path, data in files.items():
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
    if sys.argv[1:] == ["fetch"]:
        fetch()
    else:
        sys.stdout.buffer.write(build({k: base64.b64decode(v) for k, v in json.load(sys.stdin).items()}))
