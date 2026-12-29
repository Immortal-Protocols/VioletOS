"""Regression tests for Mac Vulkan builder path portability (no private siblings)."""
from __future__ import annotations

import importlib.util
import json
import os
from pathlib import Path
import shutil
import stat
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest import mock

ROOT = Path(__file__).resolve().parents[2]
VULKAN_DIR = ROOT / "tools/vulkan"
sys.path.insert(0, str(VULKAN_DIR))
import repo_paths  # noqa: E402

sys.path.insert(0, str(ROOT / "tools"))
import elf_check  # noqa: E402


def _minimal_aarch64_static_pie() -> bytes:
    """Minimal AArch64 static PIE ELF accepted by tools/elf_check.py."""
    dynamic = struct.pack("<QQ", 0, 0)
    code_at = 0x10000
    data_at = 0x20000
    headers = [
        (1, 4, 0, 0, 0, 0x1000, 0x1000, 0x1000),
        (1, 5, 0x1000, code_at, code_at, 0x1000, 0x1000, 0x1000),
        (1, 6, 0x2000, data_at, data_at, 0x1000, 0x2000, 0x1000),
        (2, 6, 0x2000, data_at, data_at, len(dynamic), len(dynamic), 8),
        (elf_check.PT_GNU_RELRO, 4, 0x2000, data_at, data_at, 0x1000, 0x1000, 1),
    ]
    headers.insert(0, (elf_check.PT_PHDR, 4, 64, 64, 64, 56 * (len(headers) + 1), 56 * (len(headers) + 1), 8))
    ident = b"\x7fELF\x02\x01\x01" + bytes(9)
    head = ident + struct.pack("<HHIQQQIHHHHHH", 3, 183, 1, code_at, 64, 0, 0, 64, 56, len(headers), 64, 0, 0)
    image = bytearray(0x3000)
    blob = head + b"".join(struct.pack("<IIQQQQQQ", *h) for h in headers)
    image[:len(blob)] = blob
    image[0x2000:0x2000 + len(dynamic)] = dynamic
    image[0x0800:0x0800 + len(elf_check.SEAL_MARK)] = elf_check.SEAL_MARK
    return bytes(image)


def _write_executable(path: Path, content: str) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(content)
    path.chmod(path.stat().st_mode | stat.S_IXUSR | stat.S_IXGRP | stat.S_IXOTH)


class BuilderPortabilityTests(unittest.TestCase):
    def test_no_private_vulkan_builder_references(self):
        forbidden = "VioletOS-" + "vulkan-builder"
        offenders = []
        for path in sorted(VULKAN_DIR.rglob("*")):
            if not path.is_file() or path.suffix not in (".py", ".sh"):
                continue
            if forbidden in path.read_text(errors="replace"):
                offenders.append(str(path.relative_to(ROOT)))
        self.assertEqual(offenders, [], f"Private sibling reference found in: {offenders}")

    def test_tools_dir_and_tool_script_preserve_explicit_override(self):
        with tempfile.TemporaryDirectory() as tmp:
            fake_root = Path(tmp) / "checkout"
            custom = Path(tmp) / "custom-tools"
            self.assertEqual(repo_paths.tools_dir(fake_root, env={}), fake_root.resolve() / "tools")
            self.assertEqual(repo_paths.tool_script("vbundle.py", fake_root, env={}),
                             fake_root.resolve() / "tools/vbundle.py")
            env = {"VIOLET_TOOLS_DIR": str(custom)}
            self.assertEqual(repo_paths.tools_dir(fake_root, env=env), custom)
            self.assertEqual(repo_paths.tool_script("vbundle.py", fake_root, env=env), custom / "vbundle.py")

    def test_musl_sysroot_resolution_and_overrides(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_root = base / "checkout"
            local = fake_root / "build/open-toolchain/aarch64/sysroot"
            explicit = base / "explicit-sysroot"
            hermetic_tc = base / "hermetic-tc"
            hermetic_sysroot = hermetic_tc / "sysroot/aarch64-unknown-linux-musl"

            # Explicit VIOLET_MUSL_SYSROOT wins.
            self.assertEqual(
                repo_paths.musl_sysroot("aarch64", fake_root, env={"VIOLET_MUSL_SYSROOT": str(explicit)}),
                explicit,
            )

            # Empty checkout falls back to its own default build path (not a sibling checkout).
            self.assertEqual(
                repo_paths.musl_sysroot("aarch64", fake_root, env={"VIOLET_HERMETIC_TOOLCHAIN": "0"}),
                local.resolve(),
            )

            # Hermetic toolchain sysroot via VIOLET_TOOLCHAIN_DIR is used when local sysroot is absent.
            (hermetic_tc / "bin").mkdir(parents=True)
            (hermetic_sysroot / "lib").mkdir(parents=True)
            (hermetic_sysroot / "include").mkdir(parents=True)
            (hermetic_sysroot / "lib/libc.a").write_bytes(b"!<arch>\n")
            self.assertEqual(
                repo_paths.musl_sysroot("aarch64", fake_root, env={"VIOLET_TOOLCHAIN_DIR": str(hermetic_tc)}),
                hermetic_sysroot,
            )

            # Local repo sysroot wins when populated.
            (local / "lib").mkdir(parents=True)
            (local / "lib/libc.a").write_bytes(b"!<arch>\n")
            self.assertEqual(
                repo_paths.musl_sysroot("aarch64", fake_root, env={"VIOLET_TOOLCHAIN_DIR": str(hermetic_tc)}),
                local.resolve(),
            )

    def test_vulkan_include_and_fixture_rustc_preserve_overrides(self):
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            fake_root = base / "checkout"
            custom_inc = base / "custom-vk-include"
            custom_lab = base / "custom-lab"
            mesa_inc = fake_root / "build/turnip-modern/mesa-26.3.3/include"

            self.assertEqual(
                repo_paths.vulkan_include_dir(fake_root, env={"VIOLET_VULKAN_INCLUDE": str(custom_inc)}),
                custom_inc,
            )
            self.assertEqual(
                repo_paths.vulkan_include_dir(fake_root, env={"VIOLET_VULKAN_LAB": str(custom_lab)}),
                custom_lab / ".tools/MoltenVK/MoltenVK/include",
            )
            (mesa_inc / "vulkan").mkdir(parents=True)
            (mesa_inc / "vulkan/vulkan.h").write_text("// header\n")
            self.assertEqual(
                repo_paths.vulkan_include_dir(fake_root, env={"VIOLET_VULKAN_LAB": str(custom_lab)}),
                mesa_inc.resolve(),
            )

            custom_rustc = base / "custom-rustc"
            self.assertEqual(
                repo_paths.fixture_rustc(fake_root, env={"VIOLET_HOST_RUSTC": str(custom_rustc)}),
                custom_rustc,
            )
            local_rustc = fake_root / "build/host-tools/rustup/toolchains/1.91.1-aarch64-apple-darwin/bin/rustc"
            local_rustc.parent.mkdir(parents=True)
            local_rustc.write_text("#!/bin/sh\n")
            self.assertEqual(repo_paths.fixture_rustc(fake_root, env={}), local_rustc.resolve())

    def _stage_isolated_checkout(self, checkout: Path, record_path: Path) -> Path:
        """Create an isolated repo layout with no private sibling directories."""
        # Shipped tools under checkout/tools and checkout/tools/vulkan.
        (checkout / "tools/vulkan/app-client").mkdir(parents=True)
        (checkout / "tools/vulkan/app-shader").mkdir(parents=True)
        (checkout / "tools/vulkan/app-trust").mkdir(parents=True)
        (checkout / "tools/vulkan/play").mkdir(parents=True)
        (checkout / "tools/vulkan/play-phone").mkdir(parents=True)
        (checkout / "tools/vulkan/cross").mkdir(parents=True)
        (checkout / "apps/lib/violet/include").mkdir(parents=True)
        (checkout / "build/turnip-modern/mesa-26.3.3/include/vulkan").mkdir(parents=True)
        (checkout / "build/vulkan-cross/runtime/mbuild/lib").mkdir(parents=True)

        shutil.copy2(ROOT / "tools/vbundle.py", checkout / "tools/vbundle.py")
        shutil.copy2(ROOT / "tools/elf_check.py", checkout / "tools/elf_check.py")
        shutil.copy2(ROOT / "tools/vulkan/repo_paths.py", checkout / "tools/vulkan/repo_paths.py")
        shutil.copy2(ROOT / "tools/vulkan/app-client/build.py", checkout / "tools/vulkan/app-client/build.py")

        # Minimal inputs expected by app-client/build.py's link invocation.
        (checkout / "build/turnip-modern/mesa-26.3.3/include/vulkan/vulkan.h").write_text("// stub\n")
        for rel in ("tools/vulkan/play/main.c", "tools/vulkan/play-phone/main.c", "tools/vulkan/cross/entry.c"):
            (checkout / rel).write_text("int stub(void) { return 0; }\n")
        for lib in ("libc++.a", "libc++abi.a", "libunwind.a"):
            (checkout / "build/vulkan-cross/runtime/mbuild/lib" / lib).write_bytes(b"!<arch>\n")

        # Fake AArch64 static PIE ELF written by our stub compiler and checked by real elf_check.py.
        elf_fixture = checkout / "build/stub-aarch64.elf"
        elf_fixture.write_bytes(_minimal_aarch64_static_pie())
        self.assertEqual(elf_check.problems(elf_check.inspect(elf_fixture.read_bytes())), [])

        fake_clang = checkout / "build/fake-clang.py"
        _write_executable(
            fake_clang,
            f"""#!{sys.executable}
import json, shutil, sys
from pathlib import Path
args = sys.argv[1:]
out = Path(args[args.index('-o') + 1])
Path({str(record_path)!r}).write_text(json.dumps(args))
shutil.copy2({str(elf_fixture)!r}, out)
""",
        )

        (checkout / "tools/build_initfs.py").write_text(
            f"""from pathlib import Path
MARKER = "repo-tools"
def c_toolchain(arch="aarch64"):
    assert arch == "aarch64", arch
    return Path({str(fake_clang)!r}), ["--target=aarch64-linux-musl"], ["-static-pie"], ["-lc"]
"""
        )

        # Stub offline AOT stages (no NDK, Mesa, spirv-cross, or private keys).
        (checkout / "tools/vulkan/app-shader/build.py").write_text(
            """import argparse, json
from pathlib import Path
p = argparse.ArgumentParser()
p.add_argument('--source', type=Path, required=True)
p.add_argument('--out', type=Path, required=True)
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=True)
(a.out / 'game.json').write_text(json.dumps({'ok': True}) + '\\n')
(a.out / 'scene.frag.spv').write_bytes(b'SPV0')
(a.out / 'shaders.h').write_text('/* stub */\\n')
"""
        )
        (checkout / "tools/vulkan/app-trust/sign.py").write_text(
            """import sys
from pathlib import Path
Path(sys.argv[2]).write_bytes(b'VKS1A610' + bytes(range(64)))
"""
        )
        (checkout / "tools/vulkan/app-client/build_driver.py").write_text(
            """import argparse
from pathlib import Path
p = argparse.ArgumentParser()
p.add_argument('--capture', type=Path, required=True)
p.add_argument('--out', type=Path, required=True)
a = p.parse_args()
a.out.mkdir(parents=True, exist_ok=True)
(a.out / 'libturnip-game.a').write_bytes(b'!<arch>\\n')
"""
        )
        return checkout / "tools/vulkan/app-client/build.py"

    def test_app_client_build_in_isolation_without_private_siblings(self):
        with tempfile.TemporaryDirectory() as tmp:
            parent = Path(tmp)
            checkout = parent / "isolated-checkout"
            record_path = parent / "clang-args.json"
            build_py = self._stage_isolated_checkout(checkout, record_path)

            app_src = parent / "sample-app"
            app_src.mkdir()
            (app_src / "game.c").write_text("void game_step(void) {}\n")
            (app_src / "scene.frag").write_text("void main() {}\n")

            # Confirm parent has NO private sibling directories.
            self.assertFalse((parent / ("VioletOS-" + "vulkan-builder")).exists())
            self.assertFalse((parent / "VioletOS-vulkan-lab").exists())
            self.assertFalse((parent / "VioletOS").exists())

            clean_env = {
                "PATH": os.environ.get("PATH", "/usr/bin:/bin"),
                "PYTHONDONTWRITEBYTECODE": "1",
            }
            out_dir = parent / "out-clean"
            res = subprocess.run(
                [sys.executable, str(build_py), str(app_src), "--output", str(out_dir)],
                env=clean_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res.returncode, 0, res.stderr)
            record = json.loads(res.stdout)
            self.assertTrue(record["ok"])
            self.assertFalse(record["tampered_signature"])
            self.assertFalse(record["user_game_executed_on_host"])
            self.assertFalse(record["deployed"])

            bundle = Path(record["path"])
            self.assertTrue(bundle.is_file())
            inspect = subprocess.run(
                [sys.executable, str(checkout / "tools/vbundle.py"), "--inspect", str(bundle)],
                env=clean_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(inspect.returncode, 0, inspect.stderr)
            self.assertIn("0 bad", inspect.stdout)

            clang_args = json.loads(record_path.read_text())
            expected_inc = "-I" + str((checkout / "build/turnip-modern/mesa-26.3.3/include").resolve())
            self.assertIn(expected_inc, clang_args)
            self.assertFalse(any("VioletOS-vulkan-lab" in arg for arg in clang_args))

            # Tamper mode still works in isolation.
            out_tamper = parent / "out-tamper"
            res_tamper = subprocess.run(
                [sys.executable, str(build_py), str(app_src), "--output", str(out_tamper), "--tamper-signature"],
                env=clean_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res_tamper.returncode, 0, res_tamper.stderr)
            tamper_rec = json.loads(res_tamper.stdout)
            self.assertTrue(tamper_rec["tampered_signature"])
            self.assertTrue(tamper_rec["app_id"].startswith("vkbad"))
            self.assertNotEqual(tamper_rec["program_sha256"], tamper_rec["signed_program_sha256"])

            # Explicit VIOLET_VULKAN_INCLUDE and VIOLET_TOOLS_DIR overrides are preserved.
            override_inc = parent / "override-vk-include"
            override_inc.mkdir()
            override_tools = parent / "override-tools"
            override_tools.mkdir()
            shutil.copy2(ROOT / "tools/vbundle.py", override_tools / "vbundle.py")
            shutil.copy2(ROOT / "tools/elf_check.py", override_tools / "elf_check.py")
            override_flag = parent / "override-tools-used.txt"
            (override_tools / "build_initfs.py").write_text(
                f"""from pathlib import Path
def c_toolchain(arch="aarch64"):
    Path({str(override_flag)!r}).write_text("yes")
    return Path({str(checkout / 'build/fake-clang.py')!r}), ["--target=aarch64-linux-musl"], ["-static-pie"], ["-lc"]
"""
            )
            out_override = parent / "out-override"
            override_env = {
                **clean_env,
                "VIOLET_VULKAN_INCLUDE": str(override_inc),
                "VIOLET_TOOLS_DIR": str(override_tools),
            }
            res_override = subprocess.run(
                [sys.executable, str(build_py), str(app_src), "--output", str(out_override)],
                env=override_env,
                capture_output=True,
                text=True,
            )
            self.assertEqual(res_override.returncode, 0, res_override.stderr)
            self.assertEqual(override_flag.read_text(), "yes")
            override_args = json.loads(record_path.read_text())
            self.assertIn("-I" + str(override_inc), override_args)

    def test_repo_paths_extended_helpers_and_overrides(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = (Path(tmp) / "repo").resolve()
            root.mkdir()
            (root / "tools").mkdir()
            (root / "tools/vulkan").mkdir()

            self.assertEqual(repo_paths.turnip_modern_dir(root, {}), root / "build/turnip-modern")
            self.assertEqual(
                repo_paths.turnip_modern_dir(root, {"VIOLET_TURNIP_MODERN_DIR": "/opt/turnip"}),
                Path("/opt/turnip"),
            )
            self.assertEqual(repo_paths.vulkan_cross_dir(root, {}), root / "build/vulkan-cross")
            self.assertEqual(
                repo_paths.vulkan_cross_dir(root, {"VIOLET_VULKAN_CROSS_DIR": "/opt/vcross"}),
                Path("/opt/vcross"),
            )
            self.assertEqual(
                repo_paths.shader_tools_dir(root, {"VIOLET_SHADER_TOOLS": "/opt/shaders"}),
                Path("/opt/shaders"),
            )
            self.assertEqual(
                repo_paths.ninja_bin(root, {"VIOLET_NINJA": "/opt/ninja"}),
                Path("/opt/ninja"),
            )
            self.assertEqual(
                repo_paths.llvm_ar_bin(root, {"VIOLET_LLVM_AR": "/opt/llvm-ar"}),
                Path("/opt/llvm-ar"),
            )
            # PATH tools keep their unresolved folder, and only count as a pair.
            brew = Path(tmp) / "brew"
            (brew / "bin").mkdir(parents=True)
            for tool in ("glslc", "spirv-val"):
                cellar = brew / "Cellar" / tool
                cellar.mkdir(parents=True)
                (cellar / tool).write_text("#!/bin/sh\n")
                (cellar / tool).chmod(0o755)
                (brew / "bin" / tool).symlink_to(cellar / tool)
            missing = Path(tmp) / "missing"
            pinned = Path(tmp) / "pinned"
            pinned.mkdir()
            (pinned / "glslc").write_text("")
            ndk = Path(tmp) / "ndk"
            (ndk / "shader-tools/darwin-x86_64").mkdir(parents=True)
            (ndk / "shader-tools/darwin-x86_64/glslc").write_text("")
            with mock.patch.object(repo_paths, "PINNED_SHADER_TOOLS", missing):
                path_env = {"PATH": str(brew / "bin")}
                self.assertEqual(repo_paths.shader_tools_dir(root, path_env), brew / "bin")
                (brew / "bin/spirv-val").unlink()
                self.assertEqual(repo_paths.shader_tools_dir(root, path_env), missing)
                ndk_env = {"ANDROID_NDK_HOME": str(ndk)}
                self.assertEqual(repo_paths.shader_tools_dir(root, ndk_env), ndk / "shader-tools/darwin-x86_64")
            with mock.patch.object(repo_paths, "PINNED_SHADER_TOOLS", pinned):
                self.assertEqual(repo_paths.shader_tools_dir(root, ndk_env), pinned)
            # A headers-only VULKAN_SDK must not hide a complete MoltenVK.
            sdk = Path(tmp) / "sdk"
            (sdk / "include/vulkan").mkdir(parents=True)
            (sdk / "include/vulkan/vulkan.h").write_text("")
            lab_env = {"VULKAN_SDK": str(sdk), "VIOLET_VULKAN_LAB": "/opt/lab"}
            self.assertEqual(repo_paths.moltenvk_dir(root, lab_env), Path("/opt/lab/.tools/MoltenVK/MoltenVK"))
            self.assertTrue(repo_paths.ninja_bin(root, {"VIOLET_NINJA": "./nj"}).is_absolute())
            # Ancestor include discovery beside VIOLET_VULKAN_LIBRARY (Python 3.9+ safe).
            mvk_root = Path(tmp) / "mvk"
            (mvk_root / "include/vulkan").mkdir(parents=True)
            (mvk_root / "include/vulkan/vulkan.h").write_text("// vk\n")
            dylib = mvk_root / "dynamic/dylib/macOS/libMoltenVK.dylib"
            dylib.parent.mkdir(parents=True)
            dylib.write_bytes(b"")
            env = {"VIOLET_VULKAN_LIBRARY": str(dylib)}
            self.assertEqual(repo_paths.moltenvk_dylib(root, env), dylib)
            self.assertEqual(repo_paths.vulkan_include_dir(root, env), (mvk_root / "include").resolve())

    def test_signer_recompile_ignores_caller_tools(self):
        spec = importlib.util.spec_from_file_location("violet_vulkan_sign", ROOT / "tools/vulkan/app-trust/sign.py")
        with mock.patch.object(sys, "path", [str(ROOT / "tools/vulkan/app-trust"), *sys.path]):
            sign = importlib.util.module_from_spec(spec)
            spec.loader.exec_module(sign)
        with tempfile.TemporaryDirectory() as tmp:
            capture = Path(tmp)
            (capture / "scene.frag").write_text("")
            hostile = {name: "/evil" for name in (
                "VIOLET_SHADER_TOOLS", "VIOLET_NINJA", "VIOLET_TOOLS_DIR", "VIOLET_TOOLCHAIN_DIR",
                "VIOLET_VULKAN_INCLUDE", "VIOLET_TURNIP_MODERN_DIR", "VULKAN_SDK", "ANDROID_NDK_HOME")}
            with mock.patch.dict(os.environ, hostile), mock.patch.object(sign, "ROOT", capture):
                with self.assertRaisesRegex(ValueError, "signing needs the offline Turnip build"):
                    sign.recompile_env()
            (capture / "build/turnip-modern/mbuild").mkdir(parents=True)
            with mock.patch.dict(os.environ, hostile), mock.patch.object(sign, "ROOT", capture), \
                    mock.patch.object(sign, "identity", return_value=(None, None)), \
                    mock.patch.object(sign.subprocess, "run", side_effect=InterruptedError) as run:
                with self.assertRaises(InterruptedError):
                    sign.sign_capture(capture, capture / "out.vks")
            env = run.call_args.kwargs["env"]
            self.assertNotIn("/evil", env.values())
            self.assertEqual(env["VIOLET_SHADER_TOOLS"], str(repo_paths.PINNED_SHADER_TOOLS))

    def test_pure_python_spirv_reflector_accepts_shipped_and_rejects_bad_abi(self):
        st = repo_paths.shader_tools_dir(ROOT)
        if not ((st / "glslc").is_file() and (st / "spirv-val").is_file()):
            self.skipTest("glslc / spirv-val not present")
        spec = importlib.util.spec_from_file_location("violet_vulkan_author", ROOT / "tools/vulkan/custom/author.py")
        author = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(author)

        with tempfile.TemporaryDirectory() as tmp:
            td = Path(tmp)
            # Shipped shaders validate without spirv-cross or VioletOS-vulkan-lab.
            for name in ("tide-run", "prism-aurora"):
                src = ROOT / "tools/vulkan/app-shader/examples" / name / "scene.frag"
                spv, res = author.validate(src, td / name)
                self.assertTrue(spv.is_file())
                self.assertEqual(res["shader_target"], "Vulkan1.3")

            bad_cases = {
                "user_input": """#version 450
layout(location = 0) in vec2 uv;
layout(location = 0) out vec4 fragColor;
layout(push_constant) uniform PC { vec4 a; vec4 b; vec4 c; vec4 d; } pc;
void main() { fragColor = vec4(uv, pc.a.xy); }
""",
                "ubo": """#version 450
layout(set = 0, binding = 0) uniform UBO { vec4 x; } u;
layout(location = 0) out vec4 fragColor;
layout(push_constant) uniform PC { vec4 a; vec4 b; vec4 c; vec4 d; } pc;
void main() { fragColor = u.x + pc.a; }
""",
                "wrong_push_count": """#version 450
layout(location = 0) out vec4 fragColor;
layout(push_constant) uniform PC { vec4 a; vec4 b; vec4 c; } pc;
void main() { fragColor = pc.a; }
""",
                "wrong_output_location": """#version 450
layout(location = 1) out vec4 fragColor;
layout(push_constant) uniform PC { vec4 a; vec4 b; vec4 c; vec4 d; } pc;
void main() { fragColor = pc.a; }
""",
                "push_array": """#version 450
layout(location = 0) out vec4 fragColor;
layout(push_constant) uniform PC { vec4 a[4]; } pc;
void main() { fragColor = pc.a[0]; }
""",
                "include_directive": """#version 450
#include "evil.glsl"
layout(location = 0) out vec4 fragColor;
void main() { fragColor = vec4(1.0); }
""",
            }
            for label, code in bad_cases.items():
                frag = td / f"{label}.frag"
                frag.write_text(code)
                with self.subTest(case=label), self.assertRaises(ValueError):
                    author.validate(frag, td / f"out-{label}")


if __name__ == "__main__":
    unittest.main()
