"""Compile only West3d's phone entry with the offline, fixed RC5 renderer."""
import hashlib
import io
import os
import stat
from pathlib import Path
import subprocess
import tarfile
import tempfile

KIT_SHA256 = "747120b600a487d11424b198518fef3e73af78568b022ebe01941bfb40000167"
GPU_SHA256 = "3123f7607005e6ce9665d8abef6a2a698b90637394d398205978aaea84641b1e"
ENTRY = "tools/vulkan/dead-west/app.c"


def dependency_paths(depfile):
    """Read Clang's one fixed-target Make dependency rule, including escaped paths."""
    raw = Path(depfile).read_bytes()
    if len(raw) > 2 << 20:
        raise ValueError("West3d compiler dependency list exceeds its bound")
    text = raw.decode("utf-8").replace("\\\r\n", "").replace("\\\n", "")
    if not text.startswith("app.o:"):
        raise ValueError("West3d compiler dependency list is missing its fixed target")
    paths, token, at = [], [], len("app.o:")
    while at < len(text):
        char = text[at]
        if char == "\\":
            at += 1
            if at == len(text) or text[at] in "\r\n":
                raise ValueError("Invalid West3d compiler dependency escape")
            token.append(text[at])
        elif char == "$":
            at += 1
            if at == len(text) or text[at] != "$":
                raise ValueError("West3d compiler dependencies must not contain variables")
            token.append("$")
        elif char.isspace():
            if token:
                paths.append("".join(token)); token = []
        elif char == "#" or ord(char) < 32 or ord(char) == 127:
            raise ValueError("Invalid West3d compiler dependency path")
        else:
            token.append(char)
        at += 1
    if token:
        paths.append("".join(token))
    if not paths or len(paths) > 4096:
        raise ValueError("Invalid West3d compiler dependency count")
    return paths


def validate_dependencies(depfile, fixed, toolchain):
    """Only the copied entry, pinned engine and shipped toolchain may affect the ELF."""
    fixed, toolchain = Path(fixed).resolve(), Path(toolchain).resolve()
    allowed = (fixed, toolchain)
    resolved = []
    for name in dependency_paths(depfile):
        path = Path(name)
        path = Path(os.path.normpath(path if path.is_absolute() else fixed / path))
        root = next((root for root in allowed if path.is_relative_to(root)), None)
        if root is None:
            raise ValueError("West3d reads an uncaptured dependency outside its fixed engine and toolchain; keep editable code in app.c")
        # Inspect only the authorized subtree: resolving from / would require metadata
        # access to sandbox-denied parent folders. Reject links at every dependency edge.
        current = root
        for part in path.relative_to(root).parts:
            current = current / part
            mode = current.lstat().st_mode
            if stat.S_ISLNK(mode):
                raise ValueError("West3d reads an uncaptured dependency through a symbolic link")
        if not stat.S_ISREG(current.lstat().st_mode):
            raise ValueError("West3d compiler dependency is not a regular file")
        resolved.append(path)
    if fixed / "dead-west/app.c" not in resolved:
        raise ValueError("West3d compiler dependencies omit its editable entry")
    return resolved


def build(source, output, toolchain):
    app, out, tc = map(Path, (source, output, toolchain))
    # The engine belongs to the bundled games. The editable OS workspace only holds the recipe.
    name = "west3d-kit.tar.gz"
    candidates = (tc.parent.parent / "Resources/MacGames" / name,
                  Path(__file__).resolve().parents[1] / "companion/mac/MacGames" / name)
    kit = next((path for path in candidates if path.is_file()), None)
    if kit is None:
        raise ValueError("This Violet build is missing its West3d game engine")
    raw = kit.read_bytes()
    if hashlib.sha256(raw).hexdigest() != KIT_SHA256:
        raise ValueError("The West3d engine does not match this builder")
    out.mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=out) as folder:
        fixed = Path(folder)
        # Only unpack the digest-pinned SDK asset. No project build scripts or objects.
        with tarfile.open(fileobj=io.BytesIO(raw), mode="r:gz") as archive:
            for item in archive:
                if not item.isfile() or item.name.startswith("/") or ".." in Path(item.name).parts:
                    raise ValueError("Invalid West3d kit entry")
                path = fixed / item.name
                path.parent.mkdir(exist_ok=True, parents=True)
                path.write_bytes(archive.extractfile(item).read())
        program = (fixed / "program.vkm").read_bytes()
        if hashlib.sha256(program).hexdigest() != GPU_SHA256:
            raise ValueError("Wrong West3d GPU program")
        (fixed / "program.S").write_text(
            '.section .rodata\n.balign 8\n.global vg_program,vg_program_end\n'
            'vg_program:\n.incbin "program.vkm"\nvg_program_end:\n')
        # Only the fork's C entry is editable. Resolve relative includes against the fixed kit.
        (fixed / "dead-west/app.c").write_bytes((app / ENTRY).read_bytes())
        sysroot = tc / "sysroot/aarch64-unknown-linux-musl"
        lib = sysroot / "lib"
        flags = [tc / "bin/clang", "-gline-tables-only", "-ffile-prefix-map=" + str(fixed) + "=/west3d", "--target=aarch64-linux-musl", "--sysroot=" + str(sysroot),
                 "-isystem", sysroot / "include", "-mcpu=cortex-a53", "-mno-outline-atomics", "-fPIE"]
        subprocess.run([*flags, "-O3", "-D_GNU_SOURCE", "-DVIOLET_MESH_PHONE", "-DVG_WARM_MB=24",
                        "-DVG_LARGE_ARENA", "-DVG_FULL_SCREEN", "-Iinclude", "-MD", "-MF", "app.d", "-MT", "app.o",
                        "-c", "dead-west/app.c", "-o", "app.o"], cwd=fixed, check=True)
        validate_dependencies(fixed / "app.d", fixed, tc)
        elf = out / "west3d-aarch64.elf"
        builtins = next(tc.glob("lib/clang/*/lib/linux/libclang_rt.builtins-aarch64.a"))
        subprocess.run([*flags, "-static-pie", "-nostdlib", "-Wl,--gc-sections,-z,text,-z,relro,-z,max-page-size=65536",
                        "-fuse-ld=lld", "-B" + str(tc / "bin"), lib / "rcrt1.o", lib / "crti.o",
                        sysroot / "relro-seal.o", "app.o", *sorted((fixed / "objects").glob("*.o")),
                        "program.S", "-L" + str(lib), "-lm", "-lc", builtins, lib / "crtn.o",
                        "-o", elf], cwd=fixed, check=True)
        data = elf.read_bytes()
        if data.count(program) != 1:
            raise ValueError("West3d must contain its original signed GPU program")
        prefix = b"/data/" + app.name.encode()
        if (prefix + b".web\0" not in data or prefix + b".new\0" not in data
                or prefix + b".web.new\0" in data or b"/data/west3d.web\0" in data):
            raise ValueError("West3d Mod saves must use the fork's .web and .new paths")
        return elf
