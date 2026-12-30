"""Offline host regression. Pass a previously compiled West3D mod ELF with its VMF1 trailer and package ID."""
from pathlib import Path
import hashlib
import runpy
import shutil
import struct
import subprocess
import sys
import tarfile
import tempfile

ROOT = Path(__file__).resolve().parents[3]
MAC = ROOT / "companion/mac"
NAMES = ("LICENSE-musl.txt", "LICENSE-rust.txt", "NOTICES.txt")


def check(compiled, package, work):
    # Xcode's MacGames folder resource, in a disposable host executable's bundle.
    games = shutil.copytree(MAC / "MacGames", work / "MacGames")
    subprocess.run(["shasum", "-a", "256", "-c", "SHA256SUMS.txt"], check=True, cwd=games)
    side = games / "Notices/West3D"
    engine = games / "west3d-kit.tar.gz"
    with tarfile.open(engine) as ar:
        assert len(ar.getmembers()) == len(set(ar.getnames())) == 76
        assert all(m.isfile() for m in ar)
        for name in NAMES:
            assert ar.extractfile(name).read() == (side / name).read_bytes()
    notices = (side / "NOTICES.txt").read_text()
    for credit in ("QuickJS", "PlutoVG", "FreeType", "zlib", "Blink", "A-LIST", "Khronos"):
        assert credit in notices
    source = MAC / "VioletAgent"
    adapter = (source / "West3DPhoneBuild.swift").read_text()
    # Only receipt lookup and proof creation depend on the rest of the app.
    methods = adapter[:adapter.index("    static func verifiedProof")] + adapter[
        adapter.index("    static func package("):adapter.index("    static func proof(")] + "}\n"
    host = work / "main.swift"
    host.write_text(methods + r"""
enum BuildCardHistory { enum Failure: Error { case changedSource } }
enum AppBundleDelivery {
    static func hash(_ data: Data) -> String {
        SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
    }
}
do {
    let args = CommandLine.arguments
    let compiled = try Data(contentsOf: URL(fileURLWithPath: args[1]))
    try West3DPhoneBuild.verifyRecipe(in: URL(fileURLWithPath: args[3]))
    let archive = try West3DPhoneBuild.package(compiled: compiled, package: args[2])
    try archive.write(to: URL(fileURLWithPath: "device.vbdl"))
    try EmulatorVBDL1.packSingleApp(name: args[2], binaryData: compiled)
        .write(to: URL(fileURLWithPath: "ordinary.vbdl"))
} catch BuildCardHistory.Failure.changedSource { exit(17) }
catch { print(error); exit(1) }
""")
    exe = work / "probe"
    subprocess.run(["swiftc", source / "EmulatorCPIO.swift", host, "-o", exe], check=True)
    def run():
        return subprocess.run([exe, compiled, package, ROOT], cwd=work).returncode
    assert run() == 0
    data = compiled.read_bytes()
    assert data[-4:] == b"VMF1"
    n = int.from_bytes(data[-6:-4], "little")
    manifest = data[-6-n:-6].decode()
    assert manifest.strip() == "caps: audio-out"
    root = work / "payload"
    entry = "bin/" + package
    (root / "bin").mkdir(parents=True)
    (root / entry).write_bytes(data[:-6-n])
    (root / entry).chmod(0o755)
    pack = runpy.run_path(str(ROOT / "tools/vbundle.py"))["pack_bundle"]
    assert pack(root, entry, manifest) == (work / "ordinary.vbdl").read_bytes()
    for name in NAMES:
        shutil.copyfile(side / name, root / name)
        (root / name).chmod(0o644)
    result = (work / "device.vbdl").read_bytes()
    assert pack(root, entry, manifest) == result
    print("PASS reference bytes", len(result), "entries", struct.unpack_from("<I", result, 16)[0],
          "chunks", struct.unpack_from("<I", result, 52)[0] // 32, hashlib.sha256(result).hexdigest())
    for name in NAMES:
        path = side / name
        original = path.read_bytes()
        path.unlink()
        assert run() == 17
        path.write_bytes(original + b"altered")
        assert run() == 17
        path.write_bytes(original)
    assert run() == 0 and (work / "device.vbdl").read_bytes() == result
    engine.write_bytes(b"altered")
    assert run() == 17
    print("PASS missing and changed notices, restored repeat, changed engine")


if __name__ == "__main__":
    if not __debug__:
        raise SystemExit("Run without -O")
    with tempfile.TemporaryDirectory() as tmp:
        check(Path(sys.argv[1]).resolve(), sys.argv[2], Path(tmp).resolve())
