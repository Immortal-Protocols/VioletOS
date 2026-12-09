#!/usr/bin/env python3
"""Scan and verify a macOS Violet Agent.app bundle for clean-Mac and notarization readiness.

Usage:
    python3 scan_macos_bundle.py "/path/to/Violet Agent.app" [options]

Checks:
- Info.plist required metadata and absence of developer-only keys (VioletRepoPath)
- Absence of forbidden files (test files, secrets/keys, .git, .DS_Store, __pycache__, nested binary archives)
- Absence of local developer paths (/Users/<dev>/) across all files (allowing only upstream CI /Users/runner/ in third-party CLIs)
- Every Mach-O binary: architecture, minimum macOS version, dynamic library deps (system/@rpath only), bundle placement
- When --verify-signed is passed:
  - Every Mach-O binary & nested bundle: valid codesign, TeamIdentifier, Developer ID authority, Hardened Runtime, secure timestamp, no ad-hoc
  - Top-level app: codesign --verify --deep --strict --verbose=4, expected entitlements, NO com.apple.security.get-task-allow
  - Bundled codex binary: preserves com.apple.security.cs.allow-jit & com.apple.security.cs.allow-unsigned-executable-memory
  - Absence of quarantine/Finder/resource-fork xattrs
"""
from __future__ import annotations

import argparse
import getpass
import json
import plistlib
import re
import subprocess
import sys
import tarfile
import zipfile
from pathlib import Path

MACHO_MAGICS = {
    bytes.fromhex(v)
    for v in (
        "feedface",
        "cefaedfe",
        "feedfacf",
        "cffaedfe",
        "cafebabe",
        "bebafeca",
        "cafebabf",
        "bfbafeca",
    )
}

ALLOWED_DYLIB_PREFIXES = (
    "/System/",
    "/usr/lib/",
    "@rpath/",
    "@loader_path/",
    "@executable_path/",
)

ALLOWED_CODE_DIRS = (
    "Contents/MacOS/",
    "Contents/Helpers/",
    "Contents/Frameworks/",
    "Contents/PlugIns/",
    "Contents/XPCServices/",
    "Contents/Library/",
)

BUNDLE_SUFFIXES = (".bundle", ".framework", ".app", ".xpc", ".appex")

FORBIDDEN_FILENAMES = {
    ".DS_Store",
    ".git",
    "__pycache__",
    "companion-signing.pem",
}

FORBIDDEN_SUFFIXES = (".pem", ".p8", ".p12", ".key", ".pyc", ".pyo")
FORBIDDEN_TEST_RE = re.compile(r"(^|/)(tests?|test_[^/]+|[^/]+_test\.py)$", re.I)
USER_PATH_RE = re.compile(rb"/Users/([A-Za-z0-9._-]+)")
FORBIDDEN_XATTRS = (
    "com.apple.quarantine",
    "com.apple.FinderInfo",
    "com.apple.ResourceFork",
)


def is_macho_header(header: bytes) -> bool:
    return len(header) >= 4 and header[:4] in MACHO_MAGICS


def is_macho(path: Path) -> bool:
    try:
        with path.open("rb") as fh:
            return is_macho_header(fh.read(4))
    except OSError:
        return False


def run_cmd(cmd):
    return subprocess.run(cmd, capture_output=True, text=True)


def parse_codesign_dvv(output: str) -> dict:
    info = {
        "identifier": None,
        "format": None,
        "flags": None,
        "runtime": False,
        "adhoc": False,
        "authorities": [],
        "team_id": None,
        "timestamp": None,
    }
    for line in output.splitlines():
        if line.startswith("Identifier="):
            info["identifier"] = line.split("=", 1)[1].strip()
        elif line.startswith("Format="):
            info["format"] = line.split("=", 1)[1].strip()
        elif line.startswith("CodeDirectory "):
            info["flags"] = line
            if "(runtime)" in line:
                info["runtime"] = True
            if "(adhoc)" in line:
                info["adhoc"] = True
        elif line.startswith("Signature=adhoc"):
            info["adhoc"] = True
        elif line.startswith("Authority="):
            info["authorities"].append(line.split("=", 1)[1].strip())
        elif line.startswith("TeamIdentifier="):
            info["team_id"] = line.split("=", 1)[1].strip()
        elif line.startswith("Timestamp="):
            info["timestamp"] = line.split("=", 1)[1].strip()
    return info


def read_entitlements(path: Path) -> dict:
    r = subprocess.run(
        ["codesign", "-d", "--entitlements", "-", "--xml", str(path)],
        capture_output=True,
    )
    if r.returncode != 0:
        return {}
    raw = r.stdout
    start = raw.find(b"<?xml")
    if start == -1:
        start = raw.find(b"<plist")
    if start == -1:
        return {}
    try:
        return plistlib.loads(raw[start:])
    except Exception:
        return {}


def inspect_archive_for_macho(path: Path) -> list[str]:
    hits = []
    name = path.name.lower()
    try:
        if name.endswith(".zip"):
            with zipfile.ZipFile(path) as zf:
                for member in zf.infolist():
                    if member.is_dir():
                        continue
                    with zf.open(member) as mf:
                        if is_macho_header(mf.read(4)):
                            hits.append(member.filename)
        elif name.endswith((".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar")):
            with tarfile.open(path) as tf:
                for member in tf.getmembers():
                    if not member.isfile():
                        continue
                    mf = tf.extractfile(member)
                    if mf and is_macho_header(mf.read(4)):
                        hits.append(member.name)
    except Exception as exc:
        hits.append(f"<unreadable archive: {exc}>")
    return hits


def scan_bundle(
    app: Path,
    *,
    expected_bundle_id: str,
    expected_arch: str,
    team_id: str,
    verify_signed: bool,
    allow_resource_macho: bool,
    extra_forbidden_terms: list[str],
    allow_guest_image_paths: bool = False,
) -> dict:
    problems: list[str] = []
    warnings: list[str] = []
    app = app.resolve()

    if not app.is_dir() or not (app / "Contents" / "Info.plist").is_file():
        return {
            "passed": False,
            "app": str(app),
            "problems": [f"Not a valid .app bundle: {app}"],
            "warnings": [],
        }

    # 1. Info.plist checks
    info_path = app / "Contents" / "Info.plist"
    with info_path.open("rb") as fh:
        info = plistlib.load(fh)

    bundle_id = info.get("CFBundleIdentifier", "")
    version = str(info.get("CFBundleShortVersionString", ""))
    build = str(info.get("CFBundleVersion", ""))
    min_macos = str(info.get("LSMinimumSystemVersion", ""))
    executable_name = str(info.get("CFBundleExecutable", ""))

    if bundle_id != expected_bundle_id:
        problems.append(
            f"CFBundleIdentifier mismatch: got {bundle_id!r}, expected {expected_bundle_id!r}"
        )
    if not version:
        problems.append("CFBundleShortVersionString is missing/empty")
    if not build:
        problems.append("CFBundleVersion is missing/empty")
    if not min_macos:
        problems.append("LSMinimumSystemVersion is missing/empty")
    if info.get("VioletRepoPath"):
        problems.append(
            f"Info.plist still contains developer VioletRepoPath={info.get('VioletRepoPath')!r}"
        )

    main_exec = app / "Contents" / "MacOS" / executable_name
    if not executable_name or not main_exec.is_file():
        problems.append(f"Main executable missing: {main_exec}")

    # 2. Walk all files and nested bundles
    current_user = getpass.getuser()
    forbidden_terms_bytes = [t.encode("utf-8").lower() for t in extra_forbidden_terms if t]

    macho_records = []
    nested_bundles = []
    file_count = 0
    user_path_hits = {}

    for p in sorted(app.rglob("*")):
        rel = p.relative_to(app).as_posix()

        # Check forbidden directory names
        if p.is_dir() and not p.is_symlink():
            if p.name in FORBIDDEN_FILENAMES or (
                p.name.lower() in ("tests", "test") and "violet-runtime" in rel
            ):
                problems.append(f"Forbidden directory in bundle: {rel}")
            if p.name.endswith(BUNDLE_SUFFIXES):
                nested_bundles.append(p)
            continue

        if p.is_symlink() or not p.is_file():
            continue

        file_count += 1
        base = p.name

        if base in FORBIDDEN_FILENAMES:
            problems.append(f"Forbidden file in bundle: {rel}")
        if base.lower().endswith(FORBIDDEN_SUFFIXES):
            problems.append(f"Forbidden key/bytecode file in bundle: {rel}")
        if FORBIDDEN_TEST_RE.search(rel):
            problems.append(f"Test file in bundle: {rel}")

        # Nested archives containing Mach-O binaries break or bloat notarization
        if base.lower().endswith((".zip", ".tar.gz", ".tgz", ".tar.xz", ".tar.bz2", ".tar")):
            archive_machos = inspect_archive_for_macho(p)
            if archive_machos:
                problems.append(
                    f"Archive inside bundle contains Mach-O binaries ({archive_machos[:3]}): {rel}"
                )

        # Read file bytes for path/term checks & Mach-O header detection
        data = p.read_bytes()
        header = data[:4]
        macho = is_macho_header(header)

        # Scan for /Users/<name> leaks
        is_third_party_cli = macho and (
            base.startswith("codex") or base.startswith("gh-") or base == "gh"
        )
        is_guest_image = rel.startswith("Contents/Resources/Emulator/image/")
        found_users = sorted({m.decode("ascii", "replace") for m in USER_PATH_RE.findall(data)})
        for uname in found_users:
            if is_third_party_cli and uname == "runner":
                continue
            # Python's stdlib ntpath.py docstring contains splitroot('C:/Users/Barney').
            if is_guest_image and uname == "Barney":
                continue
            user_path_hits.setdefault(f"/Users/{uname}", []).append(rel)
            if is_guest_image and allow_guest_image_paths:
                warnings.append(f"Guest image build path '/Users/{uname}' in {rel} (allowed for local preview)")
            elif uname == current_user or not is_third_party_cli:
                problems.append(f"Developer path '/Users/{uname}' found in {rel}")

        if forbidden_terms_bytes:
            low = data.lower()
            for term in forbidden_terms_bytes:
                if term in low:
                    problems.append(f"Forbidden term {term.decode('utf-8', 'replace')!r} in {rel}")

        if macho:
            archs = run_cmd(["lipo", "-archs", str(p)]).stdout.split()
            otool_l = run_cmd(["otool", "-L", str(p)]).stdout.splitlines()[1:]
            libs = [line.strip().split(" (")[0] for line in otool_l if line.strip()]
            bad_libs = [lib for lib in libs if not lib.startswith(ALLOWED_DYLIB_PREFIXES)]
            if bad_libs:
                problems.append(f"Non-system dynamic library deps in {rel}: {bad_libs}")

            otool_load = run_cmd(["otool", "-l", str(p)]).stdout
            minos_match = re.search(r"minos ([0-9.]+)", otool_load)
            minos = minos_match.group(1) if minos_match else None

            if expected_arch not in archs:
                problems.append(f"Mach-O missing {expected_arch} slice ({archs}): {rel}")
            elif (
                expected_arch == "arm64"
                and archs != ["arm64"]
                and not rel.startswith("Contents/Frameworks/libswift")
            ):
                warnings.append(f"Mach-O has extra architectures ({archs}): {rel}")

            if not rel.startswith(ALLOWED_CODE_DIRS):
                msg = f"Mach-O binary placed outside standard code dirs: {rel}"
                if allow_resource_macho:
                    warnings.append(msg)
                else:
                    problems.append(msg)

            rec = {
                "path": rel,
                "size_bytes": p.stat().st_size,
                "archs": archs,
                "minos": minos,
                "dylib_count": len(libs),
                "bad_dylibs": bad_libs,
            }

            if verify_signed:
                v = run_cmd(["codesign", "--verify", "--strict", str(p)])
                dv = run_cmd(["codesign", "-dvv", str(p)])
                cs = parse_codesign_dvv(dv.stdout + "\n" + dv.stderr)
                ents = read_entitlements(p)
                rec["codesign"] = cs
                rec["entitlements"] = sorted(ents.keys())
                rec["verify_ok"] = v.returncode == 0
                if v.returncode != 0:
                    problems.append(f"codesign --verify failed on {rel}: {v.stderr.strip()}")
                if cs["adhoc"]:
                    problems.append(f"Ad-hoc signature on {rel}")
                if cs["team_id"] != team_id:
                    problems.append(
                        f"Wrong TeamIdentifier on {rel}: {cs['team_id']!r} != {team_id!r}"
                    )
                if not any(a.startswith("Developer ID Application:") for a in cs["authorities"]):
                    problems.append(f"Missing Developer ID Authority on {rel}: {cs['authorities']}")
                if not cs["runtime"]:
                    problems.append(f"Missing Hardened Runtime flag on {rel}")
                if not cs["timestamp"]:
                    problems.append(f"Missing secure Timestamp on {rel}")
                if ents.get("com.apple.security.get-task-allow"):
                    problems.append(f"get-task-allow present on {rel}")
                if base.startswith("codex"):
                    for req_ent in (
                        "com.apple.security.cs.allow-jit",
                        "com.apple.security.cs.allow-unsigned-executable-memory",
                    ):
                        if not ents.get(req_ent):
                            problems.append(f"Missing required entitlement {req_ent} on {rel}")
                if base == "qemu-system-aarch64":
                    for req_ent in (
                        "com.apple.security.cs.allow-jit",
                        "com.apple.security.cs.allow-unsigned-executable-memory",
                        "com.apple.security.hypervisor",
                    ):
                        if not ents.get(req_ent):
                            problems.append(f"Missing required entitlement {req_ent} on {rel}")

            macho_records.append(rec)

    # 3. Verify nested bundles & top-level app when --verify-signed
    nested_bundle_records = []
    app_entitlements = {}
    if verify_signed:
        for b in nested_bundles:
            rel = b.relative_to(app).as_posix()
            v = run_cmd(["codesign", "--verify", "--strict", str(b)])
            dv = run_cmd(["codesign", "-dvv", str(b)])
            cs = parse_codesign_dvv(dv.stdout + "\n" + dv.stderr)
            nested_bundle_records.append({"path": rel, "verify_ok": v.returncode == 0, "codesign": cs})
            if v.returncode != 0:
                problems.append(f"codesign --verify failed on nested bundle {rel}: {v.stderr.strip()}")
            if cs["adhoc"]:
                problems.append(f"Ad-hoc signature on nested bundle {rel}")
            if cs["team_id"] != team_id:
                problems.append(
                    f"Wrong TeamIdentifier on nested bundle {rel}: {cs['team_id']!r} != {team_id!r}"
                )
            if not cs["timestamp"]:
                problems.append(f"Missing secure Timestamp on nested bundle {rel}")

        deep_v = run_cmd(["codesign", "--verify", "--deep", "--strict", "--verbose=4", str(app)])
        if deep_v.returncode != 0:
            problems.append(f"Top-level codesign --verify --deep --strict failed: {deep_v.stderr.strip()}")

        app_entitlements = read_entitlements(app)
        if app_entitlements.get("com.apple.security.get-task-allow"):
            problems.append("Top-level app contains com.apple.security.get-task-allow!")
        for req_ent in ("com.apple.security.device.audio-input", "com.apple.security.device.camera"):
            if not app_entitlements.get(req_ent):
                problems.append(f"Top-level app missing expected entitlement: {req_ent}")

        # Check xattrs
        xa = run_cmd(["xattr", "-lr", str(app)])
        for line in xa.stdout.splitlines():
            for bad_x in FORBIDDEN_XATTRS:
                if bad_x in line:
                    problems.append(f"Forbidden xattr present: {line}")

    return {
        "passed": len(problems) == 0,
        "app": str(app),
        "bundle_id": bundle_id,
        "version": version,
        "build": build,
        "min_macos": min_macos,
        "file_count": file_count,
        "macho_count": len(macho_records),
        "machos": macho_records,
        "nested_bundles": nested_bundle_records,
        "app_entitlements": sorted(app_entitlements.keys()) if verify_signed else None,
        "user_path_hits": user_path_hits,
        "warnings": warnings,
        "problems": problems,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Scan/verify Violet Agent.app macOS bundle.")
    ap.add_argument("app", type=Path, help="Path to Violet Agent.app")
    ap.add_argument("--bundle-id", default="com.immortal.violet.agent")
    ap.add_argument("--arch", default="arm64")
    ap.add_argument("--team-id", default="3UGCLFLDJ6")
    ap.add_argument("--verify-signed", action="store_true", help="Also verify Developer ID signatures and entitlements")
    ap.add_argument(
        "--allow-resource-macho",
        action="store_true",
        help="Warn instead of failing if a Mach-O sits in Contents/Resources/",
    )
    ap.add_argument(
        "--allow-guest-image-paths",
        action="store_true",
        help="Warn instead of failing on build-machine /Users/ strings inside guest OS images",
    )
    ap.add_argument("--forbid-term", action="append", default=[], help="Extra forbidden string to reject")
    ap.add_argument("--json-out", type=Path, help="Write JSON report to this path")
    args = ap.parse_args()

    report = scan_bundle(
        args.app,
        expected_bundle_id=args.bundle_id,
        expected_arch=args.arch,
        team_id=args.team_id,
        verify_signed=args.verify_signed,
        allow_resource_macho=args.allow_resource_macho,
        extra_forbidden_terms=args.forbid_term,
        allow_guest_image_paths=args.allow_guest_image_paths,
    )

    if args.json_out:
        args.json_out.parent.mkdir(parents=True, exist_ok=True)
        args.json_out.write_text(json.dumps(report, indent=2) + "\n", encoding="utf-8")

    print(
        f"Bundle: {report['app']}\n"
        f"ID: {report.get('bundle_id')} | Version: {report.get('version')} ({report.get('build')}) | min macOS: {report.get('min_macos')}\n"
        f"Files: {report.get('file_count')} | Mach-Os: {report.get('macho_count')}"
    )
    for m in report.get("machos", []):
        sig = ""
        if "codesign" in m:
            cs = m["codesign"]
            sig = f" | team={cs['team_id']} runtime={cs['runtime']} ts={'yes' if cs['timestamp'] else 'no'} ents={m.get('entitlements')}"
        print(f"  Mach-O: {m['path']} archs={m['archs']} minos={m['minos']} dylibs={m['dylib_count']}{sig}")
    for w in report.get("warnings", []):
        print(f"WARNING: {w}")
    for p in report.get("problems", []):
        print(f"PROBLEM: {p}")
    print("SCAN PASSED" if report["passed"] else "SCAN FAILED")
    return 0 if report["passed"] else 1


if __name__ == "__main__":
    sys.exit(main())
