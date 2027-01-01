"""Sign compiler output, never an app's raw GPU command stream.

    sign.py CAPTURE NEW.vks                      compile the shader again, compare, sign
    sign.py --resign OLD.vkm --from PUBLIC.pem NEW.vkm
                                                 a release's signature for a recorded mesh program
                                                 that the key in PUBLIC.pem already signed
    sign.py --init                               this Mac's development key (its public point)

Without VIOLET_RELEASE=1 the local compiler key is made on first use. macOS
checkouts share a per-user key and advertise only its public point through Violet Agent. With it, the key is the one a release
image pins, reached through VIOLET_GAMES_SIGNING_KEY (a PEM file) or
VIOLET_GAMES_SIGN_COMMAND (reads the bytes on stdin, writes a DER ECDSA-SHA256 signature
to stdout, for a key in an HSM). No signature leaves here that the pinned key refuses.
"""
import hashlib
import json
import os
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
from budget import check

ROOT = Path(__file__).resolve().parents[3]
sys.path.insert(0, str(ROOT / "image/packages"))
import sign as package_sign
sys.path.insert(0, str(ROOT / "tools/vulkan"))
import repo_paths

def identity():
    if os.environ.get("VIOLET_RELEASE", "0") not in ("", "0"):
        raise ValueError("developer shader trust unavailable for release")
    directory = (Path.home() / "Library/Application Support/Violet Agent/GameSigning"
                 if sys.platform == "darwin" else ROOT / "build/vulkan-app-trust")
    directory.mkdir(parents=True, exist_ok=True, mode=0o700)
    if directory.is_symlink() or directory.stat().st_uid != os.getuid() or directory.stat().st_mode & 0o022:
        raise ValueError("unsafe game signing directory")
    key = directory / "compiler.pem"
    if not key.exists():
        with tempfile.TemporaryDirectory(dir=directory) as d:
            pem = Path(d) / "compiler.pem"
            subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey",
                            "-noout", "-out", pem], check=True)
            pem.chmod(0o600)
            try:
                os.link(pem, key)
            except FileExistsError:
                pass  # parallel first use, other builder won
    if key.is_symlink() or key.stat().st_mode & 0o077:
        raise ValueError("unsafe shader key permissions")
    point = package_sign.public_point(key)
    if sys.platform == "darwin":
        # The companion never needs the signing key. Publish only a full,
        # validated X9.63 public point, atomically across parallel builds.
        with tempfile.TemporaryDirectory(dir=directory) as d:
            public = Path(d) / "compiler.x963"
            public.write_bytes(point)
            public.replace(directory / public.name)
    return key, point

def program_signer():
    """What signs a program (bytes to r|s) for this kind of build. Fails before any work is done."""
    if os.environ.get("VIOLET_RELEASE") == "1":
        return package_sign.games_config(ROOT).signature
    for name in ("VIOLET_GAMES_SIGNING_KEY", "VIOLET_GAMES_SIGN_COMMAND"):
        if os.environ.get(name):
            raise ValueError(f"{name} is set without VIOLET_RELEASE=1: it would be ignored for the development key")
    key, point = identity()

    def signature(message):
        der = subprocess.check_output(["openssl", "dgst", "-sha256", "-sign", key], input=message)
        raw = package_sign.der_to_raw(der)
        if not package_sign.openssl_verify(point, message, raw):
            raise ValueError("shader signing self-check failed")
        return raw
    return signature

def mesh_message(program):
    """The signed bytes of a mesh program whose header describes them (kit capture.py pack)."""
    message = program[:-64]
    if not (len(message) >= 80 and len(message) % 8 == 0 and len(program) <= 256 * 1024
            and message[:3] == b"VKM" and message[3:4] in b"23456" and message[4:8] == b"A610"):
        raise ValueError("not a recorded mesh program (a full-screen one is compiled again from its capture)")
    if hashlib.sha256(message[64:]).digest() != message[32:64]:
        raise ValueError("the mesh program does not match its own digest")
    return message

def resign(program, accepted, output):
    if os.environ.get("VIOLET_RELEASE") != "1":
        raise ValueError("--resign is for a release (VIOLET_RELEASE=1)")
    sign = program_signer()
    data = program.read_bytes()
    message = mesh_message(data)
    if not package_sign.openssl_verify(package_sign.public_point(accepted), message, data[-64:]):
        raise ValueError(f"{program} was not signed by {accepted}")
    signed = message + sign(message)
    with output.open("xb") as stream:
        stream.write(signed)

def pack(capture):
    info = json.loads((capture / "game.json").read_text())
    binary = (capture / "scene.frag.spv").read_bytes()
    check(binary)
    digest = hashlib.sha256(binary).digest()
    sparse = (capture / "game.fixed").read_bytes()
    if not (info["commands"] == [{"base":0xf2ca0000,"offset":0,"bytes":992}]
            and [p["address"] for p in info["pushes"]] == [0xf2ca82a0]
            and info["readback"]["base"] == 0xf2c58000
            and info["readback"]["bytes"] == 192*384*4
            and info["reproduced_captures"] == 3
            and info["spirv_sha256"]["fragment"] == digest.hex()
            and len(sparse) in range(8,65536-127,8)):
        raise ValueError("invalid A610 game capture")
    words = {}
    for addr, value in struct.iter_unpack("<II", sparse):
        if (addr in words or not value or addr % 4 or
            not (0xf1100000 <= addr < 0xf1120000 or 0xf2c00000 <= addr < 0xf2c0c000 or
                 0xf2ca0000 <= addr < 0xf2cac000) or 0xf2ca82a0 <= addr < 0xf2ca82e0):
            raise ValueError("unsupported sparse word")
        words[addr] = value
    if [words.get(0xf2ca8290+4*i,0) for i in range(4)] != [0x70b60013,0x04384000,0,0]:
        raise ValueError("unexpected push packet")
    return struct.pack("<8s6I32s", b"VKS1A610", 1, len(sparse), 192,384,992,0xf2ca82a0,digest) + b"".join(
        struct.pack("<II", a, words[a]) for a in sorted(words))

def recompile_env():
    """Environment for the independent recompile, with fixed inputs.

    It is only independent if the caller's overrides cannot also choose its
    compiler, Turnip, headers or helper scripts.
    """
    turnip = ROOT / "build/turnip-modern"
    if not (turnip / "mbuild").is_dir():
        raise ValueError(f"signing needs the offline Turnip build at {turnip}; "
                         "VIOLET_TURNIP_MODERN_DIR is ignored here, so build or link it there")
    env = {k: v for k, v in os.environ.items()
           if not k.startswith(("VIOLET_", "ANDROID_", "VULKAN_"))}
    env["VIOLET_SHADER_TOOLS"] = str(repo_paths.PINNED_SHADER_TOOLS)
    return env

def sign_capture(capture, output):
    sign = program_signer()
    with tempfile.TemporaryDirectory() as tmp:
        src = Path(tmp)
        fresh = src / "verified"
        (src / "game.c").write_bytes(b"")
        (src / "scene.frag").write_bytes((capture / "scene.frag").read_bytes())
        subprocess.run([sys.executable, ROOT / "tools/vulkan/app-shader/build.py",
                        "--source", src, "--out", fresh], check=True, timeout=120, env=recompile_env())
        message = pack(fresh)
        if pack(capture) != message:
            raise ValueError("shader capture does not match independent compilation")
    sig = sign(message)
    with output.open("xb") as stream:
        stream.write(message + sig)

if __name__ == "__main__":
    if sys.argv[1:] == ["--init"]:
        print(identity()[1].hex())
    elif len(sys.argv) == 6 and sys.argv[1] == "--resign" and sys.argv[3] == "--from":
        resign(*map(Path, (sys.argv[2], sys.argv[4], sys.argv[5])))
    elif len(sys.argv) == 3:
        sign_capture(Path(sys.argv[1]), Path(sys.argv[2]))
    else:
        raise SystemExit("sign.py --init | <capture> <new-output.vks> | --resign <program.vkm> --from <public.pem> <new-output.vkm>")
