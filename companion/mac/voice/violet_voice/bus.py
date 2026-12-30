"""Event bus: any thread emits, listeners subscribe.

Every event is a dict ``{"kind": str, "t": unix seconds, ...data}``. Events
are delivered to plain callbacks synchronously on the emitting thread (keep
those cheap).
"""

from __future__ import annotations

import threading
import time
from typing import Callable


class Bus:
    def __init__(self):
        self._callbacks: list[Callable[[dict], None]] = []
        self._lock = threading.Lock()

    def emit(self, kind: str, **data) -> dict:
        msg = {"kind": kind, "t": time.time(), **data}
        with self._lock:
            callbacks = list(self._callbacks)
        for cb in callbacks:
            try:
                cb(msg)
            except Exception:
                import traceback

                traceback.print_exc()
        return msg

    def subscribe(self, callback: Callable[[dict], None]) -> None:
        with self._lock:
            self._callbacks.append(callback)
