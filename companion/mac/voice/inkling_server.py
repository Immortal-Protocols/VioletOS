"""Launch Violet's pinned Inkling adapter for the lifetime of the Mac app."""

import os
from pathlib import Path
import signal
import sys
import threading
import time


def stop_with_parent(parent: int) -> None:
    while os.getppid() == parent:
        time.sleep(0.5)
    os.kill(os.getpid(), signal.SIGTERM)


def main() -> None:
    parent = os.getppid()
    adapter_path = Path(sys.argv.pop(1)).resolve()
    sys.path.insert(0, str(adapter_path.parent))
    import inkling_adapter

    # A quick restart must be able to bind while prior connections are in TIME_WAIT.
    inkling_adapter.AdapterServer.allow_reuse_address = True
    threading.Thread(target=stop_with_parent, args=(parent,), daemon=True).start()
    inkling_adapter.main()


if __name__ == "__main__":
    main()
