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


def workspace(name, version):
    template = (TOOLS / "agent-workspace/Cargo.toml").read_text()
    Path("Cargo.toml").write_text(template.replace("@VIOLET@", "/sdk/apps/lib/violet"))
    lock = LOCK.read_text().replace('name = "violet-builder-template"\nversion = "0.1.0"',
                                    f'name = "{name}"\nversion = "{version}"')
    Path("Cargo.lock").write_text(lock)
    app = Path("apps") / name
    app.mkdir(parents=True)
    return app


def fetch():
    app = workspace("violet-builder-template", "0.1.0")
    (app / "Cargo.toml").write_text('[package]\nname="violet-builder-template"\nversion="0.1.0"\n'
                                   'edition="2021"\n[dependencies]\nviolet.workspace=true\n')
    (app / "src").mkdir()
    (app / "src/main.rs").touch()
    subprocess.run(["cargo", "fetch", "--locked", "--target", TARGET], check=True)


def build(files):
    spec = tomllib.loads(files["Cargo.toml"].decode())
    pkg = spec.get("package", {})
    name, version = pkg.get("name", ""), pkg.get("version", "")
    if (set(spec) != {"package", "dependencies"} or
            spec["dependencies"] != {"violet": {"workspace": True}} or
            set(pkg) - {"name", "version", "edition", "description", "license", "authors", "publish"} or
            not re.fullmatch(r"[a-z][a-z0-9_-]{0,63}", name) or
            not re.fullmatch(r"[0-9]+\.[0-9]+\.[0-9]+", version) or pkg.get("edition") != "2021"):
        sys.exit("Store builder v1 needs a Rust 2021 app with only violet.workspace = true")
    app = workspace(name, version)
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
