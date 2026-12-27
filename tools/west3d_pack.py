"""Assemble fixed inputs from a trusted, locally reproduced West3DBuild output.
Run python3 tools/west3d_pack.py /path/to/West3DBuild to print the kit digest.
No project scripts or target code execute here.
"""
import gzip
import hashlib
import io
from pathlib import Path
import sys
import tarfile


def pack(root, target):
    out = root / "out"
    vk = root / "src/tools/vulkan"
    if hashlib.sha256((out / "app/west3d.vbdl").read_bytes()).hexdigest() != "2b43146079c67233c55f2ac918f9b7761a2853f7e44b54babf0912fb24031375":
        raise ValueError("Expected the reproduced West3d release")
    objects = out / "app.o"
    files = {"program.vkm": out / "service/program.vkm"}
    for path in objects.glob("*.o"):
        stem = path.stem.rsplit("-", 1)[0]
        if stem != "app":
            files["objects/" + stem + ".o"] = path
    if len(files) != 52:
        raise ValueError("Expected 51 fixed objects plus the GPU program")
    for name in ("dead-west/host.h", "game-kit/vg.h", "game-kit/vg_app.h", "game-kit/frame_timing.h",
                 "game-kit/audio/wa.h", "game-kit/audio/wa_out.h"):
        files[name] = vk / name
    dep, = objects.glob("app-*.d")
    for line in dep.read_text().splitlines():
        if "MoltenVK/include/" in line:
            path = Path(line.strip(" \\"))
            files["include/" + str(path).split("MoltenVK/include/")[1]] = path
    notices = Path(__file__).resolve().parents[1] / "companion/mac/MacGames/Notices/West3D"
    for name in ("LICENSE-musl.txt", "LICENSE-rust.txt", "NOTICES.txt"):
        files[name] = notices / name
    with target.open("wb") as dest, gzip.GzipFile(filename="", mode="wb", fileobj=dest, mtime=0) as zipped:
        with tarfile.open(mode="w|", fileobj=zipped) as archive:
            for name, path in sorted(files.items()):
                data = path.read_bytes()
                if b"/Users/" in data:
                    raise ValueError("Local path in " + name)
                entry = tarfile.TarInfo(name)
                entry.size = len(data)
                archive.addfile(entry, io.BytesIO(data))
    print(hashlib.sha256(target.read_bytes()).hexdigest())


if __name__ == "__main__":
    pack(Path(sys.argv[1]), Path(__file__).resolve().parents[1] / "companion/mac/MacGames/west3d-kit.tar.gz")
