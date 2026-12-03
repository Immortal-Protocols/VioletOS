"""Download the local voice models (VAD, ASR, smart-turn, Phonon TTS) and report progress to the Mac app."""
from __future__ import annotations

import json
import os
import sys
import time
from pathlib import Path

from huggingface_hub import snapshot_download
from tqdm import tqdm

VOICES = (
    "NbpkqMVS3CJeq2j8",
    "4SZHfMpw-p46Ywgs",
    "vjFyp2BcCyTlUmYb",
    "NIWIOv5vTi5eRMj8",
    "bXwrkHhURL1VFJdG",
    "nGzMHMPAWGaJFHOo",
    "LMDIYE0Oa377Qh6Z",
    "40QrMVgAxFiUnP9f",
    "d9XCyhjo4JhkHF1d",
)


def main():
    progress_path = os.environ.get("VIOLET_MODEL_PROGRESS_PATH")
    path = Path(progress_path) if progress_path else None
    environment = Path(sys.prefix)
    stages = 3

    def report(title, step, current=None, total=None):
        if path is None:
            return
        payload = {"title": title, "step": step, "stages": stages, "bytes": current, "totalBytes": total}
        temporary = path.with_suffix(".tmp")
        temporary.write_text(json.dumps(payload), encoding="utf-8")
        temporary.replace(path)

    def download(repo, title, step, patterns=None):
        class DownloadProgress(tqdm):
            def __init__(self, *args, **kwargs):
                kwargs["disable"] = False
                super().__init__(*args, **kwargs)

            def display(self, msg=None, pos=None):
                if self.unit != "B" or not self.desc.startswith("Reconstructing") or not self.total:
                    return
                now = time.monotonic()
                if self.n >= self.total or now - getattr(self, "_violet_update", 0) >= 0.25:
                    self._violet_update = now
                    report(title, step, int(self.n), int(self.total))

        report(title, step)
        options = {"tqdm_class": DownloadProgress} if path is not None else {}
        snapshot_download(repo, allow_patterns=patterns, **options)

    for repo, title in (
        ("mlx-community/silero-vad", "Downloading speech detection"),
        ("mlx-community/smart-turn-v3", "Downloading conversation timing"),
        ("mlx-community/nemotron-3.5-asr-streaming-0.6b", "Downloading speech recognition"),
        ("mlx-community/parakeet-tdt-0.6b-v3", "Downloading transcription"),
    ):
        download(repo, title, 2)
    download("gradium/phonon-31m-en", "Downloading voices", 3, ["*.json", "*.safetensors", "*.jinja", "tokenizer.model"])
    download("gradium/phonon-voices", "Downloading voices", 3, [f"voices/{voice}.safetensors" for voice in VOICES])
    (environment / ".violet-voice-models-ready").touch()


if __name__ == "__main__":
    main()
