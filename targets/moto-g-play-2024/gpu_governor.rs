//! The GPU service's governor on this phone: what was seen (process.rs, the
//! waits, a retired draw) goes to services/gpu/governor.rs, its wish is cut to
//! the supervisor's ceiling (gpu_ceiling.rs), and gpu_clock.rs makes it so.
//! Between jobs only, by the one thread that submits them.
use super::gpu_ceiling::{ceiling, HZ};
use super::gpu_clock::{at, feed, At, Clock};
use super::governor::{Governor, Level, BASE, TOP};
use super::{ceiling_page, counter, dram_w32, dram_w32_raw, dsb_sy, loader_root_verified, proto, Gpu, HANDOFF_PA};

/// Fixed steps, to compare with in a development image. They obey the ceiling
/// and the idle limit like the governor's own.
const FIXED: Option<Level> = if cfg!(any(gpu_fixed_0, gpu_fixed_0v)) { Some(0) }
    else if cfg!(gpu_fixed_1) { Some(1) } else if cfg!(gpu_fixed_2) { Some(2) } else { None };

/// Words for the supervisor and the diagnostics, in the page the loader left.
/// They inform; the supervisor's ceiling does not depend on them.
const WORDS: u32 = HANDOFF_PA + 0x480;
/// Word 0 while the clock moves or is somewhere unknown.
pub const MOVING: u32 = 0x10;

pub struct Board {
    governor: Governor,
    clock: Clock,
    level: Level,
    /// Whose call is being served, if its GPU time counts.
    client: u32,
    /// The last wait ended at a timer look, not at the interrupt.
    pub guessed: bool,
    since: u64,
    spent: [u64; 3],
    frames: u32,
    said: [u32; 2],
    /// Error interrupts and resets so far.
    trouble: (u64, u32),
}
impl Board {
    pub const fn new() -> Self {
        Self { governor: Governor::new(), clock: Clock::new(), level: BASE, client: 0, guessed: false, since: 0, spent: [0; 3], frames: 0, said: [0; 2], trouble: (0, 0) }
    }
}
fn us(ticks: u64) -> u64 { ticks * 10 / 192 }

impl Gpu {
    /// Nothing runs, nothing is broken, and the root is the loader's own.
    pub(super) fn clock_idle(&mut self) -> bool { self.mesh_idle() && loader_root_verified() }
    /// Before the service sleeps: an idle GPU at the base step has its clock
    /// closed until the next wake. A game keeps it, and so does anything
    /// unfinished, unwell or being mended.
    pub fn rest(&mut self) {
        #[cfg(fogona_vulkan)]
        if self.flight.is_some() || self.recovery.active { return; }
        if self.ready && self.governor.level == BASE && at() == At::Step(BASE) && self.err_masked == 0
            && self.at_rest() {
            feed(false);
        }
    }
    /// The first thing after any wake, and in any new service.
    pub fn wake() { feed(true); }
    /// First thing in a new service, before the GPU itself is looked at: a
    /// predecessor may have died with the clock up.
    pub fn governor_start(&mut self) {
        let mut b = core::mem::replace(&mut self.governor, Board::new());
        b.clock.settle(self);
        b.since = counter();
        self.governor = b;
        self.govern_publish(BASE);
    }
    /// The GPU is halted: down to 320 MHz before its reset (gpu_recover.rs).
    /// The clock's own check asks for work to end, which is not to come.
    pub(super) fn recovery_slow(&mut self) -> bool {
        let waits = core::mem::replace(&mut self.recovery.active, false);
        let mut c = core::mem::replace(&mut self.governor.clock, Clock::new());
        c.settle(self);
        self.governor.clock = c;
        self.recovery.active = waits;
        at() == At::Step(BASE)
    }
    /// Reset governor accounting after a service fault and publish the
    /// observed hardware clock state.
    pub(super) fn governor_after_fault(&mut self) {
        let mut b = Board::new();
        b.since = counter();
        self.governor = b;
        self.govern_publish(BASE);
    }
    /// A call begins. The jobs it waits for count for its client if they are
    /// the client's own frame: not uploads, screenshots or the compositor.
    pub fn governor_call(&mut self, open: bool, op: u32, client: u32) {
        let own = open && matches!(op, proto::OP_VK_PLAY | proto::OP_3D_SUBMIT_PASS | proto::OP_3D_PRESENT_TARGET);
        self.governor.client = if own { client } else { 0 };
    }
    /// It ended, and `ok`.
    pub fn governor_done(&mut self, open: bool, op: u32, client: u32, ok: bool) {
        self.governor.client = 0;
        if !open || !ok { return; }
        let b = &mut self.governor;
        match op {
            // By a copy, or drawn into the surface itself.
            proto::OP_3D_PRESENT_TARGET | proto::OP_VK_SHOWN => {
                b.frames = b.frames.wrapping_add(1);
                b.governor.frame(client, us(counter()), b.level);
            }
            proto::OP_3D_DESTROY_CLIENT => b.governor.gone(client),
            _ => {}
        }
    }
    /// The GPU worked `ticks` (of `per_ms`) for the call being served.
    pub fn governor_waited(&mut self, ticks: u32, per_ms: u32) {
        let (client, sure) = (self.governor.client, !self.governor.guessed);
        self.governor_worked(client, ticks, per_ms, sure);
    }
    pub fn governor_worked(&mut self, client: u32, ticks: u32, per_ms: u32, sure: bool) {
        let us = (u64::from(ticks) * 1000 / u64::from(per_ms.max(1))) as u32;
        self.governor.governor.worked(client, us, sure);
    }
    /// On every wake, before and after a call.
    #[inline(never)]
    pub fn govern(&mut self) {
        // Never while a draw is out. The turn that retires it comes back here.
        if self.flight.is_some() { return; }
        // The page first: one renewed in between must not look like the future.
        let page = ceiling_page();
        let now = counter();
        let limit = ceiling(&page, now);
        let trouble = (self.err_irq_count, self.resets);
        let b = &mut self.governor;
        if trouble != b.trouble {
            // Also after a reset that worked: the game earns its step again.
            b.trouble = trouble;
            b.governor.trouble();
        }
        b.governor.set_period(page[10]);
        let wish = b.governor.wish(us(now));
        let playing = b.governor.playing(us(now));
        let fixed = if cfg!(gpu_cycle) { Some((b.frames / 600 % 3) as Level) } else { FIXED };
        let wish = match fixed { Some(f) if playing => f, Some(_) => BASE, None => wish };
        let to = wish.min(limit);
        // An offline GPU does no work: base, whatever anyone wishes.
        let to = if self.ready { to } else { BASE };
        if at() != At::Step(to) || to != 0 && (self.err_masked != 0 || self.smmu_fsr() != 0) {
            // The word first, then the ceiling again (`may`): the supervisor
            // closes the ceiling first and then reads the word, so one of the
            // two sees the other before a supply vote goes.
            dram_w32(WORDS, MOVING | u32::from(to));
            dsb_sy();
            let mut c = core::mem::replace(&mut self.governor.clock, Clock::new());
            c.go(self, to, |l| ceiling(&ceiling_page(), counter()) >= l);
            self.governor.clock = c;
        }
        self.govern_publish(wish);
    }
    fn govern_publish(&mut self, wish: Level) {
        let b = &mut self.governor;
        let now = counter();
        b.spent[b.level as usize] += now.saturating_sub(b.since);
        b.since = now;
        let here = at();
        // Between steps counts, for the policy, as the 600 MHz it runs at.
        b.level = match here { At::Step(l) => l, At::Between => 1, At::Fast => 2, At::Strange => b.level };
        let state = if let At::Step(l) = here { u32::from(l) } else { MOVING };
        let interest = match FIXED {
            Some(0) => cfg!(gpu_fixed_0v) && b.governor.playing(us(now)),
            Some(_) => b.governor.playing(us(now)),
            None => b.governor.interest() || cfg!(gpu_cycle) && b.governor.playing(us(now)),
        };
        let ms = |t: u64| (t / (HZ / 1000)) as u32;
        dram_w32(WORDS, state);
        let g = &b.governor;
        let said = [u32::from(interest) | u32::from(wish) << 4 | u32::from(b.clock.broken()) << 8 | u32::from(here == At::Strange) << 9, g.ups.wrapping_add(b.clock.moves)];
        // The rest is for people: when something changed, and with each frame.
        dram_w32_raw(WORDS + 4, said[0]);
        if said == b.said && b.frames % 32 != 0 { return; }
        b.said = said;
        for (i, v) in [b.clock.khz, g.ups, g.downs, g.reverts, b.clock.moves, b.clock.failed, ms(b.spent[0]), ms(b.spent[1]), ms(b.spent[2]), b.frames, crate_mode(), b.clock.miss].into_iter().enumerate() {
            dram_w32_raw(WORDS + 8 + 4 * i as u32, v);
        }
    }
}
/// Which build this is, so that a record says it itself.
const fn crate_mode() -> u32 {
    if cfg!(gpu_cycle) { 6 } else if cfg!(gpu_fixed_0v) { 5 } else { match FIXED { None => 1, Some(l) => 2 + l as u32 } }
}
