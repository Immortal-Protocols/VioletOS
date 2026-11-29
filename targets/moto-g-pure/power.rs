//! MT6765 WACS2 and MT6357 channel 0 (battery voltage).
use crate::process::charger::{self, Charger};
use crate::process::policy::{percent_from_millivolts, Board, DvfsStep, Field, Opp, Reading, Regs, Sequence, Snapshot, Zone};
use crate::protocol::*;

const WRAPPER: usize = 0x09000000;
const COMMAND: usize = 0xc20;
const STATUS: usize = 0xc24;
const CLEAR: usize = 0xc28;
const ADC0: u16 = 0x1088;
const REQUEST0: u16 = 0x1110;
const POWER_CONTROL: u16 = 0x0a08;

fn read_reg(offset: usize) -> u32 {
    unsafe { ((WRAPPER + offset) as *const u32).read_volatile() }
}
fn write_reg(offset: usize, value: u32) {
    unsafe {
        ((WRAPPER + offset) as *mut u32).write_volatile(value);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}
/// WACS2's state machine: idle, and holding a read's answer until CLEAR.
const IDLE: u32 = 0;
const VALID: u32 = 6;
fn wait(state: u32) -> Option<u32> {
    let start = unsafe { ticks() };
    loop {
        let status = read_reg(STATUS);
        let now = (status >> 16) & 7;
        if now == state {
            return Some(status);
        }
        // A read whose answer was never collected (it timed out) leaves the
        // wrapper waiting for CLEAR, and every later request would fail until
        // a restart. Collect it, as Linux's pwrap_read does.
        if state == IDLE && now == VALID {
            write_reg(CLEAR, 1);
            continue;
        }
        if unsafe { ticks().wrapping_sub(start) >= ticks_per_ms * 2 } {
            // This thread may have been preempted past the deadline: look once more.
            let status = read_reg(STATUS);
            return ((status >> 16) & 7 == state).then_some(status);
        }
    }
}
fn pmic_read(addr: u16) -> Option<u16> {
    wait(0)?;
    write_reg(COMMAND, (addr as u32) << 15);
    let value = wait(VALID)? as u16;
    write_reg(CLEAR, 1);
    Some(value)
}
fn pmic_write(addr: u16, value: u16) -> Option<()> {
    wait(0)?;
    write_reg(COMMAND, 1 << 31 | (addr as u32) << 15 | value as u32);
    wait(0).map(|_| ())
}
fn ready() -> bool {
    read_reg(0xa0) & 1 != 0
        && read_reg(STATUS) & (1 << 22) != 0
        && pmic_read(0x0a).map(|id| id >> 8) == Some(0x57)
}
fn millivolts() -> Option<u32> {
    if !ready() {
        return None;
    }
    pmic_write(REQUEST0, 1)?;
    // The factory device tree requests 128 samples at 10 us per sample.
    unsafe { delay_ms(2) };
    for _ in 0..32 {
        let sample = pmic_read(ADC0)?;
        if sample & 0x8000 != 0 {
            return Some(u32::from(sample & 0x7fff) * 5400 / 32768);
        }
        unsafe { delay_ms(1) };
    }
    None
}
// Only the service thread accesses the sample cache.
static mut SAMPLE: Option<(u32, Message)> = None;
pub fn read() -> Message {
    let now = unsafe { ticks() };
    if let Some((when, previous)) = unsafe { SAMPLE } {
        if now.wrapping_sub(when) < unsafe { ticks_per_ms } * 1000 {
            return previous;
        }
    }
    let mut reply = Message::result(0);
    reply.arg = POWER_MILLIVOLTS;
    if let Some(mv) = millivolts() {
        reply.value = mv;
        let mut text = *b"BATTERY 0000 MV";
        for (i, scale) in [1000, 100, 10, 1].iter().enumerate() {
            text[i + 8] += ((mv / scale) % 10) as u8;
        }
        reply.put_text(&text);
    } else {
        reply.put_text(b"BATTERY READ FAILED");
    }
    unsafe {
        (0x09201000 as *mut u32).write_volatile(reply.value);
        SAMPLE = Some((now, reply));
    }
    reply
}
/// An estimate from the cell voltage (policy::percent_from_millivolts: a
/// generic curve, uncorrected for load), or -1 when the read failed.
pub fn battery_percent() -> i32 {
    let reply = read();
    if reply.value == 0 {
        return -1;
    }
    percent_from_millivolts(reply.value).map_or(-1, |p| p as i32)
}

// ------------------------------------------------------------ governors

// The SoC windows the supervisor maps for Power (system/supervisor/supervisor.c).
const APMIXED: usize = 0x09001000;
const MCUCFG: usize = 0x09002000;
const EFUSE: usize = 0x09003000;
const SPM: usize = 0x09004000;
/// The loader's last page (0x43fff000; the supervisor's HANDOFF_VA).
const HANDOFF: usize = 0x09fff000;
/// Power's status page; the supervisor's load meter writes at 0xf00 in it.
const STATUS_PAGE: usize = 0x09201000;
fn mmio(base: usize, offset: usize) -> u32 {
    unsafe { ((base + offset) as *const u32).read_volatile() }
}

/// The CPU's clocks and supply (cpufreq.rs: the vendor's tables and
/// sequence; tested on the host by targets/moto-g-pure/test_cpufreq.rs).
#[path = "cpufreq.rs"]
pub mod cpufreq;
/// The battery thermistor's conversion.
#[path = "sensors.rs"]
pub mod sensors;
/// The factory tree's tables (tools/power_tables.py): its idle states. Its
/// operating points are the MT6765's (bin 3), not this phone's; cpufreq.rs
/// uses the vendor kernel's for the bin the eFuse names.
#[allow(dead_code)]
#[path = "power_tables.rs"]
pub mod tables;
use cpufreq::{Cpufreq, Hw, VsramRule};

/// The registers cpufreq.rs drives, through the windows above and the PMIC wrapper.
struct Soc;
impl Hw for Soc {
    fn apmixed(&mut self, offset: usize) -> u32 {
        mmio(APMIXED, offset)
    }
    fn set_apmixed(&mut self, offset: usize, value: u32) {
        unsafe {
            ((APMIXED + offset) as *mut u32).write_volatile(value);
            core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
        }
    }
    fn mcucfg(&mut self, offset: usize) -> u32 {
        mmio(MCUCFG, offset)
    }
    fn set_mcucfg(&mut self, offset: usize, value: u32) {
        unsafe {
            ((MCUCFG + offset) as *mut u32).write_volatile(value);
            core::arch::asm!("dsb sy", "isb", options(nostack, preserves_flags));
        }
    }
    fn pmic(&mut self, addr: u16) -> Option<u16> {
        pmic_read(addr)
    }
    fn set_pmic(&mut self, addr: u16, value: u16) -> Option<()> {
        pmic_write(addr, value)
    }
    fn delay_us(&mut self, us: u32) {
        // The 13 MHz counter, whatever the CPU's clock (it may be on the crystal).
        let start = crate::process::counter();
        let ticks = u64::from(us) * 13 + 1;
        while crate::process::counter().wrapping_sub(start) < ticks {}
    }
}

extern "C" {
    /// runtime/transport.c: Power's own priority (it may go up to 200).
    fn set_own_priority(prio: u32) -> i32;
}
/// Run `f` above every other thread (the Open Runtime and Touch wake at 150,
/// Radio holds the CPU at 160): a clock change runs a domain from the
/// crystal for about 25 us and must not be preempted there, where whatever
/// ran next would crawl at 13 MHz. Back to 155, Power's priority (above the
/// Open Runtime and apps, so the governor runs while they are busy;
/// supervisor.c), after.
fn held<T>(f: impl FnOnce() -> T) -> T {
    unsafe { set_own_priority(200) };
    let r = f();
    unsafe { set_own_priority(155) };
    r
}

/// VSRAM_PROC follows VPROC 100 mV above it, never below where the
/// bootloader keeps it (0.9 V with VPROC at 0.8 V, read on this phone) and
/// never above 1.125 V.
pub const VSRAM: VsramRule = VsramRule { above_uv: 100_000, min_uv: 900_000, max_uv: 1_125_000 };

/// The battery's trip points, milli-degrees C: throttle from 42 C, hard
/// from 47 C, power off at 60 C (where MediaTek's battery driver stops). The
/// SoC's own sensors are not read (README: Thermal).
pub const ZONE: Zone = Zone { warm: 42_000, hot: 47_000, critical: 60_000, hysteresis: 3_000 };

/// Why the handset has no frequency scaling this boot, for `power hw 5`.
pub const NO_DEVINFO: u32 = 1;
pub const REFUSED: u32 = 0x10; // + cpufreq::Refusal as u32
pub const LL_NOT_PARKED: u32 = 2;
pub const START_FAILED: u32 = 3;
pub const NOT_IN_THIS_IMAGE: u32 = 4;
/// The eFuse words name no bin, or one whose tables have not run on hardware.
pub const UNCHECKED_BIN: u32 = 5;

// Only the service thread touches the governor's state.
static mut OPPS: [Opp; 16] = [Opp { khz: 0, uv: 0 }; 16];
static mut USABLE: usize = 0;

pub struct Hardware {
    pub dvfs: Option<Cpufreq>,
    /// 0, or why there is no scaling (NO_DEVINFO, REFUSED + reason, ...).
    pub why: u32,
    pub level: u32,
    /// The load meter's counts at the last look (sensors.rs `Meter`).
    meter: sensors::Meter,
    pub last_temp_sample: u32,
    /// Milliseconds spent at each point, frequency changes made, and when
    /// the current point was entered (`power hw 8`, `9`).
    residency: [u32; 16],
    changes: u32,
    entered: u64,
    /// The battery charger on I2C5 (charger.rs).
    pub charger: Charger,
}

/// The two eFuse words the speed bin comes from, from the devinfo words the
/// loader keeps (cpufreq.rs `devinfo_bin_words`), or None without them.
fn bin_words() -> Option<(u32, u32)> {
    let mut w = [0u32; 16];
    for (i, v) in w.iter_mut().enumerate() {
        *v = unsafe { ((HANDOFF + 0xf60 + 4 * i) as *const u32).read_volatile() };
    }
    cpufreq::devinfo_bin_words(&w)
}

impl Hardware {
    /// Read what the bootloader left, and if it all checks out, take the
    /// clocks and supply to the slowest point; the governor goes from there.
    pub fn start() -> Self {
        let mut hw = Hardware { dvfs: None, why: 0, level: 0, meter: sensors::Meter::new(), last_temp_sample: 0, residency: [0; 16], changes: 0, entered: 0, charger: Charger::new() };
        // The 32-bit image does not scale: its catalog has no room for the
        // tables (and it has not been run with them).
        if cfg!(target_arch = "arm") {
            hw.why = NOT_IN_THIS_IMAGE;
            return hw;
        }
        let Some((segment, ly)) = bin_words() else {
            hw.why = NO_DEVINFO;
            return hw;
        };
        let Some(level) = cpufreq::checked_level(segment, ly) else {
            hw.why = UNCHECKED_BIN;
            hw.level = cpufreq::cpu_level(segment, ly).map_or(0xff, |l| l as u32);
            return hw;
        };
        hw.level = level as u32;
        let mut regs = Soc;
        let mut c = match Cpufreq::start(&mut regs, level, Some(VSRAM)) {
            Ok(c) => c,
            Err(e) => {
                hw.why = REFUSED + e as u32;
                return hw;
            }
        };
        if !held(|| c.park_ll(&mut regs)) {
            hw.why = LL_NOT_PARKED;
            return hw;
        }
        let slowest = c.l_table()[0];
        if !held(|| c.set_point(&mut regs, 0)) || !c.set_supply(&mut regs, slowest.uv) {
            // Wherever it stopped, the supply carries the clocks; leave it there.
            hw.why = START_FAILED;
            return hw;
        }
        unsafe {
            let opps = &mut *core::ptr::addr_of_mut!(OPPS);
            for (o, p) in opps.iter_mut().zip(c.l_table()) {
                *o = Opp { khz: p.khz, uv: p.uv };
            }
            USABLE = c.top() + 1;
        }
        hw.dvfs = Some(c);
        hw
    }

    /// The point the governor starts at (the slowest, set by `start`).
    pub fn start_point(&self) -> usize {
        0
    }

    /// CPU load from the supervisor's meter (system/supervisor/loadmeter.h),
    /// read under its sequence number; the arithmetic is sensors.rs `Meter`.
    fn meter_load(&mut self) -> Option<u32> {
        let now = crate::process::now_ms();
        let m = (STATUS_PAGE + 0xf00) as *const u32;
        let count = sensors::meter_snapshot(|| unsafe {
            let seq = m.read_volatile();
            let runs = m.add(1).read_volatile();
            let window = m.add(2).read_volatile() as u64 | (m.add(3).read_volatile() as u64) << 32;
            let busy = m.add(4).read_volatile() as u64 | (m.add(5).read_volatile() as u64) << 32;
            (seq, sensors::MeterCount { runs, window, busy }, m.read_volatile())
        });
        self.meter.load(now, count)
    }
}

impl Board for Hardware {
    fn temperature(&mut self) -> Reading {
        if !ready() {
            return Reading::Failed;
        }
        let sample = auxadc(3);
        self.last_temp_sample = sample;
        match sensors::battery_mc(sample as u16) {
            Some(mc) => Reading::Ok(mc),
            None => Reading::Failed,
        }
    }
    fn load_percent(&mut self) -> Option<u32> {
        self.meter_load()
    }
    fn opps(&self) -> &'static [Opp] {
        if self.dvfs.is_none() {
            return &[];
        }
        unsafe {
            let opps: &'static [Opp; 16] = &*core::ptr::addr_of!(OPPS);
            &opps[..USABLE]
        }
    }
    fn apply(&mut self, step: DvfsStep) -> bool {
        if cfg!(target_arch = "arm") {
            return false;
        }
        let Some(c) = self.dvfs.as_mut() else { return false };
        match step {
            DvfsStep::Voltage(uv) => c.set_supply(&mut Soc, uv),
            DvfsStep::Frequency(khz) => match c.l_table().iter().position(|p| p.khz == khz) {
                Some(i) => {
                    let from = c.index;
                    let ok = held(|| c.set_point(&mut Soc, i));
                    let now = crate::process::now_ms();
                    self.residency[from] = self.residency[from].wrapping_add(now.saturating_sub(self.entered) as u32);
                    self.entered = now;
                    self.changes = self.changes.wrapping_add(1);
                    ok
                }
                None => false,
            },
        }
    }
    fn dvfs_off(&mut self) -> bool {
        if cfg!(target_arch = "arm") {
            return true;
        }
        match self.dvfs.as_mut() {
            Some(c) => held(|| c.restore(&mut Soc)),
            None => true,
        }
    }
    // cpufreq.rs's count of where the clocks are (after `off`, LK's point).
    fn dvfs_point(&self) -> Option<usize> {
        self.dvfs.as_ref().map(|c| c.index)
    }
    fn power(&mut self, value: u32) -> bool { command(value).op == OK }
    // The panel, its backlight and the touch controller are Display's and
    // Touch's; nothing here is known to be safe to switch off with them.
    fn screen_peripherals(&mut self, _: bool) {}
    fn publish(&mut self, _: &Snapshot) {}
    fn charge(&mut self, battery_mc: Option<i32>, now: u64) -> [u32; 2] {
        self.charger.tick(&mut ChargerBus, battery_mc, now).words()
    }
}

// ------------------------------------------------------------ charger

/// I2C5, which carries the charger (Motorola's ellis overlay: `&i2c5`,
/// `bq25601@6B`), mapped by the supervisor at 0x09005000. LK left its pins
/// in I2C mode; the supervisor ungates its clock (ifr_i2c_ap).
const I2C: usize = 0x09005000;
const CHARGER_ADDR: u32 = 0x6b;
// i2c-mtk.c, register map version 2 (the same block as Audio's I2C0).
const I2C_DATA: usize = 0x00;
const I2C_SLAVE_ADDR: usize = 0x04;
const I2C_INTR_MASK: usize = 0x08;
const I2C_INTR_STAT: usize = 0x0c;
const I2C_CONTROL: usize = 0x10;
const I2C_TRANSFER_LEN: usize = 0x14;
const I2C_TRANSAC_LEN: usize = 0x18;
const I2C_DELAY_LEN: usize = 0x1c;
const I2C_TIMING: usize = 0x20;
const I2C_START: usize = 0x24;
const I2C_EXT_CONF: usize = 0x28;
const I2C_LTIMING: usize = 0x2c;
const I2C_HS: usize = 0x30;
const I2C_IO_CONFIG: usize = 0x34;
const I2C_FIFO_ADDR_CLR: usize = 0x38;
const I2C_MCU_INTR: usize = 0x40;
const I2C_TRANSFER_LEN_AUX: usize = 0x44;
const I2C_CLOCK_DIV: usize = 0x48;
const I2C_DEBUGCTRL: usize = 0xe8;
// Transfers that worked and failed, and the last failure's INTR_STAT (`power hw 18`).
static mut I2C_OK: u32 = 0;
static mut I2C_FAIL: u32 = 0;
fn i2c_w(reg: usize, v: u32) {
    unsafe {
        ((I2C + reg) as *mut u32).write_volatile(v);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}
fn i2c_r(reg: usize) -> u32 {
    unsafe { ((I2C + reg) as *const u32).read_volatile() }
}
/// One transaction, FIFO mode and polled, as Audio's: write `out`, then
/// (with a repeated start) read `input.len()` bytes.
fn i2c_transfer(addr: u32, out: &[u8], input: &mut [u8]) -> bool {
    let read = !input.is_empty();
    i2c_w(I2C_DEBUGCTRL, 0x28);
    i2c_w(I2C_CLOCK_DIV, 0x0404); // clock-div 5 from the device tree
    // The slowest divider pair (8 x 64): under 30 kHz for any i2c_ck up to 136 MHz.
    i2c_w(I2C_CONTROL, 0x20 | 0x08 | if read { 0x10 | 0x02 } else { 0 });
    i2c_w(I2C_EXT_CONF, 0x8001);
    i2c_w(I2C_DELAY_LEN, 0x0a);
    i2c_w(I2C_IO_CONFIG, 0x0003); // open drain
    i2c_w(I2C_TIMING, (7 << 8) | 63);
    i2c_w(I2C_LTIMING, (7 << 6) | 63);
    i2c_w(I2C_HS, 0);
    i2c_w(I2C_SLAVE_ADDR, addr << 1);
    i2c_w(I2C_INTR_STAT, 0x1ff);
    i2c_w(I2C_FIFO_ADDR_CLR, 1);
    i2c_w(I2C_INTR_MASK, 0x2f | 0x100 | 0x20);
    i2c_w(I2C_TRANSFER_LEN, out.len() as u32);
    if read {
        i2c_w(I2C_TRANSFER_LEN_AUX, input.len() as u32);
        i2c_w(I2C_TRANSAC_LEN, 2);
    } else {
        i2c_w(I2C_TRANSAC_LEN, 1);
    }
    for &b in out {
        unsafe { ((I2C + I2C_DATA) as *mut u8).write_volatile(b) };
    }
    i2c_w(I2C_MCU_INTR, 1);
    i2c_w(I2C_START, 1);
    let start = unsafe { ticks() };
    let mut stat;
    loop {
        stat = i2c_r(I2C_INTR_STAT) & 0x1ff;
        if stat != 0 || unsafe { ticks().wrapping_sub(start) >= ticks_per_ms * 20 } {
            break;
        }
    }
    i2c_w(I2C_INTR_STAT, 0x1ff);
    // Completion alone; any of ACKERR, HS NACK, arbitration, timeout or bus error fails.
    if stat & 0x16e != 0 || stat & 1 == 0 {
        i2c_w(I2C_FIFO_ADDR_CLR, 1);
        unsafe { I2C_FAIL = I2C_FAIL.wrapping_add(1) & 0xffff | (stat | 0x8000) << 16 };
        return false;
    }
    for b in input.iter_mut() {
        *b = unsafe { ((I2C + I2C_DATA) as *const u8).read_volatile() };
    }
    unsafe { I2C_OK = I2C_OK.wrapping_add(1) };
    true
}
/// The charger's registers, for charger.rs.
struct ChargerBus;
impl charger::Bus for ChargerBus {
    fn read(&mut self, reg: u8) -> Option<u8> {
        let mut b = [0];
        i2c_transfer(CHARGER_ADDR, &[reg], &mut b).then_some(b[0])
    }
    fn write(&mut self, reg: u8, value: u8) -> Option<()> {
        i2c_transfer(CHARGER_ADDR, &[reg, value], &mut []).then_some(())
    }
}

/// cpu0's clock in kHz, measured: a chain of 64 dependent adds per pass (one
/// cycle each on a Cortex-A53) timed against the 13 MHz counter; the fastest
/// of `runs`, so a preemption only costs a run.
pub fn measure_khz(runs: u32) -> u32 {
    let mut best = u64::MAX;
    for _ in 0..runs {
        let start = crate::process::counter();
        let mut x: usize = 0;
        for _ in 0..1024 {
            unsafe {
                core::arch::asm!(".rept 64", "add {x}, {x}, #1", ".endr", x = inout(reg) x, options(nomem, nostack));
            }
        }
        core::hint::black_box(x);
        best = best.min(crate::process::counter().wrapping_sub(start));
    }
    (64 * 1024 * 13_000u64 / best.max(1)) as u32
}
fn auxadc(channel: u16) -> u32 {
    if pmic_write(REQUEST0, 1 << channel).is_none() {
        return 0;
    }
    for _ in 0..20 {
        unsafe { delay_ms(1) };
        if let Some(v) = pmic_read(ADC0 + 2 * channel) {
            if v & 0x8000 != 0 {
                return u32::from(v);
            }
        }
    }
    0
}
/// The fuel gauge's latched current and charge (MT6357 FGADC, as Linux's
/// mt6357_gauge.c reads them): raw words.
#[cfg_attr(not(target_arch = "aarch64"), allow(dead_code))]
fn gauge_raw() -> [u32; 3] {
    let mut out = [0; 3];
    if pmic_write(0xd0a, 1).is_none() {
        return out;
    }
    for _ in 0..1000 {
        if pmic_read(0xd0a).is_some_and(|v| v & 0x8000 != 0) {
            break;
        }
    }
    out[0] = pmic_read(0xd8a).map_or(0, u32::from);
    out[1] = pmic_read(0xd12).map_or(0, u32::from);
    out[2] = pmic_read(0xd14).map_or(0, u32::from);
    let _ = pmic_write(0xd0a, 8);
    for _ in 0..1000 {
        if pmic_read(0xd0a).is_some_and(|v| v & 0x8000 == 0) {
            break;
        }
    }
    let _ = pmic_write(0xd0a, 0);
    out
}
/// GET POWER POWER_HW|page: twelve raw words of the power hardware (value,
/// arg, data, tail), for `power hw` in /dev/violet/sys (Runtime passes it
/// from the Open Runtime only, which allows the cable and system apps). It
/// changes no clock or supply, but it is not free of writes: pages 3 and 7
/// start AUXADC conversions and page 3 latches the fuel gauge (PMIC
/// writes); pages 2 and 5 time the CPU in a busy loop. Pages:
/// 0 the PLLs and dividers (L, LL, CCI); 1 VPROC and VSRAM_PROC; 2 eFuse,
/// MAINPLL, SPM power status and cpu0's measured clock; 3 the AUXADC
/// channels, the fuel gauge and the battery; 4 which supplies are on; 5 the
/// governor (bin, why not, point, supplies, boot clocks, load, battery
/// temperature); 6 the load meter; 7 the charger; 8-9 the time at each
/// point and the changes made; 10-11 the loader's devinfo; 12-16 the I2C
/// devices LK's device tree names (the first fifteen); 17 the battery
/// charger's registers; 18 its last report, the I2C counts, the battery's
/// voltage and the fuel gauge (which latches it); 19 the charger's
/// registers 0x00-0x07 as Power found them at start (the bootloader's).
pub fn hw_page(board: &mut Hardware, page: u32) -> Message {
    let words: [u32; 12] = match page {
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        0 => [
            mmio(APMIXED, 0x21c), mmio(APMIXED, 0x220), mmio(APMIXED, 0x228),
            mmio(APMIXED, 0x20c), mmio(APMIXED, 0x210), mmio(APMIXED, 0x218),
            mmio(APMIXED, 0x22c), mmio(APMIXED, 0x230), mmio(APMIXED, 0x238),
            mmio(MCUCFG, 0x7a0), mmio(MCUCFG, 0x7a4), mmio(MCUCFG, 0x7c0),
        ],
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        1 if ready() => {
            let mut w = [0; 12];
            for (i, a) in [0x1488u16, 0x14aa, 0x14a2, 0x14a4, 0x1490, 0x1496, 0x19b2, 0x19fa, 0x19cc, 0x19ce, 0x19ba, 0x19c0].into_iter().enumerate() {
                w[i] = pmic_read(a).map_or(0, u32::from);
            }
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        2 => [
            mmio(EFUSE, 0x78), mmio(EFUSE, 0x210), mmio(EFUSE, 0x1c), mmio(EFUSE, 0x190),
            mmio(EFUSE, 0x194), mmio(EFUSE, 0x198), mmio(APMIXED, 0x23c), mmio(APMIXED, 0x240),
            mmio(APMIXED, 0x44), mmio(SPM, 0x180), mmio(SPM, 0x184), measure_khz(8),
        ],
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        3 if ready() => {
            let g = gauge_raw();
            [
                auxadc(3), auxadc(4), auxadc(5), auxadc(6), auxadc(7), auxadc(11),
                pmic_read(0xd08).map_or(0, u32::from), g[0], g[1], g[2],
                pmic_read(0x0008).map_or(0, u32::from), millivolts().unwrap_or(0),
            ]
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        4 if ready() => {
            // Which supplies are on: bit 15 of each LDO's status word, bit 0 of each buck's.
            const LDOS: [u16; 24] = [0x1a16, 0x1916, 0x1a2a, 0x1a3e, 0x1a52, 0x1b2c, 0x1b96, 0x1a66, 0x1a7a, 0x1a96, 0x1aaa, 0x1b42, 0x192a,
                0x193e, 0x1952, 0x1966, 0x197a, 0x1abe, 0x1ad2, 0x1996, 0x1ae6, 0x1afa, 0x1b16, 0x19ac];
            const BUCKS: [u16; 5] = [0x1624, 0x15a4, 0x1524, 0x14a4, 0x1694];
            let mut on = 0u32;
            for (i, a) in LDOS.iter().enumerate() {
                on |= u32::from(pmic_read(*a).is_some_and(|v| v & 0x8000 != 0)) << i;
            }
            let mut bucks = 0u32;
            for (i, a) in BUCKS.iter().enumerate() {
                bucks |= u32::from(pmic_read(*a).is_some_and(|v| v & 1 != 0)) << i;
            }
            [on, bucks, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0]
        }
        5 => {
            let (index, vproc, vsram, b) = board.dvfs.as_ref().map_or((0, 0, 0, Default::default()), |c| (c.index as u32, c.vproc_uv, c.vsram_uv, c.boot));
            let b: cpufreq::Boot = b;
            [board.level, board.why, index, vproc, vsram, b.l_khz, b.cci_khz, b.ll_khz, b.vproc_uv, measure_khz(4),
             board.meter.last().unwrap_or(u32::MAX), board.last_temp_sample]
        }
        #[cfg(target_arch = "aarch64")]
        8 | 9 => {
            // Time at each point (ms; the current one up to now) and the changes made.
            let mut r = board.residency;
            if let Some(c) = board.dvfs.as_ref() {
                r[c.index] = r[c.index].wrapping_add(crate::process::now_ms().saturating_sub(board.entered) as u32);
            }
            let mut w = [0; 12];
            if page == 8 {
                w[0] = board.changes;
                w[1..12].copy_from_slice(&r[..11]);
            } else {
                w[..5].copy_from_slice(&r[11..]);
                w[5] = board.dvfs.as_ref().map_or(0, |c| c.index as u32);
            }
            w
        }
        6 => {
            // The supervisor's load meter (system/supervisor/loadmeter.h).
            let m = (STATUS_PAGE + 0xf00) as *const u32;
            let mut w = [0; 12];
            for (i, v) in w.iter_mut().take(6).enumerate() {
                *v = unsafe { m.add(i).read_volatile() };
            }
            w[6] = crate::process::now_ms() as u32;
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        7 if ready() => {
            // The charger's control words, ISENSE and BATSNS.
            let mut w = [0; 12];
            for (i, a) in [0xb88u16, 0xb8a, 0xb8c, 0xb9a, 0xa88].into_iter().enumerate() {
                w[i] = pmic_read(a).map_or(0, u32::from);
            }
            w[5] = auxadc(1);
            w[6] = auxadc(0);
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        12..=16 => {
            // The loader's list of LK's I2C devices (boot/loader/loader.c i2c_handoff).
            let mut w = [0; 12];
            let base = HANDOFF + 0xe00 + (page as usize - 12) * 48;
            for (i, v) in w.iter_mut().enumerate() {
                *v = unsafe { ((base + 4 * i) as *const u32).read_volatile() };
            }
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        17 => {
            // The charger's registers 0x00-0x0b (0xdead00nn where a read failed).
            let mut w = [0; 12];
            for (i, v) in w.iter_mut().enumerate() {
                *v = charger::Bus::read(&mut ChargerBus, i as u8).map_or(0xdead_0000 | i as u32, u32::from);
            }
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        18 if ready() => {
            // The charger's last report, the I2C counts, and the battery: mV
            // and the fuel gauge's latched current (raw, page 3's word 7).
            let c = &board.charger;
            let [a, b] = c.last.words();
            let g = gauge_raw();
            [a, b, u32::from(c.last.status2), c.last.rewrites, c.id.map_or(0xffff_ffff, u32::from),
             unsafe { I2C_OK }, unsafe { I2C_FAIL }, millivolts().unwrap_or(0), g[0], g[1], g[2], crate::process::now_ms() as u32]
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        19 => {
            // The charger's registers 0x00-0x07 as Power found them (LK's).
            let f = board.charger.found;
            let mut w = [0; 12];
            for (v, b) in w.iter_mut().zip(f) {
                *v = u32::from(b);
            }
            w
        }
        // Raw bring-up pages: the 64-bit image only (the 32-bit catalog is full).
        #[cfg(target_arch = "aarch64")]
        10 | 11 => {
            // The loader's devinfo words, in two pages of twelve and four.
            let mut w = [0; 12];
            let base = HANDOFF + 0xf60 + if page == 10 { 0 } else { 48 };
            for (i, v) in w.iter_mut().enumerate().take(if page == 10 { 12 } else { 4 }) {
                *v = unsafe { ((base + 4 * i) as *const u32).read_volatile() };
            }
            w
        }
        _ => return Message::error(EMPTY),
    };
    let mut r = Message::result(words[0]).with_arg(words[1]);
    for (i, w) in words[2..10].iter().enumerate() {
        r.data[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
    }
    r.tail[..4].copy_from_slice(&words[10].to_le_bytes());
    r.tail[4..].copy_from_slice(&words[11].to_le_bytes());
    r
}
/// The power key: MT6357 TOPSTATUS bit 1 (PWRKEY_DEB), 0 while pressed, as in
/// Linux's mtk-pmic-keys. One wrapper read, so the Open Runtime can poll it.
const TOPSTATUS: u16 = 0x0024;
pub fn key() -> Message {
    if read_reg(0xa0) & 1 == 0 || read_reg(STATUS) & (1 << 22) == 0 {
        return Message::error(OFFLINE);
    }
    match pmic_read(TOPSTATUS) {
        Some(top) => Message::result(u32::from(top & (1 << 1) == 0)),
        None => Message::error(OFFLINE),
    }
}
pub fn command(value: u32) -> Message {
    match value {
        // Runtime blanks scanout and consumes the first touch on wake.
        0 | 1 => Message::result(value),
        2 if ready() => {
            if let Some(control) = pmic_read(POWER_CONTROL) {
                if control & 1 != 0 && pmic_write(POWER_CONTROL, control & !1).is_some() {
                    return Message::result(value);
                }
            }
            Message::error(OFFLINE)
        }
        _ => Message::error(OFFLINE),
    }
}

// Radio requests are serialized by the Power process. Preserve the inherited
// state of each masked field, including rails already enabled by firmware.
// The sequence itself (order, save, verify, reverse restore) is
// policy::Sequence, tested on the host against these same fields.
const RADIO_FIELDS: [Field;5] = [
    Field {addr:0x1a58,mask:1,on:1},           // VCN18
    Field {addr:0x1c1c,mask:3 << 8,on:1 << 8}, // 3.3 V selector, as in mt6357-regulator.c
    Field {addr:0x1b1c,mask:1,on:1},           // VCN33 shared analog supply
    Field {addr:0x0788,mask:7 << 3,on:1 << 5}, // XO_WCN manual mode, enabled
    Field {addr:0x1b88,mask:1,on:1},           // VCN28
];
struct Pmic;
impl Regs for Pmic {
    fn read(&mut self, addr: u16) -> Option<u16> { pmic_read(addr) }
    fn write(&mut self, addr: u16, value: u16) -> Option<()> { pmic_write(addr, value) }
    fn settle(&mut self) { unsafe { delay_ms(1) } }
}
// Only the service thread uses the saved rail state.
static mut RAILS: Sequence = Sequence::new();
fn rails() -> &'static mut Sequence {
    unsafe { &mut *core::ptr::addr_of_mut!(RAILS) }
}
fn restore_rails() -> Option<()> {
    rails().restore(&RADIO_FIELDS, &mut Pmic)
}
fn enable_rails() -> Option<()> {
    if !ready() || rails().active() != 0 {return None;}
    // Never change an active consumer's voltage.
    if pmic_read(0x1b2c)? & 0x8000 != 0 && pmic_read(0x1c1c)? & 0x300 != 0x100 {
        return None;
    }
    rails().enable(&RADIO_FIELDS, &mut Pmic)?;
    let mut status=0;
    for (i,addr) in [0x1a66,0x1b2c,0x1b96].into_iter().enumerate() {
        status |= u32::from(pmic_read(addr)? >> 15) << i;
    }
    unsafe { (0x09201004 as *mut u32).write_volatile(status); }
    (status==7).then_some(())
}
pub fn radio_rails(enable: bool) -> Message {
    if enable && enable_rails().is_some() {return Message::result(1);}
    let restored=restore_rails().is_some();
    if !enable && restored {Message::result(0)} else {Message::error(OFFLINE)}
}

pub fn usb_supply() -> Message {
    // MT6357 VUSB33 enable and physical regulator acknowledgement.
    if let Some(original)=pmic_read(0x199c) {
        if original&1 != 0 || pmic_write(0x199c,original|1).is_some() {
            for _ in 0..20 {
                if pmic_read(0x19ac).is_some_and(|v|v&0x8000!=0) {return Message::result(1);}
                unsafe { delay_ms(1) };
            }
        }
    }
    Message::error(OFFLINE)
}

// MT6357 RTC, from Motorola's drivers/misc/mediatek/rtc/mt6357 and
// include/linux/mfd/mt6357/registers.h. The bootloader enters fastboot when
// RTC_PDN1 bit 13 is set, which is how rtc_mark_fast() requests it.
const RTC_BBPU: u16 = 0x0588;
const RTC_PDN1: u16 = 0x05b4;
const RTC_PROT: u16 = 0x05bc;
const RTC_WRTGR: u16 = 0x05c2;
const RTC_FAST_BOOT: u16 = 1 << 13;
fn rtc_commit() -> Option<()> {
    pmic_write(RTC_WRTGR, 1)?;
    for _ in 0..500 {
        if pmic_read(RTC_BBPU)? & (1 << 6) == 0 {
            return Some(());
        }
        unsafe { delay_ms(1) };
    }
    None
}
fn set_fastboot(enable: bool) -> Option<()> {
    if !ready() {
        return None;
    }
    for key in [0x586a, 0x9136] {
        pmic_write(RTC_PROT, key)?;
        rtc_commit()?;
    }
    let pdn1 = pmic_read(RTC_PDN1)?;
    let wanted = if enable { pdn1 | RTC_FAST_BOOT } else { pdn1 & !RTC_FAST_BOOT };
    pmic_write(RTC_PDN1, wanted)?;
    rtc_commit()?;
    (pmic_read(RTC_PDN1)? == wanted).then_some(())
}
pub fn fastboot_mark(enable: bool) -> Message {
    match set_fastboot(enable) {
        Some(()) => Message::result(u32::from(enable)),
        None => Message::error(OFFLINE),
    }
}

// Audio reaches the PMIC through Power, which serializes every wrapper access.
// Audio may read and write the MT6357 audio block (AUD_TOP, AUDDEC, AUDENC,
// ACCDET and ZCD at 0x2080-0x233e) and only the named bits elsewhere: the
// 26 MHz audio clock buffer, the audio link pad modes and directions, and their Schmitt
// triggers. Everything else, including every regulator, is refused.
const AUDIO_BLOCK: core::ops::RangeInclusive<u16> = 0x2080..=0x233e;
const AUDIO_FIELDS: [(u16, u16); 10] = [
    (0x0024, 0x0000), // TOPSTATUS: read only (power and home key)
    (0x07ac, 0x2000), // DCXO_CW14 XO_AUDIO_EN_M
    (0x00b6, 0xffff), // GPIO_MODE2: audio MOSI pads
    (0x00b8, 0xffff), // GPIO_MODE2_SET
    (0x00ba, 0xffff), // GPIO_MODE2_CLR
    (0x00bc, 0xffff), // GPIO_MODE3: audio MISO pads (microphone)
    (0x00be, 0xffff), // GPIO_MODE3_SET
    (0x00c0, 0xffff), // GPIO_MODE3_CLR
    (0x0088, 0xff00), // GPIO_DIR0: audio MOSI and MISO pad directions
    (0x002c, 0x0ff0), // SMT_CON1: audio pad Schmitt triggers
];
// Camera may switch the MT6357 camera LDOs and nothing else: VCAMIO (1.8 V,
// the sensors' I/O), VCAMD (the rear and front sensors' core, 1.0-1.8 V) and
// VCAMA (2.8 V analog for the third sensor), with the voltage selectors of the
// last two. Their status registers are read only.
const CAMERA_FIELDS: [(u16, u16); 8] = [
    (0x1a9c, 0x0001), // LDO_VCAMIO_CON0: enable
    (0x1aaa, 0x0000), // LDO_VCAMIO_CON1: status
    (0x1a88, 0x0001), // LDO_VCAMD_CON0: enable
    (0x1a96, 0x0000), // LDO_VCAMD_CON1: status
    (0x1c94, 0x0f00), // VCAMD_ANA_CON0: voltage
    (0x1a6c, 0x0001), // LDO_VCAMA_CON0: enable
    (0x1a7a, 0x0000), // LDO_VCAMA_CON1: status
    (0x1c8c, 0x0f00), // VCAMA_ANA_CON0: voltage
];
pub fn camera_pmic(op: u32, addr: u32, arg: u32) -> Message {
    let Ok(addr) = u16::try_from(addr) else { return Message::error(DENIED) };
    let Some(&(_, mask)) = CAMERA_FIELDS.iter().find(|f| f.0 == addr) else {
        return Message::error(DENIED);
    };
    pmic_access(op, addr, arg, mask)
}
/// GET reads `addr`. EXECUTE writes `arg & 0xffff` under the mask in its high half.
pub fn audio_pmic(op: u32, addr: u32, arg: u32) -> Message {
    let Ok(addr) = u16::try_from(addr) else { return Message::error(DENIED) };
    let allowed = if AUDIO_BLOCK.contains(&addr) && addr & 1 == 0 {
        0xffff
    } else if let Some(&(_, mask)) = AUDIO_FIELDS.iter().find(|f| f.0 == addr) {
        mask
    } else {
        return Message::error(DENIED);
    };
    pmic_access(op, addr, arg, allowed)
}
fn pmic_access(op: u32, addr: u16, arg: u32, allowed: u16) -> Message {
    if !ready() {
        return Message::error(OFFLINE);
    }
    if op == EXECUTE {
        let mask = (arg >> 16) as u16;
        if mask & !allowed != 0 || mask == 0 {
            return Message::error(DENIED);
        }
        let value = arg as u16 & mask;
        // Set and clear registers act on written ones, so write them directly.
        let write = if matches!(addr, 0x00b8 | 0x00ba | 0x00be | 0x00c0) {
            Some(value)
        } else {
            pmic_read(addr).map(|old| (old & !mask) | value)
        };
        if write.and_then(|v| pmic_write(addr, v)).is_none() {
            return Message::error(OFFLINE);
        }
    }
    match pmic_read(addr) {
        Some(v) => Message::result(u32::from(v)),
        None => Message::error(OFFLINE),
    }
}
