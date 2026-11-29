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

/// The SSPM (the power co-processor): the factory kernel tells it of a
/// suspend and of the resume (spm_suspend_pre_process / post_process:
/// spm_to_sspm_command, IPI 6, eight words, command 0 SPM_SUSPEND and 1
/// SPM_RESUME, then a one-word answer). IPI 6 is mailbox 1's pin 1 (its pins
/// start at 5; the factory kernel's send table puts it at word 2, eight
/// words): its words in the mailbox's shared memory, a pin bit written to
/// the control word to raise the SSPM's interrupt, the answer flagged in the
/// control's second word, which the sender clears.
const SSPM_MBOX1: usize = 0x09007000;
const SSPM_CTRL1: usize = 0x09008000;
const SSPM_SPM_PIN: u32 = 1 << 1;
const SSPM_SPM_SLOT: usize = 2;
/// The last command's answer (or 0xffff_ffff: none in 20 ms) for each of
/// suspend and resume, for `power spm 15`.
static mut SSPM_ANSWERS: [u32; 4] = [0; 4];
fn sspm_spm_command(cmd: u32) -> u32 {
    let ctrl = SSPM_CTRL1 as *mut u32;
    let words = (SSPM_MBOX1 + 4 * SSPM_SPM_SLOT) as *mut u32;
    unsafe {
        // A stale answer from a command no one waited for: cleared first.
        if ctrl.add(1).read_volatile() & SSPM_SPM_PIN != 0 {
            ctrl.add(1).write_volatile(SSPM_SPM_PIN);
        }
        for i in 0..8 {
            words.add(i).write_volatile(if i == 0 { cmd } else { 0 });
        }
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
        ctrl.write_volatile(SSPM_SPM_PIN);
        let start = crate::process::counter();
        while crate::process::counter().wrapping_sub(start) < 20 * 13_000 {
            if ctrl.add(1).read_volatile() & SSPM_SPM_PIN != 0 {
                let answer = words.read_volatile();
                ctrl.add(1).write_volatile(SSPM_SPM_PIN);
                return answer;
            }
        }
    }
    0xffff_ffff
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
        let enabled = saved[PSC];
        let how = unsafe { *core::ptr::addr_of!(HOW) };
        // The SSPM is told, as the factory kernel does, but for the
        // core-only test (how 2), which is no system suspend.
        let tell = how != 2;
        if tell {
            let a = sspm_spm_command(0);
            unsafe { (*core::ptr::addr_of_mut!(SSPM_ANSWERS))[0] = a };
        }
        if how == 5 {
            // `sspm`: the SSPM's two commands alone, no sleep (bring-up).
            let a = sspm_spm_command(1);
            unsafe { (*core::ptr::addr_of_mut!(SSPM_ANSWERS))[1] = a };
            return Some(Outcome { refused: 0x800, ..Outcome::default() });
        }
        let (result, w) = platform_with(EXECUTE, seconds, how);
        if tell {
            let a = sspm_spm_command(1);
            unsafe { (*core::ptr::addr_of_mut!(SSPM_ANSWERS))[1] = a };
        }
        let key = super::pmic_read(PSC_INT_STATUS).map_or(0, u32::from) & u32::from(PWRKEY_INT);
        let _ = super::pmic_write(PSC_INT_STATUS, PWRKEY_INT);
        let _ = enabled;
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
        // Refused: the supervisor or the kernel said no (result), the monitor
        // answered SMC_UNK to a call (w[3]), or LEGACY_SLEEP returned an error.
        let refused = if result != 0 { 0x100 | result } else { w[3] | if w[1] != 0 { 0x200 } else { 0 } };
        Some(Outcome { refused, slept_ms: w[4], r12: regs[0], raw: regs[1], key })
    }
}

static mut LOG: Log = Log::new();
static mut RUN: Run = Run::idle();
static mut AUTO: Auto = Auto::new();
/// How a sleep is made: 0 PSCI CPU_SUSPEND with MediaTek's suspend state (the
/// factory kernel's), 1 PSCI SYSTEM_SUSPEND (`power suspend S N system`).
static mut HOW: u32 = 0;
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
            words_message(&[c(0), c(1), c(2), c(3), w[0], w[1], w[2], w[3], w[4], w[5]])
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
        auto().set(mode, now);
        return Message::result(value & 0xff);
    }
    if value & !0xff == POWER_SUSPEND_FIRMWARE {
        let (result, w) = platform(EXECUTE, SUSPEND_FIRMWARE | (value & 0xff));
        return if result == 0 { Message::result(w[0]) } else { Message::error(INVALID) };
    }
    unsafe { *core::ptr::addr_of_mut!(HOW) = arg >> 28 };
    if run().start(arg & 0x0fff_ffff, value & 0xff, now) { Message::result(value & 0xff) } else { Message::error(INVALID) }
}
