#!/usr/bin/env python3
"""Unit tests for scan_macos_bundle.py, shield_models.py caching, and assemble_release_app.py xcodegen stamping."""
from __future__ import annotations

import hashlib
import json
import os
import plistlib
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
import zipfile
from pathlib import Path
from unittest import mock

SCRIPTS_DIR = Path(__file__).resolve().parent
sys.path.insert(0, str(SCRIPTS_DIR))

import assemble_release_app as ara  # noqa: E402
import bundle_emulator as be  # noqa: E402
import mac_build_utils as mbu  # noqa: E402
import scan_macos_bundle as smb  # noqa: E402
import shield_models as sm  # noqa: E402
import sign_and_notarize_macos as snm  # noqa: E402

REPO_ROOT = SCRIPTS_DIR.parents[2]
sys.path.insert(0, str(REPO_ROOT / "tools"))
import release_pipeline  # noqa: E402


def _make_thin_arm64_binary(dst: Path) -> None:
    """Compile a minimal thin arm64 Mach-O executable with zero /Users paths."""
    subprocess.run(
        ["/usr/bin/cc", "-arch", "arm64", "-x", "c", "-", "-o", str(dst)],
        input=b"int main(void) { return 0; }\n",
        check=True,
        capture_output=True,
    )


def _make_minimal_app(root: Path, *, binary_src: Path | None = None) -> Path:
    app = root / "Violet Agent.app"
    macos = app / "Contents" / "MacOS"
    res = app / "Contents" / "Resources"
    macos.mkdir(parents=True)
    res.mkdir(parents=True)
    if binary_src is None:
        _make_thin_arm64_binary(macos / "VioletAgent")
    else:
        shutil.copyfile(binary_src, macos / "VioletAgent")
        (macos / "VioletAgent").chmod(0o755)
    info = {
        "CFBundleIdentifier": "com.immortal.violet.agent",
        "CFBundleExecutable": "VioletAgent",
        "CFBundleShortVersionString": "1.3.0",
        "CFBundleVersion": "8",
        "LSMinimumSystemVersion": "15.0",
    }
    (app / "Contents" / "Info.plist").write_bytes(plistlib.dumps(info))
    return app


class ScanMacosBundleTests(unittest.TestCase):
    def test_macho_parity_universal_and_thin(self) -> None:
        for cand in (Path("/usr/bin/true"), Path("/usr/bin/python3")):
            if not cand.is_file():
                continue
            got = mbu.inspect_macho(cand)
            self.assertIsNotNone(got, f"Expected Mach-O parse for {cand}")
            archs = subprocess.check_output(["lipo", "-archs", str(cand)], text=True).split()
            self.assertEqual(got["archs"], archs)
            otool_l = subprocess.check_output(["otool", "-L", str(cand)], text=True).splitlines()[1:]
            libs = [line.strip().split(" (")[0] for line in otool_l if line.strip()]
            self.assertEqual(got["libs"], libs)

    def test_catches_developer_plist_user_paths_and_allows_windows_and_ci_runner(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            app = _make_minimal_app(tmp)

            rep = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
            )
            self.assertTrue(rep["passed"], f"Clean minimal bundle failed: {rep['problems']}")

            # Windows path docstring (e.g. C:/Users/Barney) must not false-positive
            (app / "Contents" / "Resources" / "win.txt").write_text("C:/Users/Barney/example\n", encoding="utf-8")
            rep_win = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
            )
            self.assertTrue(rep_win["passed"], f"Windows path false-positived: {rep_win['problems']}")

            # POSIX /Users/<name> leak in non-CLI resource fails
            leak = app / "Contents" / "Resources" / "leak.txt"
            leak.write_text("built at /Users/alice/repo/src/main.swift\n", encoding="utf-8")
            # Forbidden VioletRepoPath in Info.plist fails
            info_p = app / "Contents" / "Info.plist"
            info = plistlib.loads(info_p.read_bytes())
            info["VioletRepoPath"] = "/Users/alice/VioletOS"
            info_p.write_bytes(plistlib.dumps(info))

            rep_bad = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
            )
            self.assertFalse(rep_bad["passed"])
            joined = "\n".join(rep_bad["problems"])
            self.assertIn("VioletRepoPath", joined)
            self.assertIn("/Users/alice", joined)

            # Nested archive containing Mach-O is caught
            leak.unlink()
            del info["VioletRepoPath"]
            info_p.write_bytes(plistlib.dumps(info))
            zpath = app / "Contents" / "Resources" / "nested.zip"
            with zipfile.ZipFile(zpath, "w") as zf:
                zf.write("/usr/bin/true", arcname="bin/true")
            rep_arc = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
            )
            self.assertFalse(rep_arc["passed"])
            self.assertTrue(any("Archive inside bundle contains Mach-O" in p for p in rep_arc["problems"]))

    def test_guest_image_user_path_flag_and_emulator_manifest(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            app = _make_minimal_app(Path(td))
            helpers = app / "Contents" / "Helpers" / "emulator"
            emu_res = app / "Contents" / "Resources" / "Emulator"
            img_dir = emu_res / "image"
            lic_dir = emu_res / "LICENSES"
            helpers.mkdir(parents=True)
            img_dir.mkdir(parents=True)
            (lic_dir / "qemu").mkdir(parents=True)

            _make_thin_arm64_binary(helpers / "qemu-system-aarch64")
            (img_dir / "qemu64.json").write_text(json.dumps({"board": "qemu64", "image": "qemu64.bin"}), encoding="utf-8")
            (img_dir / "qemu64.bin").write_bytes(b"kernel-with-/Users/builder/path")
            (img_dir / "initfs.cpio").write_bytes(b"initfs-data")
            (lic_dir / "THIRD_PARTY_EMULATOR_NOTICES.txt").write_text("QEMU GPLv2\n", encoding="utf-8")
            (lic_dir / "qemu" / "COPYING").write_text("GPLv2\n", encoding="utf-8")
            (lic_dir / "qemu" / "LICENSE").write_text("QEMU License\n", encoding="utf-8")
            manifest = be._compute_manifest(app, qemu_version="11.1.4", image_version="1.3.0")
            (emu_res / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

            # Strict release mode fails on guest image /Users path
            rep_strict = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
                allow_guest_image_paths=False,
            )
            self.assertFalse(rep_strict["passed"])
            self.assertTrue(any("/Users/builder" in p for p in rep_strict["problems"]))

            # Allowing guest image paths passes with warning while verifying manifest digests
            rep_warn = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
                allow_guest_image_paths=True,
            )
            self.assertTrue(rep_warn["passed"], rep_warn["problems"])
            self.assertTrue(any("/Users/builder" in w for w in rep_warn["warnings"]))

            # Tamper initfs.cpio and delete license -> caught
            (img_dir / "initfs.cpio").write_bytes(b"tampered-initfs")
            (lic_dir / "qemu" / "COPYING").unlink()
            rep_tampered = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
                allow_guest_image_paths=True,
            )
            self.assertFalse(rep_tampered["passed"])
            joined = "\n".join(rep_tampered["problems"])
            self.assertIn("Emulator manifest SHA-256 mismatch for initfs", joined)
            self.assertIn("Missing Emulator license file: qemu/COPYING", joined)

    def test_verify_signed_catches_missing_entitlements_and_get_task_allow(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            app = _make_minimal_app(Path(td))
            fake_cs = {
                "identifier": "com.immortal.violet.agent",
                "format": "Mach-O thin (arm64)",
                "flags": "CodeDirectory flags=0x10000(runtime)",
                "runtime": True,
                "adhoc": False,
                "authorities": ["Developer ID Application: Test (3UGCLFLDJ6)"],
                "team_id": "3UGCLFLDJ6",
                "timestamp": "Dec 9, 2026",
            }
            bad_ents = {"com.apple.security.get-task-allow": True, "com.apple.security.device.camera": True}

            def fake_inspect(_path: Path):
                return True, "", fake_cs, bad_ents

            ok_sub = subprocess.CompletedProcess([], 0, stdout="", stderr="")
            with mock.patch.object(smb, "inspect_codesign_and_entitlements", side_effect=fake_inspect), \
                 mock.patch.object(smb, "run_cmd", return_value=ok_sub):
                rep = smb.scan_bundle(
                    app,
                    expected_bundle_id="com.immortal.violet.agent",
                    expected_arch="arm64",
                    team_id="3UGCLFLDJ6",
                    verify_signed=True,
                    allow_resource_macho=False,
                    extra_forbidden_terms=[],
                )
            self.assertFalse(rep["passed"])
            joined = "\n".join(rep["problems"])
            self.assertIn("get-task-allow", joined)
            self.assertIn("com.apple.security.device.audio-input", joined)

    def test_third_party_cli_rejects_non_runner_user_and_nested_bundle_requires_dev_id(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            app = _make_minimal_app(tmp)
            helpers = app / "Contents" / "Helpers"
            helpers.mkdir(parents=True)
            cli = helpers / "codex-aarch64"
            _make_thin_arm64_binary(cli)
            # Append a non-runner developer path (/Users/someoneelse/) into CLI binary
            with cli.open("ab") as fh:
                fh.write(b"\x00/Users/someoneelse/codex-src\x00")
            # Nested framework bundle missing Developer ID Authority (even with matching team_id)
            fw = app / "Contents" / "Frameworks" / "Fake.framework"
            fw.mkdir(parents=True)

            app_res = app.resolve()
            cli_res = cli.resolve()
            fw_res = fw.resolve()

            def fake_inspect(path: Path):
                pres = path.resolve()
                is_bundle = pres == fw_res
                auths = ["Apple Development: Wrong"] if is_bundle else ["Developer ID Application: Test (3UGCLFLDJ6)"]
                ents = {}
                if pres == app_res:
                    ents = {"com.apple.security.device.audio-input": True, "com.apple.security.device.camera": True}
                elif pres == cli_res:
                    ents = {"com.apple.security.cs.allow-jit": True, "com.apple.security.cs.allow-unsigned-executable-memory": True}
                return True, "", {
                    "identifier": "x", "format": "Mach-O", "flags": "(runtime)",
                    "runtime": True, "adhoc": False, "authorities": auths,
                    "team_id": "3UGCLFLDJ6", "timestamp": "Dec 9, 2026",
                }, ents

            ok_sub = subprocess.CompletedProcess([], 0, stdout="", stderr="")
            with mock.patch.object(smb, "inspect_codesign_and_entitlements", side_effect=fake_inspect), \
                 mock.patch.object(smb, "run_cmd", return_value=ok_sub):
                rep = smb.scan_bundle(
                    app,
                    expected_bundle_id="com.immortal.violet.agent",
                    expected_arch="arm64",
                    team_id="3UGCLFLDJ6",
                    verify_signed=True,
                    allow_resource_macho=False,
                    extra_forbidden_terms=[],
                )
            self.assertFalse(rep["passed"])
            joined = "\n".join(rep["problems"])
            self.assertIn("/Users/someoneelse", joined)
            self.assertIn("Missing Developer ID Authority on nested bundle Contents/Frameworks/Fake.framework", joined)

    def test_fat64_macho_parsing_and_all_slice_dylib_check(self) -> None:
        def _build_thin_slice(cputype: int, cpusubtype: int, dylib: str) -> bytes:
            # LC_LOAD_DYLIB (0xC): cmd, cmdsize, str_offset(24), ts, curver, compatver + cstr padded to 8
            sbytes = dylib.encode("utf-8") + b"\x00"
            pad = (8 - ((24 + len(sbytes)) % 8)) % 8
            cmdsize = 24 + len(sbytes) + pad
            lc = struct.pack("<IIIIII", 0xC, cmdsize, 24, 2, 0x10000, 0x10000) + sbytes + (b"\x00" * pad)
            hdr = struct.pack("<IiiIIIII", 0xFEEDFACF, cputype, cpusubtype, 2, 1, len(lc), 0, 0)
            return hdr + lc

        s_arm64 = _build_thin_slice(0x0100000C, 0, "/usr/lib/libSystem.B.dylib")
        s_x64 = _build_thin_slice(0x01000007, 3, "/opt/homebrew/lib/bad.dylib")
        # Fat64 header (8B) + 2x struct fat_arch_64 (32B each -> total 72B header)
        off1 = 72
        off2 = off1 + len(s_arm64)
        fat_hdr = struct.pack(">II", 0xCAFEBABF, 2)
        e1 = struct.pack(">iiQQII", 0x0100000C, 0, off1, len(s_arm64), 3, 0)
        e2 = struct.pack(">iiQQII", 0x01000007, 3, off2, len(s_x64), 3, 0)
        with tempfile.TemporaryDirectory() as td:
            app = _make_minimal_app(Path(td))
            fat64_bin = app / "Contents" / "Helpers" / "universal64-tool"
            fat64_bin.parent.mkdir(parents=True)
            fat64_bin.write_bytes(fat_hdr + e1 + e2 + s_arm64 + s_x64)
            info = mbu.inspect_macho(fat64_bin)
            self.assertIsNotNone(info)
            self.assertEqual(info["archs"], ["arm64", "x86_64"])
            self.assertIn("/opt/homebrew/lib/bad.dylib", info["all_libs"])
            rep = smb.scan_bundle(
                app,
                expected_bundle_id="com.immortal.violet.agent",
                expected_arch="arm64",
                team_id="3UGCLFLDJ6",
                verify_signed=False,
                allow_resource_macho=False,
                extra_forbidden_terms=[],
            )
            self.assertFalse(rep["passed"])
            self.assertTrue(any("/opt/homebrew/lib/bad.dylib" in p for p in rep["problems"]))


class ShieldCacheInvalidationTests(unittest.TestCase):
    def test_compile_cache_invalidates_on_weight_or_env_change_and_leaves_no_dotfiles(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "build" / "shield"
            resources = tmp / "App.app" / "Contents" / "Resources"
            for rel in sm.REQUIRED_STAGED_FILES:
                p = stage / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(b"pkg:" + rel.encode("utf-8"))
            (stage / "ShieldFixtures.json").write_text("[]\n", encoding="utf-8")

            compile_calls: list[str] = []

            def fake_run(cmd, **kwargs):
                if len(cmd) >= 4 and cmd[:3] == ["xcrun", "coremlc", "compile"]:
                    pkg = Path(cmd[3])
                    out_dir = Path(cmd[4])
                    model_name = pkg.stem
                    compile_calls.append(model_name)
                    mc = out_dir / f"{model_name}.mlmodelc"
                    mc.mkdir(parents=True, exist_ok=True)
                    (mc / "coremldata.bin").write_bytes(b"compiled:" + model_name.encode("utf-8"))
                    return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")
                if cmd and cmd[0] == "/usr/bin/xattr":
                    return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")
                raise AssertionError(f"Unexpected subprocess command: {cmd}")

            with mock.patch.object(sm.subprocess, "run", side_effect=fake_run), \
                 mock.patch.object(sm, "_coremlc_env_key", return_value="coremlc-16.0|15.2"):
                self.assertEqual(sm.bundle_assets(stage_dir=stage, resources_dir=resources), 0)
                self.assertEqual(sorted(compile_calls), ["VioletShieldEmbedder", "VioletShieldHead"])
                self.assertEqual(sm.verify_resources(resources), 0)
                # Verify no hidden stamp dotfiles inside Resources/
                dotfiles = [p for p in resources.rglob(".*") if p.is_file()]
                self.assertEqual(dotfiles, [], f"Unexpected dotfiles in Resources/: {dotfiles}")

                # 2nd run: zero recompiles
                compile_calls.clear()
                self.assertEqual(sm.bundle_assets(stage_dir=stage, resources_dir=resources), 0)
                self.assertEqual(compile_calls, [])

                # Mutating model weight invalidates compile stamp
                (stage / "VioletShieldHead.mlpackage/Data/com.apple.CoreML/weights/weight.bin").write_bytes(b"v2-weights")
                compile_calls.clear()
                self.assertEqual(sm.bundle_assets(stage_dir=stage, resources_dir=resources), 0)
                self.assertEqual(sorted(compile_calls), ["VioletShieldEmbedder", "VioletShieldHead"])

            # Mutating coremlc/SDK env key invalidates compile stamp
            with mock.patch.object(sm.subprocess, "run", side_effect=fake_run), \
                 mock.patch.object(sm, "_coremlc_env_key", return_value="coremlc-16.1|15.4"):
                compile_calls.clear()
                self.assertEqual(sm.bundle_assets(stage_dir=stage, resources_dir=resources), 0)
                self.assertEqual(sorted(compile_calls), ["VioletShieldEmbedder", "VioletShieldHead"])

    def test_stage_assets_respects_override_and_lockfile_upgrade(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            tmp = Path(td)
            stage = tmp / "stage"
            cache = tmp / "cache"
            lock_path = tmp / "lock.json"

            def _populate_rev(rev: str, marker: bytes) -> None:
                files = []
                for rel in list(sm.REQUIRED_STAGED_FILES) + ["ShieldFixtures.json"]:
                    p = cache / rev / rel
                    p.parent.mkdir(parents=True, exist_ok=True)
                    data = marker + rel.encode("utf-8")
                    p.write_bytes(data)
                    files.append({
                        "remote": rel,
                        "local": rel,
                        "size": len(data),
                        "sha256": hashlib.sha256(data).hexdigest(),
                    })
                lock_path.write_text(json.dumps({
                    "repo": "x/y",
                    "revision": rev,
                    "url_template": "https://example.invalid/{repo}/{revision}/{remote}",
                    "files": files,
                }), encoding="utf-8")

            _populate_rev("rev1", b"v1:")
            self.assertTrue(sm.stage_assets(stage, cache_root=cache, allow_fetch=False, lock_path=lock_path))
            self.assertTrue((stage / "ShieldTokenizer/tokenizer.json").read_bytes().startswith(b"v1:"))

            # Upgrading lockfile to rev2 must refresh lock-stamped stage_dir
            _populate_rev("rev2", b"v2:")
            self.assertTrue(sm.stage_assets(stage, cache_root=cache, allow_fetch=False, lock_path=lock_path))
            self.assertTrue((stage / "ShieldTokenizer/tokenizer.json").read_bytes().startswith(b"v2:"))

            # VIOLET_SHIELD_ASSETS override takes precedence over existing staged files
            override = tmp / "override"
            for rel in sm.REQUIRED_STAGED_FILES:
                p = override / rel
                p.parent.mkdir(parents=True, exist_ok=True)
                p.write_bytes(b"ovr:" + rel.encode("utf-8"))
            with mock.patch.dict(os.environ, {"VIOLET_SHIELD_ASSETS": str(override)}):
                self.assertTrue(sm.stage_assets(stage, cache_root=cache, allow_fetch=False, lock_path=lock_path))
            self.assertTrue((stage / "ShieldTokenizer/tokenizer.json").read_bytes().startswith(b"ovr:"))


class XcodegenStampTests(unittest.TestCase):
    def test_stamp_skips_when_unchanged_invalidates_on_file_or_yml_change_and_syncs_resolved(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            mac_dir = root / "companion" / "mac"
            src_dir = mac_dir / "VioletAgent"
            ios_dir = root / "companion" / "ios" / "App"
            scripts_dir = mac_dir / "scripts"
            src_dir.mkdir(parents=True)
            ios_dir.mkdir(parents=True)
            scripts_dir.mkdir(parents=True)

            (mac_dir / "project.yml").write_text("name: VioletAgent\n", encoding="utf-8")
            (src_dir / "App.swift").write_text("struct App {}\n", encoding="utf-8")
            (ios_dir / "Socks5Server.swift").write_text("struct Socks5 {}\n", encoding="utf-8")
            (scripts_dir / "publishing_account.py").write_text("ACCOUNT = 'x'\n", encoding="utf-8")
            (mac_dir / "Package.resolved").write_text('{"version": 3, "pins": []}\n', encoding="utf-8")

            calls_log = root / "xcodegen_calls.txt"
            fake_xg = root / "fake-xcodegen"
            fake_xg.write_text(
                f"""#!/usr/bin/env python3
import sys
from pathlib import Path
if sys.argv[1:] == ["--version"]:
    print("Version 2.42.0")
    raise SystemExit(0)
Path({str(calls_log)!r}).open("a").write("generate\\n")
pbx = Path.cwd() / "VioletAgent.xcodeproj" / "project.pbxproj"
pbx.parent.mkdir(parents=True, exist_ok=True)
pbx.write_text("// fake pbxproj\\n")
""",
                encoding="utf-8",
            )
            fake_xg.chmod(fake_xg.stat().st_mode | stat.S_IXUSR)

            # 1st run generates project + copies Package.resolved
            self.assertTrue(ara.ensure_xcodeproj(mac_dir, fake_xg))
            resolved_dst = mac_dir / "VioletAgent.xcodeproj" / "project.xcworkspace" / "xcshareddata" / "swiftpm" / "Package.resolved"
            self.assertEqual(resolved_dst.read_text(encoding="utf-8"), '{"version": 3, "pins": []}\n')
            self.assertEqual(len(calls_log.read_text().splitlines()), 1)

            # 2nd run skips xcodegen
            self.assertFalse(ara.ensure_xcodeproj(mac_dir, fake_xg))
            self.assertEqual(len(calls_log.read_text().splitlines()), 1)

            # Updating Package.resolved syncs without forcing xcodegen
            (mac_dir / "Package.resolved").write_text('{"version": 3, "pins": ["v2"]}\n', encoding="utf-8")
            self.assertFalse(ara.ensure_xcodeproj(mac_dir, fake_xg))
            self.assertEqual(resolved_dst.read_text(encoding="utf-8"), '{"version": 3, "pins": ["v2"]}\n')
            self.assertEqual(len(calls_log.read_text().splitlines()), 1)

            # Adding a new Swift source file invalidates stamp
            extra = src_dir / "ExtraFeature.swift"
            extra.write_text("struct Extra {}\n", encoding="utf-8")
            self.assertTrue(ara.ensure_xcodeproj(mac_dir, fake_xg))
            self.assertEqual(len(calls_log.read_text().splitlines()), 2)

            # Deleting that file invalidates stamp
            extra.unlink()
            self.assertTrue(ara.ensure_xcodeproj(mac_dir, fake_xg))
            self.assertEqual(len(calls_log.read_text().splitlines()), 3)

            # Editing project.yml invalidates stamp
            (mac_dir / "project.yml").write_text("name: VioletAgent\noptions: {}\n", encoding="utf-8")
            self.assertTrue(ara.ensure_xcodeproj(mac_dir, fake_xg))
            self.assertEqual(len(calls_log.read_text().splitlines()), 4)


class SignInsideOutAndPipelineTests(unittest.TestCase):
    def test_sign_bundle_inside_out_strict_sparkle_order_and_no_duplicates(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            root = Path(td)
            app = _make_minimal_app(root)
            helpers = app / "Contents" / "Helpers"
            emu = helpers / "emulator"
            fw_ver = app / "Contents" / "Frameworks" / "Sparkle.framework" / "Versions" / "B"
            updater_macos = fw_ver / "Updater.app" / "Contents" / "MacOS"
            resources = app / "Contents" / "Resources"
            emu.mkdir(parents=True)
            updater_macos.mkdir(parents=True)

            _make_thin_arm64_binary(helpers / "codex-aarch64")
            _make_thin_arm64_binary(emu / "qemu-system-aarch64")
            _make_thin_arm64_binary(fw_ver / "Autoupdate")
            _make_thin_arm64_binary(fw_ver / "Sparkle")
            _make_thin_arm64_binary(updater_macos / "Updater")

            (resources / "Emulator" / "image").mkdir(parents=True)
            (resources / "Emulator" / "image" / "qemu64.json").write_text('{"image":"qemu64.bin"}', encoding="utf-8")
            (resources / "Emulator" / "image" / "qemu64.bin").write_bytes(b"kern")
            (resources / "Emulator" / "image" / "initfs.cpio").write_bytes(b"init")
            manifest = be._compute_manifest(app, qemu_version="11.1.4", image_version="1.3.0")
            (resources / "Emulator" / "manifest.json").write_text(json.dumps(manifest), encoding="utf-8")

            ent = root / "app.entitlements"
            codex_ent = root / "codex.entitlements"
            ent.write_text("<plist><dict/></plist>\n", encoding="utf-8")
            codex_ent.write_text("<plist><dict/></plist>\n", encoding="utf-8")

            recorded: list[tuple[str, list[str]]] = []

            class FakeRunner:
                def run(self, name, cmd, **kwargs):
                    recorded.append((name, [str(c) for c in cmd]))
                    return subprocess.CompletedProcess(cmd, 0, stdout="", stderr="")

            res = snm.sign_bundle_inside_out(FakeRunner(), app, "DEVID", ent, codex_ent)
            names = [n for n, _ in recorded]
            self.assertEqual(names[0], "strip-main-exec")
            self.assertEqual(names[1], "xattr-clear")
            self.assertEqual(names[-1], "sign-app")
            # Sparkle steps run strictly in bottom-up order with zero --deep flags
            sparkle_steps = [n for n in names if n.startswith("sign-sparkle-")]
            self.assertEqual(
                sparkle_steps,
                [
                    "sign-sparkle-autoupdate",
                    "sign-sparkle-updater-exec",
                    "sign-sparkle-updater",
                    "sign-sparkle-framework",
                ],
            )
            for _step, cmd in recorded:
                if cmd and cmd[0] == "codesign":
                    self.assertNotIn("--deep", cmd)
            # Ensure Sparkle/Versions/B/Sparkle is not double-signed in leaf_machos
            self.assertEqual(res["nested_machos_signed"].count("Contents/Frameworks/Sparkle.framework/Versions/B/Sparkle"), 0)
            self.assertEqual(res["nested_machos_signed"].count("Contents/Frameworks/Sparkle.framework/Versions/B/Autoupdate"), 1)
            # Verify codex & qemu got their specific entitlements
            codex_cmds = [c for n, c in recorded if n == "sign-machos" and str(helpers / "codex-aarch64") in c]
            qemu_cmds = [c for n, c in recorded if n == "sign-machos" and str(emu / "qemu-system-aarch64") in c]
            self.assertEqual(len(codex_cmds), 1)
            self.assertIn(str(codex_ent), codex_cmds[0])
            self.assertEqual(len(qemu_cmds), 1)
            self.assertIn(str(be.QEMU_ENTITLEMENTS_PATH), qemu_cmds[0])

    def test_release_pipeline_separates_external_waits_and_guards_live_actions(self) -> None:
        with tempfile.TemporaryDirectory() as td:
            steps_json = Path(td) / "steps.json"
            steps_json.write_text(
                json.dumps([
                    {"step": "copy-app", "returncode": 0, "seconds": 0.25},
                    {"step": "sign-machos", "returncode": 0, "seconds": 4.5},
                    {"step": "notary-app", "returncode": 0, "seconds": 41.0},
                    {"step": "notary-app-log", "returncode": 0, "seconds": 0.4},
                    {"step": "create-dmg", "returncode": 0, "seconds": 5.8},
                    {"step": "notary-dmg", "returncode": 0, "seconds": 51.1},
                ]),
                encoding="utf-8",
            )
            steps, ext_s = release_pipeline._read_external_notary_seconds(steps_json)
            self.assertEqual(len(steps), 6)
            self.assertAlmostEqual(ext_s, 92.5)
            # Also verify live safety guards refuse execution without explicit confirmation flags
            with self.assertRaises(SystemExit) as ctx_notary:
                release_pipeline.main(["--notarize", "--no-cpu-lock"])
            self.assertIn("--confirm-notarize", str(ctx_notary.exception))
            with self.assertRaises(SystemExit) as ctx_r2:
                release_pipeline.main(["--publish-live", "--no-cpu-lock"])
            self.assertIn("--confirm-live-r2", str(ctx_r2.exception))


if __name__ == "__main__":
    unittest.main()
