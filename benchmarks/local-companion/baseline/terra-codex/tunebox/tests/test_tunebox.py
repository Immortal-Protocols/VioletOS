#!/usr/bin/env python3
import importlib.util
from pathlib import Path
import struct
import sys
import unittest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT / 'pylib'))
spec = importlib.util.spec_from_file_location('tunebox', ROOT / 'python/tunebox/main.py')
app = importlib.util.module_from_spec(spec)
spec.loader.exec_module(app)


class TuneboxTests(unittest.TestCase):
    def test_transport_pause_and_selection(self):
        audio = []
        player = app.Player(audio.append)
        player.tick()
        self.assertEqual(audio, [])
        player.toggle()
        player.tick()
        self.assertEqual(player.position, app.CHUNK)
        self.assertEqual(audio[0], app.synth(0, 0, app.CHUNK))
        player.next()
        self.assertEqual((player.track, player.position, player.playing), (1, 0, True))
        player.tick()
        self.assertEqual(audio[1], app.synth(1, 0, app.CHUNK))
        player.toggle()
        position = player.position
        player.tick()
        self.assertEqual(len(audio), 2)
        self.assertEqual(player.position, position)
        player.next()
        self.assertEqual((player.track, player.position, player.playing), (0, 0, False))

    def test_pcm_is_stereo_distinct_and_non_silent(self):
        self.assertNotEqual(app.TRACKS[0][0], app.TRACKS[1][0])
        clips = [app.synth(i, 0, app.CHUNK) for i in range(2)]
        self.assertNotEqual(*clips)
        for clip in clips:
            self.assertEqual(len(clip), app.CHUNK * 4)
            samples = struct.unpack('<%dh' % (len(clip) // 2), clip)
            self.assertTrue(any(samples))
            self.assertEqual(samples[::2], samples[1::2])

    def test_draw_shows_title_and_transport(self):
        class Screen:
            def __init__(self): self.labels = []
            def __getattr__(self, name):
                def record(*args, **kwargs):
                    if name in ('text_center', 'button'): self.labels.append(args[3] if name == 'text_center' else args[4])
                return record
        screen = Screen()
        player = app.Player()
        app.draw(screen, player)
        self.assertIn(app.TRACKS[0][0], screen.labels)
        self.assertIn('Play', screen.labels)
        player.next()
        player.toggle()
        app.draw(screen, player)
        self.assertIn(app.TRACKS[1][0], screen.labels)
        self.assertIn('Pause', screen.labels)


if __name__ == '__main__':
    unittest.main()
