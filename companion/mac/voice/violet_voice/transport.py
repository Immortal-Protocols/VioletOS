"""Audio transport between the VioletOS phone (over Violet Agent's framed link) and the local speech pipeline."""
from __future__ import annotations

import struct
import threading
import time
from collections import deque
from typing import Callable, Protocol

import numpy as np

from . import frames

MIC_RATE = 16000
MIC_FRAME = 512  # 32 ms at 16 kHz, the listener's frame
FRAME = MIC_FRAME
PLAY_RATE = 24000
SLOW_STOP_S = 0.4  # a stop answered slower than this is answered locally from then on


class Transport(Protocol):
    on_mic: Callable[[np.ndarray], None] | None
    on_client: Callable[[dict], None] | None

    def send_audio(self, seg: int, pcm: np.ndarray) -> None: ...

    def send_control(self, msg: dict) -> None: ...


class PhoneTransport:
    """Streams phone mic frames in and sends 24 kHz TTS segments + player controls back out."""

    name = "VioletOS phone"

    def __init__(self) -> None:
        self.on_mic: Callable[[np.ndarray], None] | None = None
        self.on_client: Callable[[dict], None] | None = None
        self.online = False
        self._lock = threading.Lock()
        self._pending = np.zeros(0, dtype=np.float32)
        # Stops sent, oldest first: {"followed": speech sent after it, "at": when, "answered": here}.
        self._stops: deque[dict] = deque()
        self.stop_s: float | None = None

    def send_audio(self, seg: int, pcm: np.ndarray) -> None:
        if not self.online:
            self._report({"type": "played", "seg": seg, "samples": int(len(pcm)), "done": True, "dropped": True})
            return
        with self._lock:
            for stop in self._stops:
                stop["followed"] = True
        samples = np.clip(np.asarray(pcm, dtype=np.float32), -1.0, 1.0)
        frames.put(frames.SPEECH, struct.pack("<I", seg & 0xFFFFFFFF) + (samples * 32767.0).astype("<i2").tobytes())

    def send_control(self, msg: dict) -> None:
        if not self.online:
            if msg.get("type") == "stop":
                self._report({"type": "stopped", "seg": -1, "samples": 0, "dropped": True})
            return
        answer_here = False
        if msg.get("type") == "stop":
            answer_here = self.stop_s is not None and self.stop_s > SLOW_STOP_S
            with self._lock:
                self._stops.append({"followed": False, "at": time.monotonic(), "answered": answer_here})
        frames.event(ev="control", msg=msg)
        if answer_here:
            self._report({"type": "stopped", "seg": -1, "samples": 0, "local": True})

    def stop(self) -> None:
        self.set_online(False)

    def mic(self, body: bytes) -> None:
        """16 kHz s16le from the phone, cut into the listener's 512-sample frames."""
        if self.on_mic is None:
            return
        pcm = np.frombuffer(body[: len(body) // 2 * 2], dtype="<i2").astype(np.float32) / 32768.0
        with self._lock:
            pending = np.concatenate([self._pending, pcm])
            whole = len(pending) // FRAME * FRAME
            ready, self._pending = pending[:whole], pending[whole:]
        for i in range(0, whole, FRAME):
            self.on_mic(ready[i : i + FRAME])

    def report(self, msg: dict) -> None:
        """A playback report (played, stopped, idle) from the phone's player."""
        if msg.get("type") == "stopped":
            with self._lock:
                stop = self._stops.popleft() if self._stops else None
            if stop is not None:
                self.stop_s = time.monotonic() - stop["at"]
                if stop["followed"] or stop["answered"]:
                    return
        self._report(msg)

    def set_online(self, online: bool) -> None:
        was, self.online = self.online, online
        with self._lock:
            self._stops.clear()
            self._pending = np.zeros(0, dtype=np.float32)
        if was and not online:
            self._report({"type": "stopped", "seg": -1, "samples": 0, "reason": "disconnected"})

    def _report(self, msg: dict) -> None:
        if self.on_client is not None:
            try:
                self.on_client(msg)
            except Exception:
                pass
