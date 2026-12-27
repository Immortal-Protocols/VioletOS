#!/usr/bin/env python3
"""Sign the packaged games for a release, check each as a phone would, and collect the handoff.

    VIOLET_GAMES_SIGNING_KEY=KEY.pem (or VIOLET_GAMES_SIGN_COMMAND='...') HOST_RUSTC=... \\
      python3 tools/signing-rehearsal/games_handoff.py --games DIR --from OLD.pub.pem --public NEW.pub.pem --out HANDOFF

DIR holds the .vbdl files and their SHA256SUMS. The checks are the phone's own code built for this Mac: its bundle
reader, and the GPU service's signature check and program decoder with the new and the old key pinned. HANDOFF must
not exist; it appears only if every check passed. No device, and nothing about the private key is read or written here.
"""
import argparse
import hashlib
import json
import os
from pathlib import Path
import shutil
import subprocess
import sys

import rehearse
from rehearse import ROOT, W, ota_bundle, sign  # noqa: F401
sys.path.insert(0, str(ROOT / "tools/vulkan/app-trust"))
import resign_bundle  # noqa: E402

sha = lambda data: hashlib.sha256(data).hexdigest()


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    for name in ("games", "from", "public", "out"):
        p.add_argument("--" + name, dest=name.replace("from", "accepted"), type=Path, required=True)
    a = p.parse_args()
    os.environ["VIOLET_DISABLE_SIG_CACHE"] = "1"
    if a.out.exists():
        raise SystemExit(f"{a.out} exists already")
    new, old = sign.public_point(a.public), sign.public_point(a.accepted)
    if new == old or sha(new) in sign.DEVELOPMENT_GAMES_KEYS:
        raise SystemExit("the new games key is the old one, or a known development key")
    listed = dict(reversed(line.split()) for line in (a.games / "SHA256SUMS").read_text().splitlines())
    before = {path.name: path.read_bytes() for path in sorted(a.games.glob("*.vbdl"))}
    if {name: sha(blob) for name, blob in before.items()} != listed:
        raise SystemExit("the packages are not the ones their SHA256SUMS lists")

    env = {**os.environ, "VIOLET_RELEASE": "1", "VIOLET_GAMES_PUBLIC_KEY": str(a.public.resolve())}
    work = a.out.with_name(a.out.name + ".partial")
    shutil.rmtree(work, ignore_errors=True)  # this tool's own, from a run that failed
    work.mkdir(parents=True)
    subprocess.run([sys.executable, ROOT / "tools/vulkan/app-trust/resign_bundle.py", "--from", a.accepted, "--out", work / "packages",
                    *(a.games / name for name in before)], env=env, check=True, stdout=subprocess.DEVNULL)

    root = rehearse.key("root")
    (W / "pins").mkdir(exist_ok=True)
    keys = sign.write_keys(sign.config(ROOT, "fogona", {**env, "VIOLET_RELEASE_PUBLIC_KEY": str(root.with_name("root.pub.pem")), "VIOLET_SIGNING_KEY": str(root)}), W / "pins")
    phone = {name: rehearse.gate("handoff-" + name, rehearse.pins("handoff-" + name, {**env, "VIOLET_GAMES_PUBLIC_KEY": str(pem.resolve())}), keys)
             for name, pem in (("new", a.public), ("old", a.accepted))}
    reader = W / "gates/bundle_check"
    subprocess.run([os.environ.get("HOST_RUSTC", "rustc"), "--edition=2021", "-O", "-Awarnings", ROOT / "tools/signing-rehearsal/bundle_check.rs", "-o", reader], check=True)
    rows = []
    for name, was in before.items():
        path = work / "packages" / name
        now = path.read_bytes()
        (at, program), = resign_bundle.programs(now)
        (_, original), = resign_bundle.programs(was)
        end = at + len(program)
        table = {row + i for start, row in resign_bundle.chunks(now) if start < end and end - 64 < start + (1 << 16) for i in range(32)}
        outside = [i for i in (range(len(now)) if len(now) == len(was) else [-1]) if i < 0 or now[i] != was[i] and i not in table and not end - 64 <= i < end]
        broken = bytearray(program)
        broken[len(broken) // 2] ^= 1
        checks = {
            "bundle reader": (subprocess.run([reader, path], capture_output=True, text=True).stdout.strip(), lambda s: s.startswith("ok ")),
            "new key pinned": (phone["new"]("gpu", program), "ok".__eq__),
            "old key pinned": (phone["old"]("gpu", program), "DENIED".__eq__),
            "as packaged before, new key pinned": (phone["new"]("gpu", original), "DENIED".__eq__),
            "one bit changed, new key pinned": (phone["new"]("gpu", bytes(broken)), "DENIED".__eq__),
            "bytes changed besides the signature and its hashes": (str(len(outside)), "0".__eq__),
        }
        for case, (got, good) in checks.items():
            print(f"{'pass' if good(got) else 'FAIL'}  {path.stem:12} {case}: {got}")
        rows.append({"game": path.stem, "file": f"packages/{name}", "bytes": len(now), "sha256": sha(now), "sha256_before": sha(was),
                     "program_sha256": sha(program), "program_bytes": len(program), "checks": {c: g for c, (g, _) in checks.items()},
                     "pass": all(good(got) for got, good in checks.values())})
    if not rows or not all(row["pass"] for row in rows):
        raise SystemExit("a check failed: no handoff")
    (work / "packages/SHA256SUMS").write_text("".join(f"{r['sha256']}  {Path(r['file']).name}\n" for r in rows))
    shutil.copyfile(a.public, work / "vulkan-games.pub.pem")
    (work / "handoff.json").write_text(json.dumps({"games_key": {"point": new.hex(), "sha256": sha(new)}, "previous_games_key_sha256": sha(old),
        "source_revision": subprocess.check_output(["git", "rev-parse", "HEAD"], cwd=ROOT, text=True).strip(), "games": rows}, indent=1) + "\n")
    work.rename(a.out)
    print(f"{len(rows)} games, all checks passed; games key {sha(new)}; {a.out}")


if __name__ == "__main__":
    main()
