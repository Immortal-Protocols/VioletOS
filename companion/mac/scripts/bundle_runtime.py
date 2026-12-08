#!/usr/bin/env python3
"""Bundle clean-Mac read-only runtime assets and third-party notices into Violet Agent.app.

Usage:
    python3 bundle_runtime.py <repo_root> <app_resources_dir>

Populates `<app_resources_dir>/violet-runtime/` with the minimal read-only scripts,
guides, workspace template inputs, Python library, and font atlas needed when Violet
Agent runs on a Mac with no local VioletOS checkout. Never copies `.git`, tests,
private keys (`companion-signing.pem`), or developer build outputs.
"""
from __future__ import annotations

import os
import shutil
import sys
from pathlib import Path

SKIP_DIRS = frozenset({
    "__pycache__",
    ".git",
    "node_modules",
    "tests",
    "target",
    ".pytest_cache",
})
SKIP_FILES = frozenset({
    ".DS_Store",
    "bro-chat.patch",
})


def _should_skip_file(name: str) -> bool:
    if name in SKIP_FILES:
        return True
    if name.startswith("test_") and name.endswith(".py"):
        return True
    if name.endswith(".pyc") or name.endswith(".pyo"):
        return True
    if name.endswith(".pem") or name.endswith(".key"):
        return True
    return False


def _copy_file(src: Path, dst: Path) -> None:
    dst.parent.mkdir(parents=True, exist_ok=True)
    shutil.copyfile(src, dst)
    mode = src.stat().st_mode
    is_exec = bool(mode & 0o111)
    dst.chmod(0o755 if is_exec else 0o644)


def _copy_tree(src: Path, dst: Path) -> None:
    for root, dirs, files in os.walk(src):
        dirs[:] = sorted(d for d in dirs if d not in SKIP_DIRS)
        rel_root = Path(root).relative_to(src)
        target_dir = dst / rel_root
        target_dir.mkdir(parents=True, exist_ok=True)
        target_dir.chmod(0o755)
        for name in sorted(files):
            if _should_skip_file(name):
                continue
            file_src = Path(root) / name
            if file_src.is_symlink() or not file_src.is_file():
                continue
            _copy_file(file_src, target_dir / name)


def bundle_runtime(repo_root: Path, resources_dir: Path) -> None:
    repo_root = repo_root.resolve()
    resources_dir = resources_dir.resolve()
    resources_dir.mkdir(parents=True, exist_ok=True)

    runtime_dir = resources_dir / "violet-runtime"
    if runtime_dir.exists():
        shutil.rmtree(runtime_dir)
    runtime_dir.mkdir(parents=True, exist_ok=True)
    runtime_dir.chmod(0o755)

    # 1. Companion helper scripts (explicit allowlist: no tests, no build/signing scripts)
    for script_name in (
        "__init__.py",
        "companion_accounts.py",
        "publishing_account.py",
        "github_source.py",
        "share.py",
    ):
        src = repo_root / "companion/mac/scripts" / script_name
        if not src.is_file():
            raise FileNotFoundError(f"Required companion script missing: {src}")
        _copy_file(src, runtime_dir / "companion/mac/scripts" / script_name)

    # 2. Voice server scripts & codex-bridge (used when user installs optional local voice env)
    _copy_tree(repo_root / "companion/mac/voice", runtime_dir / "companion/mac/voice")

    # 3. Local Inkling builder harness
    _copy_tree(repo_root / "companion/mac/violet_builder", runtime_dir / "companion/mac/violet_builder")

    # 4. Minimal build & relay & USB tools
    single_files = [
        "tools/agent_build.py",
        "tools/build_initfs.py",
        "tools/elf_check.py",
        "tools/locomo_usb_sync.py",
        "tools/chariot-relay/relay.py",
        "tools/chariot-host/build_server.py",
        "tools/chariot-host/deploy.py",
        "tools/chariot-host/host.py",
        "apps/lib/python/violet.py",
    ]
    for rel in single_files:
        src = repo_root / rel
        if not src.is_file():
            raise FileNotFoundError(f"Required runtime asset missing: {src}")
        _copy_file(src, runtime_dir / rel)

    # 5. Agent workspace template sources (AGENTS.md, DESIGN.md, skills, pyexample, servers, build scripts)
    _copy_tree(repo_root / "tools/agent-workspace", runtime_dir / "tools/agent-workspace")

    # 6. Pre-rendered glyph atlas for Python apps (2.1 MB)
    font_atlas = repo_root / "build/violet-font.bin"
    if font_atlas.is_file():
        _copy_file(font_atlas, runtime_dir / "build/violet-font.bin")

    # 7. Third-party notices
    notices = repo_root / "companion/mac/THIRD_PARTY_NOTICES.txt"
    if notices.is_file():
        _copy_file(notices, resources_dir / "THIRD_PARTY_NOTICES.txt")


def main(argv: list[str]) -> int:
    if len(argv) != 3:
        sys.stderr.write("usage: bundle_runtime.py <repo_root> <app_resources_dir>\n")
        return 2
    bundle_runtime(Path(argv[1]), Path(argv[2]))
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
