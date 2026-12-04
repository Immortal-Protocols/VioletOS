"""Offline checks for the shared builder music service."""
import json
import unittest
from unittest.mock import patch

from . import music


class MusicTests(unittest.TestCase):
    def test_both_models_and_planning_on_every_job(self):
        rows = [{"status": 1, "result": json.dumps([{"file": "/v1/audio?path=a.wav"}])}]
        with patch.object(music, "request", side_effect=[{"task_id": "a"}, rows, b"wav"]) as api:
            with patch.object(music.subprocess, "run") as convert:
                convert.return_value.stdout = bytes(4)
                self.assertEqual(music.generate_music("celesta"), bytes(4))
        payload = api.call_args_list[0].args[1]
        self.assertEqual(payload["model"], "acestep-v15-xl-turbo")
        self.assertEqual(payload["lm_model_path"], "acestep-5Hz-lm-1.7B")
        self.assertIs(payload["thinking"], True)
        self.assertEqual(api.call_args_list[1].args[1], {"task_id_list": ["a"]})

    def test_service_failure_reaches_builder(self):
        rows = [{"status": 2, "result": json.dumps([{"error": "planner unavailable"}])}]
        with patch.object(music, "request", side_effect=[{"task_id": "a"}, rows]):
            with self.assertRaisesRegex(RuntimeError, "planner unavailable"):
                music.generate_music("celesta")

    def test_rejects_oversize_clips_before_queueing(self):
        with self.assertRaises(ValueError):
            music.generate_music("celesta", 21)
