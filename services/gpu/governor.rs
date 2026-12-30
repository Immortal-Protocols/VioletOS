//! Which clock the foreground game needs: the policy alone, no hardware.
//! README.md "The clock governor" says why it is built this way.
//!
//! The service reports what it sees itself: how long the GPU worked for a
//! client, and when that client's frame was handed to the display. Nothing an
//! app says is used. The answer is a wish: the supervisor's ceiling (heat,
//! battery, supply votes) is applied to it afterwards, and wins.
//!
//! A wish is a prediction that is then checked. GPU time does not scale with
//! the clock alone (memory does not get faster), so a step that did not help,
//! or a step down that cost frames, is taken back and not tried again for a
//! while that doubles.

/// The steps, as the hardware half (gpu_clock.rs) runs them.
pub const KHZ: [u32; 3] = [320_000, 600_000, 1_114_800];
pub type Level = u8;
pub const BASE: Level = 0;
pub const TOP: Level = KHZ.len() as Level - 1;

const MS: u64 = 1000;
/// One 60 Hz refresh, until `set_period` says otherwise.
pub const PERIOD_US: u32 = 16_667;
/// Without a frame for this long the game is paused, gone or loading.
const IDLE: u64 = 250 * MS;
/// The same for a game that stops and starts so often that the purse is
/// nearly empty: its step is held over the short gaps instead.
const IDLE_POOR: u64 = 1000 * MS;
const POOR: u32 = 2;
/// A game back within this long gets the step it had.
const RESUME: u64 = 2000 * MS;
/// Frames in one look at whether a step down is possible. A slow scene is
/// looked at for `LOOK` instead, if that is `FEW` frames.
const WINDOW: u32 = 60;
const LOOK: u64 = 2000 * MS;
const FEW: u32 = 8;
/// Frames ignored after a step, then frames measured.
const SETTLE: u32 = 2;
const CHECK: u32 = 24;
/// Shortest stay before a step down.
const STAY: u64 = 1000 * MS;
const BACKOFF: u64 = 4000 * MS;
const BACKOFF_MAX: u64 = 64_000 * MS;
/// Between two tries of a refused step because the GPU sets the pace by now:
/// at first, and doubling to this. Short at first, because a game that loads
/// can look like that for a moment and use up a try.
const AGAIN: u64 = 2_000 * MS;
const AGAIN_MAX: u64 = 32_000 * MS;
/// A miss this soon after a step down is that step's fault.
const PROBATION: u64 = 4000 * MS;
/// Steps up are paid from a purse: one coin per `COIN`, at most `PURSE`.
const COIN: u64 = 2000 * MS;
const PURSE: u32 = 10;
/// Frames in the running averages (a power of two).
const SMOOTH: u32 = 8;

#[derive(Clone, Copy, PartialEq, Eq)]
struct Check {
    from: Level,
    to: Level,
    /// The average frame before the step, and its GPU time.
    interval: u32,
    busy: u32,
    asked: u64,
    frames: u32,
    sum: u32,
}
/// A step that did not work, and the GPU time and pace it was refused at.
#[derive(Clone, Copy)]
struct Refused {
    until: u64,
    wait: u64,
    failed: u64,
    busy: u32,
    interval: u32,
    /// The GPU set the pace when the step was refused.
    led: bool,
    /// When it was last tried all the same, because the GPU did so since.
    again: u64,
    /// How long the next such try has to wait after that one.
    gap: u64,
}
impl Refused {
    const NO: Self = Self { until: 0, wait: 0, failed: 0, busy: 0, interval: 0, led: false, again: 0, gap: 0 };
    fn fail(&mut self, now: u64, busy: u32, interval: u32) {
        // A long quiet spell since the last failure starts afresh, and so does
        // another load: a menu does not wait as long as the battle before it.
        // (One step of the clock changes the time of the same work by less.)
        let other = busy < self.busy / 2;
        if other { self.gap = 0; }
        self.wait = if self.wait == 0 || other || now - self.failed > 2 * BACKOFF_MAX { BACKOFF } else { (self.wait * 2).min(BACKOFF_MAX) };
        (self.until, self.failed, self.busy, self.interval) = (now + self.wait, now, busy, interval);
    }
}

pub struct Governor {
    client: u32,
    wish: Level,
    /// 0 until the supervisor has said it: then `PERIOD_US`.
    period: u32,
    /// GPU time since the last frame, and whether all of it was measured.
    busy: u32,
    doubtful: bool,
    /// Frames in a row of which not all was measured.
    blind: u32,
    last: u64,
    /// Running averages of a frame's length and GPU time. 0: none yet.
    interval_avg: u32,
    busy_avg: u32,
    /// How far behind the refresh the GPU has put this game.
    late: u32,
    /// Frames in a row whose GPU time alone is longer than a refresh.
    over: u32,
    // The current look at a step down.
    frames: u32,
    opened: u64,
    sum: u32,
    peak: u32,
    peak2: u32,
    missed: bool,
    /// Frames of this look that made their refresh.
    prompt: u32,
    level: Level,
    stepped: u64,
    /// The last step up for lateness.
    rose: u64,
    /// The last change was downwards, from a step with this GPU time.
    fell: Option<u32>,
    check: Option<Check>,
    up: Refused,
    down: Refused,
    kept: (Level, u64),
    /// Coins gone from the purse. (Everything starts as zero, so that the
    /// service's state stays in .bss and costs the catalog nothing.)
    owed: u32,
    paid: u64,
    pub ups: u32,
    pub downs: u32,
    pub reverts: u32,
}

/// The longest a job of `t` can take at `to`, a slower step: 75% of it is
/// taken to scale with the clock. The games measured had 56 to 70%.
fn slower(t: u32, from: Level, to: Level) -> u32 {
    let (f, g) = (u64::from(KHZ[from as usize]), u64::from(KHZ[to as usize]));
    (u64::from(t) * (25 * g + 75 * f) / (100 * g)) as u32
}
/// The longest it can take at `to`, a faster one: only 60% scales.
fn faster(t: u32, from: Level, to: Level) -> u32 {
    let (f, g) = (u64::from(KHZ[from as usize]), u64::from(KHZ[to as usize]));
    (u64::from(t) * (40 * g + 60 * f) / (100 * g)) as u32
}
/// The shortest it can take at `to`, a slower one: the same 60%.
fn at_best(t: u32, from: Level, to: Level) -> u32 {
    let (f, g) = (u64::from(KHZ[from as usize]), u64::from(KHZ[to as usize]));
    (u64::from(t) * (40 * g + 60 * f) / (100 * g)) as u32
}
/// Three quarters of a frame are GPU work: its length is the GPU's doing.
fn gpu_led(busy: u32, interval: u32) -> bool { u64::from(busy) * 4 >= u64::from(interval) * 3 }
/// Two thirds are: enough to try again what was refused before.
fn gpu_mostly(busy: u32, interval: u32) -> bool { u64::from(busy) * 3 >= u64::from(interval) * 2 }
/// `interval`, but at most half longer than what is usual (0: not known).
fn usual(interval: u32, avg: u32) -> u32 { if avg == 0 { interval } else { interval.min(avg + avg / 2) } }

impl Governor {
    pub const fn new() -> Self {
        Self {
            client: 0, wish: BASE, period: 0, busy: 0, doubtful: false, blind: 0, last: 0, interval_avg: 0, busy_avg: 0,
            late: 0, over: 0, frames: 0, opened: 0, sum: 0, peak: 0, peak2: 0, missed: false, prompt: 0, level: BASE, stepped: 0, rose: 0, fell: None,
            check: None, up: Refused::NO, down: Refused::NO, kept: (BASE, 0), owed: 0, paid: 0,
            ups: 0, downs: 0, reverts: 0,
        }
    }
    /// The panel's refresh. Anything but 30 to 144 Hz is ignored.
    pub fn set_period(&mut self, us: u32) {
        if (6_900..=33_400).contains(&us) { self.period = us; }
    }
    /// The GPU ran `us` for `client`'s frame. `sure`: the end was seen when it
    /// happened, not at a later look (a lost interrupt).
    pub fn worked(&mut self, client: u32, us: u32, sure: bool) {
        // Another client's job does not count until its frame is on screen.
        if client != 0 && client == self.client {
            self.busy = self.busy.saturating_add(us);
            self.doubtful |= !sure;
        }
    }
    /// `client`'s frame went to the display. `level` is the running step.
    /// Only the foreground app gets this far (runtime/open `ioctl_present`).
    pub fn frame(&mut self, client: u32, now: u64, level: Level) {
        if client == 0 { return; }
        if client != self.client {
            // Nothing learned of one game holds for another.
            let (owed, paid, ups, downs, reverts) = (self.owed, self.paid, self.ups, self.downs, self.reverts);
            *self = Self { client, period: self.period, owed, paid, ups, downs, reverts, ..Self::new() };
        }
        let (busy, doubtful) = (core::mem::take(&mut self.busy), core::mem::take(&mut self.doubtful));
        let last = core::mem::replace(&mut self.last, now);
        if level != self.level {
            self.fell = (level < self.level).then_some(self.busy_avg);
            self.level = level;
            self.stepped = now;
            self.look_again();
            (self.interval_avg, self.busy_avg) = (0, 0);
        }
        if last == 0 || now.saturating_sub(last) >= self.patience(now) {
            self.keep(last + IDLE);
            self.pause();
            let (kept, at) = self.kept;
            if kept > self.wish && at != 0 && now.saturating_sub(at) < RESUME {
                self.raise(kept, now);
                self.check = None;
            }
            return;
        }
        // A job whose end was seen late says nothing about its length.
        if doubtful {
            // Nor can a step be kept for work nobody can measure any more.
            self.blind += 1;
            if self.blind >= WINDOW && self.wish != BASE { self.pause(); }
            return;
        }
        self.blind = 0;
        self.measure((now - last) as u32, busy, now);
    }
    /// The client closed its GPU context.
    pub fn gone(&mut self, client: u32) {
        if client != 0 && client == self.client {
            self.pause();
            (self.client, self.last, self.kept) = (0, 0, (BASE, 0));
        }
    }
    /// The GPU made an error or was reset: from the base again.
    pub fn trouble(&mut self) {
        self.pause();
        self.kept = (BASE, 0);
    }
    /// The step to run now. Ask on every wake: the supervisor signals the
    /// service while the clock is up, so a pause is noticed without a request.
    pub fn wish(&mut self, now: u64) -> Level {
        if self.last != 0 && now.saturating_sub(self.last) >= self.patience(now) {
            self.keep(now);
            // Also at the base: what was learned must not hold the supply.
            if self.wish != BASE || self.busy_avg != 0 { self.pause(); }
        }
        self.wish
    }
    /// Remember the step over a pause, if frames since the last one needed it:
    /// a pause screen that redraws now and then must not hand it on for ever.
    fn keep(&mut self, at: u64) {
        if self.wish != BASE && self.busy_avg > self.refresh() / 4 { self.kept = (self.wish, at); }
    }
    fn patience(&self, now: u64) -> u64 {
        let earned = (now.saturating_sub(self.paid) / COIN).min(u64::from(PURSE)) as u32;
        if self.owed.saturating_sub(earned) + POOR >= PURSE { IDLE_POOR } else { IDLE }
    }
    /// Whether the supply votes for a higher step are worth holding: one is
    /// wanted, or half of each refresh is GPU work and one may be soon.
    pub fn interest(&self) -> bool {
        self.wish != BASE || self.busy_avg > self.refresh() / 2
    }
    /// A frame came within the idle limit.
    pub fn playing(&self, now: u64) -> bool {
        self.last != 0 && now.saturating_sub(self.last) < IDLE
    }

    fn refresh(&self) -> u32 {
        if self.period == 0 { PERIOD_US } else { self.period }
    }
    fn pause(&mut self) {
        self.wish = BASE;
        self.check = None;
        (self.busy, self.doubtful) = (0, false);
        (self.interval_avg, self.busy_avg) = (0, 0);
        self.look_again();
    }
    fn look_again(&mut self) {
        (self.late, self.over) = (0, 0);
        self.new_window();
    }
    /// Lateness is kept: a slow drift takes longer than one window to show.
    fn new_window(&mut self) {
        (self.frames, self.sum, self.peak, self.peak2, self.missed, self.prompt) = (0, 0, 0, 0, false, 0);
    }
    fn raise(&mut self, to: Level, now: u64) {
        let earned = ((now - self.paid) / COIN).min(u64::from(PURSE)) as u32;
        if earned != 0 {
            self.owed = self.owed.saturating_sub(earned);
            self.paid = now;
        }
        if self.owed == PURSE { return; }
        self.owed += 1;
        self.ups = self.ups.wrapping_add(1);
        self.step(to, now);
    }
    fn step(&mut self, to: Level, now: u64) {
        self.check = Some(Check { from: self.level, to, interval: self.interval_avg, busy: self.busy_avg, asked: now, frames: 0, sum: 0 });
        self.wish = to;
        self.look_again();
    }
    fn measure(&mut self, interval: u32, busy: u32, now: u64) {
        let p = self.refresh();
        let smooth = |avg: u32, v: u32| if avg == 0 { v } else { avg - avg / SMOOTH + v / SMOOTH };
        // One hitch must not pass for the pace of the game, before or after a step.
        let even = usual(interval, self.interval_avg);
        self.interval_avg = smooth(self.interval_avg, even);
        self.busy_avg = smooth(self.busy_avg, busy);
        // Only GPU work of half a frame, or half a refresh, makes the GPU late:
        // a game that waits for the refresh it just missed has long frames that
        // are mostly waiting. Without that much work a long frame is the CPU's.
        if u64::from(busy) * 2 >= u64::from(interval.min(p)) {
            self.late = (self.late + interval.min(3 * p)).saturating_sub(p + p / 512).min(4 * p);
        } else {
            self.late = self.late.saturating_sub(p / 4);
        }
        self.over = if busy > p { self.over + 1 } else { 0 };

        if self.checked(interval, now) { return; }
        if self.late > p + p / 5 || self.over >= 2 {
            if self.behind(now) { return; }
        }
        if self.frames == 0 { self.opened = now; }
        self.frames += 1;
        self.sum += even.min(4 * p);
        self.missed |= self.late > p / 2;
        self.prompt += u32::from(interval < p + p / 8);
        if busy > self.peak { (self.peak2, self.peak) = (self.peak, busy); } else { self.peak2 = self.peak2.max(busy); }
        if self.frames == WINDOW || self.frames >= FEW && now - self.opened >= LOOK {
            self.maybe_lower(now);
            self.new_window();
        }
    }
    /// Follow up on the last step. True: this frame has been dealt with.
    fn checked(&mut self, interval: u32, now: u64) -> bool {
        let Some(mut c) = self.check else { return false };
        if self.level != c.to {
            // The ceiling is in the way. Not the step's fault: judge nothing.
            if now - c.asked > STAY { self.check = None; }
            return false;
        }
        c.frames += 1;
        if c.frames > SETTLE { c.sum += usual(interval, c.interval).min(4 * self.refresh()); }
        self.check = Some(c);
        let p = self.refresh();
        let lowering = c.to < c.from;
        // A game that was late anyway, or has a rate of its own, is asked only
        // whether its frames got longer.
        let slow = c.interval > p + p / 64;
        let seen = c.frames.saturating_sub(SETTLE);
        // A step down that puts the GPU behind is over at once.
        let failed = lowering && if slow { seen >= 4 && c.sum / seen > c.interval + c.interval / 4 } else { self.late > p };
        // A middle step that is not enough need not be watched to the end.
        if !lowering && c.to != TOP && c.frames > SETTLE && self.late > p + p / 5 {
            self.check = None;
            return false;
        }
        let enough = c.frames >= SETTLE + CHECK || seen >= FEW && now - self.stepped >= LOOK;
        if !enough && !failed { return slow || !lowering; }
        self.check = None;
        let mean = c.sum / seen.max(1);
        if lowering {
            if failed || c.interval != 0 && mean > c.interval + c.interval / 33 && mean > p + p / 64 {
                self.take_back(c, now);
                return true;
            }
            // It was no use to this game: do not go straight back up.
            if slow {
                self.fell = None;
                // Longer each time when it undoes a step up made not long ago.
                if self.rose != 0 && now - self.rose < BACKOFF_MAX {
                    self.up.fail(now, self.busy_avg, self.interval_avg);
                } else if now + BACKOFF > self.up.until {
                    (self.up.until, self.up.busy, self.up.interval) = (now + BACKOFF, self.busy_avg, self.interval_avg);
                }
                self.up.led = gpu_led(c.busy, c.interval);
                self.look_again();
                return true;
            }
        } else if c.interval != 0 && mean > p + p / 64 && mean > c.interval - c.interval / 33 {
            self.reverts = self.reverts.wrapping_add(1);
            self.up.fail(now, c.busy, c.interval);
            self.up.led = gpu_led(c.busy, c.interval);
            self.wish = c.from;
            self.look_again();
            return true;
        }
        self.new_window();
        true
    }
    fn take_back(&mut self, c: Check, now: u64) {
        self.reverts = self.reverts.wrapping_add(1);
        self.blame(c.busy, now);
        self.fell = None;
        self.raise(c.from, now);
        self.check = None;
    }
    /// The last step down, from a step with GPU time `before`, was wrong. Not
    /// if the game got heavier since: then the step was right.
    fn blame(&mut self, before: u32, now: u64) {
        let l = self.level.min(TOP - 1);
        // Work that scales with the clock alone comes out 35% above.
        if faster(self.busy_avg, l, l + 1) <= before + before / 2 { self.down.fail(now, before, 0); }
    }
    /// The GPU made the game miss refreshes. True: a higher step was asked for.
    fn behind(&mut self, now: u64) -> bool {
        let (l, busy, interval, p) = (self.level, self.busy_avg, self.interval_avg, self.refresh());
        // The window goes on: a game that is always late can still be tried
        // lower (`maybe_lower`).
        (self.late, self.over, self.missed) = (0, 0, true);
        if self.wish > l || l == TOP { return false; }
        // Refused before, unless there is more to do now, a cap that hid the
        // use of it is gone, or the processor set the pace then and the GPU does now.
        if now < self.up.until && busy < self.up.busy + self.up.busy / 4 && interval > self.up.interval - self.up.interval / 6 {
            if self.up.led || !gpu_mostly(busy, interval) || self.up.again != 0 && now - self.up.again < self.up.gap { return false; }
            (self.up.again, self.up.gap) = (now, (self.up.gap * 2).clamp(AGAIN, AGAIN_MAX));
        }
        // Too soon after a step down: that was wrong, whatever its check said.
        if let Some(before) = self.fell.take() {
            if now - self.stepped < PROBATION { self.blame(before, now); }
        }
        // What is left of a refresh once the rest of the frame is done.
        let left = p.saturating_sub(interval.saturating_sub(busy));
        let to = (l + 1..TOP).find(|&k| faster(busy, l, k) <= left).unwrap_or(TOP);
        self.raise(to, now);
        if self.wish > l { self.rose = now; }
        self.wish > l
    }
    fn maybe_lower(&mut self, now: u64) {
        let (l, p) = (self.level, self.refresh());
        if self.wish > l {
            // Held below the wish and fine there.
            if !self.missed { (self.wish, self.check) = (l, None); }
            return;
        }
        if l == BASE || self.wish < l || now - self.stepped < STAY { return; }
        if now < self.down.until && self.peak2 > self.down.busy - self.down.busy / 4 { return; }
        let mean = self.sum / self.frames;
        let then = slower(self.peak2, l, l - 1);
        // On time: it must still fit a refresh. Late, or at a rate of its own:
        // no prediction says whether the clock matters, so it is tried, ever
        // more rarely, and `checked` compares.
        // Late, but often on time, and never at the lower step: no try. (A game
        // with a rate of its own is not on time, one whose GPU work is longer
        // than a refresh anyway may lose nothing.)
        let edge = self.prompt * 4 >= self.frames && self.busy_avg <= p && at_best(self.busy_avg, l, l - 1) > p;
        let fits = mean > p + p / 64 && !edge || !self.missed && then <= p - p / 20;
        if fits {
            self.downs = self.downs.wrapping_add(1);
            self.step(l - 1, now);
            // A whole window says more than the last few frames, unless the
            // pace changed within it.
            if let Some(c) = &mut self.check { c.interval = mean.max(self.interval_avg); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    /// A game on a 60 Hz panel with two buffers. The app is busy `cpu`, then
    /// the GPU `a + b / f` (microseconds, and per GHz), one after the other as
    /// the runtime's synchronous draws are; a finished frame waits for the
    /// one before it to be shown.
    #[derive(Clone, Copy)]
    struct Scene { cpu: u32, a: u32, b: u32, cap: u32, overlap: bool, vsync: bool }
    const fn scene(cpu: u32, a: u32, b: u32) -> Scene { Scene { cpu, a, b, cap: 0, overlap: false, vsync: false } }
    /// Fitted to phone runs at 320 and 1,114.8 MHz; the present copy (1.6 ms
    /// at the top) is in `a` and `b`. README.md says where they came from.
    const SUNSLIP: Scene = scene(5_600, 3_900, 9_700);
    const NIGHT_SHIFT: Scene = scene(3_200, 4_100, 10_600);
    const DEAD_WEST: Scene = scene(3_500, 3_900, 5_500);
    const DEAD_WEST_CPU: Scene = scene(12_500, 3_800, 5_100);
    const DEAD_AIR_EASY: Scene = scene(1_500, 3_800, 5_300);
    const SUNDER_LIGHT: Scene = scene(1_500, 4_900, 2_300);
    const LIGHT: Scene = scene(2_000, 1_000, 900);

    struct Sim { g: Governor, now: u64, shown: u64, level: Level, ceiling: Level, rng: u32, jitter: u32, start: u64, log: Vec<(u64, Level)>, at: [u64; 3] }
    #[derive(Debug, Default)]
    struct Run { mean: f64, missed: u32, switches: usize }
    impl Sim {
        fn new() -> Self {
            Self { g: Governor::new(), now: 1_000_000, shown: 1_000_000, level: 0, ceiling: TOP, rng: 7, jitter: 300, start: 0, log: vec![], at: [0; 3] }
        }
        fn noise(&mut self) -> u32 {
            self.rng = self.rng.wrapping_mul(1_103_515_245).wrapping_add(12_345);
            if self.jitter == 0 { 0 } else { (self.rng >> 16) % self.jitter }
        }
        /// What the service does on a wake (gpu_governor.rs `govern`).
        fn wake(&mut self) {
            let to = self.g.wish(self.now).min(self.ceiling);
            if to != self.level {
                self.now += 1_300;
                self.level = to;
                self.log.push((self.now, to));
            }
        }
        fn gpu(&self, s: Scene) -> u32 { s.a + (u64::from(s.b) * 1_000_000 / u64::from(KHZ[self.level as usize])) as u32 }
        fn frame(&mut self, s: Scene) {
            let from = self.now;
            // `vsync`: the game presents, then waits for the next refresh.
            if s.vsync { self.now = (self.now / u64::from(PERIOD_US) + 1) * u64::from(PERIOD_US); }
            let t = self.gpu(s) + self.noise();
            let cpu = s.cpu + self.noise();
            self.now += u64::from(if s.overlap { cpu.max(t) } else { cpu + t });
            self.now = self.now.max(self.start + u64::from(s.cap));
            self.start = self.now;
            self.g.worked(1, t, true);
            self.now = self.now.max(self.shown); // the buffer before it is on screen
            let p = u64::from(PERIOD_US);
            self.shown = self.now.div_ceil(p).max(self.shown / p + 1) * p;
            self.g.frame(1, self.now, self.level);
            self.wake();
            self.at[self.level as usize] += self.now - from;
        }
        fn play(&mut self, s: Scene, frames: u32) -> Run {
            let (from, switches) = (self.now, self.log.len());
            let mut missed = 0;
            for _ in 0..frames {
                let b = self.now;
                self.frame(s);
                missed += u32::from(self.now - b > 25_000);
            }
            Run { mean: (self.now - from) as f64 / f64::from(frames) / 1000.0, missed, switches: self.log.len() - switches }
        }
        fn rest(&mut self, ms: u64) {
            let end = self.now + ms * 1000;
            // The supervisor's signal, every 125 ms while the clock is up.
            while (self.level != BASE || self.g.interest()) && self.now + 125_000 <= end {
                self.now += 125_000;
                self.wake();
            }
            self.now = self.now.max(end);
            self.shown = self.shown.max(self.now);
        }
    }
    fn fixed(s: Scene, level: Level, frames: u32) -> f64 {
        let mut m = Sim::new();
        m.level = level;
        let from = m.now;
        for _ in 0..frames {
            // Never asked: the step stays.
            let t = m.gpu(s) + m.noise();
            let cpu = s.cpu + m.noise();
            m.now = (m.now + u64::from(if s.overlap { cpu.max(t) } else { cpu + t })).max(m.start + u64::from(s.cap));
            m.start = m.now;
            m.now = m.now.max(m.shown);
            let p = u64::from(PERIOD_US);
            m.shown = m.now.div_ceil(p).max(m.shown / p + 1) * p;
        }
        (m.now - from) as f64 / f64::from(frames) / 1000.0
    }

    #[test]
    fn heavy_games_reach_the_top_within_a_fifth_of_a_second_and_stay() {
        for s in [SUNSLIP, NIGHT_SHIFT] {
            let mut m = Sim::new();
            let from = m.now;
            m.play(s, 3600);
            assert!(m.log[0].0 - from < 200_000, "{:?}", m.log[0]);
            assert_eq!(m.level, TOP);
            // Within 2% of a clock fixed at the top.
            let r = m.play(s, 3600);
            assert!(r.mean < fixed(s, TOP, 3600) * 1.02, "{r:?}");
        }
    }
    #[test]
    fn light_games_never_leave_the_base() {
        for s in [LIGHT, SUNDER_LIGHT] {
            let mut m = Sim::new();
            let r = m.play(s, 7200);
            assert!(m.log.is_empty(), "{:?}", m.log);
            assert!(r.mean < 16.8);
        }
    }
    #[test]
    fn a_medium_game_settles_in_the_middle() {
        let mut m = Sim::new();
        m.play(DEAD_AIR_EASY, 1200);
        let r = m.play(DEAD_AIR_EASY, 3600);
        assert_eq!((m.level, r.switches, r.missed), (1, 0, 0), "{r:?} {:?}", m.log);
        assert!(r.mean < 16.7);
    }
    /// At 600 MHz this one is 1% short of its deadline, a miss every two
    /// seconds: the check passes and the slow drift gives it away.
    #[test]
    fn a_step_that_almost_fits_is_tried_ever_more_rarely() {
        let mut m = Sim::new();
        m.play(DEAD_WEST, 60 * 60);
        let r = m.play(DEAD_WEST, 60 * 300);
        assert!(r.switches <= 12, "{} switches in five minutes", r.switches);
        assert!(m.at[TOP as usize] * 10 > m.now * 8, "{:?}", m.at);
        assert!(r.mean < 16.72, "{r:?}");
    }
    /// Steady 100 to 340 ms frames that are not the GPU's (Dead West), at any clock.
    #[test]
    fn stalls_without_gpu_work_raise_nothing() {
        let mut m = Sim::new();
        for n in 0..3000u32 {
            let s = if n % 97 == 96 { Scene { cpu: 100_000 + n % 7 * 40_000, ..LIGHT } } else { LIGHT };
            m.frame(s);
        }
        assert!(m.log.is_empty(), "{:?}", m.log);
    }
    #[test]
    fn a_game_waiting_for_its_own_code_runs_low() {
        // 25 ms of code beside 5 ms of GPU work at the base clock.
        let mut m = Sim::new();
        m.play(scene(25_000, 2_000, 1_000), 3000);
        assert!(m.log.is_empty(), "{:?}", m.log);
        // Overlapping: 22 ms of code, and 14 ms of GPU work that hides behind it.
        let mut m = Sim::new();
        m.play(Scene { overlap: true, ..scene(22_000, 4_000, 3_200) }, 7200);
        assert_eq!(m.level, BASE);
        assert!(m.at[0] * 10 > m.now * 9, "{:?} {:?}", m.at, m.log);
    }
    /// The clock still shortens these frames, though they stay late: a step
    /// that costs frames is taken back.
    #[test]
    fn a_late_game_the_clock_does_help_is_not_slowed() {
        let mut m = Sim::new();
        m.play(DEAD_WEST_CPU, 1200);
        let r = m.play(DEAD_WEST_CPU, 7200);
        assert!(r.mean < fixed(DEAD_WEST_CPU, TOP, 7200) * 1.03, "{r:?} {:?}", m.at);
        assert!(r.switches < 20, "{r:?}");
    }
    #[test]
    fn a_30_hz_game_is_probed_rarely_and_left_low() {
        for b in [2_000, 5_000] { // 9 and 18 ms of GPU work at the base clock
            let mut m = Sim::new();
            m.play(Scene { cap: 33_333, ..scene(4_000, 2_700, b) }, 30 * 600);
            assert_eq!(m.level, BASE);
            assert!(m.at[0] * 100 > (m.now - 1_000_000) * 97, "{:?} {:?}", m.at, m.log);
        }
    }
    /// Memory-bound: 60 FPS is out of reach, but every step helps.
    #[test]
    fn unreachable_deadlines_get_the_best_effort() {
        let mut m = Sim::new();
        m.play(scene(1_500, 13_400, 2_300), 3600);
        assert_eq!(m.level, TOP);
        // And one the clock does nothing for goes back.
        let mut m = Sim::new();
        m.play(scene(1_500, 22_000, 50), 30 * 600);
        assert_eq!(m.level, BASE);
        assert!(m.at[0] * 10 > (m.now - 1_000_000) * 9, "{:?}", m.at);
    }
    #[test]
    fn demand_that_falls_is_followed_down_one_step_at_a_time() {
        let mut m = Sim::new();
        m.play(SUNSLIP, 1200);
        let from = m.now;
        m.play(LIGHT, 600);
        let steps: Vec<_> = m.log.iter().filter(|e| e.0 > from).collect();
        assert_eq!(steps.iter().map(|e| e.1).collect::<Vec<_>>(), [1, 0]);
        assert!(steps[1].0 - from < 3_500_000, "{steps:?}");
        // And back up when it returns, whatever was refused before.
        let from = m.now;
        m.play(SUNSLIP, 60);
        assert!(m.level == TOP && m.log.last().unwrap().0 - from < 500_000, "{:?}", m.log);
    }
    #[test]
    fn a_pause_drops_the_clock_and_a_return_restores_it() {
        let mut m = Sim::new();
        m.play(SUNSLIP, 600);
        let from = m.now;
        m.rest(1000);
        assert_eq!(m.level, BASE);
        assert!(m.log.last().unwrap().0 - from <= 380_000);
        m.play(SUNSLIP, 3);
        assert_eq!(m.level, TOP);
        // A longer rest starts from nothing.
        m.rest(5000);
        m.play(LIGHT, 100);
        assert_eq!(m.level, BASE);
        assert!(!m.g.interest());
    }
    #[test]
    fn a_closed_game_or_another_one_starts_at_the_base() {
        let mut m = Sim::new();
        m.play(SUNSLIP, 600);
        m.g.gone(2);
        assert_eq!(m.g.wish(m.now), TOP);
        m.g.gone(1);
        assert_eq!((m.g.wish(m.now), m.g.playing(m.now)), (BASE, false));
        let mut m = Sim::new();
        m.play(SUNSLIP, 600);
        m.g.frame(2, m.now + 16_000, m.level);
        assert_eq!(m.g.wish(m.now + 16_000), BASE);
    }
    #[test]
    fn work_that_is_never_shown_or_never_seen_ending_earns_nothing() {
        let mut g = Governor::new();
        for n in 0..10_000u64 { g.worked(1, 40_000, true); assert_eq!(g.wish(n * 40_000), BASE); }
        let mut now = 0;
        for _ in 0..600 { now += 33_000; g.worked(1, 30_000, false); g.frame(1, now, BASE); assert_eq!(g.wish(now), BASE); }
        // Nor does another client's.
        for _ in 0..600 { now += 33_000; g.worked(2, 30_000, true); g.frame(1, now, BASE); assert_eq!(g.wish(now), BASE); }
        g.frame(0, now, BASE);
        assert_eq!(g.client, 1);
    }
    /// The ceiling wins: nothing is learned from a step that was not made.
    #[test]
    fn a_closed_ceiling_is_waited_out() {
        let mut m = Sim::new();
        m.ceiling = BASE;
        m.play(SUNSLIP, 1200);
        assert!(m.log.is_empty() && m.g.interest());
        m.ceiling = 1;
        m.play(SUNSLIP, 300);
        assert_eq!(m.level, 1);
        m.ceiling = TOP;
        m.play(SUNSLIP, 60);
        assert_eq!(m.level, TOP);
        // Closed under a game that no longer needs it: the wish follows.
        m.ceiling = BASE;
        m.play(LIGHT, 200);
        assert_eq!((m.level, m.g.wish(m.now)), (BASE, BASE));
    }
    /// An app that changes its load to provoke switching gets a bounded number.
    #[test]
    fn switching_is_bounded_whatever_the_load_does() {
        for spell in [2, 7, 20, 65, 90, 200] {
            let mut m = Sim::new();
            for n in 0..36_000 / (2 * spell) {
                let s = if n % 2 == 0 { SUNSLIP } else { LIGHT };
                m.play(s, spell);
            }
            let minutes = (m.now / 60_000_000).max(1) as usize;
            assert!(m.log.len() < 65 * minutes + 30, "{} in {minutes} min, spells of {spell}", m.log.len());
        }
        // Pausing and coming back, over and over.
        let mut m = Sim::new();
        for _ in 0..600 { m.play(SUNSLIP, 12); m.rest(400); }
        assert!(m.log.len() < 65 * (m.now / 60_000_000) as usize + 30, "{} {}", m.log.len(), m.now);
    }
    /// Random scenes: no panic, no wish above the top, idle always ends low.
    #[test]
    fn random_loads_and_ceilings_hold_the_invariants() {
        for seed in 1..200u32 {
            let mut m = Sim::new();
            m.rng = seed;
            for _ in 0..60 {
                let mut v = [0; 5];
                v.iter_mut().for_each(|v| { m.jitter = 65_536; *v = m.noise() });
                m.jitter = 300;
                m.ceiling = (v[3] % 3) as Level;
                let s = Scene { cpu: v[0] % 30_000, a: v[1] % 20_000, b: v[2] % 14_000, cap: v[4] % 3 * 16_667, overlap: v[4] % 2 == 0, vsync: v[4] % 5 == 0 };
                m.play(s, 1 + v[4] % 200);
                assert!(m.level <= m.ceiling);
                if v[3] % 5 == 0 { m.rest(1200); assert_eq!((m.level, m.g.interest()), (BASE, false)); }
            }
        }
    }
    #[test]
    fn other_refresh_rates_move_the_deadline() {
        // 13 ms of work: on time at 60 Hz, late at 90.
        for (period, high) in [(PERIOD_US, false), (11_111, true)] {
            let mut g = Governor::new();
            g.set_period(period);
            g.set_period(5); // nonsense is ignored
            let mut now = 0;
            for _ in 0..60 { now += u64::from(period).max(13_500); g.worked(1, 11_800, true); g.frame(1, now, BASE); }
            assert_eq!(g.wish(now) > BASE, high);
        }
    }
    /// 13 to 16 ms of work just misses a refresh, and the wait for the next one
    /// makes the frame look mostly idle.
    #[test]
    fn a_game_that_waits_for_the_refresh_it_missed_is_helped() {
        for b in [2_900, 3_200, 3_800] {
            let mut m = Sim::new();
            m.play(Scene { vsync: true, ..scene(3_500, 4_000, b) }, 600);
            let r = m.play(Scene { vsync: true, ..scene(3_500, 4_000, b) }, 7200);
            assert!(r.mean < 16.9 && r.switches < 12 && m.at[2] * 20 < m.now, "{b}: {r:?} {:?}", m.at);
        }
    }
    /// Whatever came before: a heavy intro, a ceiling that opened late, a
    /// pause in the middle of the first check.
    #[test]
    fn a_game_the_clock_does_not_help_comes_down_again() {
        let slow = [scene(1_500, 22_000, 50), Scene { cap: 33_333, ..scene(3_000, 3_900, 5_000) }, Scene { cap: 33_333, ..scene(3_000, 3_900, 7_700) }];
        for (n, s) in slow.into_iter().enumerate() {
            for before in 0..4 {
                let mut m = Sim::new();
                match before {
                    1 => { m.play(SUNSLIP, 600); }
                    2 => { m.ceiling = BASE; m.play(s, 100); m.ceiling = TOP; }
                    3 => { m.play(s, 10); m.rest(400); }
                    _ => {}
                }
                m.play(s, 300);
                let (at, now) = (m.at[0], m.now);
                m.play(s, 30 * 300);
                assert!((m.at[0] - at) * 100 > (m.now - now) * 93, "{n} {before} {:?}", m.at);
            }
        }
    }
    #[test]
    fn a_40_hz_game_gets_the_lowest_step_that_makes_40() {
        let mut m = Sim::new();
        m.play(Scene { cap: 25_000, ..scene(3_000, 3_900, 7_700) }, 1200);
        let (at, now) = (m.at[1], m.now);
        let r = m.play(Scene { cap: 25_000, ..scene(3_000, 3_900, 7_700) }, 40 * 300);
        assert!(r.mean < 25.3 && (m.at[1] - at) * 10 > (m.now - now) * 9, "{r:?} {:?}", m.at);
    }
    /// A step down is not blamed for a game that got heavier after it.
    #[test]
    fn a_light_scene_after_a_restless_one_comes_down_soon() {
        for (h, l) in [(180, 180), (240, 240), (300, 300), (480, 240), (600, 180)] {
            let mut m = Sim::new();
            for _ in 0..30 { m.play(SUNSLIP, h); m.play(LIGHT, l); }
            m.play(SUNSLIP, h);
            let from = m.now;
            while m.level != BASE { m.frame(LIGHT); assert!(m.now - from < 8_000_000, "{h}/{l}"); }
        }
    }
    /// Gaps just over the idle limit, more often than the purse pays for.
    #[test]
    fn short_gaps_do_not_starve_a_heavy_game() {
        let mut m = Sim::new();
        let (mut low, mut all) = (0, 0);
        for n in 0..400 {
            let (at, now) = (m.at[0], m.now);
            m.play(SUNSLIP, 60);
            if n > 60 { (low, all) = (low + m.at[0] - at, all + m.now - now); }
            m.rest(280);
        }
        assert!(low * 10 < all, "{low} of {all}");
        m.rest(1200);
        assert_eq!(m.level, BASE);
    }
    /// Heavy scenes one after the other, each with hitches of its own: a hitch
    /// in the frames that are compared must not leave the next scene slow.
    #[test]
    fn hitches_do_not_decide_a_step() {
        let mut slow = 0;
        for seed in 1..600u32 {
            let mut m = Sim::new();
            m.rng = seed;
            for _ in 0..8 {
                let mut v = [0; 6];
                v.iter_mut().for_each(|v| { m.jitter = 65_536; *v = m.noise() });
                m.jitter = 900;
                let s = Scene { a: 2_000 + v[1] % 5_000, b: 500 + v[2] % 9_500, ..scene(1_000 + v[0] % 7_000, 0, 0) };
                let (every, hitch, frames) = (18 + v[3] % 110, 20_000 + v[4] % 60_000 * 2, 60 + v[5] % 700);
                // A hitch is as long at any clock: count the frames between.
                let (mut spent, mut even) = (0, 0);
                for n in 0..frames {
                    let from = m.now;
                    if n % every == every - 1 { m.frame(Scene { cpu: s.cpu + hitch, ..s }); } else { m.frame(s); (spent, even) = (spent + m.now - from, even + 1); }
                }
                slow += u32::from(frames > 200 && spent as f64 / f64::from(even) > 1150.0 * fixed(s, TOP, 200));
            }
        }
        assert!(slow <= 6, "{slow} of 4800 scenes");
    }
    /// A step down that turns out much worse is over within a few frames.
    #[test]
    fn a_bad_try_is_cut_short() {
        let mut m = Sim::new();
        m.play(scene(1_500, 8_000, 14_000), 60 * 120);
        let (mut run, mut worst) = (0, 0);
        for _ in 0..60 * 120 {
            m.frame(scene(1_500, 8_000, 14_000));
            run = if m.level == TOP { 0 } else { run + 1 };
            worst = worst.max(run);
        }
        assert!((1..=12).contains(&worst), "{worst}");
    }
    /// A pause screen that redraws now and then does not hand the step on.
    #[test]
    fn slow_redraws_do_not_hold_the_clock() {
        for gap in [100, 200, 255, 300, 500, 750, 1_000, 1_100, 1_900, 2_100] {
            let mut m = Sim::new();
            m.play(SUNSLIP, 60 * 20);
            assert!(m.level != BASE);
            let from = m.now;
            while m.now < from + 60_000 * MS { m.frame(scene(200, 200, 100)); m.rest(gap); }
            let used = m.at;
            while m.now < from + 120_000 * MS { m.frame(scene(200, 200, 100)); m.rest(gap); }
            assert!(m.level == BASE && m.at[1..] == used[1..], "{gap}");
        }
    }
    /// Light and slow after heavy play: down in seconds, not in frames.
    #[test]
    fn a_light_capped_scene_soon_ends_low() {
        for (hz, limit) in [(5, 16), (10, 13), (15, 13), (30, 10)] {
            for seed in 1..150u32 {
                let mut m = Sim::new();
                m.rng = seed;
                m.play(SUNSLIP, 200 + seed * 37);
                let (from, mut down) = (m.now, 0);
                while m.now < from + 90_000 * MS {
                    m.frame(Scene { cap: 1_000_000 / hz, ..scene(2_000, 1_000, 300) });
                    if m.level != BASE { down = m.now - from; }
                }
                assert!(down < limit * 1000 * MS, "{hz} Hz, seed {seed}: {} ms", down / MS);
            }
        }
    }
    /// A cap hides what a step is worth. When it ends, so does the refusal.
    #[test]
    fn the_end_of_a_cap_ends_what_was_learned_under_it() {
        let work = scene(4_000, 3_900, 4_500);
        for minutes in [1, 3] {
            let mut m = Sim::new();
            m.play(Scene { cap: 33_333, ..work }, 1_800 * minutes);
            let run = m.play(work, 600);
            assert!(run.mean < 17.2, "{run:?}");
        }
    }
    /// Dead West at 720 x 1600: while the ride loads, the processor sets the
    /// pace at any clock. Then the GPU does, at the base.
    #[test]
    fn a_clock_refused_while_the_processor_was_slow_is_tried_when_the_gpu_is() {
        const LOADS: Scene = Scene { cpu: 20_500, a: 2_600, b: 4_500, cap: 0, overlap: true, vsync: false };
        const RIDE: Scene = scene(4_800, 2_600, 4_500);
        for loading in [60, 120, 180, 240, 280] {
            let mut m = Sim::new();
            m.play(LOADS, loading);
            let from = m.now;
            let r = m.play(RIDE, 600);
            assert!(r.mean < 17.0, "{loading}: {r:?} {:?}", m.log.iter().map(|l| ((l.0 as i64 - from as i64) / 1000, l.1)).collect::<Vec<_>>());
        }
        // One more try, not one after the other: a pace that the clock does
        // not change though the GPU works for most of it. And after that the
        // GPU's turn is still seen before long.
        let mut m = Sim::new();
        m.play(LOADS, 60 * 60);
        let r = m.play(LOADS, 60 * 60);
        assert!(r.switches <= 20, "{r:?}");
        m.play(RIDE, 1200);
        let r = m.play(RIDE, 600);
        assert!(r.mean < 17.0, "{r:?}");
    }
    /// The same with loadings of any length: one that looks like GPU work for
    /// a moment uses up a try, and the next must not be long in coming.
    #[test]
    fn a_ride_does_not_start_slow_whatever_its_loading_looked_like() {
        for (cpu, b) in [(3_700, 3_700), (4_800, 3_500), (5_800, 3_100)] {
            let (mut low, mut n) = (0, 0);
            for (load, seed, slow) in (30..300).step_by(9).flat_map(|l| (1..6).flat_map(move |s| [(l, s, 18_500), (l, s, 20_500)])) {
                let mut m = Sim::new();
                (m.rng, m.jitter) = (seed, 2_500);
                m.play(Scene { cpu: slow, a: 2_600, b: 4_500, cap: 0, overlap: true, vsync: false }, load);
                let at = m.at[0];
                m.play(scene(cpu, 2_600, b), 900);
                (low, n) = (low + m.at[0] - at, n + 1);
            }
            assert!(low / n < 2_200 * MS, "{cpu}: {} ms at the base", low / n / MS);
        }
    }
    /// Nobody can say how long the work takes any more: no step for it.
    #[test]
    fn work_nobody_can_measure_holds_no_clock() {
        let mut m = Sim::new();
        m.play(SUNSLIP, 600);
        assert!(m.level != BASE);
        for _ in 0..70 { m.now += 16_667; m.g.worked(1, 1_000, false); m.g.frame(1, m.now, m.level); m.wake(); }
        assert_eq!(m.level, BASE);
    }
    #[test]
    fn after_an_error_the_step_is_earned_again() {
        let mut m = Sim::new();
        m.play(SUNSLIP, 600);
        m.g.trouble();
        m.wake();
        assert_eq!(m.level, BASE);
        m.play(SUNSLIP, 120);
        assert!(m.level != BASE);
    }
    /// However little is left in the purse, a second's pause is the base.
    #[test]
    fn a_restless_game_still_ends_low_when_it_stops() {
        let mut m = Sim::new();
        let mut held = false;
        for _ in 0..200 {
            m.play(SUNSLIP, 12);
            m.rest(400);
            if m.level != BASE {
                held = true;
                m.rest(800);
                assert_eq!(m.level, BASE);
            }
        }
        assert!(held, "the purse was never low: this tests nothing");
    }
    /// The supply votes are not held for a game that is paused, even if it
    /// never needed a higher step.
    #[test]
    fn a_paused_game_ends_its_interest() {
        let mut m = Sim::new();
        m.play(scene(2_000, 4_000, 2_000), 300);
        assert!(m.level == BASE && m.g.interest());
        m.rest(400);
        assert!(!m.g.interest());
    }
    /// Any steady scene: nothing learned, blamed or tried makes it swing.
    #[test]
    fn no_steady_scene_oscillates() {
        for seed in 1..400u32 {
            let mut m = Sim::new();
            m.rng = seed;
            let mut v = [0; 5];
            v.iter_mut().for_each(|v| { m.jitter = 65_536; *v = m.noise() });
            m.jitter = 100 + v[4] % 1_500;
            let s = Scene { cpu: 1_000 + v[0] % 24_000, a: 500 + v[1] % 9_000, b: 500 + v[2] % 10_000, cap: [0, 0, 25_000, 33_333][v[3] as usize % 4], overlap: v[4] % 3 == 0, vsync: v[4] % 3 == 1 };
            m.play(s, 1200);
            let from = m.now;
            let r = m.play(s, 7200);
            let minutes = ((m.now - from) / 60_000_000).max(1) as usize;
            assert!(r.switches <= 12 * minutes, "{} in {minutes} min: cpu {} a {} b {} cap {} {} {}", r.switches, s.cpu, s.a, s.b, s.cap, s.overlap, s.vsync);
        }
    }
    /// Sandwake's title at 720 x 1600: at the top clock its frames just make the
    /// refresh or just miss it. A lower one was tried again and again.
    #[test]
    fn a_game_at_the_edge_of_the_refresh_is_not_tried_lower() {
        let mut late = 0;
        for seed in 1..40 {
            for cpu in [100, 500, 900] {
                let mut m = Sim::new();
                (m.rng, m.jitter) = (seed, 1_500);
                let s = Scene { cpu, a: 5_600, b: 9_600, cap: 0, overlap: false, vsync: true };
                m.play(s, 120);
                let below = m.at[0] + m.at[1];
                let r = m.play(s, 1800);
                late += r.missed;
                assert_eq!(m.at[0] + m.at[1], below, "{seed} {cpu} {r:?}");
            }
        }
        assert!(late > 5_000, "{late}: never at the edge, this tests nothing");
    }
}
