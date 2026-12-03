"""Download Rose's models and report actual download progress to the Mac app."""

import argparse
import json
import os
import sys
import time
from pathlib import Path

from huggingface_hub import snapshot_download
from tqdm import tqdm

VOICES = (
    "NbpkqMVS3CJeq2j8", "4SZHfMpw-p46Ywgs", "vjFyp2BcCyTlUmYb", "NIWIOv5vTi5eRMj8",
    "bXwrkHhURL1VFJdG", "nGzMHMPAWGaJFHOo", "LMDIYE0Oa377Qh6Z", "40QrMVgAxFiUnP9f",
    "d9XCyhjo4JhkHF1d",
)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--no-local-chat", action="store_true")
    args = parser.parse_args()
    progress_path = os.environ.get("VIOLET_MODEL_PROGRESS_PATH")
    path = Path(progress_path) if progress_path else None
    model = os.environ.get("VIOLET_ROSE_LOCAL_BRAIN", "mlx-community/Qwen3.5-35B-A3B-4bit")
    inkling = os.environ.get("VIOLET_USE_QWEN") != "1" and "VIOLET_ROSE_LOCAL_BRAIN" not in os.environ
    if inkling:
        model = os.environ.get("VIOLET_INKLING_SNAPSHOT", "thinkingmachines/Inkling-2-Mini")
    environment = Path(sys.prefix)
    stages = 3 if args.no_local_chat else 4

    def report(title, step, current=None, total=None):
        if path is None:
            return
        payload = {"title": title, "step": step, "stages": stages, "bytes": current, "totalBytes": total}
        temporary = path.with_suffix(".tmp")
        temporary.write_text(json.dumps(payload), encoding="utf-8")
        temporary.replace(path)

    def download(repo, title, step, patterns=None, revision=None):
        class DownloadProgress(tqdm):
            def __init__(self, *args, **kwargs):
                # The app captures stderr in a log. Keep progress callbacks
                # enabled even when the download is running without a TTY.
                kwargs["disable"] = False
                super().__init__(*args, **kwargs)

            def display(self, msg=None, pos=None):
                # The Hub aggregates bytes reconstructed on disk, including
                # data reused from a partial download.
                if self.unit != "B" or not self.desc.startswith("Reconstructing") or not self.total:
                    return
                now = time.monotonic()
                if self.n >= self.total or now - getattr(self, "_violet_update", 0) >= 0.25:
                    self._violet_update = now
                    report(title, step, int(self.n), int(self.total))

        report(title, step)
        options = {"tqdm_class": DownloadProgress} if path is not None else {}
        return snapshot_download(repo, revision=revision, allow_patterns=patterns, **options)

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
    if not args.no_local_chat:
        if inkling:
            from inkling_launch import CHECKPOINT_RECEIPT, DRAFT_FILES, DRAFT_RECEIPT, DRAFT_REPO, DRAFT_REVISION
            from inkling_runtime import install_runtime
            report("Preparing the Inkling runtime", 4)
            install_runtime(environment)
            checkpoint = os.environ.get("VIOLET_INKLING_SNAPSHOT")
            if checkpoint is None:
                checkpoint = download(model, "Downloading Inkling 2 Mini", 4)
            if not (Path(checkpoint) / "config.json").is_file():
                raise ValueError(f"Inkling checkpoint missing at {checkpoint}")
            (environment / CHECKPOINT_RECEIPT).write_text(str(Path(checkpoint).resolve()))
            # The drafter the server decodes with (inkling_launch.py refuses to start without it).
            draft = os.environ.get("VIOLET_DFLASH_SNAPSHOT")
            if draft is None:
                draft = download(DRAFT_REPO, "Downloading the Inkling drafter", 4, list(DRAFT_FILES), DRAFT_REVISION)
            missing = [name for name in DRAFT_FILES if not (Path(draft) / name).is_file()]
            if missing:
                raise ValueError(f"Inkling drafter at {draft} is missing {', '.join(missing)}")
            (environment / DRAFT_RECEIPT).write_text(str(Path(draft).resolve()))
        elif not Path(model).is_dir():
            download(model, "Downloading the conversation model", 4)
        (environment / ".violet-local-model-ready").write_text(model + "\n", encoding="utf-8")


if __name__ == "__main__":
    main()
