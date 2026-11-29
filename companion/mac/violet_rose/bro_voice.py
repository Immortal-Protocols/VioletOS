"""Use Bro's Live voice for the Violet test assistant's reply text."""
from __future__ import annotations

import os
from pathlib import Path
import subprocess
import time

import numpy as np

from rose.runtime import Sleep
from rose.speaker import MAX_AHEAD_S, PIECE, Speaker, Utterance


class BroUtterance(Utterance):
    def _speak(self, seg):
        speaker = self.speaker
        speaker.bus.emit("rose_say", id=self.id, seg=seg.id, text=seg.text, spoken=seg.spoken)
        with subprocess.Popen(
            [os.environ.get("ROSE_NODE_BIN", "node"), speaker.script],
            stdin=subprocess.PIPE,
            stdout=subprocess.PIPE,
        ) as process:
            try:
                process.stdin.write(seg.spoken.encode("utf-8"))
                process.stdin.close()
                fd = process.stdout.fileno()
                os.set_blocking(fd, False)
                remainder = b""
                while not self._cancelled:
                    if speaker.buffered_s() > MAX_AHEAD_S or speaker._stop_pending:
                        yield Sleep(0.02)
                        continue
                    try:
                        block = os.read(fd, PIECE * 2)
                    except BlockingIOError:
                        yield Sleep(0.02)
                        continue
                    if not block:
                        break
                    pcm = remainder + block
                    size = len(pcm) - len(pcm) % 2
                    remainder = pcm[size:]
                    audio = np.frombuffer(pcm[:size], dtype="<i2").astype(np.float32) / 32768
                    yield from self._emit(seg, audio)
                    seg.voice_end = seg.sent
                    yield None
                if not self._cancelled:
                    while process.poll() is None and not self._cancelled:
                        yield Sleep(0.02)
                    if not self._cancelled:
                        if process.returncode or not seg.sent or remainder:
                            raise RuntimeError("Bro's Live voice did not finish sending audio")
                        seg.complete = True
                        speaker._learn_rate(seg)
            finally:
                if process.poll() is None:
                    process.terminate()
                    try:
                        process.wait(timeout=0.2)
                    except subprocess.TimeoutExpired:
                        process.kill()


class BroSpeaker(Speaker):
    voices = {"bro": "bro"}

    def load(self, voice: str = "bro") -> None:
        started = time.monotonic()
        self.script = Path(os.environ["VIOLET_BRO_SPEECH"])
        if not self.script.is_file():
            raise RuntimeError("The configured Bro speech helper is missing")
        self.voice = "bro"
        self.load_s = time.monotonic() - started

    def set_voice(self, voice: str) -> None:
        if voice != "bro":
            raise ValueError("This Violet companion is configured for Bro's voice")
        self.voice = voice

    def utterance(self, reply_id, t_user_end):
        utterance = BroUtterance(self, reply_id, t_user_end)
        with self._lock:
            self._active.append(utterance)
        return utterance
