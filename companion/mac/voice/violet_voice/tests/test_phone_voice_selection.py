import sys
import threading
import unittest
from pathlib import Path
from unittest.mock import Mock

sys.path.insert(0, str(Path(__file__).resolve().parents[2]))

from violet_voice.host import VoiceServer
from violet_voice.voice_identity import VoiceIdentity


class PhoneVoiceTest(unittest.TestCase):
    def setUp(self):
        s = self.server = VoiceServer.__new__(VoiceServer)
        s._selection_lock = threading.Lock()
        s._speaker_loaded = True
        s.speaker = Mock(voice="zoey")
        s.speaker.set_voice.side_effect = lambda name: setattr(s.speaker, "voice", name)
        s.identity = VoiceIdentity()
        s.bus = Mock()
        s.transport = Mock()

    def choose(self, name):
        self.server.playback_report({"type": "voice_selection", "voice": name})

    def test_switch(self):
        s = self.server
        for name in ("easton", "bryony", "spencer", "zoey"):
            self.choose(name)
            self.choose(name)
            self.assertEqual((s.speaker.voice, s.identity.voice), (name, name))
            s.bus.emit.assert_called_with("voice", voice=name)
        self.assertEqual(s.speaker.set_voice.call_count, 4)

    def test_warmup_and_reports(self):
        s = self.server
        s._speaker_loaded = False
        for name in ("bryony", "easton", "unknown", None):
            self.choose(name)
        self.assertEqual(s._selected_voice, "easton")
        s.speaker.set_voice.assert_not_called()
        s.playback_report({"type": "played"})
        s.transport.report.assert_called_once_with({"type": "played"})

    def test_failure_keeps_previous_voice(self):
        s = self.server
        s.identity.adopt = Mock(return_value=False)
        self.choose("easton")
        self.assertEqual(s.speaker.voice, "zoey")
        self.assertEqual(s.bus.emit.call_args.args[0], "warning")


if __name__ == "__main__":
    unittest.main()
