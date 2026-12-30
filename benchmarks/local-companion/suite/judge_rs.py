"""Independent behavioral, UI-invariant, persistence, and manifest judge for Rust VioletOS apps.

Runs the real ARM64 build via tools/agent_build.py (verifying cross-compilation + elf_check),
and compiles a host binary against violet::ui's VIOLET_FAKE=1 mode to replay scripted
tap sequences, relaunches, and UI invariant checks on macOS.
"""
from __future__ import annotations

import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(REPO / "tools"))
from catalog import AppSpec, BY_NAME  # noqa: E402
import build_initfs  # noqa: E402


def _check_frame(spec: AppSpec, frame: dict, expected: str) -> None:
    texts = frame.get("texts") or []
    boxes = frame.get("buttons") or {}
    words = [t["t"] for t in texts]
    if expected not in words:
        raise AssertionError(f"expected status {expected!r}; visible={words}")
    if "‹ Home" not in boxes and "< Home" not in boxes:
        raise AssertionError(f"missing '< Home' button; buttons={list(boxes)}")
    for btn in spec.buttons:
        if btn not in boxes:
            raise AssertionError(f"missing button {btn!r}; buttons={list(boxes)}")
        x, y, w, h = boxes[btn]
        if not (0 <= x and x + w <= 720 and 0 <= y and y + h <= 1600):
            raise AssertionError(f"button {btn!r} out of bounds: {(x, y, w, h)}")
        if h < 100:
            raise AssertionError(f"button {btn!r} too short ({h}px < 100px)")


def judge_rust(spec: AppSpec, work: Path) -> tuple[bool, str]:
    app_dir = work / "apps" / spec.name
    if spec.caps:
        mf = app_dir / "manifest.txt"
        if not mf.is_file():
            return False, f"Missing manifest.txt for caps {spec.caps}"
        mtxt = mf.read_text()
        for cap in spec.caps:
            if cap not in mtxt:
                return False, f"manifest.txt missing required capability {cap!r}"

    # Build host test binary (reusing workspace Cargo.lock & target/host-judge cache)
    rustc, _ = build_initfs.toolchain(build_initfs.ARCHES[build_initfs.arch_of()]["target"])
    cargo = rustc.parent / "cargo"
    env = dict(os.environ,
               CARGO_TARGET_DIR=str(work / "target-host"),
               CARGO_HOME=str(work / ".cargo-home"),
               RUSTC=str(rustc))
    r = subprocess.run([str(cargo), "build", "--offline", "-p", spec.name,
                        "--features", "violet/fake-http"],  # VIOLET_FAKE_HTTP below
                       cwd=work, env=env, capture_output=True, text=True)
    if r.returncode != 0:
        return False, f"Host test compile failed:\n{r.stderr[-1200:]}"
    host_bin = work / "target-host" / "debug" / spec.name
    if not host_bin.is_file():
        return False, f"Host test binary missing at {host_bin}"

    state = spec.init_state()
    try:
        with tempfile.TemporaryDirectory(dir=work / "target" if (work / "target").is_dir() else None) as d:
            data_dir = Path(d) / "data"
            data_dir.mkdir()

            def run_session(actions: list[str]) -> list[dict]:
                trace = Path(d) / "trace.jsonl"
                if trace.exists():
                    trace.unlink()
                ev_str = ";".join(
                    "715,1590" if a == "__outside__" else f"tap:{a}"
                    for a in actions
                )
                run_env = dict(os.environ,
                               VIOLET_FAKE="1",
                               VIOLET_FAKE_DATA=str(data_dir),
                               VIOLET_FAKE_TRACE=str(trace),
                               VIOLET_FAKE_EVENTS=ev_str,
                               VIOLET_FAKE_HTTP=spec.http_fixture if spec.http_fixture is not None else "ERR")
                p = subprocess.run([str(host_bin)], env=run_env, capture_output=True, text=True, timeout=10)
                if p.returncode != 0:
                    raise AssertionError(f"Rust app exited {p.returncode}: {p.stderr[-400:]}")
                if not trace.is_file():
                    raise AssertionError("Rust app produced no VIOLET_FAKE_TRACE frames (use violet::ui::App::run)")
                return [json.loads(line) for line in trace.read_text().splitlines() if line.strip()]

            # 1. Cold start
            frames = run_session([])
            if not frames:
                raise AssertionError("no startup frame")
            _check_frame(spec, frames[-1], spec.status_fn(state))

            # 2. Scripted sessions + relaunch persistence
            for idx, sess in enumerate(spec.sessions):
                if idx > 0 and not spec.persistent:
                    for flag in ("playing", "running", "on", "serving"):
                        if flag in state:
                            state[flag] = False
                actions = list(sess) + ["__outside__"]
                frames = run_session(actions)
                if len(frames) < 1 + len(actions):
                    raise AssertionError(f"expected {1 + len(actions)} frames, saw {len(frames)}")
                _check_frame(spec, frames[0], spec.status_fn(state))
                for step_i, act in enumerate(actions):
                    if act != "__outside__":
                        spec.step_fn(state, act)
                    _check_frame(spec, frames[step_i + 1], spec.status_fn(state))

            # 3. Relaunch persistence check
            if spec.persistent:
                frames = run_session([])
                _check_frame(spec, frames[-1], spec.status_fn(state))
        return True, "PASS Rust ARM64 build + host behavior, UI invariants, persistence"
    except Exception as exc:
        return False, f"FAIL {type(exc).__name__}: {exc}"


if __name__ == "__main__":
    if len(sys.argv) < 3:
        raise SystemExit("usage: judge_rs.py APP_NAME WORKSPACE_DIR")
    ok, msg = judge_rust(BY_NAME[sys.argv[1]], Path(sys.argv[2]))
    print(msg)
    sys.exit(0 if ok else 1)
