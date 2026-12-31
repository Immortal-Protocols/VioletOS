"""The violet Python module against its fake screen (make test-unit; no phone needed)."""
import json
import os
import subprocess
import sys
import tempfile
import unittest

os.environ["VIOLET_FAKE"] = "1"
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import violet  # noqa: E402


def pixel(s, x, y):
    at = (y * violet.W + x) * 4
    b, g, r, _ = s.fb[at:at + 4]
    return (r << 16) | (g << 8) | b


class Violet(unittest.TestCase):
    def setUp(self):
        self.data = tempfile.TemporaryDirectory()
        os.environ["VIOLET_FAKE_DATA"] = self.data.name
        os.environ["VIOLET_FAKE_EVENTS"] = ""
        violet._swallow = False

    def tearDown(self):
        self.data.cleanup()

    def test_unhandled_script_hint_has_no_message_filename_or_locals(self):
        program = r"""
import sys, violet
assert sys.excepthook is sys.__excepthook__  # importing the SDK on a host is inert
def outer():
    secret = 'do not report this'
    exec(compile("raise ValueError('private')", "/private/file", "exec"), {})
try:
    outer()
except ValueError:
    print(violet._main_error_line(sys.exc_info()[2]))
"""
        out = subprocess.check_output([sys.executable, "-c", program], cwd=os.path.dirname(os.path.abspath(__file__)))
        self.assertEqual(out, b"6\n")

    def test_screen_import_does_not_load_json_but_storage_uses_real_json(self):
        source = os.path.dirname(os.path.abspath(__file__))
        code = r"""
import os, sys, tempfile
assert 'json' not in sys.modules
sys.path.insert(0, sys.argv[1])
import violet
screen = violet.Screen()
screen.fill(violet.WHITE)
assert 'json' not in sys.modules and 'violet_list' not in sys.modules  # (compiled at each start on a phone)
with tempfile.TemporaryDirectory() as directory:
    os.environ['VIOLET_FAKE_DATA'] = directory
    payload = {'score': 7, 'title': 'Opal Tap', 'items': [True, None, 'café']}
    violet.save('startup', payload)
    assert 'json' in sys.modules
    assert violet.load('startup') == payload
    value = violet._json()
    assert value.__name__ == 'json' and value.dumps({'a': 1}) == '{"a": 1}'
"""
        result = subprocess.run([sys.executable, '-S', '-c', code, source],
                                capture_output=True, text=True, timeout=15,
                                env={**os.environ, 'VIOLET_FAKE': '1'})
        self.assertEqual(result.returncode, 0, result.stderr)

    def test_shapes(self):
        s = violet.Screen()
        s.fill(violet.BACKGROUND)
        s.rect(100, 100, 200, 100, violet.ACCENT, radius=30)
        self.assertEqual(pixel(s, 200, 150), violet.ACCENT & 0xFFFFFF)
        self.assertEqual(pixel(s, 101, 101), violet.BACKGROUND & 0xFFFFFF)  # a rounded corner
        s.circle(500, 500, 40, violet.GREEN)
        self.assertEqual(pixel(s, 500, 500), violet.GREEN & 0xFFFFFF)
        self.assertEqual(pixel(s, 545, 500), violet.BACKGROUND & 0xFFFFFF)
        s.rect(-50, 1590, 100, 50, violet.RED)  # clipped, no error
        self.assertEqual(pixel(s, 0, 1599), violet.RED & 0xFFFFFF)

    def test_text_draws_and_measures(self):
        s = violet.Screen()
        s.fill(violet.BACKGROUND)
        w = s.text(40, 300, "Hello", size=48, bold=True)
        self.assertGreater(w, 60)
        self.assertEqual(w, violet.text_width("Hello", 48, True))
        if violet._load_faces():
            inked = sum(pixel(s, x, y) != violet.BACKGROUND & 0xFFFFFF for x in range(40, 40 + w) for y in range(300, 360))
            self.assertGreater(inked, 100)

    def test_color_emoji_share_the_text_advance_and_preserve_sequences(self):
        old = violet._faces
        try:
            face = violet._Face(48, False, 44, -4)
            face.glyphs["?"] = (24, 0, 0, 0, 0, 0)
            violet._faces = [face]
            s = violet.Screen()
            s.fill(violet.WHITE)
            sequence = "😀👨‍👩‍👧‍👦🇺🇸❤️"
            self.assertEqual(violet.text_width(sequence, 48), 192)
            self.assertEqual(s.text(12, 80, sequence, 48), 192)
            colors = {pixel(s, x, y) for x in range(12, 204) for y in range(80, 128)}
            self.assertGreater(len(colors), 8)
            self.assertEqual(list(violet._emoji_units("©©️⚙︎"))[0], "©")
        finally:
            violet._faces = old

    def test_emoji_preserves_text_color_and_glyph_cache(self):
        old_faces, old_atlas = violet._faces, violet._atlas
        try:
            size, ascent, glyph_h = 48, 44, 2
            face = violet._Face(size, False, ascent, -4)
            face.glyphs["A"] = (20, 0, 0, 2, glyph_h, 0)
            violet._faces = [face]
            violet._atlas = bytes([255] * 4)
            s = violet.Screen()
            x, y = 10, 80
            gy = y + ascent - glyph_h
            s.fill(violet.WHITE)
            s.text(x, y, "😀A", size=size, color=violet.ACCENT, bg=violet.WHITE)
            self.assertEqual(pixel(s, x + size, gy), violet.ACCENT & 0xFFFFFF)
            s.fill(violet.WHITE)
            s.text(x, y, "A", size=size, color=violet.ACCENT, bg=violet.WHITE)
            self.assertEqual(pixel(s, x, gy), violet.ACCENT & 0xFFFFFF)
        finally:
            violet._faces, violet._atlas = old_faces, old_atlas

    def test_pixels_clips_horizontally(self):
        s = violet.Screen()
        s.fill(violet.BACKGROUND)
        fb_len = violet.W * violet.H * 4
        red = violet._px(violet.RED) * 8
        green = violet._px(violet.GREEN) * 8
        s.pixels(-2, 0, 4, 2, red)
        self.assertEqual(len(s.fb), fb_len)
        self.assertEqual(pixel(s, 0, 0), violet.RED & 0xFFFFFF)
        self.assertEqual(pixel(s, 1, 0), violet.RED & 0xFFFFFF)
        self.assertEqual(pixel(s, 2, 0), violet.BACKGROUND & 0xFFFFFF)
        s.pixels(violet.W - 2, 10, 4, 2, green)
        self.assertEqual(pixel(s, violet.W - 1, 10), violet.GREEN & 0xFFFFFF)
        self.assertEqual(pixel(s, 0, 11), violet.BACKGROUND & 0xFFFFFF)
        s.pixels(violet.W - 2, violet.H - 1, 4, 2, green)
        s.pixels(-10, 0, 4, 2, red)
        s.pixels(violet.W + 10, 0, 4, 2, red)
        self.assertEqual(len(s.fb), fb_len)
        self.assertEqual(pixel(s, violet.W - 1, violet.H - 1), violet.GREEN & 0xFFFFFF)

    def test_ui_run_reads_updated_journal_data(self):
        os.environ["VIOLET_FAKE_EVENTS"] = "360,300"
        journal = violet.Journal("counter", {"n": 0})
        seen = []

        def view(data):
            seen.append(data["n"])
            return violet.Button("Inc", on_tap=lambda: journal.save({"n": journal.data["n"] + 1}))

        violet.ui.run("Test", journal, view)
        self.assertEqual(seen[-1], 1)

    def test_events_and_home_taps(self):
        os.environ["VIOLET_FAKE_EVENTS"] = "100,113;300,700"
        s = violet.Screen()
        s.header("Test")
        kinds = [(e.kind, e.x, e.y) for e in violet.events()]
        # The Home button's press and lift are not the app's; the other tap is.
        self.assertEqual(kinds, [("focus", 0, 0), ("down", 300, 700), ("up", 300, 700)])

    def test_lifecycle_values(self):
        # EVENT_LIFECYCLE (7): LOW_MEMORY (4) is not a focus event, nor is an unknown value.
        raw = lambda value: violet._EVENT.pack(0, 7, 0, 0, 0, value)
        kinds = [violet._decode(raw(v)).kind for v in (1, 2, 3, 4, 9)]
        self.assertEqual(kinds, ["focus", "blur", "quit", "lowmemory", "other"])
        self.assertFalse(violet._decode(raw(4)).focus)

    def test_timeout_ticks(self):
        ticks = [e for e in violet.events(timeout=0.01) if e is None]
        self.assertGreaterEqual(len(ticks), 3)

    def test_save_and_load(self):
        self.assertEqual(violet.load("score", 0), 0)
        violet.save("score", {"home": 3})
        self.assertEqual(violet.load("score"), {"home": 3})

    def test_data_names_on_the_phone(self):
        # As on the phone: /data/APP or /data/APP.KEY, never over 16 characters,
        # never a name another app owns, and two keys never share a file.
        fake, argv = violet.FAKE, sys.argv
        try:
            violet.FAKE = False
            sys.argv = ["/apps/scorekeeper"]
            self.assertEqual(violet._file("scorekeeper"), "scorekeeper")
            self.assertEqual(violet._file("best"), "scorekeeper.best")
            self.assertEqual(violet._file("scorekeeper.best"), "scorekeeper.best")
            a, b = violet._file("highscore"), violet._file("highscore2")
            self.assertNotEqual(a, b)
            for n in (a, b):
                self.assertTrue(n.startswith("scorekeeper.") and len(n) <= 16, n)
            sys.argv = ["/bin/python3", "/apps/weatherforec/main.py"][1:]
            for key in ("city", "forecast-cache", "x" * 40):
                n = violet._file(key)
                self.assertTrue(n.startswith("weatherforec.") and len(n) <= 16, n)
            sys.argv = ["/apps/neighbourhoodw"]
            with self.assertRaises(ValueError):
                violet._file("longer-key")
        finally:
            violet.FAKE, sys.argv = fake, argv


class Llm(unittest.TestCase):
    """violet.llm against a stand-in Agent on a socket pair."""

    def agent(self, replies):
        import socket
        import threading
        app, agent = socket.socketpair()
        self.seen = {}

        def serve():
            def frame():
                n = int.from_bytes(agent.recv(4, socket.MSG_WAITALL), "little")
                return agent.recv(n, socket.MSG_WAITALL)
            self.seen["header"] = json.loads(frame())
            self.seen["images"] = [frame() for _ in self.seen["header"]["images"]]
            for r in replies:
                b = json.dumps(r).encode()
                agent.sendall(len(b).to_bytes(4, "little") + b)
            agent.close()
        threading.Thread(target=serve, daemon=True).start()
        fd = os.dup(app.fileno())
        app.close()
        violet._agent_open = lambda: fd

    def tearDown(self):
        violet._agent_open = self.real

    def setUp(self):
        self.real = violet._agent_open

    def test_text_and_status(self):
        heard = []
        self.agent([{"t": "status", "message": "Asking Codex"}, {"t": "done", "text": "Hello"}])
        self.assertEqual(violet.llm("hi", system="be brief", on_status=heard.append), "Hello")
        self.assertEqual(heard, ["Asking Codex"])
        self.assertEqual(self.seen["header"], {"prompt": "hi", "system": "be brief", "images": []})

    def test_schema_answers_json_and_images_follow(self):
        schema = {"type": "object", "properties": {"kcal": {"type": "number"}}}
        self.agent([{"t": "done", "text": "{\"kcal\": 210}", "json": {"kcal": 210}}])
        jpeg = b"\xff\xd8\xff\xe0rest"
        got = violet.llm("eggs", images=[jpeg, (2, 1, bytes(6))], schema=schema)
        self.assertEqual(got, {"kcal": 210})
        self.assertEqual(self.seen["header"]["images"], [{"type": "jpeg", "width": 0, "height": 0, "bytes": 8},
                                                         {"type": "rgb", "width": 2, "height": 1, "bytes": 6}])
        self.assertEqual(self.seen["images"], [jpeg, bytes(6)])

    def test_errors(self):
        self.agent([{"t": "error", "code": "offline", "message": "not connected"}])
        with self.assertRaises(violet.AgentError) as e:
            violet.llm("hi")
        self.assertEqual(e.exception.code, "offline")
        with self.assertRaises(ValueError):
            violet.llm("hi", images=[b"GIF89a"])
        violet._agent_open = self.real
        with self.assertRaises(violet.AgentError) as e:
            violet.llm("hi")
        self.assertEqual(e.exception.code, "unavailable", "the fake screen has no Agent")


class Speak(unittest.TestCase):
    """violet.speak against a stand-in Agent on a socket pair."""

    def agent(self, replies):
        import socket
        import threading
        app, agent = socket.socketpair()
        self.seen = {}

        def serve():
            n = int.from_bytes(agent.recv(4, socket.MSG_WAITALL), "little")
            self.seen["header"] = json.loads(agent.recv(n, socket.MSG_WAITALL))
            for r in replies:
                b = json.dumps(r).encode()
                agent.sendall(len(b).to_bytes(4, "little") + b)
            agent.close()
        threading.Thread(target=serve, daemon=True).start()
        fd = os.dup(app.fileno())
        app.close()
        violet._agent_open = lambda: fd

    def setUp(self):
        self.real = violet._agent_open

    def tearDown(self):
        violet._agent_open = self.real

    def test_clips_arrive_in_order_of_their_lines(self):
        heard, seen = [], []
        self.agent([{"t": "status", "message": "Speaking"},
                    {"t": "clip", "i": 1, "rate": 24000, "format": "mulaw", "data": "/38A"},
                    {"t": "clip", "i": 0, "rate": 24000, "format": "mulaw", "data": ""},
                    {"t": "done", "count": 2}])
        clips = violet.speak(["Ten seconds.", "Go!"], on_clip=lambda i, c: seen.append(i), on_status=heard.append)
        self.assertEqual(clips, [b"", b"\xff\x7f\x00"])
        self.assertEqual((seen, heard), ([1, 0], ["Speaking"]))
        self.assertEqual(self.seen["header"], {"speak": ["Ten seconds.", "Go!"]})

    def test_bad_lines_and_errors(self):
        for lines, code in (([], "invalid"), (["  "], "invalid"), (["x" * 241], "too_large"), (["x"] * 49, "too_large")):
            with self.assertRaises(violet.AgentError) as e:
                violet.speak(lines)
            self.assertEqual(e.exception.code, code)
        self.agent([{"t": "error", "code": "unavailable", "message": "no voice"}])
        with self.assertRaises(violet.AgentError) as e:
            violet.speak(["Go"])
        self.assertEqual(e.exception.code, "unavailable")
        self.agent([{"t": "clip", "i": 0, "format": "mulaw", "data": "abc"}])
        with self.assertRaises(violet.AgentError) as e:
            violet.speak(["Go"])
        self.assertEqual(e.exception.code, "failed")

    def test_speech_pcm_is_48_khz_stereo(self):
        import struct
        pcm = violet.speech_pcm(b"\xff\x00\x80")
        self.assertEqual(len(pcm), 3 * 8)
        self.assertEqual(struct.unpack("<4h", pcm[:8]), (0, 0, 0, 0))
        self.assertEqual(struct.unpack("<4h", pcm[8:16]), (-32124,) * 4)
        self.assertEqual(struct.unpack("<h", pcm[16:18])[0], 32124)



class Lists(unittest.TestCase):
    """violet.List: the same rules as the Rust SDK's faceplate::list."""

    def setUp(self):
        self.s = violet.Screen()
        self.s.fill(violet.BACKGROUND)
        self.t = 10.0
        self.drawn = []

    def row(self, s, key, x, y, w, h, pressed):
        self.drawn.append((key, y, h, pressed))

    def draw(self, lst):
        self.drawn = []
        lst.draw(self.s, self.row)
        return self.drawn

    def list(self, n=1000, height=88, about=None, **more):
        lst = violet.List(40, 200, 640, 1200, gap=12, **more)
        lst.rows(range(n), height, about)
        return lst

    def touch(self, lst, kind, y, x=100, after=0.008):
        self.t += after
        return lst.touch(violet.Event(kind, x, y, t_us=int(self.t * 1e6)), self.t)

    def drag(self, lst, y, dy, n=10, rest=0.1):
        self.touch(lst, "down", y)
        for k in range(1, n + 1):
            self.touch(lst, "move", y + dy * k)
        self.touch(lst, "up", y + dy * n, after=rest)

    def settle(self, lst):
        for _ in range(600):
            self.t += 0.016
            lst.step(self.t)
            self.draw(lst)
            if not lst._scroll.moving():
                return
        self.fail("it never comes to rest")

    def test_it_moves_as_the_rust_list_does(self):
        moves = os.path.join(os.path.dirname(os.path.abspath(__file__)), "../violet/src/faceplate/list/moves.txt")
        lst, ms, steps = violet.List(0, 0, 680, 1200, gap=12), 0, 0

        def touch(kind, y):
            lst.touch(violet.Event(kind, 100, y, t_us=1000000 + ms * 1000), ms / 1000)

        with open(moves) as lines:
            for line in lines:
                what, *n = line.split()
                if what == "rows":
                    lst.rows(range(int(n[0])), int(n[1]))
                elif what == "finger":
                    y, dy, count, rest = map(int, n)
                    touch("down", y)
                    for k in range(1, count + 1):
                        ms += 8
                        touch("move", y + dy * k)
                    ms += rest
                    touch("up", 0)
                elif what == "steps":
                    for _ in range(int(n[0])):
                        ms += 16
                        lst.step(ms / 1000)
                    self.assertAlmostEqual(lst.offset, float(n[1]), delta=0.25, msg=line)
                    self.assertEqual(lst._scroll.moving(), n[2] == "1", line)
                    steps += 1
        self.assertGreater(steps, 20)

    def test_only_the_visible_rows_are_asked_for_and_drawn(self):
        asked = []

        def high(key):
            asked.append(key)
            return 60 + key % 5 * 20

        lst = self.list(100000, high, about=100)
        rows = self.draw(lst)
        self.assertEqual([r[0] for r in rows], list(range(len(rows))))
        self.assertLess(len(asked), 25)
        self.assertEqual(asked, sorted(set(asked)))
        y = 200
        for key, at, h, _ in rows:
            self.assertEqual((at, h), (y, 60 + key % 5 * 20))
            y += h + 12
        self.assertGreaterEqual(y, 1400)
        for key, where in ((50000, "top"), (99999, "foot"), (0, "near"), (70000, "near")):
            self.assertTrue(lst.jump(key, where))
            rows = self.draw(lst)
            self.assertIn(key, [r[0] for r in rows])
            key, at, h, _ = next(r for r in rows if r[0] == key)
            self.assertEqual(at, 200 if where == "top" or key == 0 else 1400 - h)
        self.assertLess(len(asked), 100)
        self.assertFalse(lst.jump(-1))

    def test_a_row_over_the_window_that_is_higher_than_guessed_moves_nothing(self):
        lst = self.list(1000, lambda key: 150, about=88)
        lst.jump(500, "top")
        self.draw(lst)
        for _ in range(12):
            before = {k: y for k, y, _, _ in self.draw(lst)}
            self.drag(lst, 400, 13)  # (8 past the slop of 20: a slow drag, no throw)
            after = {k: y for k, y, _, _ in self.draw(lst)}
            self.assertEqual({after[k] - before[k] for k in before if k in after}, {110})

    def test_when_rows_change_what_is_seen_stays(self):
        lst = self.list(1000)
        lst.jump(500, "top")
        self.drag(lst, 600, -5)
        before = {k: y for k, y, _, _ in self.draw(lst)}
        lst.rows([f"new {i}" for i in range(7)] + [k for k in range(1000) if k % 3], 88)
        after = {k: y for k, y, _, _ in self.draw(lst)}
        first = min(k for k in before if k in after)
        self.assertEqual(after[first], before[first])
        lst.rows(range(3), 88)  # shorter than the window
        self.assertEqual([r[:2] for r in self.draw(lst)], [(0, 200), (1, 300), (2, 400)])
        lst.rows(range(-5, 3), 88)  # at the start it stays at the start
        self.assertEqual(self.draw(lst)[0][:2], (-5, 200))
        lst.rows([], 88)
        self.assertEqual(self.draw(lst), [])
        self.assertIsNone(lst.hit(100, 300))
        self.assertIsNone(self.touch(lst, "down", 300))
        self.assertIsNone(self.touch(lst, "up", 300))

    def test_taps_presses_and_drags(self):
        lst = self.list(long_press=True)
        self.draw(lst)
        self.assertIsNone(lst.wait(self.t))
        # a quick tap flashes, then comes
        self.touch(lst, "down", 320)
        self.assertIsNone(self.touch(lst, "up", 320, after=0.03))
        self.assertEqual([r[0] for r in self.draw(lst) if r[3]], [1])
        self.assertAlmostEqual(lst.wait(self.t), 0.081, places=3)
        self.assertIsNone(lst.step(self.t + 0.05))
        self.assertEqual(lst.step(self.t + 0.081), ("tap", 1))
        self.assertEqual([r[0] for r in self.draw(lst) if r[3]], [])
        # one already seen pressed comes at once
        self.touch(lst, "down", 320, after=1)
        lst.step(self.t + 0.151)
        self.assertEqual(lst.pressed, 1)
        self.assertEqual(self.touch(lst, "up", 320, after=0.2), ("tap", 1))
        # held on: a long press, and no tap after it
        self.touch(lst, "down", 420)
        self.assertEqual(lst.step(self.t + 0.51), ("press", 2))
        self.assertIsNone(self.touch(lst, "up", 420, after=0.6))
        # a drag, a gap, another part of the screen, a blur: none
        self.drag(lst, 700, -9)
        self.assertGreater(lst.offset, 60)
        self.settle(lst)
        lst.jump(0, "top")
        self.draw(lst)
        for y in (294, 1500):
            self.touch(lst, "down", y)
            self.touch(lst, "up", y)
            self.assertIsNone(lst.step(self.t + 1))
        self.touch(lst, "down", 320)
        self.touch(lst, "blur", 0)
        self.assertIsNone(self.touch(lst, "up", 320))
        self.assertIsNone(lst.step(self.t + 1))
        # a second tap before the first one's flash is over loses neither
        self.touch(lst, "down", 320)
        self.touch(lst, "up", 320)
        self.assertEqual(self.touch(lst, "down", 420), ("tap", 1))
        self.touch(lst, "up", 420)
        self.assertEqual(lst.step(self.t + 0.1), ("tap", 2))
        # the finger that stops a throw taps nothing
        self.drag(lst, 1200, -60, rest=0.008)
        self.t += 0.05
        lst.step(self.t)
        self.touch(lst, "down", 700)
        self.touch(lst, "up", 700, after=0.05)
        self.assertIsNone(lst.step(self.t + 0.1))

    def test_nothing_is_drawn_outside_the_window(self):
        lst = self.list(100)
        lst.jump(20, "top")
        self.drag(lst, 700, -7)

        def row(s, key, x, y, w, h, pressed):
            s.rect(x, y, w, h, violet.RED)
            s.rect(x, y, w, h, violet.RED, radius=24)
            s.circle(x + 40, y + 44, 44, violet.GREEN)
            s.text(x + 100, y, "Row", size=88, bg=violet.RED)
            s.pixels(x + 400, y, 1, h, b"\xff\xff\xff\xff" * h)

        lst.draw(self.s, row)
        ground = violet.BACKGROUND & 0xFFFFFF
        columns = (60, 80, 150, 440, 600)
        self.assertTrue(all(pixel(self.s, x, y) == ground for x in columns for y in (*range(100, 200), *range(1400, 1500))))
        self.assertIn(violet.RED & 0xFFFFFF, [pixel(self.s, 600, y) for y in (200, 215)])
        self.assertIn(violet.RED & 0xFFFFFF, [pixel(self.s, 600, y) for y in (1399, 1384)])
        self.s.rect(0, 0, 10, 10, violet.RED)  # and the whole screen again after it
        self.assertEqual(pixel(self.s, 5, 5), violet.RED & 0xFFFFFF)

    def test_what_the_module_lacks_is_still_an_error(self):
        self.assertIs(violet.List, violet.List)
        with self.assertRaises(AttributeError):
            violet.Lost

    def test_the_loop_in_its_description(self):
        os.environ["VIOLET_FAKE_EVENTS"] = "100,320;100,520"
        lst, did, pictures = self.list(), [], 0
        try:
            for e in violet.events(timeout=lst.wait):
                got = lst.step() if e is None else lst.touch(e)
                if got:
                    did.append(got)
                if e is None and lst.changed:
                    self.draw(lst)
                    pictures += 1
        finally:
            os.environ["VIOLET_FAKE_EVENTS"] = ""
        self.assertEqual(did, [("tap", 1), ("tap", 3)])
        self.assertLess(pictures, 8)


class ApiLevel(unittest.TestCase):
    def answer(self, said):
        real, violet.sys_command = violet.sys_command, lambda line: said if line == "api" else ""
        try:
            return violet.api_level()
        finally:
            violet.sys_command = real

    def test_the_level_the_system_says(self):
        self.assertEqual(self.answer("level=3"), 3)

    def test_a_system_from_before_api_levels_is_level_zero(self):
        for said in ("", "error unknown command", "level=", "level=x"):
            self.assertEqual(self.answer(said), 0, said)


if __name__ == "__main__":
    unittest.main()
