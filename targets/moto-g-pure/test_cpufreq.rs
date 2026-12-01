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
    /// Only VPROC stops following its selector.
    vproc_stuck: bool,
    /// VPROC's setting while it is stuck (the regulator does not follow).
    written: Option<u16>,
    writes: usize,
    pll_writes: usize,
    vproc_writes: usize,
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
        // Never further above VPROC than the tracking allows (or the rule
        // rests at): the jump that stopped the phone broke this.
        let limit = (v + MAX_SHIFT_UV).max(VSRAM.for_vproc(v));
        assert!(self.vsram_uv() <= limit, "VSRAM {} is {} uV above VPROC {v}", self.vsram_uv(), self.vsram_uv() - v);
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
        if addr == VPROC.vosel && self.vproc_stuck {
            // What was written reads back from the setting register; the
            // regulator itself (above) stays where it was.
            return self.written.or(self.pmic.get(&addr).copied());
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
            // A point's supply, the boot's, or a step of the tracking between them.
            assert!((table[0].uv..=table[15].uv).contains(&uv) || uv == 800_000, "VPROC {uv} uV is outside the table");
            self.vproc_writes += 1;
        } else {
            assert!((900_000..=1_125_000).contains(&uv), "VSRAM {uv} uV");
        }
        if addr == VPROC.vosel && self.vproc_stuck {
            self.written = Some(value & 0x7f);
        } else if !self.stuck {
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
    assert_eq!(cpu_level(1, 1), Some(4));
    for (segment, ly, level) in [(2, 0, 2), (5, 0, 2), (3, 0, 3), (4, 0, 3), (7, 0, 4), (8, 0, 4), (9, 0, 4), (15, 0, 4), (25, 0, 4),
                                 (20, 0, 6), (32, 0, 7), (1, 2, 5), (32, 2, 8)] {
        assert_eq!(cpu_level(segment, ly), Some(level), "segment {segment} ly {ly}");
    }
    // Where the vendor falls back to bin 3 (the MT6765's 2.3 GHz) for a
    // segment it does not name, there is no bin: a misread word picks nothing.
    for (segment, ly) in [(0, 0), (6, 0), (10, 0), (33, 0), (0xffff_ffff, 0), (0, 2), (6, 2), (0x8000_0001, 2)] {
        assert_eq!(cpu_level(segment, ly), None, "segment {segment:#x} ly {ly}");
    }
    // Only bin 4 has run on hardware: the others are refused.
    assert_eq!(checked_level(1, 1), Some(4));
    for (segment, ly) in [(2, 0), (3, 0), (20, 0), (32, 0), (1, 2), (32, 2), (0, 0)] {
        assert_eq!(checked_level(segment, ly), None, "segment {segment} ly {ly}");
    }
    // Bin 4 tops out at the G25's 2.0 GHz, its LL cluster at 1.5 GHz.
    assert_eq!(tables::L[4][15].khz, 2_001_000);
    assert_eq!(tables::LL[4][15].khz, 1_500_000);
    assert_eq!(tables::L[4][0], Point { khz: 900_000, uv: 600_000, postdiv: 2, clkdiv: 1 });
}

/// The loader's hand-off as boot/loader/loader.c builds it, read from that
/// file: which property words it copies, in order.
fn loader_devinfo_words() -> Vec<usize> {
    let src = include_str!("../../boot/loader/loader.c");
    let at = src.find("static void devinfo_handoff").expect("devinfo_handoff in loader.c");
    let list = &src[at..];
    let open = list.find("words[").unwrap();
    let body = &list[list[open..].find('{').unwrap() + open + 1..];
    let body = &body[..body.find('}').unwrap()];
    body.split(',').map(|w| w.trim().parse().unwrap()).collect()
}

#[test]
fn the_bin_words_come_from_the_loaders_hand_off() {
    let words = loader_devinfo_words();
    assert_eq!(words.len(), 14);
    // A property of 201 words (this phone's length, `hw10` 0xc9) whose
    // word i is i, except the two the vendor reads: data word 30 (the
    // segment) is the property's word 31, data word 132 ("ly") its word 133.
    let mut prop: Vec<u32> = (0..201).collect();
    prop[31] = 1;
    prop[133] = 1;
    let mut out = [0u32; 16];
    out[0] = DEVINFO_MAGIC;
    out[1] = prop.len() as u32;
    for (i, &w) in words.iter().enumerate() {
        out[2 + i] = prop[w];
    }
    assert_eq!(devinfo_bin_words(&out), Some((1, 1)));
    assert_eq!(devinfo_bin_words(&out).and_then(|(s, l)| checked_level(s, l)), Some(4));
    // A segment one word off would be the neighbours' (30 or 32): never these.
    prop[31] = 31;
    for (i, &w) in words.iter().enumerate() {
        out[2 + i] = prop[w];
    }
    assert_eq!(devinfo_bin_words(&out), Some((31, 1)));
    // No property ("DEV" and 0), or one too short: no words.
    let mut none = out;
    none[0] = 0x4445_5600;
    assert_eq!(devinfo_bin_words(&none), None);
    let mut short = out;
    short[1] = 137;
    assert_eq!(devinfo_bin_words(&short), None);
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
    /// The battery thermistor's sample (sensors.rs), or None: no sensor.
    temp: Option<u16>,
}
impl Phone {
    fn boot() -> Phone {
        let mut m = phone();
        let mut c = Cpufreq::start(&mut m, 4, Some(VSRAM)).unwrap();
        assert!(c.park_ll(&mut m));
        assert_eq!(mhz(m.khz(&LL)), 400);
        assert!(c.set_point(&mut m, 0) && c.set_supply(&mut m, 600_000));
        let opps: Vec<Opp> = c.l_table().iter().map(|p| Opp { khz: p.khz, uv: p.uv }).collect();
        Phone { m, c, opps: Box::leak(opps.into_boxed_slice()), load: 0, temp: None }
    }
}
impl Board for Phone {
    fn temperature(&mut self) -> Reading {
        // As targets/moto-g-pure/power.rs reads it.
        match self.temp {
            None => Reading::Absent,
            Some(sample) => sensors::battery_mc(sample).map_or(Reading::Failed, Reading::Ok),
        }
    }
    fn load_percent(&mut self) -> Option<u32> {
        Some(self.load)
    }
    fn dvfs_point(&self) -> Option<usize> {
        Some(self.c.index)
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
    // Power reports where the clocks are: LK's 1.5 GHz point.
    assert_eq!((g.dvfs.current, mhz(p.c.l_table()[g.dvfs.current].khz)), (6, 1617));
    assert!(g.set_dvfs(&mut p, DvfsMode::Auto, 3_000));
    for t in 0..10 {
        g.tick(&mut p, 3_100 + t * 100);
    }
    assert_eq!((p.c.index, g.dvfs.current, mhz(p.m.khz(&L)), p.m.vproc_uv()), (0, 0, 900, 600_000), "auto at idle: back to the slowest point");
}

/// Off from point 0 (the usual idle case), then auto or a pin below LK's
/// point: the governor counts from where the clocks really are.
#[test]
fn leaving_off_starts_from_the_boot_point() {
    for next in [DvfsMode::Auto, DvfsMode::Pinned(0), DvfsMode::Pinned(3), DvfsMode::Pinned(5), DvfsMode::Pinned(9)] {
        let mut p = Phone::boot();
        let mut g = Manager::new(ZONE, 0);
        g.tick(&mut p, 0);
        assert_eq!((p.c.index, g.dvfs.current), (0, 0));
        assert!(g.set_dvfs(&mut p, DvfsMode::Off, 100));
        assert_eq!((p.c.index, g.dvfs.current, mhz(p.m.khz(&L))), (6, 6, 1500));
        assert!(g.set_dvfs(&mut p, next, 200));
        for t in 0..10 {
            g.tick(&mut p, 300 + t * 100);
        }
        let want = match next { DvfsMode::Pinned(k) => k, _ => 0 };
        assert_eq!((p.c.index, g.dvfs.current), (want, want), "{next:?}");
        assert!(p.m.khz(&L).abs_diff(p.c.l_table()[want].khz) < 1_000, "{next:?}");
        assert_eq!(p.m.vproc_uv(), p.c.l_table()[want].uv, "{next:?}");
        // Screen off holds the slowest point.
        assert_eq!(g.set_dvfs(&mut p, DvfsMode::Auto, 1_400), true);
        assert_eq!(g.sleep(&mut p, 1_500), Ok(0));
        g.tick(&mut p, 1_600);
        assert_eq!((p.c.index, mhz(p.m.khz(&L)), p.m.vproc_uv()), (0, 900, 600_000), "{next:?}");
    }
}

/// `off` from the top point with VPROC stuck there: the clocks fall to LK's
/// point, but VSRAM_PROC stays above VPROC (the model checks every write).
#[test]
fn off_with_vproc_stuck_keeps_vsram_above_it() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(15), 0));
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (1_118_750, 1_125_000));
    p.m.vproc_stuck = true;
    assert!(!g.set_dvfs(&mut p, DvfsMode::Off, 100), "the supply did not follow");
    assert_eq!(g.dvfs_mode, DvfsMode::Pinned(15));
    assert_eq!(mhz(p.m.khz(&L)), 1500, "the clocks went first");
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (1_118_750, 1_125_000));
    // The governor counts from where the clocks are, and a regulator that
    // follows again takes the supply down with VSRAM_PROC after it.
    g.tick(&mut p, 200);
    assert_eq!(g.dvfs.current, p.c.index);
    p.m.vproc_stuck = false;
    assert!(g.set_dvfs(&mut p, DvfsMode::Auto, 300));
    for t in 0..10 {
        g.tick(&mut p, 400 + t * 100);
    }
    assert_eq!((p.c.index, p.m.vproc_uv(), p.m.vsram_uv()), (0, 600_000, 900_000));
}

/// The battery's heat throttles the real table: warm caps at point 10,
/// hot at point 5; `off` gives way to the cap.
#[test]
fn the_battery_temperature_throttles_the_phone() {
    // A sample for a temperature, by the thermistor's conversion.
    let sample = |c: i32| (200u16..3800).map(|r| 0x8000 | r).min_by_key(|&s| sensors::battery_mc(s).map_or(i32::MAX, |mc| (mc - c * 1000).abs())).unwrap();
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    p.temp = Some(sample(30));
    p.load = 100;
    g.tick(&mut p, 0);
    assert_eq!(p.c.index, 15, "30 C: the top point");
    p.temp = Some(sample(44));
    g.tick(&mut p, 1_000);
    assert_eq!((p.c.index, mhz(p.m.khz(&L))), (10, 1838), "warm");
    p.temp = Some(sample(50));
    g.tick(&mut p, 2_000);
    assert_eq!(p.c.index, 5, "hot");
    assert!(p.m.vproc_uv() <= p.c.l_table()[5].uv);
    // Cool again: back up one level at a time (dwell and hysteresis).
    p.temp = Some(sample(30));
    for t in 0..30 {
        g.tick(&mut p, 3_000 + t * 1_000);
    }
    assert_eq!(p.c.index, 15);
    // Off at LK's point, then hot: the cap ends `off`.
    assert!(g.set_dvfs(&mut p, DvfsMode::Off, 40_000));
    assert_eq!(p.c.index, 6);
    p.temp = Some(sample(44));
    g.tick(&mut p, 41_000);
    assert_eq!((g.dvfs_mode, p.c.index), (DvfsMode::Off, 6), "warm allows LK's point");
    p.temp = Some(sample(50));
    g.tick(&mut p, 42_000);
    assert_eq!((g.dvfs_mode, p.c.index), (DvfsMode::Auto, 5), "hot: back to the governor, capped");
}

#[test]
fn the_load_meter() {
    use sensors::{meter_snapshot, Meter, MeterCount};
    let c = |runs, window, busy| MeterCount { runs, window, busy };
    let mut m = Meter::new();
    assert_eq!(m.load(100, c(0, 0, 0)), None, "no meter");
    // First look: the share of the windows others took.
    assert_eq!(m.load(100, c(1, 26_000, 0)), Some(0));
    assert_eq!(m.load(200, c(2, 52_000, 13_000)), Some(50));
    // Every kick taken, idle.
    assert_eq!(m.load(1_200, c(12, 312_000, 13_000)), Some(0));
    // One kick missing is the kick's phase, not load.
    assert_eq!(m.load(2_200, c(21, 546_000, 13_000)), Some(0));
    // Half the kicks missing: half load, though the windows ran idle.
    assert_eq!(m.load(3_200, c(26, 676_000, 13_000)), Some(40));
    // No new window: the last figure, until 350 ms; then full load.
    assert_eq!(m.load(3_500, c(26, 676_000, 13_000)), Some(40));
    assert_eq!(m.load(3_550, c(26, 676_000, 13_000)), Some(100));
    assert_eq!(m.last(), Some(100));
    // The time counters wrap without a false figure.
    let mut m = Meter::new();
    m.load(100, c(5, u64::MAX - 999, u64::MAX - 499));
    assert_eq!(m.load(200, c(6, 25_000 - 1_000, 0)), Some(2));
    // The seqlock: an odd or changed sequence number is read again.
    let reads = [(3, c(1, 1, 1), 3), (4, c(2, 2, 2), 6), (6, c(3, 3, 3), 6), (8, c(4, 4, 4), 8)];
    let mut i = 0;
    assert_eq!(meter_snapshot(|| { i += 1; reads[i - 1] }), c(3, 3, 3));
    // Never consistent: the fifth read is taken.
    let mut n = 0;
    assert_eq!(meter_snapshot(|| { n += 1; (1, c(n, 0, 0), 1) }), c(5, 0, 0));
    // Two cores metered (the services' and the app in front's): the busier.
    assert_eq!(sensors::busier(Some(20), Some(90)), Some(90));
    assert_eq!(sensors::busier(None, Some(30)), Some(30));
    assert_eq!(sensors::busier(Some(30), None), Some(30));
    assert_eq!(sensors::busier(None, None), None);
    // Power's status page as loadmeter.h's struct load_meter_page lays it out,
    // core n's at 0xf00 + 0x20 n: core 1's is read from 0xf20, not core 0's.
    let mut page = [0u32; 1024];
    for (core, (seq, runs, window, busy)) in [(2u32, 7u32, 0x1_0000_0010u64, 0x5u64), (4, 9, 0x20, 0x2_0000_0003)].into_iter().enumerate() {
        let at = (0xf00 + 0x20 * core) / 4;
        page[at..at + 6].copy_from_slice(&[seq, runs, window as u32, (window >> 32) as u32, busy as u32, (busy >> 32) as u32]);
    }
    assert_eq!(sensors::meter_read(0, |w| page[w]), (2, c(7, 0x1_0000_0010, 5), 2));
    assert_eq!(sensors::meter_read(1, |w| page[w]), (4, c(9, 0x20, 0x2_0000_0003), 4));
    // With one core, core 1's meter never runs: no figure from it, core 0's is followed.
    let (mut m0, mut m1) = (Meter::new(), Meter::new());
    m0.load(100, c(1, 26_000, 0));
    let one = sensors::meter_read(1, |w| if w >= 0xf20 / 4 { 0 } else { page[w] }).1;
    assert_eq!(sensors::busier(m0.load(200, c(2, 52_000, 13_000)), m1.load(200, one)), Some(50));
    // Four cores metered (Storage on 2 and Radio on 3, service_core.h): the
    // busiest, and cores whose meter never ran give no figure.
    assert_eq!(sensors::METERS, 4);
    assert_eq!(sensors::busiest(&[Some(10), Some(20), Some(85), None]), Some(85));
    assert_eq!(sensors::busiest(&[Some(10), None, None, None]), Some(10));
    assert_eq!(sensors::busiest(&[None; 4]), None);
    // Core 3's meter is the last in the page: 0xf60 to 0xf78.
    let mut page = [0u32; 1024];
    page[0xf60 / 4..0xf60 / 4 + 6].copy_from_slice(&[6, 3, 0x40, 0, 0x10, 0]);
    assert_eq!(sensors::meter_read(3, |w| page[w]), (6, c(3, 0x40, 0x10), 6));
    assert!(0xf00 + 0x20 * (sensors::METERS - 1) + 24 <= 0x1000);
}

/// The hang on the phone (November 29, 2026): the governor's climb from the
/// slowest point to the fastest set VSRAM_PROC to 1.125 V while VPROC was
/// still at 0.6 V, and the SoC stopped. Both ways now go in steps that keep
/// the two within MAX_SHIFT_UV (Model::check, after every write), and end
/// where they ended before.
#[test]
fn the_rails_climb_and_fall_together() {
    let mut p = Phone::boot();
    let mut g = Manager::new(ZONE, 0);
    let before = p.m.vproc_writes;
    assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(15), 0));
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (1_118_750, 1_125_000));
    assert!(p.m.vproc_writes - before >= 3, "VPROC climbed in steps");
    assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(0), 100));
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (600_000, 900_000));
    assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(15), 200));
    assert!(g.set_dvfs(&mut p, DvfsMode::Off, 300));
    assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (800_000, 900_000));
    // Every pair of points, both ways.
    for a in 0..16 {
        for b in 0..16 {
            assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(a), 1_000 + 200 * (16 * a + b) as u64));
            assert!(g.set_dvfs(&mut p, DvfsMode::Pinned(b), 1_100 + 200 * (16 * a + b) as u64));
            let uv = p.c.l_table()[b].uv;
            assert_eq!((p.m.vproc_uv(), p.m.vsram_uv()), (vosel_uv(vosel(uv).unwrap()), VSRAM.for_vproc(vosel_uv(vosel(uv).unwrap()))));
        }
    }
}

#[test]
fn a_tracking_step_always_moves() {
    // From anywhere the rule allows to anywhere it allows, in a few steps.
    for p in (600_000..=1_118_750).step_by(6_250 * 4) {
        for tp in (600_000..=1_118_750).step_by(6_250 * 4) {
            let mut now = (p, VSRAM.for_vproc(p));
            let to = (tp, VSRAM.for_vproc(tp));
            let mut steps = 0;
            while now != to {
                let next = track_step(&VSRAM, now, to);
                assert_ne!(next, now, "stuck at {now:?} on the way to {to:?}");
                assert!(next.1 >= next.0 && next.1 <= (next.0 + MAX_SHIFT_UV).max(VSRAM.for_vproc(next.0)), "{next:?}");
                now = next;
                steps += 1;
                assert!(steps < 16);
            }
        }
    }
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
