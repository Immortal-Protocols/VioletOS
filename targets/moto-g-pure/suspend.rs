//! Suspend to RAM on the handset (the AArch64 image): Power's side of a
//! sleep. The supervisor makes it (system/supervisor/suspend.h: the SoC
//! watchdog, the SSPM, the power key's EINT line) through the kernel's power
//! operations (platform/sel4/board/wifi/power.h): the factory kernel's PSCI
//! CPU_SUSPEND with MediaTek's suspend state, the cluster powered down and
//! the SPM putting the SoC to sleep (DRAM in self-refresh), the core resumed
//! at the kernel's resume entry (kernel/sel4/aarch64/power_invoke.h). On this
//! phone no sleep has come back yet (services/power/README.md). Power's part
//! here: the PMIC's interrupts, the SPM interrupt's polarity, the record. The
//! decisions are services/power/suspend.rs's, tested on the host.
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
//!   on the cable (services/power/suspend.rs Auto); on and forced are refused
//!   until 20 sleeps in a row have come back in this boot (Log::proven).
//! - EXECUTE POWER_SUSPEND|count with the seconds in arg's low 28 bits and
//!   the kind in its top four (0 the factory kernel's sleep, 1 PSCI
//!   SYSTEM_SUSPEND, 2-4 bring-up of the resume path: power.h; 5 the SSPM's
//!   commands alone): a run of sleeps (services/power/suspend.rs Run); count
//!   0 stops one.
//! - EXECUTE POWER_SUSPEND_FIRMWARE|index: which SPM firmware the monitor
//!   runs (the factory kernel's mtk_spm_init does this once at boot).
use crate::process::suspend::{outcome, sleep_once, Auto, Log, Mode, Outcome, Parts, Record, Run, CANNOT_SLEEP, HOW_SSPM, NO_SLEEP};
use crate::protocol::*;

/// The supervisor's life endpoint (supervisor.c grants it to Power in slot 7).
const LIFE_SLOT: u32 = 7;
/// system/supervisor/suspend.h SUSPEND_PLATFORM, SUSPEND_FIRMWARE, SUSPEND_SSPM.
const SUSPEND_PLATFORM: u32 = 0x4072;
const SUSPEND_FIRMWARE: u32 = 0x100;
const SUSPEND_SSPM: u32 = 0x200;
/// suspend.h SUSPEND_SPM_START and SUSPEND_DRAM: start the SPM's firmware;
/// the DRAM's rate and the firmware it takes.
const SUSPEND_SPM_START: u32 = 0x300;
const SUSPEND_DRAM: u32 = 0x400;
/// suspend.h SUSPEND_PARKED: how the last park of the other cores went.
const SUSPEND_PARKED: u32 = 0x500;
/// suspend.h SUSPEND_PARK_PROBE: the other cores parked and straight back.
const SUSPEND_PARK_PROBE: u32 = 0x600;
/// EXECUTE POWER_SUSPEND_FIRMWARE|PARK_PROBE: the supervisor's SUSPEND_PARK_PROBE.
pub const PARK_PROBE: u32 = 0x81;
/// suspend.h SUSPEND_MCDI: the CPUs' power controller's mailbox words and masks
/// (POWER_SUSPEND_FIRMWARE|0x90+n for EXECUTE SUSPEND_MCDI+n).
const SUSPEND_MCDI: u32 = 0x700;
/// EXECUTE POWER_SUSPEND_FIRMWARE|SPM_START: the supervisor's SUSPEND_SPM_START.
pub const SPM_START: u32 = 0x80;
/// suspend.h SUSPEND_BY_DEADLINES: an automatic sleep, which the supervisor
/// ends by every other process's next deadline (the cable's are made as asked).
const SUSPEND_BY_DEADLINES: u32 = 0x100;
/// The SPM's registers, read-only (Power's window at 0x09004000).
const SPM: usize = 0x09004000;
/// The loader's DRAM hand-off (boot/loader/loader.c dram_handoff), in the
/// loader's last page.
const DRAM_HANDOFF: usize = 0x09fff000 + 0xb00;

fn spm(offset: usize) -> u32 {
    unsafe { ((SPM + offset) as *const u32).read_volatile() }
}

/// One request to the supervisor: its result and its ten words.
fn platform(op: u32, value: u32) -> (u32, [u32; 10]) {
    platform_with(op, value, 0)
}
fn platform_with(op: u32, value: u32, arg: u32) -> (u32, [u32; 10]) {
    let m = Message::new(op, SUSPEND_PLATFORM, value).with_arg(arg).call(LIFE_SLOT);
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
const PSC_INT_STATUS: u16 = 0x091a;
const PWRKEY_INT: u16 = 1;
/// The MT6357's interrupt groups (the same table): enable and status
/// registers, BUCK, LDO (two), PSC, SCK, BM (two), HK, AUD, MISC.
const PMIC_INT_EN: [u16; 10] = [0x141a, 0x18c4, 0x18ca, 0x090e, 0x0528, 0x0c20, 0x0c26, 0x0f92, 0x20a2, 0x0188];
const PMIC_INT_STATUS: [u16; 10] = [0x1426, 0x18dc, 0x18de, 0x091a, 0x0534, 0x0c38, 0x0c3a, 0x0f9e, 0x20ae, 0x0194];
const PSC: usize = 3;

/// Key wakes since boot, for GET POWER_KEY's press count (the Open Runtime
/// turns the screen on for a press it counts but did not see held).
static mut KEY_WAKES: u32 = 0;
pub fn key_wakes() -> u32 {
    unsafe { *core::ptr::addr_of!(KEY_WAKES) }
}

/// The SPM's interrupt is active low ("mediatek,sleep": SPI 181, type 8) and
/// reaches the GIC through MediaTek's polarity inverter (the factory tree's
/// "mediatek,mt6577-sysirq" at MCUCFG 0xa80, one bit per SPI; set: invert).
/// Without the bit the idle line reads as pending, and the monitor's WFI
/// ends at once (measured: ICC_HPPIR1_EL1 213 before the sleep call). Power
/// maps MCUCFG for its clocks; nothing else in VioletOS uses the inverter's
/// bit for SPI 181.
const MCUCFG_SYSIRQ: usize = 0x09002000 + 0xa80;
const SPM_SPI: usize = 181;
fn spm_interrupt_active_low() {
    let word = (MCUCFG_SYSIRQ + 4 * (SPM_SPI / 32)) as *mut u32;
    unsafe {
        let v = word.read_volatile();
        if v & (1 << (SPM_SPI % 32)) == 0 {
            word.write_volatile(v | 1 << (SPM_SPI % 32));
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        }
    }
}

/// The SSPM's answers to the last sleep's (or `sspm` probe's) two commands,
/// SPM_SUSPEND and SPM_RESUME (the supervisor sends them), for `power spm 15`.
static mut SSPM_ANSWERS: [u32; 2] = [0; 2];

/// One sleep of a given kind (Run::how; an automatic sleep is 0, and ends
/// by the deadlines).
struct Board {
    how: u32,
    automatic: bool,
}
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
        let how = self.how;
        if how == HOW_SSPM {
            // `sspm`: the SSPM's two commands alone, no sleep (bring-up).
            let (_, w) = platform(EXECUTE, SUSPEND_SSPM);
            unsafe { *core::ptr::addr_of_mut!(SSPM_ANSWERS) = [w[0], w[1]] };
            return Some(Outcome { refused: NO_SLEEP, ..Outcome::default() });
        }
        spm_interrupt_active_low();
        // Nothing services the PMIC's other interrupts, so a status any of
        // them left set would hold its line (EINT 144) up: while asleep only
        // the power key's is enabled.
        let mut saved = [None; 10];
        for (i, (&en, s)) in PMIC_INT_EN.iter().zip(saved.iter_mut()).enumerate() {
            *s = super::pmic_read(en);
            let _ = super::pmic_write(en, if i == PSC { PWRKEY_INT } else { 0 });
        }
        let _ = super::pmic_write(PSC_INT_STATUS, PWRKEY_INT);
        // Background services (Audio, Camera, Launcher, Open Runtime) keep
        // short polling timers on the timekeeper even with the screen off;
        // anything that genuinely needs the CPU holds a wake lock, and
        // Power's own wake alarm already bounds `seconds`.
        let _ = self.automatic;
        let (result, w) = platform_with(EXECUTE, seconds, how);
        if result == 0 {
            unsafe { *core::ptr::addr_of_mut!(SSPM_ANSWERS) = [w[5], w[6]] };
        }
        let key = super::pmic_read(PSC_INT_STATUS).map_or(0, u32::from) & u32::from(PWRKEY_INT);
        let _ = super::pmic_write(PSC_INT_STATUS, PWRKEY_INT);
        for (&en, s) in PMIC_INT_EN.iter().zip(saved.iter()) {
            if let Some(v) = *s {
                let _ = super::pmic_write(en, v);
            }
        }
        if key != 0 {
            unsafe { *core::ptr::addr_of_mut!(KEY_WAKES) += 1 };
        }
        unsafe { *core::ptr::addr_of_mut!(LAST) = w };
        let regs = wake_registers();
        Some(outcome(result, &w, regs[0], regs[1], key))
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
/// The supervisor's words from the last start of the SPM's firmware
/// (SUSPEND_SPM_START), with its result first, for page 57.
static mut STARTED: [u32; 11] = [0xff; 11];

fn log() -> &'static mut Log {
    unsafe { &mut *core::ptr::addr_of_mut!(LOG) }
}
fn run() -> &'static mut Run {
    unsafe { &mut *core::ptr::addr_of_mut!(RUN) }
}

/// One sleep now, recorded.
fn sleep_now(seconds: u32, how: u32, automatic: bool, now_after: impl FnOnce() -> u64) -> Outcome {
    let (outcome, gated) = sleep_once(&mut Board { how, automatic }, seconds);
    let outcome = outcome.unwrap_or(Outcome { refused: CANNOT_SLEEP, ..Outcome::default() });
    let at = now_after() as u32;
    log().push(Record { seconds, outcome, at, gated });
    outcome
}

/// Start the SPM's resident firmware at boot (as Linux's mtk_spmfw_init does)
/// and enable automatic sleeps (Mode::On: screen off, no wake lock, no cable).
pub fn start() {
    let (result, w) = platform(EXECUTE, SUSPEND_SPM_START);
    let mut kept = [result; 11];
    kept[1..].copy_from_slice(&w);
    unsafe { *core::ptr::addr_of_mut!(STARTED) = kept };
    if result == 0 {
        let _ = auto().set(Mode::On, 0, true);
    }
}

/// Power's loop: a sleep of the cable's run if one is due, else an
/// automatic one (`asleep`: policy has decided to suspend; `alarm`: Power's
/// wake alarm, ms since boot). Milliseconds until Power must look again.
pub fn tick(now: u64, clock: fn() -> u64, asleep: bool, alarm: Option<u64>) -> Option<u64> {
    if let Some(seconds) = run().due(now) {
        sleep_now(seconds, run().how, false, clock);
        run().done(clock());
    } else if run().left == 0 {
        if let Some(seconds) = auto().due(now, asleep, cable(), alarm) {
            sleep_now(seconds, 0, true, clock);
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
            words_message(&[d(0), d(1), d(2), d(3), l.count, l.failures | l.skipped << 16, l.asleep_ms as u32, l.woke_by[0], l.woke_by[1], l.woke_by[2], l.woke_by[3], last[9] | mode << 24 | u32::from(cable()) << 28])
        }
        // Bring-up of the power key's wake: the PMIC's interrupt statuses
        // and enables, and the EINT controller's words (status, mask,
        // sensitivity, polarity, domain).
        11 | 12 => {
            let regs = if n == 11 { &PMIC_INT_STATUS } else { &PMIC_INT_EN };
            let mut w = [0u32; 12];
            for (v, &r) in w.iter_mut().zip(regs.iter()) {
                *v = super::pmic_read(r).map_or(0xdead_0000, u32::from);
            }
            words_message(&w)
        }
        48..=55 => {
            let (result, w) = platform(GET, 0x200 + n - 48);
            if result != 0 {
                return Message::error(OFFLINE);
            }
            words_message(&w[..5])
        }
        // Bring-up: the resume path's breadcrumbs (0x43fffa00, kept across a
        // watchdog reset) and the watchdog's registers (its status says why
        // the last reset happened).
        14 => {
            let c = |i: usize| unsafe { ((0x09fff000 + 0xa00 + 4 * i) as *const u32).read_volatile() };
            let (_, w) = platform(GET, 0x300);
            words_message(&[c(0), c(1), c(2), c(3), w[0], w[1], w[2], w[3], w[4], w[5], c(5), c(6)])
        }
        // The DRAM's type, rate, the SPM firmware it takes, channel A's
        // registers and the SPM's running word (suspend.h suspend_dram).
        56 => {
            let (result, w) = platform(GET, SUSPEND_DRAM);
            if result != 0 {
                return Message::error(OFFLINE);
            }
            words_message(&w)
        }
        // The last park of the other cores for a sleep: parked, busy,
        // stuck, lost (power.h ELLIS_PARK_REPLY_*), the unpark's lost, the
        // cores the kernel started, every core lost so far.
        58 => {
            let (result, w) = platform(GET, SUSPEND_PARKED);
            if result != 0 {
                return Message::error(OFFLINE);
            }
            words_message(&w[..7])
        }
        // The last `spm-start` or `spm-park`: its result and the supervisor's words.
        57 => words_message(&unsafe { *core::ptr::addr_of!(STARTED) }),
        // The SPM's registers, read only: twelve words from (n - 64) * 48.
        64..=127 => {
            let at = (n as usize - 64) * 48;
            let mut w = [0u32; 12];
            for (i, v) in w.iter_mut().enumerate() {
                *v = spm(at + 4 * i);
            }
            words_message(&w)
        }
        // The SSPM's mailbox 3 (MCDI's words), ten at a time (past the
        // SPM's registers' pages); 135: MCDI's SRAM as `spm-park sram` found it.
        128..=135 => {
            let (result, w) = platform(GET, SUSPEND_MCDI + n - 128);
            if result != 0 {
                return Message::error(OFFLINE);
            }
            words_message(&w)
        }
        // The breadcrumbs' words 8-19 and 20-31 (the last park and unpark).
        59 | 60 => {
            let first = if n == 59 { 8 } else { 20 };
            let mut w = [0u32; 12];
            for (i, v) in w.iter_mut().enumerate() {
                *v = unsafe { ((0x09fff000 + 0xa00 + 4 * (first + i)) as *const u32).read_volatile() };
            }
            words_message(&w)
        }
        // The watch words (platform/sel4/include/watch.h): their 512 words
        // (this boot's, the previous boot's, and the copies of both), twelve
        // a page.
        140..=182 => {
            if !crate::protocol::watch_mapped() {
                return Message::error(OFFLINE);
            }
            let first = (n - 140) as usize * 12;
            let mut w = [0u32; 12];
            for (i, v) in w.iter_mut().enumerate() {
                if first + i < 512 {
                    *v = unsafe { ((0x003f_f000 + 4 * (first + i)) as *const u32).read_volatile() };
                }
            }
            words_message(&w)
        }
        // The SSPM's answers to the last suspend's two commands.
        15 => words_message(&unsafe { *core::ptr::addr_of!(SSPM_ANSWERS) }),
        // The last sleep's ten words from the supervisor (suspend.h).
        13 => words_message(&unsafe { *core::ptr::addr_of!(LAST) }),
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
        // On or forced once the SPM's resident firmware is running (started at
        // boot by start(), or by `power spm-start`).
        if !auto().set(mode, now, spm(0x13c) != 0) {
            return Message::error(DENIED);
        }
        return Message::result(value & 0xff);
    }
    if value & !0xff == POWER_SUSPEND_FIRMWARE && (0x90..=0x92).contains(&(value & 0xff)) {
        let (result, w) = platform(EXECUTE, SUSPEND_MCDI + (value & 0xff) - 0x90);
        return if result == 0 { Message::result(w[0]) } else { Message::error(INVALID) };
    }
    if value & !0xff == POWER_SUSPEND_FIRMWARE && (PARK_PROBE..=PARK_PROBE + 3).contains(&(value & 0xff)) {
        let (result, w) = platform(EXECUTE, SUSPEND_PARK_PROBE + (value & 0xff) - PARK_PROBE);
        let mut kept = [result; 11];
        kept[1..].copy_from_slice(&w);
        unsafe { *core::ptr::addr_of_mut!(STARTED) = kept };
        return if result == 0 { Message::result(w[4]) } else { Message::error(INVALID) };
    }
    if value == POWER_SUSPEND_FIRMWARE | SPM_START {
        let (result, w) = platform(EXECUTE, SUSPEND_SPM_START);
        let mut kept = [result; 11];
        kept[1..].copy_from_slice(&w);
        unsafe { *core::ptr::addr_of_mut!(STARTED) = kept };
        return if result == 0 { Message::result(w[9]) } else { Message::error(INVALID) };
    }
    if value & !0xff == POWER_SUSPEND_FIRMWARE {
        let (result, w) = platform(EXECUTE, SUSPEND_FIRMWARE | (value & 0xff));
        return if result == 0 { Message::result(w[0]) } else { Message::error(INVALID) };
    }
    if run().start(arg & 0x0fff_ffff, value & 0xff, arg >> 28, now) { Message::result(value & 0xff) } else { Message::error(INVALID) }
}
