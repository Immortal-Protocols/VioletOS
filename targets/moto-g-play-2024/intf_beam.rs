//! The Moto G Play 2024's beam: the line of its frame the display engine is
//! sending the panel now, read from the DSI timing engine (SM6225 "khaje"
//! MDSS, DPU INTF_1). The Open Runtime holds a present whose rows contain the
//! beam (runtime/open/scanout.rs), as the Moto G Pure does with DISP_RDMA0,
//! and Display reads it for its own prints (services/display/process.rs
//! `scan_line`). Nothing here writes a register.
//!
//! Where it is. The stock device tree (vendor_boot of
//! U1TFS34.100-35-14-1-21, "Qualcomm Technologies, Inc. Khaje SoC"):
//! qcom,mdss_mdp reg <0x05e00000 0x8f030>, qcom,sde-intf-off <0x0 0x6b800>,
//! qcom,sde-intf-type "none" "dsi", and dsi_ctrl0's mdp_intf_base
//! 0x05e6b800. The supervisor maps the page 0x05e6b000 read-only
//! (fogona_supervisor.h, FOGONA_BEAM). The registers are msm's
//! dpu_hw_intf.c / sde_hw_intf.c: LINE_COUNT counts lines from the start of
//! the vertical sync pulse (dpu_encoder_vsync_time, get_frame_count), so the
//! panel's row 0 is line vsync pulse + back porch, which DISPLAY_V_START_F0
//! holds (times the pixel clocks of a line, HSYNC_CTL's top half).
//!
//! The panel (dtbo): video mode, 720 x 1600, 60 Hz with a dynamic 90 Hz made
//! by shortening the vertical front porch. icnl9916c (Tianma, the Chipone
//! touch controller's panel): pulse 4 + back porch 32 + 1600 + front porch
//! 1268 = 2904 lines; nt36528 (CSOT) 2851; ili9883c (TXD) 2994. So the panel
//! is sent rows 0..1599 in about 9.2 ms and then blanks for about 7.5 ms at
//! 60 Hz (1.7 ms at 90 Hz): a frame copied in the blanking never tears, so
//! long as it is written before the engine starts fetching the next frame,
//! at the sync pulse's start or, with programmable fetch, earlier in the
//! front porch (`Timing::lead`, `fetch_row`).
//!
//! Before it is believed: the timing registers must describe a running
//! engine with 1600 rows, the counter must count at a frame period of 6 to 25
//! ms through a 4 ms burst of reads, and three later reads (120 ms to 1 s on)
//! must land where that rate and the registers' lines-a-frame say, within
//! 0.6 %: a wrong wrap point drifts by its error every frame. Until then, and
//! if any of it fails, callers keep today's behaviour (`Scanner::step` gives
//! no position).

/// INTF_1's page, and where INTF_1 starts in it.
pub const PAGE_PA: u32 = 0x05e6_b000;
pub const INTF_IN_PAGE: usize = 0x800;
/// Rows of the panel.
pub const ROWS: u32 = 1600;

/// INTF register offsets (msm DPU dpu_hw_intf.c, SDE sde_hw_intf.c).
pub mod reg {
    pub const TIMING_ENGINE_EN: usize = 0x000;
    pub const CONFIG: usize = 0x004;
    pub const HSYNC_CTL: usize = 0x008;
    pub const VSYNC_PERIOD_F0: usize = 0x00c;
    pub const VSYNC_PULSE_WIDTH_F0: usize = 0x014;
    pub const DISPLAY_V_START_F0: usize = 0x01c;
    pub const DISPLAY_V_END_F0: usize = 0x024;
    pub const HSYNC_SKEW: usize = 0x04c;
    /// Bit 0 counts frames, bit 1 lines (the kernel writes 0x3 when it sets
    /// the timing up).
    pub const FRAME_LINE_COUNT_EN: usize = 0x0a8;
    pub const FRAME_COUNT: usize = 0x0ac;
    pub const LINE_COUNT: usize = 0x0b0;
    /// Programmable fetch (INTF_CONFIG bit 31): the pixel clock, from the
    /// sync pulse's start, at which the engine starts fetching the next
    /// frame, in its front porch (dpu_encoder_phys_vid
    /// programmable_fetch_config: (vtotal - lines) * htotal + 1).
    pub const PROG_FETCH_START: usize = 0x170;
}

/// The registers as read once, for the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Regs {
    pub en: u32,
    pub config: u32,
    pub hsync: u32,
    pub vperiod: u32,
    pub vpulse: u32,
    pub vstart: u32,
    pub vend: u32,
    pub skew: u32,
    pub count_en: u32,
    pub frame: u32,
    pub line: u32,
    pub fetch_start: u32,
}

impl Regs {
    pub fn read(r: &mut impl FnMut(usize) -> u32) -> Regs {
        Regs {
            en: r(reg::TIMING_ENGINE_EN),
            config: r(reg::CONFIG),
            hsync: r(reg::HSYNC_CTL),
            vperiod: r(reg::VSYNC_PERIOD_F0),
            vpulse: r(reg::VSYNC_PULSE_WIDTH_F0),
            vstart: r(reg::DISPLAY_V_START_F0),
            vend: r(reg::DISPLAY_V_END_F0),
            skew: r(reg::HSYNC_SKEW),
            count_en: r(reg::FRAME_LINE_COUNT_EN),
            frame: r(reg::FRAME_COUNT),
            line: r(reg::LINE_COUNT),
            fetch_start: r(reg::PROG_FETCH_START),
        }
    }
}

/// The frame as the timing engine sends it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Timing {
    /// Pixel clocks a line.
    pub htotal: u32,
    /// Lines a frame, blanking included.
    pub vtotal: u32,
    /// The line row 0 is sent on (vsync pulse + back porch).
    pub vstart: u32,
    /// The frame counter counts too (FRAME_LINE_COUNT_EN bit 0).
    pub frames: bool,
    /// Programmable fetch: the engine reads ahead of the line it sends.
    pub fetch: bool,
    /// Lines before row 0 at which the engine starts fetching the frame's
    /// rows from memory: at the sync pulse's start (`vstart` lines before),
    /// or, with programmable fetch, that much earlier still, in the front
    /// porch. From then on row 0 is being read: a copy over the top rows
    /// must have written them before.
    pub lead: u32,
}

/// Front-porch lines assumed fetched in when the engine says it fetches
/// early (INTF_CONFIG bit 31) but PROG_FETCH_START gives no line of the front
/// porch: more than the 24 msm's DPU asks for on this chip.
pub const FETCH_GUESS: u32 = 64;

/// Why the beam is not believed (logged once).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refused {
    /// The timing engine is off.
    Off { en: u32 },
    /// The line counter is not counting (FRAME_LINE_COUNT_EN bit 1 clear).
    NotCounting { count_en: u32 },
    /// HSYNC_CTL makes no line of a 720-pixel panel.
    Hsync { ctl: u32 },
    /// VSYNC_PERIOD_F0 makes no frame of 1600 rows.
    Vsync { period: u32 },
    /// The display start and end lines are not 1600 rows apart.
    Rows { first: u32, last: u32 },
    /// The counter did not move.
    Stuck { line: u32 },
    /// A line past the frame's end.
    Range { line: u32 },
    /// The counter went back without wrapping at the frame's end.
    Backwards { from: u32, to: u32 },
    /// The counter's rate makes no frame of 6 to 25 ms (40 to 166 Hz).
    Rate { period_ns: u64 },
    /// Later reads were not where the rate and the frame's lines said: the
    /// counter does not wrap where the registers say (parts per million).
    Drift { ppm: u64 },
    /// The clock gave no undisturbed reads to measure with.
    Clock,
}

/// The refusal as the log says it, in the derived Debug's words: written by hand because
/// printing with the derived one links core's struct builders (2 KiB) into the Open Runtime,
/// whose catalog has a fixed window on the handset.
impl core::fmt::Display for Refused {
    fn fmt(&self, f: &mut core::fmt::Formatter) -> core::fmt::Result {
        match *self {
            Refused::Off { en } => write!(f, "Off {{ en: {en} }}"),
            Refused::NotCounting { count_en } => write!(f, "NotCounting {{ count_en: {count_en} }}"),
            Refused::Hsync { ctl } => write!(f, "Hsync {{ ctl: {ctl} }}"),
            Refused::Vsync { period } => write!(f, "Vsync {{ period: {period} }}"),
            Refused::Rows { first, last } => write!(f, "Rows {{ first: {first}, last: {last} }}"),
            Refused::Stuck { line } => write!(f, "Stuck {{ line: {line} }}"),
            Refused::Range { line } => write!(f, "Range {{ line: {line} }}"),
            Refused::Backwards { from, to } => write!(f, "Backwards {{ from: {from}, to: {to} }}"),
            Refused::Rate { period_ns } => write!(f, "Rate {{ period_ns: {period_ns} }}"),
            Refused::Drift { ppm } => write!(f, "Drift {{ ppm: {ppm} }}"),
            Refused::Clock => f.write_str("Clock"),
        }
    }
}

/// The registers describe a running engine sending 1600 rows.
pub fn timing(g: &Regs) -> Result<Timing, Refused> {
    if g.en & 1 == 0 {
        return Err(Refused::Off { en: g.en });
    }
    // (10 Dec, on the phone: FRAME_LINE_COUNT_EN reads 0 before and after it is written with 3, the
    // supervisor's write at boot and Display's alike, so every write went out with no beam to race and
    // fast scrolling tore) the enable is not read back on this engine: whether the line counter counts
    // is what the burst and the probing find out (Stuck, Rate, Drift), not this bit
    let _ = Refused::NotCounting { count_en: g.count_en };
    let htotal = g.hsync >> 16;
    if htotal <= 720 || htotal > 8192 || g.hsync & 0xffff >= htotal {
        return Err(Refused::Hsync { ctl: g.hsync });
    }
    if g.vperiod % htotal != 0 {
        return Err(Refused::Vsync { period: g.vperiod });
    }
    let vtotal = g.vperiod / htotal;
    if vtotal <= ROWS || vtotal > 4 * ROWS {
        return Err(Refused::Vsync { period: g.vperiod });
    }
    let skew = g.skew;
    if skew >= htotal || g.vstart < skew || g.vend + 1 < skew {
        return Err(Refused::Rows { first: g.vstart, last: g.vend });
    }
    // display_v_start = (pulse + back porch) * htotal + skew;
    // display_v_end = (vtotal - front porch) * htotal + skew - 1.
    let first = (g.vstart - skew) / htotal;
    let last = (g.vend + 1 - skew).div_ceil(htotal);
    if last.wrapping_sub(first) != ROWS || last > vtotal {
        return Err(Refused::Rows { first, last });
    }
    let fetch = g.config >> 31 != 0;
    // Programmable fetch starts on a line of the front porch (last..=vtotal,
    // counted from the sync pulse's start): that many lines before the pulse.
    let early = if !fetch {
        0
    } else {
        let at = g.fetch_start / htotal;
        if g.fetch_start != 0 && (last..=vtotal).contains(&at) { vtotal - at } else { FETCH_GUESS }
    };
    let lead = (first + early).min(vtotal - ROWS);
    Ok(Timing { htotal, vtotal, vstart: first, frames: g.count_en & 1 != 0, fetch, lead })
}

impl Timing {
    /// The line rotated so that 0 is row 0's: rows 0..1600, then the
    /// blanking up to vtotal (front porch, sync pulse, back porch). None: a
    /// line past the frame (the counter may run 1..=vtotal).
    pub fn rotate(&self, raw: u32) -> Option<u32> {
        if raw > self.vtotal + 1 {
            return None;
        }
        let raw = raw.min(self.vtotal - 1);
        Some((raw + self.vtotal - self.vstart) % self.vtotal)
    }

    /// The frame period for a line of `line_ps` picoseconds.
    pub fn period_ns(&self, line_ps: u64) -> u64 {
        self.vtotal as u64 * line_ps / 1000
    }
}

/// One read of the counter between two of the clock.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    pub t: u64,
    pub line: u32,
    /// How long the read took: preempted reads are not measured with.
    pub spread: u64,
}

/// Reads longer than this (preempted) are not used to measure the rate.
pub const STEADY_NS: u64 = 20_000;

pub fn sample(r: &mut impl FnMut(usize) -> u32, now: &mut impl FnMut() -> u64) -> Sample {
    let a = now();
    let line = r(reg::LINE_COUNT);
    let b = now();
    Sample { t: a + (b.saturating_sub(a)) / 2, line, spread: b.saturating_sub(a) }
}

/// What a burst of reads measured: from line `l0` at `t0`, `lines` lines in
/// all at `line_ps` picoseconds a line.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Calib {
    pub t0: u64,
    pub l0: u32,
    pub line_ps: u64,
    pub lines: u64,
    pub samples: u32,
    pub wraps: u32,
    /// The frame counter moved with the wraps.
    pub frames: bool,
}

/// How long the first burst reads the counter.
pub const BURST_NS: u64 = 4_000_000;
/// Two reads further apart than this (the reader was preempted) may hide a
/// whole frame: the burst measures again from the later one.
pub const BURST_GAP_NS: u64 = 500_000;

/// An undisturbed read, after at most 64 tries.
fn steady(r: &mut impl FnMut(usize) -> u32, now: &mut impl FnMut() -> u64) -> Option<Sample> {
    (0..64).map(|_| sample(r, now)).find(|s| s.spread < STEADY_NS)
}

/// Read the counter for `span` ns as fast as it goes: it must stay inside
/// the frame, go forward (wrapping only by going back more than half a
/// frame) and count at a plausible frame period. Spins `span` (bounded: 3 x
/// span).
pub fn burst(t: &Timing, r: &mut impl FnMut(usize) -> u32, now: &mut impl FnMut() -> u64, span: u64) -> Result<Calib, Refused> {
    let Some(mut first) = steady(r, now) else { return Err(Refused::Clock) };
    if first.line > t.vtotal + 1 {
        return Err(Refused::Range { line: first.line });
    }
    let mut deadline = first.t + 3 * span;
    let mut f0 = r(reg::FRAME_COUNT);
    let (mut prev, mut prev_t, mut lines, mut wraps, mut samples) = (first.line, first.t, 0u64, 0u32, 1u32);
    let mut restarts = 0;
    // The latest undisturbed read: where the measure ends.
    let mut end: Option<(u64, u64)> = None;
    loop {
        let s = sample(r, now);
        samples = samples.saturating_add(1);
        if s.line > t.vtotal + 1 {
            return Err(Refused::Range { line: s.line });
        }
        if s.t.saturating_sub(prev_t) > BURST_GAP_NS || s.spread >= BURST_GAP_NS {
            // Preempted: how many frames went by is not known. Again from
            // here (a few times: a reader preempted that often measures
            // another time, `Scanner::step`).
            restarts += 1;
            if restarts > 4 {
                return Err(Refused::Clock);
            }
            let Some(again) = steady(r, now) else { return Err(Refused::Clock) };
            first = again;
            deadline = first.t + 3 * span;
            f0 = r(reg::FRAME_COUNT);
            (prev, prev_t, lines, wraps, end) = (first.line, first.t, 0, 0, None);
            continue;
        }
        if s.line >= prev {
            lines += (s.line - prev) as u64;
        } else if prev - s.line > t.vtotal / 2 {
            // From the frame's end to its start.
            wraps += 1;
            lines += (t.vtotal.saturating_sub(prev) + s.line) as u64;
        } else {
            return Err(Refused::Backwards { from: prev, to: s.line });
        }
        (prev, prev_t) = (s.line, s.t);
        if s.spread < STEADY_NS {
            end = Some((s.t, lines));
            if s.t.saturating_sub(first.t) >= span {
                break;
            }
        }
        if s.t >= deadline || samples >= 4_000_000 {
            match end {
                Some((te, _)) if te.saturating_sub(first.t) >= span / 2 => break,
                _ => return Err(Refused::Clock),
            }
        }
    }
    let Some((te, lines)) = end else { return Err(Refused::Clock) };
    if lines < 32 {
        return Err(Refused::Stuck { line: first.line });
    }
    let line_ps = (te - first.t) * 1000 / lines;
    let period_ns = t.period_ns(line_ps);
    if !(6_000_000..=25_000_000).contains(&period_ns) {
        return Err(Refused::Rate { period_ns });
    }
    let f1 = r(reg::FRAME_COUNT);
    Ok(Calib { t0: first.t, l0: first.line, line_ps, lines, samples, wraps, frames: wraps > 0 && f1 != f0 })
}

/// A later read checks the burst's rate against the frame's length.
pub const CONFIRM_NS: u64 = 120_000_000;
/// Later than this the frames since the burst are no longer certain: the
/// check starts again from a fresh read.
pub const CONFIRM_MAX_NS: u64 = 1_000_000_000;
pub const CONFIRM_PPM: u64 = 6_000;
/// Checks that must agree, each at least this far apart.
pub const CONFIRMS: u32 = 3;
pub const CONFIRM_GAP_NS: u64 = 40_000_000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Confirm {
    /// Too soon after the burst (or too long: start again).
    Early,
    TooLate,
    /// Where it should be: the rate over the whole time since.
    Good { line_ps: u64 },
    Bad { ppm: u64 },
}

/// The counter reads `raw` at `now`: is that where the burst's rate and
/// the frame's lines put it? The whole lines since the burst are the whole
/// frames nearest the rate's count plus the line now less the line then; the
/// rate over them must agree with the burst's.
pub fn confirm(t: &Timing, c: &Calib, now: u64, raw: u32) -> Confirm {
    let dt = now.saturating_sub(c.t0);
    if dt < CONFIRM_NS {
        return Confirm::Early;
    }
    if dt > CONFIRM_MAX_NS {
        return Confirm::TooLate;
    }
    let vt = t.vtotal as i64;
    let raw = raw.min(t.vtotal) as i64;
    let expected = (dt as u128 * 1000 / c.line_ps.max(1) as u128) as i64;
    let x = expected + c.l0 as i64 - raw;
    let k = (x + vt / 2).div_euclid(vt);
    let lines = k * vt + raw - c.l0 as i64;
    if lines <= 0 {
        return Confirm::Bad { ppm: 1_000_000 };
    }
    let line_ps = (dt as u128 * 1000 / lines as u128) as u64;
    let ppm = line_ps.abs_diff(c.line_ps) * 1_000_000 / c.line_ps.max(1);
    if ppm > CONFIRM_PPM {
        Confirm::Bad { ppm }
    } else {
        Confirm::Good { line_ps }
    }
}

/// Reads that stop moving for this long: the engine stopped (no position).
pub const STALLED_NS: u64 = 5_000_000;
/// Lines past the frame in a row tolerated (misreads) before the beam is
/// given up.
const ANOMALIES: u32 = 32;
/// A burst the clock disturbed (the reader preempted again and again) is
/// tried again this much later, a few times.
pub const RETRY_NS: u64 = 1_000_000_000;
const TRIES: u8 = 3;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Unprobed { tries: u8, next: u64 },
    Probing { t: Timing, c: Calib, line_ps: u64, good: u32, last_good: u64 },
    On { t: Timing, line_ps: u64 },
    Off,
}

/// Where the beam is: `line` lines since row 0 began (rows 0..1600, then
/// the blanking up to `vtotal`), read at `at`; the next frame is fetched
/// from `lead` lines before its row 0 (Timing::lead).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pos {
    pub line: u32,
    pub vtotal: u32,
    pub line_ps: u64,
    pub lead: u32,
    pub at: u64,
}

impl Pos {
    pub fn period_ns(&self) -> u64 {
        self.vtotal as u64 * self.line_ps / 1000
    }
    /// When row 0 of this frame began.
    pub fn frame_start(&self) -> u64 {
        self.at.saturating_sub(self.line as u64 * self.line_ps / 1000)
    }
}

/// What changed, to be logged once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Event {
    Nothing,
    /// Believed from now on.
    On { t: Timing, line_ps: u64, c: Calib },
    Off(Refused),
}

/// The beam, from the first read to believed (or refused).
#[derive(Clone, Copy, Debug)]
pub struct Scanner {
    /// The registers at the first read.
    pub regs: Regs,
    state: State,
    line: u32,
    moved: u64,
    anomalies: u32,
    /// Why it was refused (`code`), 0 while it is not.
    why: u8,
}

impl Default for Scanner {
    fn default() -> Self {
        Scanner::new()
    }
}

impl Scanner {
    pub const fn new() -> Scanner {
        Scanner {
            regs: Regs { en: 0, config: 0, hsync: 0, vperiod: 0, vpulse: 0, vstart: 0, vend: 0, skew: 0, count_en: 0, frame: 0, line: 0, fetch_start: 0 },
            state: State::Unprobed { tries: 0, next: 0 },
            line: u32::MAX,
            moved: 0,
            anomalies: 0,
            why: 0,
        }
    }

    /// For the phone's status page: 0 unprobed, 1 probing, 2 believed, 3 refused, and why it was
    /// refused above (1 Off, 2 NotCounting, 3 Hsync, 4 Vsync, 5 Rows, 6 Stuck, 7 Range, 8 Backwards,
    /// 9 Rate, 10 Drift, 11 Clock).
    pub fn code(&self) -> u32 {
        let state = match self.state { State::Unprobed { .. } => 0, State::Probing { .. } => 1, State::On { .. } => 2, State::Off => 3 };
        state | (self.why as u32) << 8
    }

    pub fn on(&self) -> bool {
        matches!(self.state, State::On { .. })
    }
    /// Still being checked (not yet believed nor refused).
    pub fn probing(&self) -> bool {
        matches!(self.state, State::Unprobed { .. } | State::Probing { .. })
    }
    pub fn refused(&self) -> bool {
        matches!(self.state, State::Off)
    }

    /// Read the beam: Some once believed and moving. The first call reads
    /// the registers and spins a burst (BURST_NS); the next ones, until
    /// believed, cost one read each.
    pub fn step(&mut self, r: &mut impl FnMut(usize) -> u32, now: &mut impl FnMut() -> u64) -> (Option<Pos>, Event) {
        match self.state {
            State::Off => (None, Event::Nothing),
            State::Unprobed { tries, next } => {
                if tries > 0 && now() < next {
                    return (None, Event::Nothing);
                }
                self.regs = Regs::read(r);
                let probed = timing(&self.regs).and_then(|t| burst(&t, r, now, BURST_NS).map(|c| (t, c)));
                match probed {
                    Ok((t, c)) => {
                        self.state = State::Probing { t, c, line_ps: c.line_ps, good: 0, last_good: 0 };
                        (None, Event::Nothing)
                    }
                    Err(Refused::Clock) if tries + 1 < TRIES => {
                        self.state = State::Unprobed { tries: tries + 1, next: now() + RETRY_NS };
                        (None, Event::Nothing)
                    }
                    Err(e) => self.refuse(e),
                }
            }
            State::Probing { t, mut c, line_ps, good, last_good } => {
                let s = sample(r, now);
                if s.spread >= STEADY_NS {
                    return (None, Event::Nothing);
                }
                if s.line > t.vtotal + 1 {
                    return self.refuse(Refused::Range { line: s.line });
                }
                match confirm(&t, &c, s.t, s.line) {
                    Confirm::Early => (None, Event::Nothing),
                    Confirm::TooLate => {
                        // From this read again, at the burst's rate.
                        c.t0 = s.t;
                        c.l0 = s.line;
                        self.state = State::Probing { t, c, line_ps, good: 0, last_good: 0 };
                        (None, Event::Nothing)
                    }
                    Confirm::Bad { ppm } => self.refuse(Refused::Drift { ppm }),
                    Confirm::Good { line_ps: now_ps } => {
                        if good > 0 && s.t.saturating_sub(last_good) < CONFIRM_GAP_NS {
                            return (None, Event::Nothing);
                        }
                        let good = good + 1;
                        if good < CONFIRMS {
                            self.state = State::Probing { t, c, line_ps: now_ps, good, last_good: s.t };
                            return (None, Event::Nothing);
                        }
                        self.state = State::On { t, line_ps: now_ps };
                        self.line = s.line;
                        self.moved = s.t;
                        let pos = t.rotate(s.line).map(|line| Pos { line, vtotal: t.vtotal, line_ps: now_ps, lead: t.lead, at: s.t });
                        (pos, Event::On { t, line_ps: now_ps, c })
                    }
                }
            }
            State::On { t, line_ps } => {
                let raw = r(reg::LINE_COUNT);
                let at = now();
                let Some(line) = t.rotate(raw) else {
                    self.anomalies += 1;
                    if self.anomalies >= ANOMALIES {
                        return self.refuse(Refused::Range { line: raw });
                    }
                    return (None, Event::Nothing);
                };
                self.anomalies = 0;
                if raw != self.line {
                    self.line = raw;
                    self.moved = at;
                } else if at.saturating_sub(self.moved) >= STALLED_NS {
                    return (None, Event::Nothing);
                }
                (Some(Pos { line, vtotal: t.vtotal, line_ps, lead: t.lead, at }), Event::Nothing)
            }
        }
    }

    fn refuse(&mut self, e: Refused) -> (Option<Pos>, Event) {
        self.why = match e {
            Refused::Off { .. } => 1,
            Refused::NotCounting { .. } => 2,
            Refused::Hsync { .. } => 3,
            Refused::Vsync { .. } => 4,
            Refused::Rows { .. } => 5,
            Refused::Stuck { .. } => 6,
            Refused::Range { .. } => 7,
            Refused::Backwards { .. } => 8,
            Refused::Rate { .. } => 9,
            Refused::Drift { .. } => 10,
            Refused::Clock => 11,
        };
        self.state = State::Off;
        (None, Event::Off(e))
    }
}

// ---- When a copy into the one scanned buffer is safe ----

/// Rows the engine may hold fetched ahead of the row it sends (its pixel
/// RAM, about 17 rows of 720 at 4 bytes, and the pipe after it).
pub const BUFFERED: i32 = 32;
/// Lines the beam may move between the check and the first row written:
/// the call to Display, what Display does before the copy, and the copy's
/// start (about 0.37 ms).
pub const LATENCY: i32 = 64;
/// How far above rows a copy that outruns the beam must start.
pub const MARGIN: i32 = BUFFERED + LATENCY;
/// The copy runs at most this many times as fast as the beam (the GPU's
/// A2D copy, about 0.6 ms for the whole screen, against 9.2 ms of rows).
pub const OVERTAKE: u32 = 16;

/// The beam as a row: the row being sent, or, in the blanking, how far
/// before the next frame's row 0 (negative).
pub fn beam_row(line: u32, vtotal: u32) -> i32 {
    if line < ROWS {
        line as i32
    } else {
        line as i32 - vtotal as i32
    }
}

/// Where the engine reads the frame from memory, as a row: the row being
/// sent; in the blanking, row 0 once it has begun fetching the next frame
/// (`lead` lines before its row 0, Timing::lead), and before that how far
/// before that moment (negative). It never goes back within a frame.
pub fn fetch_row(line: u32, vtotal: u32, lead: u32) -> i32 {
    let b = beam_row(line, vtotal);
    if b >= 0 {
        b
    } else if b >= -(lead as i32) {
        0
    } else {
        b + lead as i32
    }
}

/// The row from which a copy of y0..y1 may start behind the beam: it leaves
/// y1 before a copy up to OVERTAKE times as fast catches it.
pub fn leave_row(y0: u32, y1: u32) -> i32 {
    (y1 - (y1 - y0) / OVERTAKE) as i32
}

/// Rows y0..y1 may be copied now with the beam at `line`: far enough above
/// where the engine fetches (a copy at least as fast as the beam stays
/// ahead; in the blanking it reaches the top rows before the next frame's
/// fetch does), or near enough their end that the beam leaves them first.
pub fn clear(line: u32, vtotal: u32, lead: u32, y0: u32, y1: u32) -> bool {
    if y0 >= y1 {
        return true;
    }
    beam_row(line, vtotal) >= leave_row(y0, y1) || fetch_row(line, vtotal, lead) + MARGIN < y0 as i32
}

/// Lines until rows y0..y1 are clear (0 if they are now): once not clear,
/// they are next when the beam reaches their leave row (the fetch only comes
/// nearer them until then).
pub fn wait_lines(line: u32, vtotal: u32, lead: u32, y0: u32, y1: u32) -> u32 {
    if clear(line, vtotal, lead, y0, y1) {
        return 0;
    }
    (leave_row(y0, y1) - beam_row(line, vtotal)).max(0) as u32
}

/// Frame bookkeeping from a position: a new frame when row 0 began at least
/// half a period after the last one counted (or, `fresh` after the clock
/// kept the count, any time after it). Frames missed between reads are
/// counted; the count and its time never go back.
pub fn frame_step(frame: &mut u64, frame_ns: &mut u64, pos: &Pos, fresh: bool) {
    let period = pos.period_ns().max(1);
    let start = pos.frame_start();
    let new = if fresh { start > *frame_ns } else { start >= *frame_ns + period / 2 };
    if new {
        let n = ((start - *frame_ns + period / 2) / period).max(1);
        *frame += n;
        *frame_ns = start;
    }
}

/// Frame bookkeeping from the clock alone (no beam): whole periods since the
/// last frame counted, as QEMU's grid does from boot.
pub fn clock_step(frame: &mut u64, frame_ns: &mut u64, period: u64, now: u64) {
    let period = period.max(1);
    if now >= *frame_ns + period {
        let n = (now - *frame_ns) / period;
        *frame += n;
        *frame_ns += n * period;
    }
}
