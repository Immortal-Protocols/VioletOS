"""Resolve repository tool and toolchain paths for Mac Vulkan tools.

Shipped helper modules (build_initfs, vbundle, elf_check, violet_toolchain)
live in this repository's `tools/` directory rather than a private sibling
checkout. Explicit environment overrides are preserved when set.
"""
from __future__ import annotations

import os
from pathlib import Path
import shutil
import sys


def _env(env=None):
    return os.environ if env is None else env


def repo_root(start: Path | None = None) -> Path:
    if start is not None:
        return Path(start).resolve()
    return Path(__file__).resolve().parents[2]


def tools_dir(root: Path | None = None, env=None) -> Path:
    """Repository `tools/` directory, or explicit `VIOLET_TOOLS_DIR` override."""
    override = _env(env).get("VIOLET_TOOLS_DIR")
    if override:
        return Path(override).expanduser()
    return repo_root(root) / "tools"


def add_tools_path(root: Path | None = None, env=None) -> Path:
    """Prepend `tools_dir()` to `sys.path` and return it."""
    path = tools_dir(root, env)
    text = str(path)
    if text in sys.path:
        sys.path.remove(text)
    sys.path.insert(0, text)
    return path


def tool_script(name: str, root: Path | None = None, env=None) -> Path:
    """Path to a shipped script under `tools_dir()` (e.g. `vbundle.py`)."""
    return tools_dir(root, env) / name


def musl_sysroot(arch: str = "aarch64", root: Path | None = None, env=None) -> Path:
    """AArch64/AArch32 musl sysroot for cross builds.

    Order:
      1. Explicit `VIOLET_MUSL_SYSROOT` override.
      2. This checkout's `build/open-toolchain/<arch>/sysroot` when populated.
      3. Hermetic toolchain sysroot via `violet_toolchain.find_musl_sysroot`
         (honors `VIOLET_TOOLCHAIN_DIR`, `VIOLET_AGENT_SUPPORT_DIR`, etc.).
      4. This checkout's default `build/open-toolchain/<arch>/sysroot` path.
    """
    e = _env(env)
    override = e.get("VIOLET_MUSL_SYSROOT")
    if override:
        return Path(override).expanduser()
    repo = repo_root(root)
    rel = "build/open-toolchain/aarch64/sysroot" if arch == "aarch64" else "build/open-toolchain/sysroot"
    local = repo / rel
    if (local / "lib/libc.a").exists():
        return local
    add_tools_path(repo, e)
    try:
        import violet_toolchain as tc
    except ImportError:
        return local

    hermetic = tc.find_musl_sysroot(arch, repo=repo, env=e)
    if hermetic is not None:
        return Path(hermetic)
    return local


def vulkan_include_dir(root: Path | None = None, env=None) -> Path:
    """Directory providing `<vulkan/vulkan.h>` without shadowing host C headers.

    Order:
      1. Explicit `VIOLET_VULKAN_INCLUDE` override.
      2. Mesa headers (`<turnip_modern_dir>/mesa-26.3.3/include`) when present.
      3. `VIOLET_MOLTENVK_DIR/include` or `VULKAN_SDK/include` when present.
      4. Ancestor `include/` beside `VIOLET_VULKAN_LIBRARY` when present.
      5. Explicit `VIOLET_VULKAN_LAB` MoltenVK include path.
      6. Sibling `VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK/include`.
    """
    e = _env(env)
    override = e.get("VIOLET_VULKAN_INCLUDE")
    if override:
        return Path(override).expanduser()
    repo = repo_root(root)
    mesa = turnip_modern_dir(repo, e) / "mesa-26.3.3/include"
    if (mesa / "vulkan/vulkan.h").is_file():
        return mesa
    for var in ("VIOLET_MOLTENVK_DIR", "VULKAN_SDK"):
        val = e.get(var)
        if val:
            cand = Path(val).expanduser() / "include"
            if (cand / "vulkan/vulkan.h").is_file():
                return cand
    vk_lib = e.get("VIOLET_VULKAN_LIBRARY")
    if vk_lib:
        p = Path(vk_lib).expanduser().resolve()
        for anc in (p.parent, *list(p.parents)[:4]):
            cand = anc / "include"
            if (cand / "vulkan/vulkan.h").is_file():
                return cand
    lab_override = e.get("VIOLET_VULKAN_LAB")
    lab = Path(lab_override).expanduser() if lab_override else repo.parent / "VioletOS-vulkan-lab"
    return lab / ".tools/MoltenVK/MoltenVK/include"


def fixture_rustc(root: Path | None = None, env=None) -> Path:
    """Rust 1.91.1 compiler for historical byte-parity tests.

    Order:
      1. Explicit `VIOLET_HOST_RUSTC` override.
      2. This checkout's `build/host-tools/rustup/toolchains/1.91.1-aarch64-apple-darwin/bin/rustc`.
      3. Sibling `VioletOS/build/host-tools/rustup/toolchains/1.91.1-aarch64-apple-darwin/bin/rustc`.
    """
    e = _env(env)
    override = e.get("VIOLET_HOST_RUSTC")
    if override:
        return Path(override).expanduser()
    repo = repo_root(root)
    rel = "build/host-tools/rustup/toolchains/1.91.1-aarch64-apple-darwin/bin/rustc"
    local = repo / rel
    if local.is_file():
        return local
    return repo.parent / "VioletOS" / rel


PINNED_SHADER_TOOLS = Path.home() / "Library/Android/sdk/ndk/28.2.13676358/shader-tools/darwin-x86_64"


def shader_tools_dir(root: Path | None = None, env=None) -> Path:
    """Directory holding `glslc` and `spirv-val`.

    Order:
      1. Explicit `VIOLET_SHADER_TOOLS` override.
      2. The pinned `PINNED_SHADER_TOOLS` (NDK 28.2) when installed, so captures
         and the signer's independent recompile use the same compiler.
      3. `$ANDROID_NDK_HOME/shader-tools/<host>` when present.
      4. Directory of `glslc` on `PATH` (when `spirv-val` sits beside it).
    """
    e = _env(env)
    override = e.get("VIOLET_SHADER_TOOLS")
    if override:
        return Path(override).expanduser()
    if (PINNED_SHADER_TOOLS / "glslc").is_file():
        return PINNED_SHADER_TOOLS
    ndk_home = e.get("ANDROID_NDK_HOME")
    if ndk_home:
        for host in ("darwin-arm64", "darwin-x86_64", "linux-x86_64"):
            cand = Path(ndk_home).expanduser() / "shader-tools" / host
            if (cand / "glslc").is_file():
                return cand
    which_glslc = shutil.which("glslc", path=e.get("PATH"))
    if which_glslc and (Path(which_glslc).parent / "spirv-val").is_file():
        return Path(which_glslc).absolute().parent
    return PINNED_SHADER_TOOLS


def ninja_bin(root: Path | None = None, env=None) -> Path:
    """Path to `ninja` for Mesa/Turnip sub-builds.

    Order:
      1. Explicit `VIOLET_NINJA` override.
      2. `<repo>/build/turnip-tools/.venv/bin/ninja` when present.
      3. `violet_toolchain.find_ninja()` (hermetic toolchain, Android SDK, PATH).
      4. `<repo>/build/turnip-tools/.venv/bin/ninja`.
    """
    e = _env(env)
    override = e.get("VIOLET_NINJA")
    if override:
        # Callers run ninja from Mesa's build directory.
        return Path(override).expanduser().absolute()
    repo = repo_root(root)
    local = repo / "build/turnip-tools/.venv/bin/ninja"
    if local.is_file():
        return local
    add_tools_path(repo, e)
    try:
        import violet_toolchain as tc
        found = tc.find_ninja(repo=repo, env=e)
    except ImportError:
        found = shutil.which("ninja", path=e.get("PATH"))
    if found is not None:
        return Path(found)
    return local


def llvm_ar_bin(root: Path | None = None, env=None) -> Path:
    """Path to `llvm-ar` for static archive updates."""
    e = _env(env)
    override = e.get("VIOLET_LLVM_AR")
    if override:
        return Path(override).expanduser()
    repo = repo_root(root)
    add_tools_path(repo, e)
    try:
        import violet_toolchain as tc
        found = tc.find_llvm_bin("llvm-ar", repo=repo, env=e)
    except ImportError:
        found = shutil.which("llvm-ar", path=e.get("PATH"))
    if found is not None:
        return Path(found)
    return Path.home() / "Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-ar"


def turnip_modern_dir(root: Path | None = None, env=None) -> Path:
    """Directory holding Mesa 26.3.3 source and offline Turnip build."""
    override = _env(env).get("VIOLET_TURNIP_MODERN_DIR")
    if override:
        return Path(override).expanduser()
    return repo_root(root) / "build/turnip-modern"


def vulkan_cross_dir(root: Path | None = None, env=None) -> Path:
    """Directory holding cross-compiled AArch64 Turnip and libc++ archives."""
    override = _env(env).get("VIOLET_VULKAN_CROSS_DIR")
    if override:
        return Path(override).expanduser()
    return repo_root(root) / "build/vulkan-cross"


def moltenvk_dir(root: Path | None = None, env=None) -> Path:
    """MoltenVK root directory (containing `include/` and `dynamic/dylib/macOS/`)."""
    e = _env(env)
    override = e.get("VIOLET_MOLTENVK_DIR")
    if override:
        return Path(override).expanduser()
    sdk = e.get("VULKAN_SDK")
    if sdk:
        p = Path(sdk).expanduser()
        if (p / "lib/libMoltenVK.dylib").is_file() and (p / "include/vulkan/vulkan.h").is_file():
            return p
    lab_override = e.get("VIOLET_VULKAN_LAB")
    lab = Path(lab_override).expanduser() if lab_override else repo_root(root).parent / "VioletOS-vulkan-lab"
    return lab / ".tools/MoltenVK/MoltenVK"


def moltenvk_dylib(root: Path | None = None, env=None) -> Path:
    """Path to `libMoltenVK.dylib` (honors `VIOLET_VULKAN_LIBRARY`, `VIOLET_MOLTENVK_DIR`, `VULKAN_SDK`)."""
    e = _env(env)
    explicit = e.get("VIOLET_VULKAN_LIBRARY")
    if explicit:
        return Path(explicit).expanduser()
    mvk = moltenvk_dir(root, e)
    for rel in ("dynamic/dylib/macOS/libMoltenVK.dylib", "lib/libMoltenVK.dylib", "libMoltenVK.dylib"):
        cand = mvk / rel
        if cand.is_file():
            return cand
    for sys_cand in ("/opt/homebrew/lib/libMoltenVK.dylib", "/usr/local/lib/libMoltenVK.dylib"):
        p = Path(sys_cand)
        if p.is_file():
            return p
    return mvk / "dynamic/dylib/macOS/libMoltenVK.dylib"
