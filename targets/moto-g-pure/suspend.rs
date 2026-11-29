//! Suspend to RAM on the handset (the AArch64 image): Power's side of a
//! sleep. The supervisor makes it (system/supervisor/suspend.h) through the
//! kernel's power operations (platform/sel4/board/wifi/power.h): MediaTek's
//! SPM puts the SoC to sleep (DRAM in self-refresh, the 26 MHz clock off)
//! while the CPU waits in the secure monitor, powered, and comes back with
//! its state when the SPM wakes it. The decisions are
//! services/power/suspend.rs's, tested on the host.
//!
//! Requests (Runtime passes them from the Open Runtime only, which allows the
//! cable and system apps; `power spm`, `power suspend` in /dev/violet/sys):
//! - GET POWER_SUSPEND|page: 0-8 the monitor's answers to power.h's nine
//!   questions (PSCI version and features, SMCCC version, the SPM's firmware
//!   status and wake sources); 9 the SPM's wake registers; 10 the DRAM the
//!   loader saw, the totals, and in its last word the sleeps the supervisor
//!   made, the automatic mode (bits 24-25) and the cable (bit 28); 16+n the
//!   nth most recent sleep.
//! - EXECUTE POWER_SUSPEND_AUTO|mode: automatic sleeps off, on, or forced
//!   on the cable (services/power/suspend.rs Auto).
//! - EXECUTE POWER_SUSPEND|count with the seconds in arg: a run of sleeps
//!   (services/power/suspend.rs Run); count 0 stops one.
//! - EXECUTE POWER_SUSPEND_FIRMWARE|index: which SPM firmware the monitor
//!   runs (the factory kernel's mtk_spm_init does this once at boot).
use crate::process::suspend::{sleep_once, Auto, Log, Mode, Outcome, Parts, Record, Run};
use crate::protocol::*;

/// The supervisor's life endpoint (supervisor.c grants it to Power in slot 7).
const LIFE_SLOT: u32 = 7;
/// system/supervisor/suspend.h SUSPEND_PLATFORM, SUSPEND_FIRMWARE.
const SUSPEND_PLATFORM: u32 = 0x4072;
const SUSPEND_FIRMWARE: u32 = 0x100;
/// The SPM's registers, read-only (Power's window at 0x09004000).
const SPM: usize = 0x09004000;
/// The loader's DRAM hand-off (boot/loader/loader.c dram_handoff), in the
/// loader's last page.
const DRAM_HANDOFF: usize = 0x09fff000 + 0xd00;

fn spm(offset: usize) -> u32 {
    unsafe { ((SPM + offset) as *const u32).read_volatile() }
}

/// One request to the supervisor: its result and its ten words.
fn platform(op: u32, value: u32) -> (u32, [u32; 10]) {
    let m = Message::new(op, SUSPEND_PLATFORM, value).call(LIFE_SLOT);
    let mut w = [0u32; 10];
    for (i, v) in w.iter_mut().enumerate() {
        let b = if i < 8 { &m.data[i * 4..i * 4 + 4] } else { &m.tail[(i - 8) * 4..(i - 8) * 4 + 4] };
        *v = u32::from_le_bytes([b[0], b[1], b[2], b[3]]);
    }
    (if m.op == OK { m.value } else { 0xff }, w)
}

/// The SPM's wake status after a sleep, as the factory kernel reads it
/// (__spm_get_wakeup_status): SPM_SW_RSV_0 (the wake bits, "r12"),
/// SPM_WAKEUP_STA, SPM_IRQ_STA, and the PCM timer's remainder.
fn wake_registers() -> [u32; 12] {
    const AT: [usize; 12] = [0x608, 0x144, 0x158, 0x420, 0x28, 0x15c, 0x160, 0x41c, 0x134, 0x170, 0x604, 0x780];
    let mut w = [0u32; 12];
    for (v, &o) in w.iter_mut().zip(AT.iter()) {
        *v = spm(o);
    }
    w
}

/// The MT6357's power key interrupt (the factory kernel's mt6357 interrupt
/// table: the PSC group's enable register and its status, the key bit 0;
/// mtk-pmic-keys enables the same bit). Enabled for a sleep, so a press
/// raises the PMIC's line (EINT 144, which the supervisor unmasks while
/// asleep); its status read and cleared after.
const PSC_INT_EN: u16 = 0x090e;
const PSC_INT_STATUS: u16 = 0x091a;
const PWRKEY_INT: u16 = 1;

/// Key wakes since boot, for GET POWER_KEY's press count (the Open Runtime
/// turns the screen on for a press it counts but did not see held).
static mut KEY_WAKES: u32 = 0;
pub fn key_wakes() -> u32 {
    unsafe { *core::ptr::addr_of!(KEY_WAKES) }
}

struct Board;
impl Parts for Board {
    // The SPM gates the SoC's clocks itself. No PMIC rail is switched here
    // yet (services/power/README.md says which are on and whose they are).
    fn parts(&self) -> usize {
        0
    }
    fn gate(&mut self, _: usize, _: bool) -> bool {
        false
    }
    fn sleep(&mut self, seconds: u32) -> Option<Outcome> {
        let _ = super::pmic_write(PSC_INT_STATUS, PWRKEY_INT);
        let enabled = super::pmic_read(PSC_INT_EN);
        if let Some(e) = enabled {
            let _ = super::pmic_write(PSC_INT_EN, e | PWRKEY_INT);
        }
        let (result, w) = platform(EXECUTE, seconds);
        let key = super::pmic_read(PSC_INT_STATUS).map_or(0, u32::from) & u32::from(PWRKEY_INT);
        let _ = super::pmic_write(PSC_INT_STATUS, PWRKEY_INT);
        if let Some(e) = enabled {
            let _ = super::pmic_write(PSC_INT_EN, e);
        }
        if key != 0 {
            unsafe { *core::ptr::addr_of_mut!(KEY_WAKES) += 1 };
        }
        unsafe { *core::ptr::addr_of_mut!(LAST) = w };
        let regs = wake_registers();
        // Refused: the supervisor or the kernel said no (result), the monitor
        // answered SMC_UNK to a call (w[3]), or LEGACY_SLEEP returned an error.
        let refused = if result != 0 { 0x100 | result } else { w[3] | if w[1] != 0 { 0x200 } else { 0 } };
        Some(Outcome { refused, slept_ms: w[4], r12: regs[0], raw: regs[1], key })
    }
}

static mut LOG: Log = Log::new();
static mut RUN: Run = Run::idle();
static mut AUTO: Auto = Auto::new();
fn auto() -> &'static mut Auto {
    unsafe { &mut *core::ptr::addr_of_mut!(AUTO) }
}
/// MT6357 CHR_CON0 bit 4 (RGS_CHRDET, the factory kernel's chrdet_int_handler):
/// VBUS is in.
pub fn cable() -> bool {
    super::pmic_read(0x0a88).is_some_and(|v| v & 0x10 != 0)
}
/// The last sleep's ten supervisor words, for page 9.
static mut LAST: [u32; 10] = [0; 10];

fn log() -> &'static mut Log {
    unsafe { &mut *core::ptr::addr_of_mut!(LOG) }
}
fn run() -> &'static mut Run {
    unsafe { &mut *core::ptr::addr_of_mut!(RUN) }
}

/// One sleep now, recorded.
pub fn sleep_now(seconds: u32, now_after: impl FnOnce() -> u64) -> Outcome {
    let (outcome, gated) = sleep_once(&mut Board, seconds);
    let outcome = outcome.unwrap_or(Outcome { refused: 0x400, ..Outcome::default() });
    let at = now_after() as u32;
    log().push(Record { seconds, outcome, at, gated });
    outcome
}

/// Power's loop: a sleep of the cable's run if one is due, else an
/// automatic one (`asleep`: policy has decided to suspend). Milliseconds
/// until Power must look again.
pub fn tick(now: u64, clock: fn() -> u64, asleep: bool) -> Option<u64> {
    if let Some(seconds) = run().due(now) {
        sleep_now(seconds, clock);
        run().done(clock());
    } else if run().left == 0 {
        if let Some(seconds) = auto().due(now, asleep, cable(), None) {
            sleep_now(seconds, clock);
            auto().woke(clock());
        }
    }
    let now = clock();
    match (run().next_ms(now), auto().next_ms(now, asleep)) {
        (Some(a), Some(b)) => Some(a.min(b)),
        (a, b) => a.or(b),
    }
}

fn words_message(words: &[u32]) -> Message {
    let mut r = Message::result(words.first().copied().unwrap_or(0));
    r.arg = words.get(1).copied().unwrap_or(0);
    for i in 0..8 {
        let v = words.get(2 + i).copied().unwrap_or(0);
        r.data[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    for i in 0..2 {
        let v = words.get(10 + i).copied().unwrap_or(0);
        r.tail[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    r
}

/// GET POWER_SUSPEND|page: twelve words.
pub fn page(n: u32) -> Message {
    match n {
        0..=8 => {
            let (result, w) = platform(GET, n);
            if result != 0 {
                return Message::error(OFFLINE);
            }
            words_message(&[n, w[0], w[1], w[2], w[3]])
        }
        9 => words_message(&wake_registers()),
        10 => {
            let d = |i: usize| unsafe { ((DRAM_HANDOFF + 4 * i) as *const u32).read_volatile() };
            let l = log();
            let last = unsafe { *core::ptr::addr_of!(LAST) };
            let mode = match auto().mode { Mode::Off => 0, Mode::On => 1, Mode::Force => 2 };
            words_message(&[d(0), d(1), d(2), d(3), l.count, l.failures, l.asleep_ms as u32, l.woke_by[0], l.woke_by[1], l.woke_by[2], l.woke_by[3], last[9] | mode << 24 | u32::from(cable()) << 28])
        }
        16..=47 => match log().recent((n - 16) as usize) {
            Some(r) => words_message(&[r.seconds, r.outcome.refused, r.outcome.slept_ms, r.outcome.r12, r.outcome.raw, r.at, r.gated, r.outcome.key]),
            None => Message::error(EMPTY),
        },
        _ => Message::error(EMPTY),
    }
}

/// EXECUTE POWER_SUSPEND|count (arg seconds), POWER_SUSPEND_FIRMWARE|index
/// or POWER_SUSPEND_AUTO|mode.
pub fn execute(value: u32, arg: u32, now: u64) -> Message {
    if value & !0xff == POWER_SUSPEND_AUTO {
        let mode = match value & 0xff {
            0 => Mode::Off,
            1 => Mode::On,
            2 => Mode::Force,
            _ => return Message::error(INVALID),
        };
        auto().set(mode, now);
        return Message::result(value & 0xff);
    }
    if value & !0xff == POWER_SUSPEND_FIRMWARE {
        let (result, w) = platform(EXECUTE, SUSPEND_FIRMWARE | (value & 0xff));
        return if result == 0 { Message::result(w[0]) } else { Message::error(INVALID) };
    }
    if run().start(arg, value & 0xff, now) { Message::result(value & 0xff) } else { Message::error(INVALID) }
}
