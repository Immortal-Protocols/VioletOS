"""The Mac's shared speech models. A Unix socket connection owns one phone's streams.

Inkling receives the worker's conversation history on each loopback completion.
Only the speech models and immutable voice prompt prefixes live here. The phone
worker runs its VAD, conductor, playback acknowledgements and persistence.
"""
from __future__ import annotations

import argparse
from copy import copy
import contextlib
import json
import os
from pathlib import Path
import socket
import socketserver
import struct
import sys
import threading
import time

from .runtime import BACKGROUND, LISTEN, SPEAK, Runtime


class SpeechModels:
    def __init__(self):
        self.asr = None
        self.phonon = None
        self.voices = {}

    def load_listener(self):
        if self.asr is not None:
            return
        import mlx.core as mx
        import numpy as np
        from mlx_audio.stt.utils import load_model
        from mlx_audio.vad import load as load_vad
        from .listener import FINAL_ASR_REPO, SR, STREAM_ASR_REPO, STREAM_ATT_CONTEXT, TURN_REPO

        turn, final, stream = load_vad(TURN_REPO), load_model(FINAL_ASR_REPO), load_model(STREAM_ASR_REPO)
        stream.default_att_context_size = list(STREAM_ATT_CONTEXT)
        noise = (np.random.default_rng(0).standard_normal(SR) * 0.01).astype(np.float32)
        turn.predict_endpoint(noise, sample_rate=SR)
        final.generate(mx.array(noise))
        session = stream.create_streaming_session(language="en")
        session.feed(noise)
        for _ in range(16):
            session.step(max_decode_tokens=8)
        session.cancel()
        self.asr = (turn, final, stream)

    def transcribe(self, audio):
        import mlx.core as mx
        import numpy as np
        return self.asr[1].generate(mx.array(np.frombuffer(audio, dtype=np.float32))).text

    def endpoint(self, audio):
        import numpy as np
        from .listener import SR
        return float(self.asr[0].predict_endpoint(np.frombuffer(audio, dtype=np.float32), sample_rate=SR).probability)

    def stream(self):
        return self.asr[2].create_streaming_session(language="en")

    def stream_step(self, session, audio):
        import numpy as np
        from .listener import _pending

        if audio:
            session.feed(np.frombuffer(audio, dtype=np.float32))
        deltas = session.step(max_decode_tokens=8)
        return {"deltas": list(deltas or []), "pending": _pending(session), "queued": session._queued}

    def load_voice(self, voice):
        from huggingface_hub import hf_hub_download
        from mlx_audio.tts.utils import load_model
        from .speaker import REPO
        from .voice_catalog import VOICES, VOICE_REPO, VOICE_REVISION, verify_voice_file

        name = voice.lower() if voice.lower() in VOICES else voice
        voice_id = VOICES.get(name, name)
        if voice_id not in VOICES.values():
            raise ValueError(f"Unknown voice {voice!r}")
        if self.phonon is None:
            self.phonon = load_model(REPO)
        if voice_id not in self.voices:
            path = hf_hub_download(VOICE_REPO, f"voices/{voice_id}.safetensors", revision=VOICE_REVISION)
            path = verify_voice_file(voice_id, path)
            prompt = self.phonon._resolve_audio_prompt(path, None, False)
            state = self.phonon.get_state_for_audio_prompt(prompt)
            self.voices[voice_id] = state
        return name

    def render(self, voice, text):
        import numpy as np
        from mlx_audio.codec.models.mimi.modules.conv import ConvTranspose1d
        from .voice_catalog import VOICES

        # Mimi keeps convolution and transformer history on its decoder.
        # Each active segment needs its own decoder/cache objects, while the
        # MLX parameter arrays and FlowLM are shared by reference.
        model = copy(self.phonon)
        decoder = self.phonon.mimi
        model.mimi = type(decoder).from_config(model.config.mimi)
        model.mimi.update(decoder.parameters())
        # Phonon caches the transposed convolution weights outside the MLX
        # parameter tree. Refresh those views as its own load_weights does.
        for module in model.mimi.modules():
            if isinstance(module, ConvTranspose1d):
                module.update_in_place()
        prefix = self.voices[VOICES.get(voice, voice)]
        state = {"flow_cache": [copy(cache) for cache in prefix["flow_cache"]]}
        for frame in model.generate_audio_stream(state, text):
            yield np.asarray(frame, dtype=np.float32).tobytes()


class Engine:
    def __init__(self, runtime, models):
        self.runtime, self.models = runtime, models


class Session:
    """State is owned by the socket, never looked up by a client-supplied ID."""

    def __init__(self, engine):
        self.engine = engine
        self.stream = None
        self.synthesis = None

    def call(self, command, *, audio=b"", background=False, **args):
        # background: an app's lines (app_speech.py), which wait for live speech and listening
        priority = BACKGROUND if background else SPEAK if command in {"speak", "load_voice", "speech_frame", "cancel_speech"} else LISTEN
        return self.engine.runtime.run(lambda: self._call(command, audio, args), priority=priority, name=command)

    def _call(self, command, audio, args):
        models = self.engine.models
        if command == "load_listener":
            models.load_listener()
        elif command == "transcribe":
            return {"text": models.transcribe(audio)}
        elif command == "endpoint":
            return {"probability": models.endpoint(audio)}
        elif command == "stream_reset":
            self._stop_stream()
            if args["active"]:
                self.stream = models.stream()
        elif command == "stream_step":
            return models.stream_step(self.stream, audio)
        elif command == "load_voice":
            return {"voice": models.load_voice(args["voice"])}
        elif command == "speak":
            self._stop_speech()
            self.synthesis = models.render(args["voice"], args["text"])
        elif command == "speech_frame":
            frame = next(self.synthesis, None)
            return {"finished": True} if frame is None else {"audio": frame}
        elif command == "cancel_speech":
            self._stop_speech()
        else:
            raise ValueError("Unknown speech model operation")
        return {}

    def _stop_speech(self):
        if self.synthesis is not None:
            self.synthesis.close()
            self.synthesis = None

    def _stop_stream(self):
        if self.stream is not None:
            self.stream.cancel()
            self.stream = None

    def close(self):
        self.engine.runtime.run(self._stop_stream, name="release-asr")
        self.engine.runtime.run(self._stop_speech, name="release-speech")


# A small JSON envelope and optional raw float32 PCM. Never deserialize
# Python objects from the socket. The private socket path is given only to
# this companion instance's workers.
_HEADER = struct.Struct("!II")


def _receive(stream):
    header = stream.read(_HEADER.size)
    if not header:
        raise EOFError
    if len(header) != _HEADER.size:
        raise ValueError("Truncated model message")
    size, samples = _HEADER.unpack(header)
    if size > 1 << 20 or samples > 64 << 20 or samples % 4:
        raise ValueError("Invalid model message length")
    args = json.loads(stream.read(size))
    audio = stream.read(samples)
    if len(audio) != samples:
        raise EOFError
    return args, audio


def _send(stream, args, audio=b""):
    message = json.dumps(args).encode()
    stream.write(_HEADER.pack(len(message), len(audio)))
    stream.write(message)
    stream.write(audio)
    stream.flush()


class WorkerConnection:
    @classmethod
    def connect(cls, path, *, on_disconnect=None, timeout=30):
        sock = socket.socket(socket.AF_UNIX)
        deadline = time.monotonic() + timeout
        while True:
            try:
                sock.connect(path)
                return cls(sock, on_disconnect=on_disconnect)
            except (FileNotFoundError, ConnectionRefusedError):
                if time.monotonic() >= deadline:
                    sock.close()
                    raise
                time.sleep(0.05)

    def __init__(self, sock, *, on_disconnect=None):
        self.on_disconnect = on_disconnect
        self.socket = sock
        self.stream = sock.makefile("rwb")
        self.lock = threading.Lock()

    def call(self, command, *, audio=b"", **args):
        with self.lock:
            try:
                _send(self.stream, dict(args, command=command), audio)
                reply, data = _receive(self.stream)
            except (EOFError, OSError) as exc:
                if self.on_disconnect:
                    self.on_disconnect()
                    self.on_disconnect = None
                raise ConnectionError("Shared speech model connection closed") from exc
        if "error" in reply:
            raise RuntimeError(reply["error"])
        return dict(reply, audio=data)

    def close(self):
        with contextlib.suppress(OSError):
            self.socket.shutdown(socket.SHUT_RDWR)
        self.stream.close()
        self.socket.close()


class ModelServer(socketserver.ThreadingUnixStreamServer):
    daemon_threads = True

    def __init__(self, path, engine):
        self.engine = engine
        super().__init__(path, _Handler)
        os.chmod(path, 0o600)


class _Handler(socketserver.StreamRequestHandler):
    def handle(self):
        session = Session(self.server.engine)
        try:
            while True:
                args, audio = _receive(self.rfile)
                try:
                    result = session.call(args.pop("command"), audio=audio, **args)
                    samples = result.pop("audio", b"")
                    _send(self.wfile, result, samples)
                except (BrokenPipeError, ConnectionResetError):
                    return
                except Exception as error:
                    _send(self.wfile, {"error": str(error)})
        except (EOFError, OSError, ValueError):
            pass
        finally:
            session.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("socket")
    args = parser.parse_args()
    path = Path(args.socket)
    os.umask(0o077)
    runtime = Runtime()
    try:
        with ModelServer(str(path), Engine(runtime, SpeechModels())) as server:
            # The parent's pipe also closes on a crash or forced quit.
            def watch_host():
                while os.read(sys.stdin.fileno(), 4096):
                    pass
                server.shutdown()
            threading.Thread(target=watch_host, daemon=True).start()
            server.serve_forever()
    finally:
        runtime.stop()
        with contextlib.suppress(FileNotFoundError):
            path.unlink()
        with contextlib.suppress(OSError):
            path.parent.rmdir()


if __name__ == "__main__":
    main()
