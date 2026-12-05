"""Two workers use the live socket protocol and priority scheduler with fake models."""
import os
import socket
import sys
import threading
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))
sys.path.insert(0, str(Path(__file__).resolve().parents[3]))
from violet_voice.conductor import VioletConductor
from violet_voice.local_inkling import LocalInklingChat
from violet_voice.model_daemon import Engine, WorkerConnection, _Handler
from violet_voice.runtime import BACKGROUND, LISTEN, SPEAK, Runtime


class FakeModels:
    def __init__(self):
        self.streams = []

    def stream(self):
        state = SimpleNamespace(samples=b"", closed=False)
        state.cancel = lambda: setattr(state, "closed", True)
        self.streams.append(state)
        return state

    def stream_step(self, stream, audio):
        assert not stream.closed
        stream.samples += audio
        return {"deltas": [stream.samples.decode()], "pending": False}

    def render(self, voice, text):
        for word in text.split():
            yield (voice + word).encode().ljust(8)


class ModelDaemonTests(unittest.TestCase):
    def setUp(self):
        self.models = FakeModels()
        self.runtime = Runtime(gpu=False)
        self.engine = Engine(self.runtime, self.models)
        self.addCleanup(self.runtime.stop)

    def worker(self):
        client, server = socket.socketpair()

        def serve():
            with server:
                _Handler(server, None, SimpleNamespace(engine=self.engine))

        thread = threading.Thread(target=serve)
        thread.start()
        connection = WorkerConnection(client)
        return connection, thread

    def test_simultaneous_asr_voice_and_disconnect(self):
        a, at = self.worker()
        b, bt = self.worker()
        try:
            a.call("stream_reset", active=True)
            b.call("stream_reset", active=True)
            a.call("speak", voice="A", text="one two")
            b.call("speak", voice="B", text="red blue")
            self.assertEqual(a.call("speech_frame")["audio"].strip(), b"Aone")
            self.assertEqual(b.call("speech_frame")["audio"].strip(), b"Bred")
            self.assertEqual(a.call("stream_step", audio=b"1111")["deltas"], ["1111"])
            self.assertEqual(b.call("stream_step", audio=b"2222")["deltas"], ["2222"])
            a.call("cancel_speech")  # One phone barges in.
            a.close()
            at.join(2)
            self.assertFalse(at.is_alive())
            self.assertTrue(self.models.streams[0].closed)
            self.assertFalse(self.models.streams[1].closed)
            self.assertEqual(b.call("stream_step", audio=b"3333")["deltas"], ["22223333"])
            self.assertEqual(b.call("speech_frame")["audio"].strip(), b"Bblue")
            self.assertTrue(b.call("speech_frame")["finished"])
        finally:
            if at.is_alive():
                a.close()
                at.join(2)
            b.close()
            bt.join(2)
        self.assertTrue(self.models.streams[1].closed)

    def test_listen_preempts_speak_and_background_at_next_unit(self):
        started = threading.Event()
        resume = threading.Event()
        order = []

        def build():
            started.set()
            resume.wait(2)
            yield None
            order.append("build")

        job = self.runtime.submit(build, priority=BACKGROUND, name="build")
        self.assertTrue(started.wait(2))
        self.runtime.call(lambda: order.append("speak"), priority=SPEAK)
        self.runtime.call(lambda: order.append("listen"), priority=LISTEN)
        resume.set()
        job.result(timeout=2)
        self.assertEqual(order, ["listen", "speak", "build"])

    def test_share_checks_current_phone_permission_and_namespace_each_time(self):
        key = "aabbcc001122"
        bridge = Mock()
        bridge.call.side_effect = [{"ok": False}, {"ok": True, "namespace": key}]
        worker = SimpleNamespace(bridge=bridge)
        args = {"name": "game", "description": "A game"}
        with patch.dict(os.environ, VIOLET_WORKSPACE="/test/phone/workspace"), patch("scripts.share.share_app") as publish:
            reply, _ = VioletConductor._conversation_tool(worker, "share_app", args)
            self.assertFalse(reply["ok"])
            publish.assert_not_called()
            VioletConductor._conversation_tool(worker, "share_app", args)
            publish.assert_called_once_with("/test/phone/workspace", "game", "A game", namespace=key)
        self.assertEqual(bridge.call.call_count, 2)
        bridge.call.assert_called_with("publishing_allowed", {})

    def test_restarting_one_worker_restores_only_its_history(self):
        a = LocalInklingChat(lambda: "", history=[{"user": True, "text": "A only"}])
        b = LocalInklingChat(lambda: "", history=[{"user": False, "text": "B only"}])
        self.assertEqual(a.history, [{"role": "user", "content": "A only"}])
        self.assertEqual(b.history, [{"role": "assistant", "content": "B only"}])


if __name__ == "__main__":
    unittest.main()
