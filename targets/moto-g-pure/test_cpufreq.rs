//! Host test (`make test-unit`) of the handset's CPU frequency and supply
//! (cpufreq.rs) and the battery thermistor (sensors.rs), against a model of
//! the PLLs, the dividers and the two regulators that starts as this phone's
//! bootloader leaves them (read on the XT2163DL, November 28, 2026), driven
//! by Power's own governor (services/power/policy.rs). Every register write
//! is checked against the rules: no domain ever runs faster than the supply
//! carries, a PLL changes only while its domain is on the crystal, VSRAM_PROC
//! is never below VPROC, and only the vendor table's voltages are set.
#![allow(dead_code)]
#[path = "../../services/power/policy.rs"]
mod policy;
#[path = "cpufreq.rs"]
mod cpufreq;
#[path = "sensors.rs"]
mod sensors;
use cpufreq::*;
use policy::{Board, DvfsMode, DvfsStep, Manager, Opp, Reading, Snapshot, Zone};
use std::collections::HashMap;

/// kHz to the nearest MHz (the PCW is set from whole MHz, so a point reads back a kHz off).
fn mhz(khz: u32) -> u32 {
    (khz + 500) / 1000
}

/// What the phone's bootloader left (`power hw 0` and `1`): L 1500 MHz, LL
/// 920 MHz, CCI 600 MHz, VPROC 0.8 V, VSRAM_PROC 0.9 V.
fn phone() -> Model {
    let mut m = Model::default();
    for (a, v) in [(L_CON0, 0x191), (L_CON1, 0x811c_d89d), (LL_CON0, 0x191), (LL_CON1, 0x0111_b13b), (CCI_CON0, 0x191), (CCI_CON1, 0x8217_13b1)] {
        m.apmixed.insert(a, v);
    }
    for (a, v) in [(L_DIV, 0x10a00), (LL_DIV, 0xaff), (CCI_DIV, 0x10a00)] {
        m.mcucfg.insert(a, v);
    }
    m.pmic.insert(VPROC.vosel, 0x2d);
    m.pmic.insert(VSRAM_PROC.vosel, 0x3d);
    m.level = 4;
    m
}

#[derive(Default)]
struct Model {
    apmixed: HashMap<usize, u32>,
    mcucfg: HashMap<usize, u32>,
    pmic: HashMap<u16, u16>,
    level: usize,
    /// The regulators stop following their selectors (a failed read-back).
    stuck: bool,
    writes: usize,
    pll_writes: usize,
    clock_us: u64,
}
impl Model {
    fn vproc_uv(&self) -> u32 {
        vosel_uv(self.pmic[&VPROC.vosel])
    }
    fn vsram_uv(&self) -> u32 {
        vosel_uv(self.pmic[&VSRAM_PROC.vosel])
    }
    /// A domain's clock now: the crystal counts as nothing to carry.
    fn khz(&self, d: &Domain) -> u32 {
        let div = self.mcucfg[&d.div];
        if (div & MUX_MASK) >> MUX_SHIFT == MUX_CRYSTAL {
            return 26_000;
        }
        khz_of(self.apmixed[&d.con1], div).expect("a divider the model knows")
    }
    /// The rules, after every write.
    fn check(&self) {
        let v = self.vproc_uv();
        for (d, table, name) in [(&L, &tables::L[self.level], "L"), (&CCI, &tables::CCI[self.level], "CCI"), (&LL, &tables::LL[self.level], "LL")] {
            let khz = self.khz(d);
            if khz == 26_000 {
                continue;
            }
            let need = supply_for(table, khz.saturating_sub(2_000)).unwrap_or_else(|| panic!("{name} at {khz} kHz is above the table"));
            assert!(v >= need, "{name} at {khz} kHz on {v} uV (needs {need})");
        }
        assert!(self.vsram_uv() >= v, "VSRAM {} below VPROC {v}", self.vsram_uv());
    }
}
impl Hw for Model {
    fn apmixed(&mut self, offset: usize) -> u32 {
        *self.apmixed.get(&offset).unwrap_or_else(|| panic!("read of APMIXED {offset:#x}"))
    }
    fn set_apmixed(&mut self, offset: usize, value: u32) {
        let d = [&L, &LL, &CCI].into_iter().find(|d| d.con1 == offset).unwrap_or_else(|| panic!("write of APMIXED {offset:#x}"));
        assert_eq!((self.mcucfg[&d.div] & MUX_MASK) >> MUX_SHIFT, MUX_CRYSTAL, "a PLL changed while its domain runs from it");
        assert!(value & PCW_CHANGE != 0, "a PCW change without its change bit");
        self.apmixed.insert(offset, value);
        self.writes += 1;
        self.pll_writes += 1;
        self.check();
    }
    fn mcucfg(&mut self, offset: usize) -> u32 {
        *self.mcucfg.get(&offset).unwrap_or_else(|| panic!("read of MCUCFG {offset:#x}"))
    }
    fn set_mcucfg(&mut self, offset: usize, value: u32) {
        assert!(self.mcucfg.contains_key(&offset), "write of MCUCFG {offset:#x}");
        self.mcucfg.insert(offset, value);
        self.writes += 1;
        self.check();
    }
    fn pmic(&mut self, addr: u16) -> Option<u16> {
        // The read-back registers report the selectors (with other bits beside them).
        if addr == VPROC.da {
            return Some(if self.stuck { 0x3b2d } else { 0x3b00 | self.pmic[&VPROC.vosel] });
        }
        if addr == VSRAM_PROC.da {
            return Some(if self.stuck { 0x3d23 } else { self.pmic[&VSRAM_PROC.vosel] << 8 | 0x23 });
        }
        self.pmic.get(&addr).copied()
    }
    fn set_pmic(&mut self, addr: u16, value: u16) -> Option<()> {
        assert!(addr == VPROC.vosel || addr == VSRAM_PROC.vosel, "write of PMIC {addr:#x}");
        let uv = vosel_uv(value);
        if addr == VPROC.vosel {
            let table = &tables::L[self.level];
            assert!(table.iter().any(|p| vosel(p.uv) == Some(value & 0x7f)) || uv == 800_000, "VPROC {uv} uV is no point's");
        } else {
            assert!((900_000..=1_125_000).contains(&uv), "VSRAM {uv} uV");
        }
        if !self.stuck {
            self.pmic.insert(addr, value & 0x7f);
        }
        self.writes += 1;
        self.check();
        Some(())
    }
    fn delay_us(&mut self, us: u32) {
        self.clock_us += u64::from(us);
    }
}

#[test]
fn the_vendor_speed_bins() {
    // This phone: segment 1, "ly" 1 (bit 1 clear): the MT6762's 2.0 GHz bin.
    assert_eq!(cpu_level(1, 1), 4);
    for (segment, ly, level) in [(0, 0, 3), (2, 0, 2), (5, 0, 2), (3, 0, 3), (4, 0, 3), (7, 0, 4), (8, 0, 4), (9, 0, 4), (15, 0, 4), (25, 0, 4),
                                 (20, 0, 6), (32, 0, 7), (6, 0, 3), (33, 0, 3), (1, 2, 5), (0, 2, 5), (32, 2, 8)] {
        assert_eq!(cpu_level(segment, ly), level, "segment {segment} ly {ly}");
    }
    // Bin 4 tops out at the G25's 2.0 GHz, its LL cluster at 1.5 GHz.
    assert_eq!(tables::L[4][15].khz, 2_001_000);
    assert_eq!(tables::LL[4][15].khz, 1_500_000);
    assert_eq!(tables::L[4][0], Point { khz: 900_000, uv: 600_000, postdiv: 2, clkdiv: 1 });
}

#[test]
fn the_tables_are_sound() {
    for level in 0..9 {
        for (name, t) in [("L", &tables::L[level]), ("LL", &tables::LL[level]), ("CCI", &tables::CCI[level])] {
            for w in t.windows(2) {
                assert!(w[0].khz < w[1].khz && w[0].uv <= w[1].uv, "{name}{level}: {w:?}");
            }
            for p in t {
                assert_eq!(vosel_uv(vosel(p.uv).unwrap()), p.uv, "{name}{level}: {p:?} off the regulator's grid");
                assert!((600_000..=1_118_750).contains(&p.uv));
                let vco = p.khz as u64 * p.postdiv as u64 * p.clkdiv as u64;
                assert!((1_500_000..=3_800_000).contains(&vco), "{name}{level}: {p:?}");
                // The PCW gives the point's frequency back within a MHz.
                let con1 = postdiv_code(p.postdiv).unwrap() << POSTDIV_SHIFT | pcw(p);
                let div = clkdiv_code(p.clkdiv).unwrap() << CLKDIV_SHIFT | MUX_PLL << MUX_SHIFT;
                assert!(khz_of(con1, div).unwrap().abs_diff(p.khz) < 1_000, "{name}{level}: {p:?}");
            }
        }
        // One supply: the CCI at point i never needs more than the L cluster
        // there, and the LL cluster's slowest point no more than the slowest.
        for i in 0..16 {
            assert!(tables::CCI[level][i].uv <= tables::L[level][i].uv, "level {level} point {i}");
        }
        assert!(tables::LL[level][0].uv <= tables::L[level][0].uv);
    }
}

#[test]
fn start_reads_the_bootloader_state() {
    let mut m = phone();
    let c = Cpufreq::start(&mut m, 4, Some(VSRAM)).unwrap();
    assert_eq!((c.boot.l_khz / 1000, c.boot.cci_khz / 1000, c.boot.ll_khz / 1000), (1500, 600, 920));
    assert_eq!((c.boot.vproc_uv, c.boot.vsram_uv), (800_000, 900_000));
    // LL at 920 MHz needs 0.76875 V: until it is parked, nothing slower than the 1617 MHz point.
    assert_eq!(c.floor, 6);
    assert_eq!(c.index, 6);
    assert_eq!(m.writes, 0, "start only reads");
}

#[test]
fn start_refuses_what_it_cannot_vouch_for() {
    let mut m = phone();
    m.mcucfg.insert(L_DIV, 0x10800); // on the crystal
    assert_eq!(Cpufreq::start(&mut m, 4, Some(VSRAM)).err(), Some(Refusal::NotOnPll));
    let mut m = phone();
    m.apmixed.insert(L_CON1, 0x8000_0000 | pcw(&Point { khz: 2_200_000, uv: 0, postdiv: 1, clkdiv: 1 }));
    assert_eq!(Cpufreq::start(&mut m, 4, Some(VSRAM)).err(), Some(Refusal::AboveTable));
    let mut m = phone();
    m.pmic.insert(VPROC.vosel, vosel(700_000).unwrap());
    assert_eq!(Cpufreq::start(&mut m, 4, Some(VSRAM)).err(), Some(Refusal::Undervolted));
    assert_eq!(Cpufreq::start(&mut phone(), 9, Some(VSRAM)).err(), Some(Refusal::Tables));
    // Without a VSRAM rule, VPROC never goes above where VSRAM is (0.9 V).
    let c = Cpufreq::start(&mut phone(), 4, None).unwrap();
    assert_eq!(tables::L[4][c.top()].uv, 875_000);
}

/// Power's board on the model (as targets/moto-g-pure/power.rs builds it).
struct Phone {
    m: Model,
    c: Cpufreq,
    opps: &'static [Opp],
    load: u32,
}
impl Phone {
    fn boot() -> Phone {
        let mut m = phone();
        let mut c = Cpufreq::start(&mut m, 4, Some(VSRAM)).unwrap();
        assert!(c.park_ll(&mut m));
        assert_eq!(mhz(m.khz(&LL)), 400);
        assert!(c.set_point(&mut m, 0) && c.set_supply(&mut m, 600_000));
        let opps: Vec<Opp> = c.l_table().iter().map(|p| Opp { khz: p.khz, uv: p.uv }).collect();
        Phone { m, c, opps: Box::leak(opps.into_boxed_slice()), load: 0 }
    }
}
impl Board for Phone {
    fn temperature(&mut self) -> Reading {
        Reading::Absent
    }
    fn load_percent(&mut self) -> Option<u32> {
        Some(self.load)
    }
    fn opps(&self) -> &'static [Opp] {
        self.opps
    }
    fn apply(&mut self, step: DvfsStep) -> bool {
        match step {
            DvfsStep::Voltage(uv) => self.c.set_supply(&mut self.m, uv),
            DvfsStep::Frequency(khz) => {
                let i = self.c.l_table().iter().position(|p| p.khz == khz).unwrap();
                self.c.set_point(&mut self.m, i)
            }
        }
    }
    fn dvfs_off(&mut self) -> bool {
        self.c.restore(&mut self.m)
    }
    fn power(&mut self, _: u32) -> bool {
        true
    }
    fn screen_peripherals(&mut self, _: bool) {}
    fn publish(&mut self, _: &Snapshot) {}
}
const ZONE: Zone = Zone { warm: 42_000, hot: 47_000, critical: 60_000, hysteresis: 3_000 };
const VSRAM: VsramRule = VsramRule { above_uv: 100_000, min_uv: 900_000, max_uv: 1_125_000 };

#[test]
fn boot_parks_the_ll_cluster_and_goes_to_the_slowest_point() {
    let p = Phone::boot();
    assert_eq!((mhz(p.m.khz(&L)), mhz(p.m.khz(&CCI)), mhz(p.m.khz(&LL))), (900, 300, 400));
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (600_000, 900_000));
    assert_eq!(p.c.floor, 0);
}

#[test]
fn the_governor_on_the_model_keeps_every_rule() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    // A pseudo-random load, 20 minutes of governor ticks.
    let mut seed = 7u32;
    let mut seen = std::collections::BTreeSet::new();
    for t in 0..12_000u64 {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        if t % 25 == 0 {
            p.load = (seed >> 16) % 101;
        }
        g.tick(&mut p, t * 100);
        assert!(p.m.khz(&L).abs_diff(p.c.l_table()[p.c.index].khz) < 1_000);
        assert_eq!(g.dvfs.current, p.c.index);
        seen.insert(p.c.index);
    }
    assert!(seen.len() > 8, "the load moved it over most points: {seen:?}");
    // Full load: the top point, 2.0 GHz on 1.11875 V, VSRAM_PROC at 1.125 V.
    p.load = 100;
    g.tick(&mut p, 2_000_000);
    assert_eq!((mhz(p.m.khz(&L)), p.m.vproc_uv(), p.m.vsram_uv()), (2001, 1_118_750, 1_125_000));
    assert_eq!(mhz(p.m.khz(&CCI)), 1048);
    // Idle: back down after the hold, and the supplies follow.
    p.load = 0;
    for t in 0..10 {
        g.tick(&mut p, 2_000_100 + t * 100);
    }
    assert_eq!((mhz(p.m.khz(&L)), p.m.vproc_uv(), p.m.vsram_uv()), (900, 600_000, 900_000));
}

#[test]
fn screen_off_without_a_lock_is_the_slowest_point() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    p.load = 100;
    g.tick(&mut p, 0);
    assert_eq!(p.c.index, 15);
    assert_eq!(g.sleep(&mut p, 10), Ok(0));
    g.tick(&mut p, 20);
    assert_eq!((p.c.index, p.m.vproc_uv()), (0, 600_000), "at once, whatever the load");
    // A held lock lets the load count again.
    g.lock(&mut p, 0x105, policy::KIND_AUDIO, true, 30).ok();
    g.tick(&mut p, 40);
    assert_eq!(p.c.index, 0, "no new lock with the screen off");
    assert!(g.wake(&mut p));
    g.tick(&mut p, 50);
    assert_eq!(p.c.index, 15);
}

#[test]
fn pinned_and_off() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(9), 0));
    assert_eq!(mhz(p.m.khz(&L)), 1809);
    p.load = 100;
    g.tick(&mut p, 100);
    assert_eq!(p.c.index, 9, "pinned, whatever the load");
    assert!(!g.set_dvfs(&mut p, DvfsMode::Pinned(16), 200));
    // Off: exactly the bootloader's clock and supply words again.
    assert!(g.set_dvfs(&mut p, DvfsMode::Off, 300));
    let b = phone();
    for a in [L_CON1, CCI_CON1] {
        assert_eq!(p.m.apmixed[&a] & !PCW_CHANGE, b.apmixed[&a] & !PCW_CHANGE, "APMIXED {a:#x}");
    }
    assert_eq!(p.m.mcucfg[&L_DIV], b.mcucfg[&L_DIV]);
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (800_000, 900_000));
    let writes = p.m.writes;
    p.load = 0;
    for t in 0..20 {
        g.tick(&mut p, 400 + t * 100);
    }
    assert_eq!(p.m.writes, writes, "off: the governor leaves it alone");
    assert!(g.set_dvfs(&mut p, DvfsMode::Auto, 3_000));
}

#[test]
fn a_regulator_that_does_not_follow_stops_the_climb() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    p.m.stuck = true;
    p.load = 100;
    for t in 0..20 {
        g.tick(&mut p, t * 100);
    }
    // The supply never confirmed, so no clock rose above what it carries.
    assert_eq!(mhz(p.m.khz(&L)), 900);
    assert_eq!(g.dvfs.current, 0);
}

#[test]
fn the_battery_thermistor() {
    // On the phone at a desk: 0x8552 (1362 of 4095, 598 mV).
    let mc = sensors::battery_mc(0x8552).unwrap();
    assert!((27_000..=31_000).contains(&mc), "{mc}");
    assert_eq!(sensors::battery_mc(0x0552), None, "not ready");
    assert_eq!(sensors::battery_mc(0x8000), None, "shorted");
    assert_eq!(sensors::battery_mc(0x8fff), None, "open");
    // Warmer reads lower on the ADC: monotonic.
    let mut last = i32::MIN;
    for raw in (200..3800u16).rev().step_by(7) {
        if let Some(mc) = sensors::battery_mc(0x8000 | raw) {
            assert!(mc >= last, "{raw}: {mc} after {last}");
            last = mc;
        }
    }
    // 25 C is 10 kOhm against 16.9 kOhm: 669 mV, 1522 of 4096.
    assert!(sensors::battery_mc(0x8000 | 1522).unwrap().abs_diff(25_000) < 300);
}
