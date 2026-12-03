"""The one place that says how Violet starts Inkling 2 Mini on nanoattention.

Measured on the pinned runtime: three loop passes give correct apps and clean tool
calls (two give degenerate output), and the DFlash2 drafter decodes at 90-180 tok/s
(about 17 tok/s without it). The Mac app and the benchmarks both start the server here:

    python inkling_launch.py --port 8080 [--environment build/rose-env] [--print] [--exit-with-parent]
"""
import argparse
import json
import os
from pathlib import Path
import sys

LOOP_PASSES = 3
DRAFT_REPO = "incoai/Inkling-2-Mini-DFlash2"
DRAFT_REVISION = "4f9088ea66c21f2b99ed657d1941c306b03e84d2"
DRAFT_FILES = ("config.json", "model.safetensors")
CONTEXT = 32768
MAX_TOKENS = 8192
RUNTIME = "nanoattention-0.3.4"
CHECKPOINT_RECEIPT = ".violet-inkling-snapshot"
DRAFT_RECEIPT = ".violet-dflash-snapshot"
ADAPTER = Path(__file__).resolve().parent.parent / "violet_builder" / "nano_server.py"


class MissingModel(RuntimeError):
    """A model or runtime piece the server needs is not on this Mac."""


def _snapshot(environment, env, variable, receipt, files, what):
    value = env.get(variable)
    if not value:
        try:
            value = (environment / receipt).read_text(encoding="utf-8").strip()
        except OSError:
            value = ""
    if not value:
        raise MissingModel(f"{what} is not downloaded ({receipt} is missing in {environment}). "
                           "Run model setup (companion/mac/violet_rose/setup.sh).")
    path = Path(value)
    absent = [name for name in files if not (path / name).is_file()]
    if absent:
        raise MissingModel(f"{what} at {path} is incomplete (no {', '.join(absent)}). "
                           "Run model setup (companion/mac/violet_rose/setup.sh).")
    return path


def resolve(environment_dir, env=None):
    """Where the runtime, the checkpoint, the drafter and the adapter's Python are."""
    env = os.environ if env is None else env
    environment = Path(environment_dir)
    return dict(
        runtime=environment / RUNTIME,
        checkpoint=_snapshot(environment, env, "VIOLET_INKLING_SNAPSHOT", CHECKPOINT_RECEIPT,
                             ("config.json",), "Inkling 2 Mini"),
        draft=_snapshot(environment, env, "VIOLET_DFLASH_SNAPSHOT", DRAFT_RECEIPT, DRAFT_FILES,
                        "The Inkling drafter (DFlash2)"),
        python=Path(env.get("VIOLET_NANO_PYTHON") or environment / "bin" / "python"),
    )


def server_command(port, *, runtime, checkpoint, draft, env=None, python=None):
    """The adapter's argv: the benchmarked configuration, on loopback `port`."""
    env = os.environ if env is None else env
    runtime = Path(runtime)
    python = python or env.get("VIOLET_NANO_PYTHON") or runtime.parent / "bin" / "python"
    return [
        str(python), str(ADAPTER), str(checkpoint),
        "--nano-tools", str(env.get("VIOLET_NANO_TOOLS") or runtime / "tools"),
        "--engine", "native",
        "--binary", str(env.get("VIOLET_NANO_BINARY") or runtime / "nano"),
        "--draft", str(draft),
        "--loop-passes", str(LOOP_PASSES),
        "--loopcd", "off",
        "--context", str(CONTEXT),
        "--max-tokens", str(MAX_TOKENS),
        "--port", str(port),
    ]


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--port", type=int, required=True)
    parser.add_argument("--environment", type=Path,
                        default=Path(os.environ.get("ROSE_ENV") or ADAPTER.parents[3] / "build" / "rose-env"))
    parser.add_argument("--print", action="store_true", help="print the command as JSON instead of running it")
    parser.add_argument("--exit-with-parent", action="store_true",
                        help="stop the server when the process that started this one exits (the Mac app)")
    args = parser.parse_args()
    try:
        found = resolve(args.environment)
        command = server_command(args.port, runtime=found["runtime"], checkpoint=found["checkpoint"],
                                 draft=found["draft"], python=found["python"])
        for path, what in ((command[0], "the adapter's Python"), (command[command.index("--binary") + 1], "nano")):
            if not os.access(path, os.X_OK):
                raise MissingModel(f"The Inkling runtime is incomplete: {what} is missing at {path}. "
                                   "Run model setup (companion/mac/violet_rose/setup.sh).")
    except MissingModel as error:
        print(f"inkling_launch: {error}", file=sys.stderr)
        return 2
    if args.exit_with_parent:
        command.append("--exit-with-parent")
    if args.print:
        print(json.dumps(command))
        return 0
    environment = dict(os.environ, HF_HUB_OFFLINE="1", TRANSFORMERS_OFFLINE="1", PYTHONUNBUFFERED="1")
    os.execve(command[0], command, environment)


if __name__ == "__main__":
    sys.exit(main())
