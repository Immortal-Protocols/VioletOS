"""Phone apps' own lines in Violet's voice, rendered without the model (docs/agent-protocol.md, "Apps and the model").

Violet Agent sends ``{"cmd": "render", "id": N, "lines": [...]}``; each line becomes one clip, sent as a RENDER frame
(the id u32 LE, the line's index u16 LE, then 24 kHz s16le mono), and the request ends with one
``{"ev": "render_end", "id": N, "ok": ..., "count": ...}`` event (or ``code`` and ``message`` when it failed).
``{"cmd": "render_cancel", "id": N}`` stops it.

The lines are rendered with the voice the user chose for Violet, on a model connection of their own (its own Phonon
stream and Mimi decoder in the shared daemon) at background priority, so a reply Violet is speaking never waits
for an app's cues. One request renders at a time, in the order they came.
"""
from __future__ import annotations

import queue
import re
import struct
import threading
from typing import Callable

import numpy as np

from .speaker import FIRST_MARGIN, RATE, SILENCE, TAIL_KEEP
from .textnorm import speakable

MAX_LINES = 48
MAX_LINE = 240
MAX_CLIP_S = 20.0           # the phone takes at most 20 s for one line
TAIL = TAIL_KEEP["sentence"]  # kept after the last voiced sample (Phonon pads most of a second)


def trim(audio: np.ndarray) -> np.ndarray:
    """The clip without Phonon's padding: 20 ms before the first voiced sample, a short tail after the last."""
    loud = np.flatnonzero(np.abs(audio) > SILENCE)
    if loud.size == 0:
        return audio[:0]
    return audio[max(0, int(loud[0]) - FIRST_MARGIN): int(loud[-1]) + 1 + TAIL]


def pcm16(audio: np.ndarray) -> bytes:
    """Float samples as s16le."""
    return (np.clip(audio, -1.0, 1.0) * 32767.0).astype("<i2").tobytes()


class AppSpeech:
    """Renders apps' lines, one request at a time, on a worker thread.

    ``connect()`` gives the model connection (made on first use), ``voice()`` the voice to speak with;
    ``clip(id, index, pcm)`` and ``end(id, ok, count, code, message)`` take the results.
    """

    def __init__(self, connect: Callable[[], object], voice: Callable[[], str | None],
                 clip: Callable[[int, int, bytes], None], end: Callable[..., None]):
        self._connect, self._voice, self._clip, self._end = connect, voice, clip, end
        self._models = None
        self._jobs: queue.Queue = queue.Queue()
        self._waiting: set[int] = set()    # queued or rendering
        self._cancelled: set[int] = set()
        self._lock = threading.Lock()
        self._thread = threading.Thread(target=self._run, name="app-speech", daemon=True)
        self._thread.start()

    def render(self, rid, lines) -> None:
        if type(rid) is not int or rid < 0 or rid > 0xFFFFFFFF:
            return
        if (not isinstance(lines, list) or not lines or len(lines) > MAX_LINES
                or any(not isinstance(t, str) or not t.strip() or len(t) > MAX_LINE for t in lines)):
            self._end(rid, ok=False, count=0, code="invalid", message="The lines could not be spoken.")
            return
        with self._lock:
            self._waiting.add(rid)
        self._jobs.put((rid, list(lines)))

    def cancel(self, rid) -> None:
        with self._lock:
            if rid in self._waiting:
                self._cancelled.add(rid)

    def stop(self) -> None:
        self._jobs.put(None)

    def _is_cancelled(self, rid: int) -> bool:
        with self._lock:
            return rid in self._cancelled

    def _run(self) -> None:
        for job in iter(self._jobs.get, None):
            rid, lines = job
            if self._is_cancelled(rid):
                self._forget(rid)
                continue
            try:
                count = self._render(rid, lines)
            except Exception as exc:  # noqa: BLE001 - a failed render is reported, never fatal to the voice server
                print(f"[violet] app speech {rid}: {type(exc).__name__}: {exc}", flush=True)
                if not self._is_cancelled(rid):
                    self._end(rid, ok=False, count=0, code="failed", message="Violet's voice could not render the lines.")
            else:
                if count is not None:
                    self._end(rid, ok=True, count=count)
            self._forget(rid)

    def _forget(self, rid: int) -> None:
        with self._lock:
            self._waiting.discard(rid)
            self._cancelled.discard(rid)

    def _render(self, rid: int, lines: list[str]) -> int | None:
        """Render and send each line; None if the request was cancelled."""
        voice = self._voice()
        if not voice:
            self._end(rid, ok=False, count=0, code="unavailable", message="Violet's voice is not loaded.")
            return None
        if self._models is None:
            self._models = self._connect()
        models = self._models
        models.call("load_voice", voice=voice)
        limit = int(MAX_CLIP_S * RATE)
        for index, line in enumerate(lines):
            spoken = speakable(line)
            frames: list[np.ndarray] = []
            if re.search(r"[A-Za-z0-9]", spoken):
                models.call("speak", voice=voice, text=spoken, background=True)
                try:
                    total = 0
                    while total < limit:
                        if self._is_cancelled(rid):
                            return None
                        reply = models.call("speech_frame", background=True)
                        if reply.get("finished"):
                            break
                        x = np.frombuffer(reply["audio"], dtype=np.float32)
                        frames.append(x)
                        total += len(x)
                finally:
                    models.call("cancel_speech", background=True)
            audio = trim(np.concatenate(frames)[:limit]) if frames else np.zeros(0, dtype=np.float32)
            if self._is_cancelled(rid):
                return None
            self._clip(rid, index, pcm16(audio))
        return len(lines)


def clip_frame(rid: int, index: int, pcm: bytes) -> bytes:
    """A RENDER frame's body."""
    return struct.pack("<IH", rid, index) + pcm
