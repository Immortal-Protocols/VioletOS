//! Host tests for the Moto G Play 2024's beam (intf_beam.rs), Display's
//! cached-scanout sweep (scanout_cache.rs) and the runtime's record of its
//! surfaces' rows not yet in memory (surface_clean.rs):
//!
//!   rustc --edition=2021 --test -O targets/moto-g-play-2024/test_intf_beam.rs -o build/tests/intf_beam && build/tests/intf_beam
//!
//! A model of the DSI timing engine (its registers as msm's DPU programs
//! them, a line counter running at a true rate from a true phase, wrapping
//! where it really wraps) under a clock that advances with every read and
//! can be preempted; then the panel scanning one buffer while a copy writes
//! it, to show that a present the rule lets start never tears.
#![allow(dead_code)]

#[path = "intf_beam.rs"]
mod intf_beam;
#[path = "scanout_cache.rs"]
mod scanout_cache;
#[path = "surface_clean.rs"]
mod surface_clean;

use intf_beam::*;
use std::cell::{Cell, RefCell};

/// The timing engine as the bootloader left it, and what the counter does.
#[derive(Clone, Copy, Debug)]
struct Panel {
    /// What the registers say.
    hpw: u32,
    hbp: u32,
    hfp: u32,
    vpw: u32,
    vbp: u32,
    vfp: u32,
    en: u32,
    count_en: u32,
    config: u32,
    /// Front-porch lines fetched in with programmable fetch (CONFIG bit 31).
    fetch_lines: u32,
    /// Where the counter really wraps (the registers' vtotal unless a test says).
    wrap: Option<u32>,
    /// A line's true length (ps) and the counter's offset at t = 0 (ps).
    line_ps: u64,
    phase_ps: u64,
    /// The counter runs 1..=vtotal instead of 0..vtotal.
    one_based: bool,
    /// The counter reads this and never moves.
    stuck: Option<u32>,
    /// The counter counts this many times as fast (a counter of something else).
    speed: u64,
}

impl Panel {
    /// The Tianma icnl9916c timing (dtbo) at `hz`, by its front porch.
    fn icnl(hz: u64) -> Panel {
        let mut p = Panel {
            hpw: 4,
            hbp: 48,
            hfp: 48,
            vpw: 4,
            vbp: 32,
            vfp: 1268,
            en: 1,
            count_en: 3,
            config: 1 << 31,
            fetch_lines: 24,
            wrap: None,
            line_ps: 0,
            phase_ps: 0,
            one_based: false,
            stuck: None,
            speed: 1,
        };
        // The 60 Hz line length; 90 Hz shortens the front porch only.
        p.line_ps = 1_000_000_000_000 / 60 / p.vtotal() as u64;
        if hz == 90 {
            p.vfp = (p.vtotal() * 60 / 90) - (p.vpw + p.vbp + 1600);
        }
        p
    }
    fn htotal(&self) -> u32 {
        self.hpw + self.hbp + 720 + self.hfp
    }
    fn vtotal(&self) -> u32 {
        self.vpw + self.vbp + 1600 + self.vfp
    }
    fn vstart(&self) -> u32 {
        self.vpw + self.vbp
    }
    fn period_ns(&self) -> u64 {
        self.vtotal() as u64 * self.line_ps / 1000
    }
    fn lines(&self, t: u64) -> u64 {
        (t as u128 * 1000 * self.speed as u128 / self.line_ps as u128 + self.phase_ps as u128 / self.line_ps as u128) as u64
    }
    fn line(&self, t: u64) -> u32 {
        if let Some(s) = self.stuck {
            return s;
        }
        let wrap = self.wrap.unwrap_or(self.vtotal()) as u64;
        (self.lines(t) % wrap) as u32 + self.one_based as u32
    }
    /// Lines since row 0 of the frame being sent began (the rotated line).
    fn rotated(&self, t: u64) -> u32 {
        let v = self.vtotal() as u64;
        ((self.lines(t) % v + v - self.vstart() as u64) % v) as u32
    }
    fn frame(&self, t: u64) -> u32 {
        (self.lines(t) / self.wrap.unwrap_or(self.vtotal()) as u64) as u32
    }
    /// The registers as dpu_hw_intf_setup_timing_engine writes them.
    fn reg(&self, off: usize, t: u64) -> u32 {
        let h = self.htotal();
        match off {
            reg::TIMING_ENGINE_EN => self.en,
            reg::CONFIG => self.config,
            reg::HSYNC_CTL => h << 16 | self.hpw,
            reg::VSYNC_PERIOD_F0 => self.vtotal() * h,
            reg::VSYNC_PULSE_WIDTH_F0 => self.vpw * h,
            reg::DISPLAY_V_START_F0 => self.vstart() * h,
            reg::DISPLAY_V_END_F0 => (self.vtotal() - self.vfp) * h - 1,
            reg::HSYNC_SKEW => 0,
            reg::FRAME_LINE_COUNT_EN => self.count_en,
            reg::FRAME_COUNT => self.frame(t),
            reg::LINE_COUNT => self.line(t),
            // dpu_encoder_phys_vid programmable_fetch_config (0 when it is off).
            reg::PROG_FETCH_START if self.config >> 31 != 0 => (self.vtotal() - self.fetch_lines) * h + 1,
            reg::PROG_FETCH_START => 0,
            _ => 0xdead_beef,
        }
    }
    fn regs(&self) -> Regs {
        Regs::read(&mut |off| self.reg(off, 0))
    }
}

/// A clock that moves with every read (an MMIO read and a counter read
/// each take time) and may be preempted.
struct Sim {
    p: Panel,
    t: Cell<u64>,
    read_ns: u64,
    clock_ns: u64,
    /// (from, how long): the first read after `from` comes this much later.
    preempt: RefCell<Vec<(u64, u64)>>,
}

impl Sim {
    fn new(p: Panel, t0: u64) -> Sim {
        Sim { p, t: Cell::new(t0), read_ns: 180, clock_ns: 40, preempt: RefCell::new(Vec::new()) }
    }
    fn advance(&self, d: u64) {
        let mut t = self.t.get() + d;
        let mut pre = self.preempt.borrow_mut();
        if let Some(i) = pre.iter().position(|&(from, _)| t >= from) {
            t += pre[i].1;
            pre.remove(i);
        }
        self.t.set(t);
    }
    fn r(&self) -> impl FnMut(usize) -> u32 + '_ {
        move |off| {
            self.advance(self.read_ns);
            self.p.reg(off, self.t.get())
        }
    }
    fn now(&self) -> impl FnMut() -> u64 + '_ {
        move || {
            self.advance(self.clock_ns);
            self.t.get()
        }
    }
    fn at(&self, t: u64) {
        self.t.set(self.t.get().max(t));
    }
    fn step(&self, s: &mut Scanner) -> (Option<Pos>, Event) {
        s.step(&mut self.r(), &mut self.now())
    }
}

fn ppm(a: u64, b: u64) -> u64 {
    a.abs_diff(b) * 1_000_000 / b
}

// ---- The registers ----

#[test]
fn the_stock_panels_timings_read_as_their_frames() {
    // (pulse, back porch, front porch) of the three fogona panels (dtbo), at 60 and 90 Hz.
    for (vpw, vbp, vfp, lines) in [(4, 32, 1268, 2904), (1, 18, 1232, 2851), (2, 30, 1362, 2994), (4, 32, 300, 1936)] {
        let p = Panel { vpw, vbp, vfp, ..Panel::icnl(60) };
        let t = timing(&p.regs()).unwrap();
        assert_eq!((t.vtotal, t.vstart, t.htotal), (lines, vpw + vbp, 820), "{vpw} {vbp} {vfp}");
        assert!(t.frames && t.fetch);
        // Fetched from the sync pulse's start and 24 lines of front porch before it.
        assert_eq!(t.lead, vpw + vbp + 24);
    }
}

#[test]
fn the_next_frame_is_fetched_from_where_the_registers_say() {
    let p = Panel::icnl(60);
    // No programmable fetch: from the sync pulse's start, 36 lines before row 0.
    let off = timing(&Panel { config: 0, ..p }.regs()).unwrap();
    assert_eq!((off.fetch, off.lead), (false, 36));
    // 300 lines of front porch.
    assert_eq!(timing(&Panel { fetch_lines: 300, ..p }.regs()).unwrap().lead, 336);
    // Fetch said on, but its start is not in the front porch (zero, or among
    // the rows): assumed early by FETCH_GUESS lines.
    for start in [0, 820 * 500, u32::MAX] {
        let mut g = p.regs();
        g.fetch_start = start;
        assert_eq!(timing(&g).unwrap().lead, 36 + FETCH_GUESS, "{start:#x}");
    }
    // Never more than the blanking (90 Hz, a front porch of 300 lines all fetched in).
    let short = Panel { vfp: 300, fetch_lines: 300, ..p };
    let t = timing(&short.regs()).unwrap();
    assert_eq!(t.lead, t.vtotal - ROWS);
}

#[test]
fn an_engine_that_is_off_not_counting_or_not_this_panel_is_refused() {
    let ok = Panel::icnl(60);
    assert!(matches!(timing(&Panel { en: 0, ..ok }.regs()), Err(Refused::Off { .. })));
    assert!(matches!(timing(&Panel { count_en: 0, ..ok }.regs()), Err(Refused::NotCounting { .. })));
    // Frames counted but not lines: no line counter.
    assert!(matches!(timing(&Panel { count_en: 1, ..ok }.regs()), Err(Refused::NotCounting { .. })));
    let mut g = ok.regs();
    g.hsync = 0;
    assert!(matches!(timing(&g), Err(Refused::Hsync { .. })));
    let mut g = ok.regs();
    g.vperiod += 1;
    assert!(matches!(timing(&g), Err(Refused::Vsync { .. })));
    let mut g = ok.regs();
    g.vend -= 820; // 1599 rows
    assert!(matches!(timing(&g), Err(Refused::Rows { .. })));
    let mut g = ok.regs();
    g.vperiod = 1500 * 820; // fewer lines than rows
    assert!(matches!(timing(&g), Err(Refused::Vsync { .. })));
    // All zero (an unpowered block reads as zeros): refused, never believed.
    assert!(timing(&Regs::default()).is_err());
}

#[test]
fn lines_rotate_so_that_row_zero_is_line_zero() {
    let t = timing(&Panel::icnl(60).regs()).unwrap();
    assert_eq!(t.rotate(36), Some(0));
    assert_eq!(t.rotate(36 + 1599), Some(1599));
    assert_eq!(t.rotate(36 + 1600), Some(1600)); // the front porch
    assert_eq!(t.rotate(0), Some(2904 - 36)); // the sync pulse: just before row 0
    assert_eq!(t.rotate(35), Some(2903));
    assert_eq!(t.rotate(2904), Some(2903 - 36)); // a counter running 1..=vtotal
    assert_eq!(t.rotate(2905), Some(2903 - 36));
    assert_eq!(t.rotate(2906), None);
}

// ---- The burst ----

#[test]
fn a_burst_measures_the_line_at_60_and_90_hz() {
    for hz in [60, 90] {
        for (phase, one_based) in [(0, false), (777_000_000, true), (16_660_000_000_000, false)] {
            let p = Panel { phase_ps: phase, one_based, ..Panel::icnl(hz) };
            let sim = Sim::new(p, 1_000_000_000);
            let t = timing(&p.regs()).unwrap();
            let c = burst(&t, &mut sim.r(), &mut sim.now(), BURST_NS).unwrap();
            assert!(ppm(c.line_ps, p.line_ps) < 3_000, "{hz} Hz: {} ps against {}", c.line_ps, p.line_ps);
            assert!(ppm(t.period_ns(c.line_ps), p.period_ns()) < 3_000);
            assert!(c.lines > 600 && c.samples > 1000, "{c:?}");
        }
    }
    // A burst across the frame's end counts the wrap, and the frame counter with it.
    let p = Panel::icnl(60);
    let sim = Sim::new(p, p.period_ns() * 30 - 2_000_000);
    let t = timing(&p.regs()).unwrap();
    let c = burst(&t, &mut sim.r(), &mut sim.now(), BURST_NS).unwrap();
    assert_eq!(c.wraps, 1);
    assert!(c.frames);
    assert!(ppm(c.line_ps, p.line_ps) < 3_000);
}

#[test]
fn a_burst_preempted_measures_again_from_after() {
    let p = Panel::icnl(60);
    let t = timing(&p.regs()).unwrap();
    // 3 ms, and longer than a frame (how many frames went by is not known).
    for pause in [3_000_000, 21_000_000, 600_000] {
        let start = 2_000_000_000;
        let sim = Sim::new(p, start);
        sim.preempt.borrow_mut().push((start + 1_500_000, pause));
        let c = burst(&t, &mut sim.r(), &mut sim.now(), BURST_NS).unwrap();
        assert!(ppm(c.line_ps, p.line_ps) < 3_000, "pause {pause}: {} against {}", c.line_ps, p.line_ps);
    }
}

#[test]
fn a_counter_that_is_stuck_wrong_or_too_fast_is_refused() {
    let p = Panel::icnl(60);
    let t = timing(&p.regs()).unwrap();
    let refused = |q: Panel| {
        let sim = Sim::new(q, 5_000_000_000);
        let got = burst(&t, &mut sim.r(), &mut sim.now(), BURST_NS);
        got
    };
    assert!(matches!(refused(Panel { stuck: Some(700), ..p }), Err(Refused::Stuck { .. })));
    assert!(matches!(refused(Panel { stuck: Some(0), ..p }), Err(Refused::Stuck { .. })));
    // Wraps at line 1000, far from the frame's end, during the burst (at
    // line 990 when it starts). One that wraps between bursts is the
    // later checks' (a_counter_that_wraps_elsewhere_than_the_registers_say_is_refused).
    let at = (5_000_000_000u64 * 1000 / p.line_ps) % 1000;
    let early = Panel { wrap: Some(1000), phase_ps: ((990 + 1000 - at) % 1000) * p.line_ps, ..p };
    assert!(matches!(refused(early), Err(Refused::Backwards { .. })), "{:?}", refused(early));
    // Past the frame's end.
    assert!(matches!(refused(Panel { stuck: Some(5000), ..p }), Err(Refused::Range { .. })));
    // Pixel clocks, not lines: a frame of 20 us, or out of the frame.
    assert!(matches!(refused(Panel { speed: 820, ..p }), Err(Refused::Rate { .. }) | Err(Refused::Range { .. }) | Err(Refused::Backwards { .. })));
    // A frame of 100 ms: not a panel's.
    let slow = Panel { line_ps: p.line_ps * 6, ..p };
    assert!(matches!(refused(slow), Err(Refused::Rate { .. })));
}

// ---- Believed, or not ----

/// The runtime's loop: a read every `every` ns from `from` until `until`.
fn drive(sim: &Sim, s: &mut Scanner, from: u64, until: u64, every: u64) -> Vec<(u64, Option<Pos>, Event)> {
    let mut out = Vec::new();
    let mut t = from;
    while t < until {
        sim.at(t);
        let (pos, ev) = sim.step(s);
        out.push((sim.t.get(), pos, ev));
        t += every;
    }
    out
}

#[test]
fn the_counter_is_believed_after_three_later_reads_agree() {
    for hz in [60, 90] {
        let p = Panel { phase_ps: 123_456_789, ..Panel::icnl(hz) };
        let sim = Sim::new(p, 3_000_000_000);
        let mut s = Scanner::new();
        let log = drive(&sim, &mut s, 3_000_000_000, 3_600_000_000, 8_000_000);
        let on: Vec<_> = log.iter().filter(|(_, _, e)| matches!(e, Event::On { .. })).collect();
        assert_eq!(on.len(), 1, "{hz} Hz");
        assert!(!log.iter().any(|(_, _, e)| matches!(e, Event::Off(_))));
        let (at, pos, Event::On { t, line_ps, .. }) = on[0] else { unreachable!() };
        // Not before three checks: 120 ms and two more 40 ms apart.
        assert!(*at >= 3_000_000_000 + CONFIRM_NS + 2 * CONFIRM_GAP_NS, "believed at {at}");
        assert!(at - 3_000_000_000 < 300_000_000, "believed at {at}");
        assert_eq!(t.vtotal, p.vtotal());
        assert!(ppm(*line_ps, p.line_ps) < 200, "{line_ps} against {}", p.line_ps);
        assert!(pos.is_some());
        // From then on every read gives where the panel is.
        for (at, pos, _) in log.iter().filter(|(at2, _, _)| at2 > at) {
            let pos = pos.expect("a position once believed");
            let truth = p.rotated(*at);
            assert!(pos.line.abs_diff(truth) <= 1 || pos.line.abs_diff(truth) >= p.vtotal() - 1, "{} against {truth}", pos.line);
            assert_eq!(pos.vtotal, p.vtotal());
        }
        assert!(s.on());
    }
}

#[test]
fn a_counter_that_wraps_elsewhere_than_the_registers_say_is_refused() {
    // The registers say 2904 lines; the counter wraps at another line.
    for wrap in [2851, 2880, 2994, 1936, 1000] {
        for phase in [0u64, 1_000_000_000, 7_777_777_777] {
            let p = Panel { wrap: Some(wrap), phase_ps: phase, ..Panel::icnl(60) };
            let sim = Sim::new(p, 1_000_000_000);
            let mut s = Scanner::new();
            let log = drive(&sim, &mut s, 1_000_000_000, 3_000_000_000, 16_000_000);
            assert!(!log.iter().any(|(_, _, e)| matches!(e, Event::On { .. })), "wrap {wrap} believed");
            assert!(log.iter().any(|(_, _, e)| matches!(e, Event::Off(_))), "wrap {wrap} never refused");
            assert!(log.iter().all(|(_, p, _)| p.is_none()));
            assert!(s.refused());
        }
    }
}

#[test]
fn checks_after_a_long_quiet_start_again_and_preempted_reads_are_skipped() {
    let p = Panel { phase_ps: 42_000_000, ..Panel::icnl(60) };
    let sim = Sim::new(p, 1_000_000_000);
    let mut s = Scanner::new();
    assert_eq!(sim.step(&mut s), (None, Event::Nothing)); // the burst
    // Nothing for 5 s, then a read: too late to count frames by; again from it.
    sim.at(6_000_000_000);
    assert_eq!(sim.step(&mut s), (None, Event::Nothing));
    assert!(s.probing());
    // A read preempted between its two clock reads proves nothing either way.
    sim.at(6_200_000_000);
    sim.preempt.borrow_mut().push((6_200_000_100, 2_000_000));
    assert_eq!(sim.step(&mut s), (None, Event::Nothing));
    let log = drive(&sim, &mut s, 6_210_000_000, 6_700_000_000, 10_000_000);
    assert!(log.iter().any(|(_, _, e)| matches!(e, Event::On { .. })));
}

#[test]
fn a_counter_that_stops_gives_no_position_and_one_past_the_frame_is_a_misread() {
    let mut p = Panel::icnl(60);
    let sim = Sim::new(p, 1_000_000_000);
    let mut s = Scanner::new();
    drive(&sim, &mut s, 1_000_000_000, 1_500_000_000, 8_000_000);
    assert!(s.on());
    // The engine stops: the same line for longer than STALLED_NS.
    p.stuck = Some(1234);
    let sim2 = Sim::new(p, 2_000_000_000);
    let log = drive(&sim2, &mut s, 2_000_000_000, 2_020_000_000, 1_000_000);
    assert!(log.iter().skip(6).all(|(_, pos, _)| pos.is_none()));
    assert!(s.on());
    // A few misreads past the frame cost a read each; many give the beam up.
    p.stuck = Some(9999);
    let sim3 = Sim::new(p, 3_000_000_000);
    let log = drive(&sim3, &mut s, 3_000_000_000, 3_000_000_000 + 40 * 1_000_000, 1_000_000);
    assert!(log.iter().all(|(_, pos, _)| pos.is_none()));
    assert!(log.iter().any(|(_, _, e)| matches!(e, Event::Off(Refused::Range { .. }))));
    assert!(s.refused());
}

// ---- When to copy ----

#[test]
fn a_whole_screen_present_waits_while_the_beam_is_in_its_rows() {
    let t = timing(&Panel::icnl(60).regs()).unwrap();
    let (v, lead) = (t.vtotal, t.lead);
    assert_eq!(lead, 60);
    // The beam at row 800: wait until it is past row 1500 (y1 - 1600/16).
    assert!(!clear(800, v, lead, 0, 1600));
    assert_eq!(wait_lines(800, v, lead, 0, 1600), 700);
    // At row 1590 it leaves the rows before the copy could catch it.
    assert!(clear(1590, v, lead, 0, 1600));
    // In the front porch, far from the next frame's fetch: the blanking is free.
    assert!(clear(1700, v, lead, 0, 1600));
    // Free until MARGIN lines before the engine starts fetching the next
    // frame (`lead` lines before its row 0), not MARGIN before row 0.
    let last = v - lead - MARGIN as u32 - 1;
    assert!(clear(last, v, lead, 0, 1600));
    assert!(!clear(last + 1, v, lead, 0, 1600));
    // 100 lines before row 0, 40 before the fetch: a copy starting LATENCY
    // lines late would be read half written. (Margins from row 0 alone let it.)
    assert!(!clear(v - 100, v, lead, 0, 1600));
    assert!(beam_row(v - 100, v) + MARGIN < 0);
    assert_eq!(wait_lines(v - 100, v, lead, 0, 1600), 100 + 1500);
    // Row 0 being fetched: only rows past MARGIN may be copied ahead of it.
    assert!(!clear(v - 50, v, lead, 0, 1600));
    assert!(!clear(v - 50, v, lead, MARGIN as u32, 1600));
    assert!(clear(v - 50, v, lead, MARGIN as u32 + 1, 1600));
    // Above a band of rows, by more than MARGIN: copied ahead of the beam.
    assert!(clear(100, v, lead, 300, 400));
    assert!(!clear(250, v, lead, 300, 400));
    assert_eq!(wait_lines(250, v, lead, 300, 400), 394 - 250);
    // An empty present never waits.
    assert!(clear(800, v, lead, 900, 900));
}

#[test]
fn where_the_engine_fetches_never_goes_back_within_a_frame() {
    for (v, lead) in [(2904u32, 36u32), (2904, 60), (1936, 336)] {
        let mut last = i32::MIN;
        // From just after row 1599 (the frame's rows done) round to it again.
        for k in 0..v {
            let line = (ROWS + k) % v;
            let f = fetch_row(line, v, lead);
            assert!(f >= last, "{v} {lead}: line {line} fetch row {f} after {last}");
            last = f;
        }
        assert_eq!(fetch_row(v - lead, v, lead), 0);
        if v - lead > ROWS {
            assert_eq!(fetch_row(v - lead - 1, v, lead), -1);
        }
        assert_eq!(fetch_row(0, v, lead), 0);
        assert_eq!(fetch_row(1599, v, lead), 1599);
    }
}

/// The display engine as the copy rule must assume it: rows are sent from
/// line `vstart` of each frame; it fetches a row at most `buffered` rows ahead
/// of the one it sends, and starts fetching a frame `lead` lines before its
/// row 0, its first `buffered` rows then at once.
#[derive(Clone, Copy, Debug)]
struct Engine {
    vtotal: u32,
    vstart: u32,
    lead: u32,
    buffered: u32,
}

impl Engine {
    /// When row y of frame f is fetched (lines from line 0 of frame 0).
    fn fetched(&self, y: u32, f: i64) -> f64 {
        let at = if y < self.buffered { -(self.lead as f64) } else { (y - self.buffered) as f64 };
        f as f64 * self.vtotal as f64 + self.vstart as f64 + at
    }
}

/// The panel scanning the one buffer while a present's copy writes rows
/// y0..y1 into it, in lines of time. The present is asked for at `asked`; it
/// starts when `rule(line)` lets it (looking again after the lines to the
/// leave row, as the runtime's loop does with `wait_lines`), and its copy
/// writes its first row `latency` lines later, then `speed` rows a line.
/// Some(frames waited) if every frame shows the rows all old or all new;
/// None: a tear.
fn present(e: &Engine, asked: f64, y0: u32, y1: u32, speed: f64, latency: f64, rule: Option<&dyn Fn(u32) -> bool>) -> Option<f64> {
    let v = e.vtotal as f64;
    let rot = |t: f64| ((t - e.vstart as f64).rem_euclid(v)) as u32;
    let mut start = asked;
    if let Some(rule) = rule {
        for _ in 0..8 {
            let line = rot(start);
            if rule(line) {
                break;
            }
            start += (leave_row(y0, y1) - beam_row(line, e.vtotal)).max(1) as f64;
        }
        assert!(rule(rot(start)));
    }
    let first = start + latency;
    let written = |y: u32| first + (y - y0) as f64 / speed;
    let f0 = (first / v).floor() as i64 - 1;
    for f in f0..f0 + 4 {
        let new = (y0..y1).filter(|&y| written(y) <= e.fetched(y, f)).count();
        if new != 0 && new != (y1 - y0) as usize {
            return None;
        }
    }
    Some((start - asked) / v)
}

/// Today's rule (`clear`, `wait_lines`) for an engine.
fn the_rule(e: Engine, y0: u32, y1: u32) -> impl Fn(u32) -> bool {
    move |line| {
        let ok = clear(line, e.vtotal, e.lead, y0, y1);
        // wait_lines agrees: zero exactly when clear, else the lines to the leave row.
        assert_eq!(wait_lines(line, e.vtotal, e.lead, y0, y1) == 0, ok);
        ok
    }
}

/// A small deterministic generator for the trials.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        self.next() % n
    }
}

#[test]
fn a_present_the_rule_lets_start_never_tears() {
    let mut rng = Rng(0x9e37_79b9_7f4a_7c15);
    let mut worst = 0.0f64;
    // The three panels at 60 Hz, fetching from the sync pulse or with 24
    // lines of programmable fetch (or FETCH_GUESS), and 90 Hz.
    let engines = [
        Engine { vtotal: 2904, vstart: 36, lead: 36, buffered: 32 },
        Engine { vtotal: 2904, vstart: 36, lead: 60, buffered: 32 },
        Engine { vtotal: 2904, vstart: 36, lead: 36 + FETCH_GUESS, buffered: 32 },
        Engine { vtotal: 2851, vstart: 19, lead: 43, buffered: 32 },
        Engine { vtotal: 2994, vstart: 32, lead: 56, buffered: 32 },
        Engine { vtotal: 1936, vstart: 36, lead: 60, buffered: 32 },
    ];
    for e in engines {
        for speed in [1.2, 2.0, 3.7, 8.0, 16.0] {
            for latency in [0.0, 20.0, 40.0, LATENCY as f64] {
                for _ in 0..1000 {
                    let (y0, y1) = match rng.below(4) {
                        0 => (0, 1600),
                        1 => (0, 64 + rng.below(1536) as u32),
                        _ => {
                            let a = rng.below(1599) as u32;
                            (a, a + 1 + rng.below((1600 - a) as u64) as u32)
                        }
                    };
                    let asked = rng.below(e.vtotal as u64 * 1000) as f64 / 1000.0 + 10.0 * e.vtotal as f64;
                    let rule = the_rule(e, y0, y1);
                    let waited = present(&e, asked, y0, y1, speed, latency, Some(&rule))
                        .unwrap_or_else(|| panic!("tear: {e:?} speed {speed} latency {latency} rows {y0}..{y1} asked {asked}"));
                    assert!(waited <= 1.0, "waited {waited} frames");
                    worst = worst.max(waited);
                }
            }
        }
    }
    assert!(worst > 0.3, "the rule never made a present wait ({worst})");
}

#[test]
fn a_margin_from_row_0_alone_tears_the_top_rows_the_engine_fetches_early() {
    // The rule without the engine's early fetch (margins counted from row 0,
    // as before): a whole-screen copy let start late in the blanking is read
    // half written when it starts LATENCY lines late and the engine fetches
    // 24 lines of front porch ahead. Today's rule, the same presents: none.
    let e = Engine { vtotal: 2904, vstart: 36, lead: 60, buffered: 32 };
    let from_row_0 = |line: u32| beam_row(line, e.vtotal) >= leave_row(0, 1600) || beam_row(line, e.vtotal) + MARGIN < 0;
    let mut rng = Rng(4242);
    let (mut old, mut now) = (0, 0);
    for _ in 0..1000 {
        // Asked in the last 200 lines before row 0.
        let asked = 10.0 * 2904.0 + 36.0 - 200.0 + rng.below(200_000) as f64 / 1000.0;
        old += present(&e, asked, 0, 1600, 3.7, LATENCY as f64, Some(&from_row_0)).is_none() as u32;
        now += present(&e, asked, 0, 1600, 3.7, LATENCY as f64, Some(&the_rule(e, 0, 1600))).is_none() as u32;
    }
    assert!(old >= 50, "{old} of 1000 tore by the old margins");
    assert_eq!(now, 0);
}

#[test]
fn without_the_rule_whole_screen_presents_tear_often() {
    // The control: today's fogona (no beam) copies at once. A copy begun
    // while the panel is sent its rows (55 % of a 60 Hz frame here) tears
    // unless it starts behind the beam late enough: about 40 % of them.
    let e = Engine { vtotal: 2904, vstart: 36, lead: 36, buffered: 32 };
    let mut rng = Rng(12345);
    let mut tears = 0;
    for _ in 0..1000 {
        let asked = rng.below(2904 * 1000) as f64 / 1000.0 + 29040.0;
        if present(&e, asked, 0, 1600, 3.7, 20.0, None).is_none() {
            tears += 1;
        }
    }
    assert!(tears > 300, "{tears} of 1000 tore");
}

// ---- Frames ----

#[test]
fn frames_are_counted_from_the_beam_and_never_go_back() {
    let p = Panel { phase_ps: 5_000_000_000, ..Panel::icnl(60) };
    let period = p.period_ns();
    let (mut frame, mut frame_ns) = (0u64, 0u64);
    // The clock counted first (as QEMU's grid), then the beam takes over.
    clock_step(&mut frame, &mut frame_ns, 16_666_667, 2_000_000_000);
    assert_eq!((frame, frame_ns), (119, 119 * 16_666_667));
    let mut rng = Rng(7);
    let mut t = 2_000_000_000u64;
    let mut fresh = true;
    let (mut last_frame, mut last_ns) = (frame, frame_ns);
    let mut base: Option<i64> = None;
    for _ in 0..5000 {
        t += 100_000 + rng.below(40_000_000);
        let truth = p.lines(t);
        let line = ((truth % p.vtotal() as u64 + p.vtotal() as u64 - p.vstart() as u64) % p.vtotal() as u64) as u32;
        let pos = Pos { line, vtotal: p.vtotal(), line_ps: p.line_ps, lead: 60, at: t };
        frame_step(&mut frame, &mut frame_ns, &pos, fresh);
        fresh = false;
        assert!(frame >= last_frame && frame_ns >= last_ns);
        (last_frame, last_ns) = (frame, frame_ns);
        // The frame whose row 0 began last, by the panel.
        let row0 = (truth + p.vtotal() as u64 - p.vstart() as u64) / p.vtotal() as u64 - 1;
        let b = *base.get_or_insert(frame as i64 - row0 as i64);
        assert_eq!(frame as i64 - row0 as i64, b, "a frame lost or counted twice");
        // When its row 0 began, within a line (once the beam counted one:
        // the clock's last frame may stand until the beam's next).
        if frame > 119 {
            let phase_lines = p.phase_ps / p.line_ps;
            let true_start = ((row0 * p.vtotal() as u64 + p.vstart() as u64 - phase_lines) as u128 * p.line_ps as u128 / 1000) as i128;
            assert!((frame_ns as i128 - true_start).abs() < 7_000, "{frame_ns} against {true_start}");
        }
    }
    let _ = period;
}

#[test]
fn the_clock_counts_as_qemus_grid_did() {
    let (mut frame, mut frame_ns) = (0, 0);
    for now in [0, 5, 16_666_667, 16_666_668, 50_000_000, 1_000_000_000] {
        clock_step(&mut frame, &mut frame_ns, 16_666_667, now);
        assert_eq!(frame, now / 16_666_667);
        assert_eq!(frame_ns, frame * 16_666_667);
    }
}

// ---- Display's cache over scanout ----

#[test]
fn rows_touched_are_swept_when_the_gpu_writes_them() {
    use scanout_cache::{Touched, BAND, STRAY};
    let sweep = |c: &mut Touched, y0, y1| c.swept(y0, y1).collect::<Vec<_>>();
    let mut c = Touched::new();
    assert_eq!(sweep(&mut c, 0, 1600), vec![]);
    // The band, then a whole-screen copy: the band's rows and their strays
    // (whole bands of BAND rows), and nothing is left.
    c.add(0, 72);
    assert_eq!(sweep(&mut c, 0, 1600), vec![(0, (72 + STRAY).next_multiple_of(BAND))]);
    assert!(c.is_empty());
    // A copy beside what was touched sweeps nothing and keeps it.
    c.add(800, 820);
    assert_eq!(sweep(&mut c, 0, 700), vec![]);
    assert!(c.holds(800 - STRAY) && c.holds(820 + STRAY - 1));
    // The top of it swept: the bands it covers whole are forgotten, the one
    // it covers in part stays.
    assert_eq!(sweep(&mut c, 700, 810), vec![(784, 810)]);
    assert!(!c.holds(784) && c.holds(800) && c.holds(820));
    // Rows touched far apart are swept apart, never every row between them.
    let mut c = Touched::new();
    c.add(0, 72);
    c.add(1500, 1600);
    assert_eq!(sweep(&mut c, 0, 1600), vec![(0, 96), (1472, 1600)]);
    assert!(c.is_empty());
}

#[test]
fn a_touch_at_the_foot_of_the_screen_leaves_nothing_no_copy_sweeps() {
    // Touched rows reach past the screen's last (y1 + STRAY): kept, they
    // would join every later touch at the top into a sweep of the whole
    // screen after every copy (about 72k lines a frame on the phone).
    use scanout_cache::Touched;
    let mut c = Touched::new();
    c.add(1590, 1600);
    assert_eq!(c.swept(0, 1600).collect::<Vec<_>>(), vec![(1568, 1600)]);
    assert!(c.is_empty());
    for _ in 0..3 {
        c.add(0, 72);
        let rows: u32 = c.swept(64, 1600).map(|(a, b)| b - a).sum();
        assert!(rows <= 32, "{rows} rows swept for the band");
    }
}

#[test]
fn no_row_that_may_be_cached_escapes_a_gpu_copy_over_it() {
    use scanout_cache::{Touched, STRAY};
    let mut rng = Rng(99);
    let mut c = Touched::new();
    // Rows that may have a line in Display's cache (the model): touched or
    // within STRAY of a touch, and not swept since.
    let mut maybe = vec![false; 1600];
    let mut swept_rows = 0u64;
    for _ in 0..20_000 {
        if rng.below(2) == 0 {
            let y0 = rng.below(1600) as u32;
            let y1 = (y0 + 1 + rng.below(200) as u32).min(1600);
            c.add(y0, y1);
            for y in y0.saturating_sub(STRAY)..(y1 + STRAY).min(1600) {
                maybe[y as usize] = true;
            }
        } else {
            let y0 = rng.below(1600) as u32;
            let y1 = (y0 + 64 + rng.below(1600) as u32).min(1600);
            let mut swept = vec![false; 1600];
            let mut last = 0;
            for (s0, s1) in c.swept(y0, y1) {
                assert!(y0 <= s0 && s0 < s1 && s1 <= y1 && s0 >= last, "run {s0}..{s1} of {y0}..{y1}");
                last = s1;
                swept[s0 as usize..s1 as usize].fill(true);
                swept_rows += (s1 - s0) as u64;
            }
            for y in y0..y1 {
                if maybe[y as usize] {
                    assert!(swept[y as usize], "row {y} may be cached and was not swept");
                    maybe[y as usize] = false;
                }
            }
            // What the sweeper still keeps covers what may be cached.
            for (y, &m) in maybe.iter().enumerate() {
                assert!(!m || c.holds(y as u32), "row {y} may be cached but is not kept");
            }
        }
    }
    assert!(swept_rows > 0);
}

// ---- The runtime's surfaces: which rows may be only in its cache ----

#[test]
fn display_is_told_a_surface_is_in_memory_only_when_every_row_of_it_is() {
    use surface_clean::{gpu_sized, Unclean};
    // At start nothing is known: neither surface may be said to be in memory.
    let mut u = Unclean::new(1600);
    assert!(!u.is_clean(0) && !u.is_clean(1));
    let mut rng = Rng(2024);
    // The model: rows of each surface written by the processor and not yet
    // cleaned (at start: all, as for Unclean), and whether the GPU owns it.
    let mut dirty = [vec![true; 1600], vec![true; 1600]];
    let mut gpu = [false; 2];
    let mut back = 0usize;
    let (mut said, mut cleaned) = (0, 0);
    for _ in 0..50_000 {
        match rng.below(8) {
            // The processor writes rows (a frame's, or rows carried over):
            // a GPU-owned surface is cleaned and invalidated whole first (`target`).
            0..=3 => {
                if gpu[back] {
                    gpu[back] = false;
                    dirty[back].fill(false);
                    u.all_clean(back);
                }
                let y0 = rng.below(1600) as u32;
                let y1 = (y0 + 1 + rng.below(400) as u32).min(1600);
                dirty[back][y0 as usize..y1 as usize].fill(true);
                u.dirtied(back, y0, y1);
            }
            // The GPU takes the surface (`target_gpu`): cleaned whole, then
            // its writes go to memory.
            4 => {
                gpu[back] = true;
                dirty[back].fill(false);
                u.all_clean(back);
            }
            // A cache line written back on its own: one row less to clean.
            5 => {
                let y = rng.below(1600) as usize;
                dirty[back][y] = false;
            }
            // A frame handed over (`clear_of` then `show_with_flags`): cleaned
            // first when Display will copy it with the GPU.
            _ => {
                let (x0, x1) = if rng.below(3) == 0 { (rng.below(700) as u32, 720) } else { (0, 720) };
                let y0 = rng.below(1600) as u32;
                let y1 = (y0 + 1 + rng.below(1600) as u32).min(1600);
                if gpu_sized(x0, y0, x1, y1, 720) {
                    if let Some((a, b)) = u.take(back) {
                        dirty[back][a as usize..b as usize].fill(false);
                        cleaned += 1;
                    }
                    assert!(u.is_clean(back));
                }
                if u.is_clean(back) {
                    said += 1;
                    let left = dirty[back].iter().position(|&d| d);
                    assert_eq!(left, None, "surface {back} said in memory with row {left:?} only in a cache");
                }
                back = 1 - back;
            }
        }
    }
    assert!(said > 1000 && cleaned > 1000, "said {said}, cleaned {cleaned}");
    // Display copies narrow or short frames by the processor: no clean for them.
    assert!(gpu_sized(0, 0, 720, 1600, 720) && gpu_sized(0, 100, 720, 164, 720));
    assert!(!gpu_sized(0, 100, 720, 163, 720) && !gpu_sized(1, 0, 720, 1600, 720) && !gpu_sized(0, 0, 719, 1600, 720));
}

// ---- Costs on this Mac (ignored: `intf_beam --ignored --nocapture`) ----

#[cfg(target_arch = "aarch64")]
unsafe fn maintain(a: usize, end: usize, invalidate: bool) {
    let mut a = a & !63;
    while a < end {
        if invalidate {
            core::arch::asm!("dc civac, {0}", in(reg) a);
        } else {
            core::arch::asm!("dc cvac, {0}", in(reg) a);
        }
        a += 64;
    }
    core::arch::asm!("dsb sy");
}

#[test]
#[ignore]
fn costs_on_this_mac() {
    use std::hint::black_box;
    use std::time::Instant;
    let per = |n: u32, t: Instant| t.elapsed().as_nanos() as f64 / n as f64;
    // The beam read once believed (the register read itself is the phone's: ~0.1-0.3 us of bus).
    let p = Panel::icnl(60);
    let sim = Sim::new(p, 1_000_000_000);
    let mut s = Scanner::new();
    drive(&sim, &mut s, 1_000_000_000, 1_400_000_000, 8_000_000);
    assert!(s.on());
    let n = 1_000_000;
    let t = Instant::now();
    for _ in 0..n {
        black_box(sim.step(&mut s));
    }
    println!("Scanner::step, believed (model register): {:.1} ns", per(n, t));
    let t = Instant::now();
    let mut acc = 0u32;
    for i in 0..n {
        let line = i % 2904;
        acc = acc.wrapping_add(clear(black_box(line), 2904, 60, 0, 1600) as u32 + wait_lines(line, 2904, 60, 200, 900));
    }
    black_box(acc);
    println!("clear + wait_lines: {:.1} ns", per(n, t));
    let (mut f, mut fns) = (0u64, 0u64);
    let t = Instant::now();
    for i in 0..n as u64 {
        let pos = Pos { line: (i * 37 % 2904) as u32, vtotal: 2904, line_ps: 5_739_210, lead: 60, at: 1_000_000_000 + i * 1_000 };
        frame_step(&mut f, &mut fns, black_box(&pos), false);
    }
    black_box((f, fns));
    println!("frame_step: {:.1} ns", per(n, t));
    // Display's bookkeeping a frame: the band's rows cleaned (one add a row),
    // then a whole-screen GPU copy's sweep worked out (not the sweep itself).
    let t = Instant::now();
    let mut swept = 0u32;
    for _ in 0..n / 100 {
        let mut c = scanout_cache::Touched::new();
        for y in 0..72 {
            c.add(black_box(y), y + 1);
        }
        swept += c.swept(black_box(0), 1600).map(|(a, b)| b - a).sum::<u32>();
    }
    black_box(swept);
    println!("Touched: 72 rows added and a whole-screen sweep worked out: {:.1} ns", per(n / 100, t));
    let t = Instant::now();
    let mut u = surface_clean::Unclean::new(1600);
    let mut said = 0u32;
    for i in 0..n {
        u.dirtied((i & 1) as usize, black_box(i % 1500), i % 1500 + 100);
        if surface_clean::gpu_sized(0, i % 1500, 720, i % 1500 + 100, 720) {
            said += u.take((i & 1) as usize).is_some() as u32 + u.is_clean((i & 1) as usize) as u32;
        }
    }
    black_box(said);
    println!("Unclean: a write, a frame's take and the word: {:.1} ns", per(n, t));
    let t = Instant::now();
    let mut burst_cost = 0;
    for _ in 0..10 {
        let sim = Sim::new(p, 1_000_000_000);
        let tm = timing(&p.regs()).unwrap();
        burst_cost += burst(&tm, &mut sim.r(), &mut sim.now(), BURST_NS).unwrap().samples;
    }
    println!("burst (model clock, 4 ms of model time): {:.0} us of this Mac, {} reads", per(10, t) / 1000.0, burst_cost / 10);
    #[cfg(target_arch = "aarch64")]
    unsafe {
        // Scanout-sized buffer: rows written then cleaned (Display's `clean`), a whole screen's
        // clean (the runtime's `clean_back` of a full frame), one row's, and a row's copy (`put_row`).
        let mut buf = vec![0u32; 720 * 1600 + 16];
        let a = buf.as_mut_ptr() as usize;
        let end = a + 720 * 1600 * 4;
        let rounds = 50;
        let t = Instant::now();
        for r in 0..rounds {
            buf[..720 * 1600].fill(r);
            maintain(a, end, true);
        }
        let fill_civac = per(rounds, t);
        let t = Instant::now();
        for r in 0..rounds {
            buf[..720 * 1600].fill(r);
        }
        let fill = per(rounds, t);
        println!("whole screen written: {:.0} us; its clean+invalidate after: {:.0} us", fill / 1000.0, (fill_civac - fill) / 1000.0);
        let t = Instant::now();
        for _ in 0..rounds {
            maintain(a, end, false);
        }
        println!("whole screen clean (lines already clean): {:.0} us", per(rounds, t) / 1000.0);
        let src = vec![7u32; 720];
        let n = 200_000;
        let t = Instant::now();
        for i in 0..n {
            let y = (i % 1600) as usize;
            buf[y * 720..y * 720 + 720].copy_from_slice(black_box(&src));
            maintain(a + y * 2880, a + y * 2880 + 2880, true);
        }
        println!("a row written and cleaned+invalidated: {:.0} ns", per(n, t));
        let t = Instant::now();
        for i in 0..n {
            let y = (i % 1600) as usize;
            maintain(a + y * 2880, a + y * 2880 + 2880, true);
        }
        println!("a row's clean+invalidate, nothing cached: {:.0} ns", per(n, t));
    }
}
