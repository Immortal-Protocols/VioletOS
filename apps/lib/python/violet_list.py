"""violet_list: the long list of VioletOS Python apps. Use it as violet.List."""
import time
from bisect import bisect_left, bisect_right
from itertools import accumulate
from math import exp, log


class _Scroll:
    """How a list moves: the Rust SDK's Scroller (faceplate/scroll.rs) in screen pixels, two to its point."""

    TAU, K1, K2 = 0.49949983, 10.0503359, 12.0523386  # its decay, and the two rates of its bounce

    def __init__(self):
        self.at, self.view, self.max = 0.0, 1.0, 0.0
        self.hold = None  # a finger leads: its y, and the offset (without the rubber band) when it was there
        self.run = None   # (x, v, since): thrown from x at v
        self.back = None  # (end, side, s, u, since): it bounces, s past that end, u its speed term
        self.now = 0.0
        self.trail = []

    def band(self, x):
        return x * self.view * 0.55 / (self.view + 0.55 * x)

    def unband(self, s):
        s = min(s, self.view * 0.999)
        return s * self.view / (0.55 * (self.view - s))

    def raw(self):
        if self.at > self.max:
            return self.max + self.unband(self.at - self.max)
        return self.at if self.at >= 0 else -self.unband(-self.at)

    def moving(self):
        return self.run is not None or self.back is not None

    def stop(self):
        self.hold = self.run = self.back = None

    def sample(self, y, t_us):
        if not self.trail or t_us >= self.trail[-1][0]:
            self.trail = self.trail[-19:] + [(t_us, y)]

    def lead(self, y):
        x = self.hold[1] + self.hold[0] - y
        if x > self.max:
            x = self.max + self.band(x - self.max)
        self.at = x if x >= 0 else -self.band(-x)

    def speed(self, t_us):
        """The finger's as it lifts: 60 readings a second, the oldest of the last three pairs weighing most."""
        trail = self.trail
        if len(trail) < 2 or t_us - trail[-1][0] > 40000:
            return 0.0

        def y_at(t):
            if t < trail[0][0]:
                return None
            i = max(n for n, p in enumerate(trail) if p[0] <= t)
            (ta, ya), (tb, yb) = trail[i], trail[min(i + 1, len(trail) - 1)]
            return ya + (yb - ya) * (t - ta) / (tb - ta) if tb > ta else ya

        ys = [y_at(trail[-1][0] - k * 16667.0) for k in range(4)]
        pairs = [(w, (a - b) / 0.016667) for w, a, b in zip((0.05, 0.35, 0.6), ys, ys[1:]) if b is not None]
        if pairs:
            v = sum(w * v for w, v in pairs) / sum(w for w, _ in pairs)
        else:
            span = trail[-1][0] - trail[0][0]
            v = (trail[-1][1] - trail[0][1]) * 1e6 / span if span > 0 else 0.0
        return max(-16000.0, min(16000.0, -v)) if abs(v) >= 200 else 0.0

    def let_go(self, v, now):
        self.hold = None
        side = 1 if self.at > self.max else -1
        s = (self.at - self.max if side > 0 else -self.at)
        if s > 0:
            slope = 0.55 * (self.view / (self.view + 0.55 * self.unband(s))) ** 2
            self.back = (self.max if side > 0 else 0.0), side, s, v * side * slope, now
        elif v:
            self.run = self.at, v, now

    def coast(self, t):
        """Where a throw is after t seconds, and how fast: it slows by 0.998 a millisecond, and evenly at the last."""
        x, v, _ = self.run
        slow = self.TAU * max(0.0, log(abs(v) / 90.0))
        e = exp(-min(t, slow) / self.TAU)
        u = min(1.0, max(0.0, (t - slow) / 0.28))
        return x + v * self.TAU * (1 - e) + v * e * 0.28 * (u - u * u / 2), v * e * (1 - u)

    def bounce(self, t):
        _, _, s0, u0, _ = self.back
        k1, k2 = self.K1, self.K2
        d = k2 - k1

        def at(t):
            a, b = exp(-k1 * t), exp(-k2 * t)
            return s0 * a + u0 * (a - b) / d, -k1 * s0 * a + u0 * (k2 * b - k1 * a) / d

        s, v = at(t)
        if v >= 0 or u0 < -s0 * d:
            return s, v
        q = k1 / k2 * (1 + s0 * d / u0) if u0 > 0 else 1.0
        lo, hi = -log(q) / d if q < 1 else 0.0, t
        near = min(6.0, 0.6 * at(lo)[0])
        if s > near:
            return s, v
        hi = _halve(lambda t: at(t)[0] > near, lo, hi)
        v = at(hi)[1]
        if v >= 0:
            return s, v
        left = max(0.0, 1 + (t - hi) * v / (2 * near))
        return near * left * left, v * left

    def step(self, now):
        self.now = now
        if self.run:
            x, v = self.coast(now - self.run[2])
            side = 1 if self.run[1] > 0 else -1
            end = self.max if side > 0 else 0.0
            if (x - end) * side <= 0:
                self.at = min(max(x, 0.0), self.max)
                if not v:
                    self.run = None
                return
            # it is past an end: the bounce began as it crossed it
            t = _halve(lambda t: (self.coast(t)[0] - end) * side < 0, 0.0, now - self.run[2])
            self.back, self.run = (end, side, 0.0, abs(self.coast(t)[1]), self.run[2] + t), None
        if self.back:
            end, side, _, _, since = self.back
            s, v = self.bounce(max(0.0, now - since))
            if s < 0:
                # let go so fast toward the list that it runs on into it
                t = _halve(lambda t: self.bounce(t)[0] > 0, 0.0, now - since)
                self.run, self.back = (end, side * self.bounce(t)[1], since + t), None
                return self.step(now)
            self.at = end + side * s
            if s < 0.5 and abs(v) < 20:
                self.at, self.back = end, None

    def size(self, view, most):
        """The window and the list are so high now."""
        self.view, self.max = float(max(1, view)), float(max(0, most))
        if self.back and self.back[1] > 0 and self.back[0] != self.max:
            # the end is elsewhere: it bounces there, or runs on, from where it is and as fast as it goes
            end, _, _, _, since = self.back
            now = max(self.now, since)
            s, v = self.bounce(now - since)
            past, self.back = end + s - self.max, None
            if past > 0:
                self.back = self.max, 1, past, v + self.K1 * past, now
            elif v > 0:
                self.run = end + s, v, now
        if self.run and (self.run[0] > self.max if self.run[1] > 0 else self.run[0] < 0):
            self.run = None  # thrown from past where the list ends now
        if not (self.hold or self.moving()):
            self.at = min(max(self.at, 0.0), self.max)

    def shift(self, by):
        """Everything is so much further down the list."""
        self.at += by
        if self.hold:
            self.hold = self.hold[0], self.hold[1] + by
        if self.run:
            self.run = self.run[0] + by, self.run[1], self.run[2]
        if self.back and self.back[1] > 0:
            self.back = (self.back[0] + by,) + self.back[1:]


def _halve(before, lo, hi):
    for _ in range(30):
        mid = (lo + hi) / 2
        if before(mid):
            lo = mid
        else:
            hi = mid
    return hi


class List:
    """A long list that lays out and draws only the rows in its window, and scrolls as the phone's own lists do.

        names = violet.List(40, 260, 640, 1200, gap=12)
        names.rows(range(10000), 96)                # keys (each once, hashable), and how high a row is

        def row(s, key, x, y, w, h, pressed):
            s.rect(x, y, w, h, ACCENT if pressed else PANEL, radius=24)
            s.text(x + 24, y + 24, f"Row {key}", bg=ACCENT if pressed else PANEL)

        for e in violet.events(timeout=names.wait):
            did = names.step() if e is None else names.touch(e)
            if did:
                kind, key = did                     # "tap", or "press" with long_press=True
            if e is None and names.changed:         # draw only then: every waiting touch is in by now
                names.draw(s, row)
                s.show(names.y, names.h)

    The height is a number of pixels, or a function of the key. With `about` (a guess) that function is
    asked only of rows that come into view, and what is seen does not move when a row above it is higher
    or lower than that. When rows() is called again, the first visible row that is still there stays
    where it is; a list at its top stays at the top.
    """

    def __init__(self, x, y, w, h, gap=0, lead=0, foot=0, long_press=False):
        self.x, self.y, self.w, self.h = int(x), int(y), int(w), int(h)
        self.gap, self.lead, self.foot, self.long_press = int(gap), int(lead), int(foot), long_press
        self.changed = True   # the next picture is another
        self.pressed = None   # the key of the row that is drawn pressed
        self._scroll = _Scroll()
        self._keys, self._index, self._tops, self._known, self._height = [], {}, [0], None, None
        self._stays = self._jump = self._down = self._tap = None
        self._drawn = 0.0

    @property
    def offset(self):
        """How far the list is scrolled, in pixels."""
        return self._scroll.at

    def rows(self, keys, height, about=None):
        """The rows are these now."""
        seen = [(self._keys[i], self._tops[i]) for i in self.visible()] if self._scroll.at > 0 else []
        self._keys = keys = list(keys)
        self._index = {k: i for i, k in enumerate(keys)}
        self._height = height if callable(height) else None
        guess = about is not None and callable(height)
        self._known = bytearray(len(keys)) if guess else None
        if guess or not callable(height):
            step = max(0, int(about if guess else height)) + self.gap
            self._tops = list(range(0, step * len(keys) + 1, step)) if step else [0] * (len(keys) + 1)
        else:
            self._tops = list(accumulate((max(0, int(height(k))) + self.gap for k in keys), initial=0))
        self._stays = self._jump = None
        for key, was in seen:
            if key in self._index:
                self._stays = self._index[key]
                self._scroll.shift(self._tops[self._stays] - was)
                break
        if self._down and self._down[2] not in self._index:
            self._down[2] = None
        if self._tap and self._tap[0] not in self._index:
            self._tap = None
        if self.pressed not in self._index:
            self.pressed = None
        self._fit()

    def jump(self, key, to="near"):
        """Put a row at the "top" or the "foot" of the window, or "near": wherever is nearer, if it is not all
        seen already. False: there is no such row."""
        i = self._index.get(key)
        if i is None:
            return False
        if to == "near":
            top = self._tops[i] + self.lead
            if self._scroll.at <= top and top + self._high(i) <= self._scroll.at + self.h:
                return True
            to = "top" if top < self._scroll.at else "foot"
        self._jump = i, to
        self._put()
        return True

    def visible(self):
        """The places in the list of the rows in the window."""
        at, n = round(self._scroll.at) - self.lead, len(self._keys)
        first = bisect_right(self._tops, at + self.gap, 1, n + 1) - 1
        return range(first, max(first, bisect_left(self._tops, at + self.h, 0, n)))

    def hit(self, x, y):
        """The key of the row there, or None."""
        if not (self.x <= x < self.x + self.w and self.y <= y < self.y + self.h):
            return None
        at = y - self.y + round(self._scroll.at) - self.lead
        i = bisect_right(self._tops, at) - 1
        return self._keys[i] if 0 <= i < len(self._keys) and at < self._tops[i] + self._high(i) else None

    def draw(self, s, row):
        """Paint the window with the screen's fill colour and draw its rows: row(s, key, x, y, w, h, pressed)."""
        self._layout()
        outer = s._rows
        s._rows = max(outer[0], self.y), min(outer[1], self.y + self.h)
        try:
            s.rect(self.x, self.y, self.w, self.h, s.bg)
            top = self.y + self.lead - round(self._scroll.at)
            for i in self.visible():
                key = self._keys[i]
                row(s, key, self.x, top + self._tops[i], self.w, self._high(i), key is not None and key == self.pressed)
        finally:
            s._rows = outer
        self.changed, self._drawn = False, time.monotonic()

    def touch(self, e, now=None):
        """Give it every event. A tap or a long press comes back as ("tap", key) or ("press", key)."""
        now = time.monotonic() if now is None else now
        t_us = e.t_us or int(now * 1e6)
        scroll, did = self._scroll, None
        if e.kind == "down":
            did = self._due(now, True)
            self._down = None
            if self.x <= e.x < self.x + self.w and self.y <= e.y < self.y + self.h:
                caught = scroll.moving()
                scroll.stop()
                scroll.trail = [(t_us, e.y)]
                if caught:
                    scroll.hold = e.y, scroll.raw()
                self._down = [e.x, e.y, None if caught else self.hit(e.x, e.y), now]
        elif e.kind == "move" and self._down:
            x, y, on, _ = self._down
            scroll.sample(e.y, t_us)
            if not scroll.hold and abs(e.y - y) > 20:
                scroll.hold = y + (20 if e.y > y else -20), scroll.raw()
            if scroll.hold:
                scroll.lead(e.y)
                self.changed = True
            if on is not None and (scroll.hold or (e.x - x) ** 2 + (e.y - y) ** 2 > 400):
                self._let_go()
        elif e.kind == "up" and self._down:
            on, self._down = self._down[2], None
            if scroll.hold:
                scroll.let_go(scroll.speed(t_us), now)
                self.changed = True
            elif on is not None and self.pressed is None:
                # a quick tap: it is seen pressed for a moment, then acted on
                self.pressed, self._tap, self.changed = on, (on, now + 0.08), True
            elif on is not None:
                self._let_go()
                did = "tap", on
        elif e.kind == "blur":
            self.cancel(now)
        elif e.kind == "focus":
            self.changed = True
        return did

    def cancel(self, now=None):
        """The touch is something else's now: nothing is pressed."""
        if self._scroll.hold:
            self._scroll.let_go(0.0, time.monotonic() if now is None else now)
        self._let_go()
        self._down = None

    def step(self, now=None):
        """On to the next picture, when events() yields None. Returns what touch() does."""
        now = time.monotonic() if now is None else now
        if self._scroll.moving():
            self._scroll.step(now)
            self.changed = True
        did = self._due(now, False)
        if did is None and self._down and self._down[2] is not None:
            on, since = self._down[2:]
            if self.pressed is None and now - since >= 0.15:
                self.pressed, self.changed = on, True
            if self.long_press and now - since >= 0.5:
                self._let_go()
                did = "press", on
        return did

    def wait(self, now=None):
        """The timeout for events(): seconds to the next step, or None while nothing is to happen."""
        now = time.monotonic() if now is None else now
        if self.changed or self._scroll.moving():
            return max(0.0, self._drawn + 1 / 60 - now)
        at = None
        if self._tap:
            at = self._tap[1]
        elif self._down and self._down[2] is not None:
            at = self._down[3] + 0.15 if self.pressed is None else self._down[3] + 0.5 if self.long_press else None
        return None if at is None else max(0.0, at - now) + 0.001

    def _due(self, now, force):
        if self._tap and (force or now >= self._tap[1]):
            key = self._tap[0]
            self._let_go()
            return "tap", key

    def _let_go(self):
        self.changed = self.changed or self.pressed is not None
        self.pressed = self._tap = None
        if self._down:
            self._down[2] = None

    def _high(self, i):
        return self._tops[i + 1] - self._tops[i] - self.gap

    def _fit(self):
        rows = self._tops[-1] - self.gap if self._keys else 0
        self._scroll.size(self.h, self.lead + rows + self.foot - self.h)
        self.changed = True

    def _put(self):
        i, to = self._jump
        self._scroll.stop()
        self._scroll.at = float(self._tops[i] + self.lead + (self._high(i) - self.h if to == "foot" else 0))
        self._down = None
        self._let_go()
        self._fit()

    def _learn(self, i):
        """A row's height is asked for. By how much it is more than the guess."""
        self._known[i] = 1
        by = max(0, int(self._height(self._keys[i]))) - self._high(i)
        if by:
            self._tops[i + 1:] = map(by.__add__, self._tops[i + 1:])
        return by

    def _layout(self):
        stays, self._stays = self._stays, None
        if self._jump:
            stays = self._jump[0]
            if self._known and not self._known[stays]:
                self._learn(stays)
            self._put()
            self._jump = None
        if not self._known:
            return
        # one row keeps its place through all of it: the first whose height was known, or the first there is
        seen = self.visible()
        if stays is None:
            stays = next((i for i in seen if self._known[i]), seen.start)
        while True:
            i = next((i for i in self.visible() if not self._known[i]), None)
            if i is None:
                return
            by = self._learn(i)
            if by and i < stays:
                self._scroll.shift(by)
            self._fit()
