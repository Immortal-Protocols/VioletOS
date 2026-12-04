"""Generate an embeddable soundtrack using the Mac's local ACE-Step service."""
import argparse
import http.client
import json
import os
from pathlib import Path
import subprocess
import tempfile
import time

MODEL = "acestep-v15-xl-turbo"
PLANNER = "acestep-5Hz-lm-1.7B"


def request(path, payload=None, *, limit=1024 * 1024):
    conn = http.client.HTTPConnection("127.0.0.1", 8001, timeout=60)
    try:
        headers = {"Content-Type": "application/json"}
        if os.environ.get("ACESTEP_API_KEY"):
            headers["Authorization"] = "Bearer " + os.environ["ACESTEP_API_KEY"]
        conn.request("POST" if payload is not None else "GET", path,
                     json.dumps(payload) if payload is not None else None, headers)
        response = conn.getresponse()
        if response.status != 200:
            raise ValueError(f"ACE-Step returned HTTP {response.status}")
        body = response.read(limit + 1)
        if len(body) > limit:
            raise ValueError("ACE-Step response exceeded size limit")
        if payload is None:
            return body
        envelope = json.loads(body)
        if envelope.get("code") != 200:
            raise ValueError(envelope.get("error") or "ACE-Step rejected the job")
        return envelope["data"]
    except ConnectionRefusedError as exc:
        raise RuntimeError("Start the local ACE-Step music service (companion/mac/README.md).") from exc
    finally:
        conn.close()


def generate_music(prompt, seconds=10):
    if not isinstance(prompt, str) or not 1 <= len(prompt.strip()) <= 2000:
        raise ValueError("Music prompt must be 1–2000 characters")
    if type(seconds) is not int or not 10 <= seconds <= 20:
        raise ValueError("Music clip must be 10–20 seconds")
    job = request("/release_task", {
        "model": MODEL, "lm_model_path": PLANNER, "lm_backend": "mlx", "thinking": True,
        "task_type": "text2music", "prompt": prompt.strip(), "lyrics": "[Instrumental]",
        "audio_duration": seconds, "batch_size": 1, "inference_steps": 8, "audio_format": "wav",
    })
    deadline = time.monotonic() + 600
    while time.monotonic() < deadline:
        rows = request("/query_result", {"task_id_list": [job["task_id"]]})
        if rows and rows[0]["status"] != 0:
            track = json.loads(rows[0]["result"])[0]
            if rows[0]["status"] != 1:
                raise RuntimeError(track.get("error") or "ACE-Step generation failed")
            if track.get("dit_model", MODEL) != MODEL or track.get("lm_model", PLANNER) != PLANNER:
                raise ValueError("ACE-Step returned a track from a different model configuration")
            path = track["file"]
            if not path.startswith("/v1/audio?"):
                raise ValueError("Unexpected ACE-Step audio URL")
            wav = request(path, limit=24 * 1024 * 1024)
            # Force the input demuxer and pipe-only protocol. The phone's audio
            # device takes headerless signed little-endian stereo at 48 kHz.
            proc = subprocess.run([
                "/opt/homebrew/bin/ffmpeg", "-v", "error", "-protocol_whitelist", "pipe",
                "-f", "wav", "-i", "pipe:0", "-t", str(seconds), "-ar", "48000",
                "-ac", "2", "-f", "s16le", "pipe:1",
            ], input=wav, stdout=subprocess.PIPE, check=True, timeout=30)
            if not proc.stdout or len(proc.stdout) % 4:
                raise ValueError("ACE-Step produced invalid PCM")
            return proc.stdout
        time.sleep(2)
    raise TimeoutError("ACE-Step music generation timed out")


if __name__ == "__main__":
    parser = argparse.ArgumentParser()
    parser.add_argument("workspace", type=Path)
    parser.add_argument("prompt")
    parser.add_argument("seconds", type=int)
    args = parser.parse_args()
    try:
        pcm = generate_music(args.prompt, args.seconds)
        with tempfile.NamedTemporaryFile(dir=args.workspace, prefix="music-", suffix=".pcm", delete=False) as f:
            f.write(pcm)
        print(Path(f.name).name)
    except Exception as exc:
        parser.exit(1, f"Music generation failed: {exc}\n")
