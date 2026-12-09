#!/usr/bin/env python3
"""Repeatable Developer ID signing, notarization, DMG packaging, stapling, and verification
for Violet Agent for macOS.

Mirrors the established Immortal Company / Lastbook macOS release sequence:
  1. Copy built Release Violet Agent.app into a clean output directory (never mutate source)
  2. Strip local debug symbols (-S) from main app binary if needed so no /Users/<dev> stabs ship
  3. Clear extended attributes (xattr -cr) and pre-scan the bundle (scan_macos_bundle.py)
  4. Sign bottom-up with Developer ID Application (pinned SHA-1), --options runtime --timestamp:
     - All nested Mach-O binaries/dylibs (applying required JIT entitlements to codex*)
     - All nested .bundle / .framework / .app / .xpc / .appex containers
     - Top-level Violet Agent.app with clean release VioletAgent.entitlements (no get-task-allow)
  5. Verify post-signing bundle integrity & smoke-run re-signed helper binaries (--version)
  6. Zip Violet Agent.app -> xcrun notarytool submit --wait -> fetch notary log (even on success) -> staple .app
  7. Package versioned UDZO DMG (Violet-Agent-<version>-macos-<arch>.dmg) with Applications drop link
  8. Sign DMG with Developer ID + --timestamp -> submit DMG to notarytool --wait -> fetch notary log -> staple DMG
  9. Exhaustive verification:
     - Mount DMG read-only and copy inside-DMG Violet Agent.app to a clean staging dir
     - Verify codesign --verify --deep --strict --verbose=4, xcrun stapler validate, spctl -a -vvv on BOTH DMG and inside-DMG app
     - Re-run scan_macos_bundle.py --verify-signed on inside-DMG app
 10. Emit versioned .sha256 and release-metadata.json
"""
from __future__ import annotations

import argparse
import datetime
import hashlib
import json
import os
import plistlib
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

from scan_macos_bundle import (
    BUNDLE_SUFFIXES,
    is_macho,
    scan_bundle,
)
from bundle_emulator import (
    QEMU_ENTITLEMENTS_PATH,
    refresh_manifest as refresh_emulator_manifest,
)

DEFAULT_IDENTITY = "6E1739CEBD219E54CDA4421ABE2496ADBBA3A4FF"
DEFAULT_TEAM_ID = "3UGCLFLDJ6"
DEFAULT_BUNDLE_ID = "com.immortal.violet.agent"
DEFAULT_KEY_PATH = Path.home() / ".appstoreconnect" / "private_keys" / "AuthKey_6W953KNZ4J.p8"
DEFAULT_KEY_ID = "6W953KNZ4J"
DEFAULT_ISSUER_ID = "f2a8bd72-1d69-4ac9-81ab-2b4230869627"
LASTBOOK_DMGBUILD = (
    Path.home()
    / "Documents/Codex/2026-11-12/lastbook-release-readiness/work/mac-dmg-tools/bin/dmgbuild"
)

CODEX_ENTITLEMENTS_PLIST = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>com.apple.security.cs.allow-jit</key>
	<true/>
	<key>com.apple.security.cs.allow-unsigned-executable-memory</key>
	<true/>
</dict>
</plist>
"""


def sha256_file(path: Path) -> str:
    h = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


class Runner:
    def __init__(self, log_dir: Path):
        self.log_dir = log_dir
        self.log_dir.mkdir(parents=True, exist_ok=True)
        self.steps: list[dict] = []

    def run(self, name: str, cmd: list[str], *, check: bool = True, env=None) -> subprocess.CompletedProcess:
        t0 = time.time()
        r = subprocess.run([str(c) for c in cmd], capture_output=True, text=True, env=env)
        elapsed = round(time.time() - t0, 2)
        log_file = self.log_dir / f"{name}.log"
        with log_file.open("a", encoding="utf-8") as fh:
            fh.write(f"$ {' '.join(map(str, cmd))}\n")
            fh.write(f"exit={r.returncode} elapsed={elapsed}s\n")
            fh.write(f"--- stdout ---\n{r.stdout}\n--- stderr ---\n{r.stderr}\n\n")
        self.steps.append({"step": name, "returncode": r.returncode, "seconds": elapsed})
        (self.log_dir / "steps.json").write_text(json.dumps(self.steps, indent=2) + "\n", encoding="utf-8")
        if check and r.returncode != 0:
            raise SystemExit(
                f"Step '{name}' failed (exit {r.returncode}). See {log_file}\n"
                f"stdout: {r.stdout[-1200:]}\nstderr: {r.stderr[-1200:]}"
            )
        return r


def build_auth_args(args) -> list[str]:
    if args.keychain_profile:
        return ["--keychain-profile", args.keychain_profile]
    key_path = Path(args.api_key).expanduser()
    if not key_path.is_file():
        raise SystemExit(f"App Store Connect API key not found: {key_path}")
    return ["--key", str(key_path), "--key-id", args.api_key_id, "--issuer", args.api_issuer]


def notarize_and_fetch_log(runner: Runner, name: str, artifact: Path, auth_args: list[str], out_dir: Path) -> tuple[dict, dict]:
    print(f"[notarize] Submitting {artifact.name} ({artifact.stat().st_size / (1024*1024):.1f} MiB)...")
    submit = runner.run(
        f"{name}-submit",
        ["xcrun", "notarytool", "submit", str(artifact), *auth_args, "--wait", "--output-format", "json"],
    )
    submit_json = json.loads(submit.stdout)
    (out_dir / f"{name}-submit.json").write_text(json.dumps(submit_json, indent=2) + "\n", encoding="utf-8")
    sub_id = submit_json.get("id", "")
    status = submit_json.get("status", "")
    print(f"[notarize] {artifact.name}: id={sub_id} status={status}")

    # Always fetch notarization log (even on Accepted) to check for warnings/issues
    log_json = {}
    if sub_id:
        log_r = runner.run(
            f"{name}-log",
            ["xcrun", "notarytool", "log", sub_id, *auth_args],
            check=False,
        )
        if log_r.stdout.strip():
            try:
                log_json = json.loads(log_r.stdout)
                (out_dir / f"{name}-log.json").write_text(
                    json.dumps(log_json, indent=2) + "\n", encoding="utf-8"
                )
            except json.JSONDecodeError:
                (out_dir / f"{name}-log.txt").write_text(log_r.stdout, encoding="utf-8")

    issues = log_json.get("issues") or []
    if issues:
        print(f"[notarize] {name} reported {len(issues)} issue(s):")
        for issue in issues[:10]:
            print(f"  - {issue.get('severity')}: {issue.get('path')} -> {issue.get('message')}")
    else:
        print(f"[notarize] {name} log: 0 issues / 0 warnings")

    if status != "Accepted":
        raise SystemExit(f"Notarization '{name}' failed with status={status!r} (id={sub_id})")

    return submit_json, log_json


def find_dmgbuild(explicit: str | None) -> Path | None:
    if explicit:
        p = Path(explicit)
        return p if p.is_file() else None
    found = shutil.which("dmgbuild")
    if found:
        return Path(found)
    if LASTBOOK_DMGBUILD.is_file():
        return LASTBOOK_DMGBUILD
    return None


def create_dmg(
    runner: Runner,
    app: Path,
    dmg_path: Path,
    out_dir: Path,
    dmgbuild_bin: Path | None,
) -> str:
    if dmg_path.exists():
        dmg_path.unlink()

    if dmgbuild_bin:
        icon_path = app / "Contents" / "Resources" / "AppIcon.icns"
        settings_lines = [
            f"files = [{str(app)!r}]",
            "symlinks = {'Applications': '/Applications'}",
            "window_rect = ((160, 140), (660, 420))",
            "icon_locations = {'Violet Agent.app': (175, 200), 'Applications': (485, 200)}",
            "icon_size = 112",
            "text_size = 15",
            "background = '#111015'",
            "hide_extensions = []",
            "show_toolbar = False",
            "show_status_bar = False",
            "show_sidebar = False",
            "show_tab_view = False",
            "default_view = 'icon-view'",
            "include_icon_view_settings = True",
            "format = 'UDZO'",
        ]
        if icon_path.is_file():
            settings_lines.append(f"icon = {str(icon_path)!r}")
        settings_file = out_dir / "dmg-settings.py"
        settings_file.write_text("\n".join(settings_lines) + "\n", encoding="utf-8")
        runner.run(
            "create-dmg",
            [str(dmgbuild_bin), "-s", str(settings_file), "Violet Agent", str(dmg_path)],
        )
        return f"dmgbuild ({dmgbuild_bin})"

    # Clean fallback using built-in hdiutil
    with tempfile.TemporaryDirectory(prefix="violet-dmg-stage-") as stage:
        stage_dir = Path(stage)
        runner.run("dmg-stage-copy", ["ditto", str(app), str(stage_dir / app.name)])
        (stage_dir / "Applications").symlink_to("/Applications")
        runner.run(
            "create-dmg",
            [
                "hdiutil",
                "create",
                "-volname",
                "Violet Agent",
                "-srcfolder",
                str(stage_dir),
                "-ov",
                "-format",
                "UDZO",
                str(dmg_path),
            ],
        )
    return "hdiutil"


def git_head_commit(repo_dir: Path) -> str:
    r = subprocess.run(["git", "-C", str(repo_dir), "rev-parse", "HEAD"], capture_output=True, text=True)
    return r.stdout.strip() if r.returncode == 0 else ""


def sign_bundle_inside_out(
    runner: Runner,
    app: Path,
    identity: str,
    app_entitlements: Path,
    codex_entitlements: Path,
) -> dict:
    # 1. Strip debug symbols (-S) from main app executable so no /Users/<dev> OSO stabs remain
    info = plistlib.loads((app / "Contents" / "Info.plist").read_bytes())
    main_exec = app / "Contents" / "MacOS" / info["CFBundleExecutable"]
    runner.run("strip-main-exec", ["strip", "-S", str(main_exec)])

    # 2. Remove extended attributes, Finder info, quarantine flags, resource forks
    runner.run("xattr-clear", ["xattr", "-cr", str(app)])

    # 3. Collect all Mach-O files inside the app EXCEPT the main executable (which gets signed with the top-level app)
    machos = [
        p
        for p in app.rglob("*")
        if not p.is_symlink() and p.is_file() and p != main_exec and is_macho(p)
    ]
    machos.sort(key=lambda p: (len(p.parts), str(p)), reverse=True)

    for p in machos:
        cmd = [
            "codesign",
            "--force",
            "--sign",
            identity,
            "--timestamp",
            "--options",
            "runtime",
        ]
        if p.name.startswith("codex"):
            cmd += ["--entitlements", str(codex_entitlements)]
        elif p.name == "qemu-system-aarch64":
            cmd += ["--entitlements", str(QEMU_ENTITLEMENTS_PATH)]
        cmd.append(str(p))
        runner.run("sign-machos", cmd)

    # 3b. If the bundled emulator is present, refresh manifest.json SHA-256 digests
    # now that qemu-system-aarch64 has its final Developer ID signature, BEFORE
    # signing the top-level app bundle (which seals Contents/Resources/).
    if (app / "Contents" / "Resources" / "Emulator" / "manifest.json").is_file():
        refresh_emulator_manifest(app)

    # 4. Sign all nested bundles/frameworks/apps/xpc deepest-first
    nested_bundles = [
        p
        for p in app.rglob("*")
        if not p.is_symlink() and p.is_dir() and p.name.endswith(BUNDLE_SUFFIXES)
    ]
    nested_bundles.sort(key=lambda p: (len(p.parts), str(p)), reverse=True)
    for b in nested_bundles:
        runner.run(
            "sign-nested-bundles",
            [
                "codesign",
                "--force",
                "--sign",
                identity,
                "--timestamp",
                "--options",
                "runtime",
                str(b),
            ],
        )

    # 4b. Explicit Sparkle 2 bottom-up sequence if Sparkle.framework is present
    # (Autoupdate -> Updater.app -> Sparkle.framework, all with --options runtime --timestamp, no --deep)
    sparkle_fw = app / "Contents" / "Frameworks" / "Sparkle.framework"
    if sparkle_fw.is_dir():
        sparkle_ver = sparkle_fw / "Versions" / "B"
        sparkle_targets = []
        for xpc in sorted(sparkle_ver.glob("XPCServices/*.xpc")):
            if xpc.is_dir() and not xpc.is_symlink():
                sparkle_targets.append(("sign-sparkle-xpc", xpc))
        autoupdate = sparkle_ver / "Autoupdate"
        if autoupdate.is_file() and not autoupdate.is_symlink():
            sparkle_targets.append(("sign-sparkle-autoupdate", autoupdate))
        updater_app = sparkle_ver / "Updater.app"
        if updater_app.is_dir() and not updater_app.is_symlink():
            sparkle_targets.append(("sign-sparkle-updater", updater_app))
        sparkle_targets.append(("sign-sparkle-framework", sparkle_fw))
        for step_name, target in sparkle_targets:
            runner.run(
                step_name,
                [
                    "codesign",
                    "--force",
                    "--sign",
                    identity,
                    "--timestamp",
                    "--options",
                    "runtime",
                    str(target),
                ],
            )

    # 5. Sign top-level app bundle with clean release entitlements (NO --deep)
    runner.run(
        "sign-app",
        [
            "codesign",
            "--force",
            "--sign",
            identity,
            "--timestamp",
            "--options",
            "runtime",
            "--entitlements",
            str(app_entitlements),
            str(app),
        ],
    )

    return {
        "nested_machos_signed": [p.relative_to(app).as_posix() for p in machos],
        "nested_bundles_signed": [b.relative_to(app).as_posix() for b in nested_bundles],
    }


def smoke_test_helpers(runner: Runner, app: Path) -> list[dict]:
    results = []
    for p in sorted(app.rglob("*")):
        if p.is_symlink() or not p.is_file() or not is_macho(p):
            continue
        if (
            p.name.startswith("codex")
            or p.name.startswith("gh-")
            or p.name == "gh"
            or p.name == "qemu-system-aarch64"
        ):
            r = runner.run(f"smoke-{p.name}", [str(p), "--version"])
            results.append(
                {
                    "binary": p.relative_to(app).as_posix(),
                    "version_output": (r.stdout or r.stderr).strip().splitlines()[0]
                    if (r.stdout or r.stderr).strip()
                    else "",
                }
            )
    return results


def verify_dmg_and_inside_app(
    runner: Runner,
    dmg_path: Path,
    expected_bundle_id: str,
    expected_arch: str,
    team_id: str,
    allow_resource_macho: bool,
    out_dir: Path,
) -> dict:
    # Verify DMG itself
    runner.run("verify-codesign-dmg", ["codesign", "--verify", "--strict", "--verbose=4", str(dmg_path)])
    stapler_dmg = runner.run("verify-stapler-dmg", ["xcrun", "stapler", "validate", str(dmg_path)])
    spctl_dmg = runner.run(
        "verify-spctl-dmg",
        ["spctl", "-a", "-vvv", "-t", "open", "--context", "context:primary-signature", str(dmg_path)],
    )
    dmg_spctl_out = spctl_dmg.stdout + spctl_dmg.stderr
    if "source=Notarized Developer ID" not in dmg_spctl_out:
        raise SystemExit(f"spctl on DMG did not report Notarized Developer ID:\n{dmg_spctl_out}")

    # Mount DMG read-only and verify the app inside it
    with tempfile.TemporaryDirectory(prefix="violet-dmg-verify-") as tmp:
        tmp_path = Path(tmp)
        mount_point = tmp_path / "mount"
        mount_point.mkdir()
        staged_app = tmp_path / "Violet Agent.app"
        runner.run(
            "verify-dmg-attach",
            ["hdiutil", "attach", "-readonly", "-nobrowse", "-mountpoint", str(mount_point), str(dmg_path)],
        )
        try:
            mounted_app = mount_point / "Violet Agent.app"
            if not mounted_app.is_dir():
                raise SystemExit(f"Mounted DMG missing Violet Agent.app at {mount_point}")
            apps_link = mount_point / "Applications"
            if not apps_link.is_symlink() or os.readlink(apps_link) != "/Applications":
                raise SystemExit("Mounted DMG missing Applications -> /Applications symlink")
            runner.run("verify-dmg-ditto", ["ditto", str(mounted_app), str(staged_app)])
        finally:
            runner.run("verify-dmg-detach", ["hdiutil", "detach", str(mount_point), "-force"], check=False)

        runner.run(
            "verify-codesign-inside-app",
            ["codesign", "--verify", "--deep", "--strict", "--verbose=4", str(staged_app)],
        )
        stapler_app = runner.run("verify-stapler-inside-app", ["xcrun", "stapler", "validate", str(staged_app)])
        spctl_app = runner.run(
            "verify-spctl-inside-app",
            ["spctl", "-a", "-vvv", "-t", "execute", str(staged_app)],
        )
        app_spctl_out = spctl_app.stdout + spctl_app.stderr
        if "source=Notarized Developer ID" not in app_spctl_out:
            raise SystemExit(f"spctl on inside-DMG app did not report Notarized Developer ID:\n{app_spctl_out}")

        scan = scan_bundle(
            staged_app,
            expected_bundle_id=expected_bundle_id,
            expected_arch=expected_arch,
            team_id=team_id,
            verify_signed=True,
            allow_guest_image_paths=True,
            allow_resource_macho=allow_resource_macho,
            extra_forbidden_terms=[],
        )
        (out_dir / "post-dmg-scan.json").write_text(json.dumps(scan, indent=2) + "\n", encoding="utf-8")
        if not scan["passed"]:
            raise SystemExit(f"Post-DMG bundle scan failed: {scan['problems']}")

        helper_smoke = smoke_test_helpers(runner, staged_app)

    return {
        "dmg_stapler": (stapler_dmg.stdout + stapler_dmg.stderr).strip(),
        "dmg_spctl": dmg_spctl_out.strip(),
        "inside_app_stapler": (stapler_app.stdout + stapler_app.stderr).strip(),
        "inside_app_spctl": app_spctl_out.strip(),
        "post_dmg_scan_passed": scan["passed"],
        "machos_verified": scan["macho_count"],
        "helper_smoke": helper_smoke,
    }


def main() -> int:
    ap = argparse.ArgumentParser(description="Sign, notarize, package, staple, and verify Violet Agent for macOS.")
    ap.add_argument("--app", type=Path, required=True, help="Input built Release Violet Agent.app")
    ap.add_argument("--out-dir", type=Path, required=True, help="Clean output directory for release artifacts")
    ap.add_argument("--entitlements", type=Path, help="Path to VioletAgent.entitlements")
    ap.add_argument("--identity", default=DEFAULT_IDENTITY, help="Developer ID SHA-1 or identity name")
    ap.add_argument("--team-id", default=DEFAULT_TEAM_ID)
    ap.add_argument("--bundle-id", default=DEFAULT_BUNDLE_ID)
    ap.add_argument("--arch", default="arm64")
    ap.add_argument("--version", help="Override version (default: CFBundleShortVersionString)")
    ap.add_argument("--source-commit", help="Git commit SHA (default: git rev-parse HEAD)")
    ap.add_argument("--keychain-profile", help="Optional xcrun notarytool keychain profile name")
    ap.add_argument("--api-key", default=str(DEFAULT_KEY_PATH), help="App Store Connect .p8 key path")
    ap.add_argument("--api-key-id", default=DEFAULT_KEY_ID)
    ap.add_argument("--api-issuer", default=DEFAULT_ISSUER_ID)
    ap.add_argument("--dmgbuild", help="Optional path to dmgbuild binary")
    ap.add_argument("--allow-resource-macho", action="store_true")
    ap.add_argument("--skip-notarize", action="store_true", help="Sign and package only (local dry-run)")
    ap.add_argument("--clean-out", action="store_true", help="Remove existing --out-dir before running")
    args = ap.parse_args()

    src_app = args.app.resolve()
    if not src_app.is_dir() or not (src_app / "Contents" / "Info.plist").is_file():
        raise SystemExit(f"Invalid --app bundle: {src_app}")

    script_dir = Path(__file__).resolve().parent
    mac_dir = script_dir.parent
    repo_dir = mac_dir.parent.parent
    entitlements = (args.entitlements or (mac_dir / "VioletAgent" / "VioletAgent.entitlements")).resolve()
    if not entitlements.is_file():
        raise SystemExit(f"Entitlements file not found: {entitlements}")

    # Confirm entitlements file itself does not contain get-task-allow
    ent_dict = plistlib.loads(entitlements.read_bytes())
    if ent_dict.get("com.apple.security.get-task-allow"):
        raise SystemExit(f"Release entitlements file must NOT contain get-task-allow: {entitlements}")

    out_dir = args.out_dir.resolve()
    if out_dir.exists():
        if args.clean_out:
            shutil.rmtree(out_dir)
        else:
            raise SystemExit(f"Output directory already exists (pass --clean-out to replace): {out_dir}")
    out_dir.mkdir(parents=True)

    logs_dir = out_dir / "logs"
    runner = Runner(logs_dir)

    info = plistlib.loads((src_app / "Contents" / "Info.plist").read_bytes())
    version = args.version or str(info["CFBundleShortVersionString"])
    build = str(info["CFBundleVersion"])
    min_macos = str(info.get("LSMinimumSystemVersion", "15.0"))
    source_commit = args.source_commit or git_head_commit(repo_dir)

    work_app = out_dir / "Violet Agent.app"
    dmg_name = f"Violet-Agent-{version}-macos-{args.arch}.dmg"
    dmg_path = out_dir / dmg_name
    sha_path = out_dir / f"{dmg_name}.sha256"
    meta_path = out_dir / "release-metadata.json"

    print(f"[release] Copying {src_app} -> {work_app}")
    runner.run("copy-app", ["ditto", str(src_app), str(work_app)])

    # Write deterministic codex helper entitlements to logs_dir for full auditability
    codex_ent_path = logs_dir / "codex-helper.entitlements"
    codex_ent_path.write_text(CODEX_ENTITLEMENTS_PLIST, encoding="utf-8")

    # Sign inside-out (strips main binary debug symbols, clears xattrs, signs Mach-Os -> bundles -> app)
    print("[release] Stripping debug symbols, clearing xattrs, and signing inside-out...")
    sign_info = sign_bundle_inside_out(
        runner,
        work_app,
        args.identity,
        entitlements,
        codex_ent_path,
    )

    # Scan signed bundle (checks Info.plist, no dev paths, dylibs, signatures, entitlements, xattrs)
    print("[release] Scanning signed bundle...")
    signed_scan = scan_bundle(
        work_app,
        expected_bundle_id=args.bundle_id,
        expected_arch=args.arch,
        team_id=args.team_id,
        verify_signed=True,
        allow_guest_image_paths=True,
        allow_resource_macho=args.allow_resource_macho,
        extra_forbidden_terms=[],
    )
    (logs_dir / "signed-scan.json").write_text(json.dumps(signed_scan, indent=2) + "\n", encoding="utf-8")
    if not signed_scan["passed"]:
        raise SystemExit("Signed bundle scan FAILED:\n  " + "\n  ".join(signed_scan["problems"]))
    print(
        f"[release] Signed bundle scan PASSED: {signed_scan['file_count']} files, "
        f"{signed_scan['macho_count']} Mach-Os verified"
    )

    # Smoke-test re-signed bundled CLI helpers right away
    smoke = smoke_test_helpers(runner, work_app)
    for item in smoke:
        print(f"[release] Helper smoke OK: {item['binary']} -> {item['version_output']}")

    notary_app_id = None
    notary_dmg_id = None
    notary_app_issues = []
    notary_dmg_issues = []

    if not args.skip_notarize:
        auth_args = build_auth_args(args)
        app_zip = out_dir / f"Violet-Agent-{version}-notary-upload.zip"
        print(f"[release] Archiving app for notarization: {app_zip.name}")
        runner.run("zip-app", ["ditto", "-c", "-k", "--keepParent", str(work_app), str(app_zip)])
        app_sub, app_log = notarize_and_fetch_log(runner, "notary-app", app_zip, auth_args, logs_dir)
        notary_app_id = app_sub.get("id")
        notary_app_issues = app_log.get("issues") or []
        app_zip.unlink()

        print("[release] Stapling notarization ticket to Violet Agent.app...")
        runner.run("staple-app", ["xcrun", "stapler", "staple", str(work_app)])
        runner.run("validate-staple-app", ["xcrun", "stapler", "validate", str(work_app)])

    # Package DMG containing the stapled Violet Agent.app + Applications drop link
    dmgbuild_bin = find_dmgbuild(args.dmgbuild)
    print(f"[release] Building DMG {dmg_name}...")
    dmg_tool_used = create_dmg(runner, work_app, dmg_path, out_dir, dmgbuild_bin)
    print(f"[release] DMG built via {dmg_tool_used}: {dmg_path.stat().st_size / (1024*1024):.2f} MiB")

    # Sign DMG
    print("[release] Signing DMG with Developer ID...")
    runner.run("sign-dmg", ["codesign", "--force", "--sign", args.identity, "--timestamp", str(dmg_path)])

    verify_summary = {}
    if not args.skip_notarize:
        dmg_sub, dmg_log = notarize_and_fetch_log(runner, "notary-dmg", dmg_path, auth_args, logs_dir)
        notary_dmg_id = dmg_sub.get("id")
        notary_dmg_issues = dmg_log.get("issues") or []

        print("[release] Stapling notarization ticket to DMG...")
        runner.run("staple-dmg", ["xcrun", "stapler", "staple", str(dmg_path)])

        print("[release] Running exhaustive post-staple verification (DMG + mounted inside-DMG app)...")
        verify_summary = verify_dmg_and_inside_app(
            runner,
            dmg_path,
            args.bundle_id,
            args.arch,
            args.team_id,
            args.allow_resource_macho,
            logs_dir,
        )

    dmg_sha = sha256_file(dmg_path)
    dmg_size = dmg_path.stat().st_size
    sha_path.write_text(f"{dmg_sha}  {dmg_name}\n", encoding="utf-8")

    metadata = {
        "product": "Violet Agent",
        "bundle_id": args.bundle_id,
        "version": version,
        "build": build,
        "platform": "macos",
        "arch": args.arch,
        "min_macos": min_macos,
        "source_commit": source_commit,
        "filename": dmg_name,
        "sha256": dmg_sha,
        "size_bytes": dmg_size,
        "notarization_id": notary_dmg_id,
        "notary_app_id": notary_app_id,
        "notary_dmg_id": notary_dmg_id,
        "notary_app_issues": notary_app_issues,
        "notary_dmg_issues": notary_dmg_issues,
        "team_id": args.team_id,
        "signing_identity_sha1": args.identity,
        "dmg_tool": dmg_tool_used,
        "signed_nested_machos": sign_info["nested_machos_signed"],
        "signed_nested_bundles": sign_info["nested_bundles_signed"],
        "verification": verify_summary,
        "published_at": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    meta_path.write_text(json.dumps(metadata, indent=2) + "\n", encoding="utf-8")

    print("\n=== RELEASE ARTIFACTS READY ===")
    print(f"DMG:      {dmg_path} ({dmg_size} bytes)")
    print(f"SHA-256:  {dmg_sha}")
    print(f"Checksum: {sha_path}")
    print(f"Metadata: {meta_path}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
