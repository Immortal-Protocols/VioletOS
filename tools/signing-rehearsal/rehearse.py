"""Rehearse RC5 signing with throwaway keys: what the Mac tools sign, through the phone's own checks built for this Mac.

    python3 tools/signing-rehearsal/rehearse.py [--games DIR_OF_VBDL] [--source GAME_FOLDER] [--image DIR]

Every private key used here is made in build/signing-rehearsal/keys, or is this worktree's own self-made developer
shader key. The committed release keys are read as public halves only. Nothing is sent anywhere and no phone is used.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile

ROOT = Path(__file__).resolve().parents[2]
sys.path[:0] = [str(ROOT / "image/packages"), str(ROOT / "tools")]
import build as packages  # noqa: E402
import ota_bundle  # noqa: E402
import sign  # noqa: E402

W = ROOT / "build/signing-rehearsal"
KEYS = W / "keys"
CASES = []


def record(group, case, want, got):
    good = got == want if isinstance(want, str) else want(got)
    CASES.append({"group": group, "case": case, "got": got, "pass": good})
    print(f"{'pass' if good else 'FAIL'}  {group:9} {case}: {got}")


def refused(call):
    try:
        call()
    except (SystemExit, ValueError, subprocess.CalledProcessError) as error:
        return "refused: " + str(error)[:110]
    return "accepted"


def is_refused(got):
    return got.startswith("refused")


def key(name):
    pem = KEYS / f"{name}.pem"
    KEYS.mkdir(parents=True, exist_ok=True, mode=0o700)
    if not pem.exists():
        old = os.umask(0o077)
        subprocess.run(["openssl", "ecparam", "-name", "prime256v1", "-genkey", "-noout", "-out", pem], check=True)
        os.umask(old)
    public = KEYS / f"{name}.pub.pem"
    subprocess.run(["openssl", "ec", "-in", pem, "-pubout", "-out", public], check=True, capture_output=True)
    return pem


def raw_signature(pem, message):
    der = subprocess.run(["openssl", "dgst", "-sha256", "-sign", pem], input=message, capture_output=True, check=True).stdout
    return der, sign.der_to_raw(der)


def crypto():
    """BearSSL and verify_crypto.c for this Mac, as system/package-manager/test_verify.sh builds them."""
    out = ROOT / "build/tests/signing"
    if not (out / "libpackagecrypto.a").is_file():
        subprocess.run(["bash", ROOT / "system/package-manager/test_verify.sh"], check=True, stdout=subprocess.DEVNULL)
    return out


def gate(name, shader_key_rs, package_keys_rs):
    out = W / "gates" / name
    shutil.rmtree(out, ignore_errors=True)
    out.mkdir(parents=True)
    rustc, lib = os.environ.get("HOST_RUSTC", "rustc"), crypto()
    env = {**os.environ, "SHADER_KEY_RS": str(shader_key_rs), "VIOLET_PACKAGE_KEYS_RS": str(package_keys_rs)}
    subprocess.run([rustc, "--edition=2021", "-O", "-Awarnings", "--crate-type=rlib", "--crate-name=verify", "-Cpanic=abort",
                    ROOT / "system/package-manager/verify.rs", "--out-dir", out], check=True, env=env)
    subprocess.run([rustc, "--edition=2021", "-O", "-Awarnings", "-Cpanic=abort", ROOT / "tools/signing-rehearsal/gate.rs",
                    "-o", out / "gate", "-L", out, "-L", lib, "-lstatic=packagecrypto"], check=True, env=env)

    def ask(mode, data, *extra):
        path = out / "input"
        path.write_bytes(data)
        return subprocess.run([out / "gate", mode, path, *map(str, extra)], check=True, capture_output=True, text=True).stdout.strip()
    return ask


def embedded(blob):
    """The signed mesh programs in an app bundle, found by their own payload digest."""
    at = 0
    while (at := min((i for n in range(2, 7) if (i := blob.find(b"VKM%dA610" % n, at)) >= 0), default=-1)) >= 0:
        commands, uploads = struct.unpack_from("<2I", blob, at + 24)
        if 0 < commands <= 8 and 0 < uploads <= 16:
            end, last = at + 64 + 8 * (commands + uploads), 0
            digest = hashlib.sha256(blob[at + 64:end])
            while end + 72 <= len(blob) and (address := struct.unpack_from("<I", blob, end)[0]) > last:
                last = address
                digest.update(blob[end:end + 8])
                end += 8
                if digest.digest() == blob[at + 32:at + 64]:
                    yield blob[at:end + 64]
                    break
        at += 8


def tool_signed(environ, *args):
    """What tools/vulkan/app-trust/sign.py writes, or its refusal."""
    with tempfile.TemporaryDirectory(dir=W) as folder:
        out = Path(folder) / "program"
        run = subprocess.run([sys.executable, ROOT / "tools/vulkan/app-trust/sign.py", *args, out], env=environ, capture_output=True, text=True)
        return out.read_bytes() if run.returncode == 0 else "refused: " + run.stderr.strip().splitlines()[-1][:110]


def pins(name, environ, repo=ROOT):
    dest = W / "pins" / name
    dest.mkdir(parents=True, exist_ok=True)
    return packages.shader_key(repo, dest, environ)


def games_part(args, package_keys):
    base = {k: v for k, v in os.environ.items() if not k.startswith("VIOLET_")}
    # A throwaway games key: what a release will be once the committed one is replaced.
    production = key("games")
    release = {**base, "VIOLET_RELEASE": "1", "VIOLET_DISABLE_SIG_CACHE": "1", "VIOLET_GAMES_PUBLIC_KEY": str(KEYS / "games.pub.pem")}
    by_file = {**release, "VIOLET_GAMES_SIGNING_KEY": str(production)}
    by_command = {**release, "VIOLET_GAMES_SIGN_COMMAND": f"openssl dgst -sha256 -sign '{production}'"}
    committed = pins("release-committed", {**base, "VIOLET_RELEASE": "1"})
    phones = {
        "release image, committed games key": gate("release-committed", committed, package_keys),
        "release image, replaced games key": gate("release-replaced", pins("release-replaced", release), package_keys),
        "developer image of this worktree": gate("developer", pins("developer", {**base, "VIOLET_RELEASE": "0"}), package_keys),
    }
    now, after, mine = phones
    own = {}
    if args.source:
        with tempfile.TemporaryDirectory(dir=W) as folder:
            capture = Path(folder) / "capture"
            subprocess.run([sys.executable, ROOT / "tools/vulkan/app-shader/build.py", "--source", args.source.resolve(), "--out", capture],
                           check=True, stdout=subprocess.DEVNULL)
            for how, env in (("developer signer", {**base, "VIOLET_RELEASE": "0"}), ("release signer, key file", by_file), ("release signer, command", by_command)):
                own[f"{args.source.name}, {how}"] = tool_signed(env, capture)
            record("builder", "a shader signed by a command with a stranger's key", is_refused, tool_signed(
                {**release, "VIOLET_GAMES_SIGN_COMMAND": f"openssl dgst -sha256 -sign '{key('stranger')}'"}, capture))
    games = {p.stem: next(embedded(p.read_bytes()), None) for p in sorted(args.games.glob("*.vbdl"))} if args.games else {}
    for name, blob in games.items():
        if blob is None:
            record("games", f"{name}: a signed program is in the bundle", "found", "not found")
            continue
        for phone, want in ((now, "ok"), (after, "DENIED"), (mine, "DENIED")):
            record("games", f"{name} as packaged, on {phone}", want, phones[phone]("gpu", blob))
        before = ROOT / sign.GAMES_KEY
        old = W / "old.vkm"
        old.write_bytes(blob)
        for how, env in (("key file", by_file), ("command", by_command)):
            new = tool_signed(env, "--resign", old, "--from", before)
            record("games", f"{name} signed again by the {how}, on {after}", "ok", phones[after]("gpu", new) if isinstance(new, bytes) else new)
    for name, blob in own.items():
        runs_on = mine if "developer" in name else after
        for phone in phones:
            record("games", f"{name}, on {phone}", "ok" if phone == runs_on else "DENIED",
                   phones[phone]("gpu", blob) if isinstance(blob, bytes) else blob)
    ask, stranger = phones[after], key("stranger")
    samples = dict(list(own.items())[:1] + [(k, v) for k, v in games.items() if v][-1:])
    signed = {}
    for name, blob in samples.items():
        body = blob[:-64]
        der, raw = raw_signature(production, body)
        good = signed[name] = body + raw
        record("mismatch", f"{name}, right key", "ok", ask("gpu", good))
        for case, bad in {
            "unsigned": body, "zero signature": body + bytes(64), "stranger's key": body + raw_signature(stranger, body)[1],
            "r and s swapped": body + raw[32:] + raw[:32], "DER signature": body + der, "signature twice": good + raw,
            "last 8 bytes cut": good[:-8], "header alone": good[:64], "empty": b"\0", "8 bytes added": good + bytes(8),
            "older or unknown magic": b"VKM9A610" + good[8:], "other format's magic": (b"VKM5A610" if good[3:4] == b"1" else b"VKS1A610") + good[8:],
        }.items():
            record("mismatch", f"{name}, {case}", "DENIED", ask("gpu", bad))
    if len(signed) == 2:
        a, b = signed.values()
        record("mismatch", "one program with the other's signature", "DENIED", ask("gpu", a[:-64] + b[-64:]))
    if own:
        # The full-screen program is small enough for every byte.
        name = next(iter(own))
        record("mismatch", f"{name}, each byte changed in turn", lambda got: got.endswith(" 0 taken"), ask("sweep", signed[name]))
    # The signature covers the bytes and nothing else: a signed but malformed program is stopped by the decoder alone.
    if "VKM" in str([v[:3] for v in signed.values()]):
        body = bytearray(next(v for v in signed.values() if v[:3] == b"VKM")[:-64])
        body[20:24] = struct.pack("<I", 0xf1100000)
        record("mismatch", "rightly signed, output outside its memory", "INVALID", ask("gpu", bytes(body) + raw_signature(production, bytes(body))[1]))
    signer = [sys.executable, ROOT / "tools/vulkan/app-trust/sign.py", "--init"]
    record("builder", "development key under VIOLET_RELEASE=1", "refused",
           "refused" if subprocess.run(signer, env={**base, "VIOLET_RELEASE": "1"}, capture_output=True).returncode else "accepted")
    record("builder", "release image without a committed games key", is_refused, refused(lambda: pins("none", {**base, "VIOLET_RELEASE": "1"}, W / "nowhere")))
    record("builder", "the release root as the games key", is_refused, refused(lambda: pins("none", {
        **release, "VIOLET_RELEASE_PUBLIC_KEY": str(KEYS / "games.pub.pem")})))
    record("builder", "VIOLET_RELEASE unset with Vulkan", is_refused, refused(lambda: pins("none", base)))
    return committed


def packages_part(root, stranger):
    base = {"VIOLET_RELEASE": "1", "VIOLET_RELEASE_PUBLIC_KEY": str(KEYS / "root.pub.pem")}
    for case, env in {
        "release build without a signing key": base,
        "VIOLET_RELEASE=true": {**base, "VIOLET_RELEASE": "true"},
        "signing key without VIOLET_RELEASE=1": {"VIOLET_SIGNING_KEY": str(root)},
    }.items():
        record("builder", case, is_refused, refused(lambda: sign.config(ROOT, "fogona", env)))
    record("builder", "release build with a stranger's signing key", is_refused, refused(
        lambda: sign.config(ROOT, "fogona", {**base, "VIOLET_SIGNING_KEY": str(stranger)}).signature(b"x")))


def image_part(directory, ask, root, stranger):
    image = (directory / "boot.img").read_bytes()
    pinned = json.loads((directory / "package-keys.json").read_text())
    record("image", "pins only the release root (ID 1)", "['1'] True", f"{list(pinned['keys'])} {pinned['release']}")
    record("image", "says it is a release, and not a developer or test image", "True False False",
           " ".join(str(m in image) for m in (ota_bundle.RELEASE_MARK, ota_bundle.DEVELOPER_MARK, ota_bundle.TEST_MARK)))
    for name, pem in (("rehearsal root", KEYS / "root.pub.pem"), ("companion key", KEYS / "companion.pub.pem")):
        record("image", f"holds the {name}", "True", str(sign.public_point(pem) in image))
    games = sign.public_point(KEYS / "games.pub.pem")
    record("image", "names the throwaway games key, and so does its record", "True True",
           f"{ota_bundle.games_key(image) == games} {pinned['vulkan_games'] == sign.games_record(games, 'VIOLET_GAMES_PUBLIC_KEY')}")
    record("image", "holds the committed games key", "False", str(sign.public_point(ROOT / sign.GAMES_KEY) in image))
    record("image", "holds the real release root", "False", str(sign.public_point(ROOT / "image/keys/release-root.pub.pem") in image))
    vpks = sorted(directory.glob("packages/*.vpk"))
    results = {p.name: ask("package", p.read_bytes()) for p in vpks}
    record("image", f"its {len(vpks)} packages, by the phone's check", lambda got: vpks and got == "all ok",
           "all ok" if all(v.startswith("Ok(") for v in results.values()) else json.dumps(results))
    if vpks:
        good = min((p.read_bytes() for p in vpks), key=len)
        for case, bad, want in (("changed", good[:40] + bytes([good[40] ^ 1]) + good[41:], "Err(Signature)"),
                                ("unsigned", good[:-80], "Err(Truncated)"),
                                ("said to be from the developer key", good[:-76] + struct.pack("<I", 2) + good[-72:], "Err(Key)")):
            record("image", f"a package {case}", want, ask("package", bad))
    version = ota_bundle.image_version(image)
    env = {"VIOLET_RELEASE": "1", "VIOLET_RELEASE_PUBLIC_KEY": str(KEYS / "root.pub.pem"), "VIOLET_SIGNING_KEY": str(root),
           "VIOLET_GAMES_PUBLIC_KEY": str(KEYS / "games.pub.pem")}
    slot = ota_bundle.fogona_image(directory / "boot.img")
    bundle = ota_bundle.bundle(sign.config(ROOT, "fogona", env), version, ota_bundle.LAYOUT_ANDROID_V4, slot)
    flip = lambda b, i: b[:i] + bytes([b[i] ^ 1]) + b[i + 1:]  # noqa: E731
    record("update", "the image as an update", f"ok version {version} key 1", ask("update", bundle, 1))
    record("update", "on a phone already newer", "Version", ask("update", bundle, version + 1))
    record("update", "image changed", "Digest", ask("update", flip(bundle, len(bundle) // 2), 1))
    record("update", "version changed", "Signature", ask("update", flip(bundle, 8), 1))
    record("update", "unsigned", "Signature", ask("update", bundle[:64] + bytes(64) + bundle[128:], 1))
    record("update", "from the stranger", "Signature", ask("update", bundle[:64] + raw_signature(stranger, bundle[:64])[1] + bundle[128:], 1))
    real = {**env, "VIOLET_RELEASE_PUBLIC_KEY": str(ROOT / "image/keys/release-root.pub.pem")}
    record("update", "real release root pinned, throwaway key signing", is_refused, refused(
        lambda: ota_bundle.bundle(sign.config(ROOT, "fogona", real), version, ota_bundle.LAYOUT_ANDROID_V4, slot)))
    # A key that stays in an HSM signs through a command; openssl stands in for it.
    held = {k: v for k, v in env.items() if k != "VIOLET_SIGNING_KEY"}
    for case, pem, want in (("signed by a command", root, f"ok version {version} key 1"), ("a command with a stranger's key", stranger, is_refused)):
        signer = sign.config(ROOT, "fogona", {**held, "VIOLET_SIGN_COMMAND": f"openssl dgst -sha256 -sign '{pem}'"})
        made = []
        said = refused(lambda: made.append(ota_bundle.bundle(signer, version, ota_bundle.LAYOUT_ANDROID_V4, slot)))
        record("update", case, want, ask("update", made[0], 1) if made else said)
    other = slot.replace(games, sign.public_point(KEYS / "stranger.pub.pem"))
    for case, bad, more in (
            ("pins a stranger's games key", other, {}),
            ("pins this games key, while the committed one is expected", slot, {"VIOLET_GAMES_PUBLIC_KEY": ""}),
            ("does not say which games key it pins", slot.replace(ota_bundle.GAMES_MARK, b"x" * len(ota_bundle.GAMES_MARK)), {}),
            ("is said to have no Vulkan games", slot, {"VIOLET_TURNIP_PLAY": "0"})):
        record("update", f"release signature for an image that {case}", is_refused, refused(
            lambda: ota_bundle.bundle(sign.config(ROOT, "fogona", {**env, **more}), version, ota_bundle.LAYOUT_ANDROID_V4, bad)))


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    p.add_argument("--games", type=Path)
    p.add_argument("--source", type=Path, help="a full-screen game folder to compile and sign, such as tools/vulkan/app-shader/examples/tide-run")
    p.add_argument("--image", type=Path, help="a VIOLET_RELEASE=1 build folder signed with this script's throwaway keys")
    args = p.parse_args()
    os.environ["VIOLET_DISABLE_SIG_CACHE"] = "1"
    root, stranger = key("root"), key("stranger")
    if args.image:
        args.image = args.image.resolve()
        package_keys = args.image / "package_keys.rs"
    else:
        signer = sign.config(ROOT, "fogona", {"VIOLET_RELEASE": "1", "VIOLET_RELEASE_PUBLIC_KEY": str(KEYS / "root.pub.pem"), "VIOLET_SIGNING_KEY": str(root)})
        (W / "pins").mkdir(exist_ok=True)
        package_keys = sign.write_keys(signer, W / "pins")
    committed = games_part(args, package_keys)
    packages_part(root, stranger)
    if args.image:
        image_part(args.image, gate("image", committed, package_keys), root, stranger)
    (W / "results.json").write_text(json.dumps(CASES, indent=1) + "\n")
    bad = sum(not c["pass"] for c in CASES)
    print(f"{len(CASES)} cases, {bad} failed")
    return bad != 0


if __name__ == "__main__":
    sys.exit(main())
