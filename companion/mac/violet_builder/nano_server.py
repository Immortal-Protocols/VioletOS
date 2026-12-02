"""Violet wrapper around nanoattention's inkling_adapter.py adding configurable --effort
(default 'none' for <10s app builds and low-latency voice) and per-request reasoning_effort."""
from __future__ import annotations

import os
import sys
from pathlib import Path


def main() -> int:
    # Extract --nano-tools PATH and --effort LEVEL before delegating to inkling_adapter.main()
    argv = list(sys.argv[1:])
    nano_tools = os.environ.get("VIOLET_NANO_TOOLS")
    effort = os.environ.get("VIOLET_INKLING_EFFORT", "none")
    rest = []
    i = 0
    while i < len(argv):
        if argv[i] == "--nano-tools" and i + 1 < len(argv):
            nano_tools = argv[i + 1]
            i += 2
        elif argv[i] == "--effort" and i + 1 < len(argv):
            effort = argv[i + 1]
            i += 2
        else:
            rest.append(argv[i])
            i += 1
    if not nano_tools:
        raise SystemExit("Pass --nano-tools PATH/TO/nanoattention/tools or set VIOLET_NANO_TOOLS")
    sys.path.insert(0, str(Path(nano_tools).resolve()))
    import inkling_adapter  # type: ignore

    inkling_adapter.EFFORT = effort

    # Allow per-request override via `"reasoning_effort": "none"|"minimal"|"low"|"medium"`
    orig_execute = inkling_adapter.InklingBackend.execute

    def patched_execute(self, payload):
        req_effort = payload.pop("reasoning_effort", None)
        prev = inkling_adapter.EFFORT
        if isinstance(req_effort, str) and req_effort in ("none", "minimal", "low", "medium", "high"):
            inkling_adapter.EFFORT = req_effort
        try:
            return orig_execute(self, payload)
        finally:
            inkling_adapter.EFFORT = prev

    inkling_adapter.InklingBackend.execute = patched_execute
    sys.argv = [sys.argv[0], *rest]
    return inkling_adapter.main() or 0


if __name__ == "__main__":
    sys.exit(main())
