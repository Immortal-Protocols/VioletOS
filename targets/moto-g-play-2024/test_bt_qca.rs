//! bt_qca.rs against a pretend WCN39xx, and bt_uart.rs against a pretend GENI
//! engine: rustc --test (tools/run_unit_tests.py bt_fogona).
#![allow(dead_code)]
#[path = "bt_qca.rs"]
mod qca;
#[path = "bt_uart.rs"]
mod uart;
use qca::*;
use std::collections::VecDeque;

const SOC: u32 = 0x4002_0150;

fn patch(len: usize, mode: u8) -> Vec<u8> {
    let mut v: Vec<u8> = (0..len).map(|k| k as u8).collect();
    v[..4].copy_from_slice(&(((len as u32 - 4) << 8) | 1).to_le_bytes());
    v[14] = mode;
    v
}
/// Tags 17, 2 and 27, in a type 4 header or not, then a signature.
fn nvm(wrapped: bool) -> Vec<u8> {
    let mut tags = Vec::new();
    for (id, data) in [(5u16, vec![7u8; 300]), (17, vec![0x82, 1, 0x11, 8, 4]), (2, vec![1, 2, 3, 4, 5, 6]), (27, vec![1])] {
        tags.extend(id.to_le_bytes());
        tags.extend((data.len() as u16).to_le_bytes());
        tags.extend([0; 8]);
        tags.extend(data);
    }
    let mut v = Vec::new();
    if wrapped {
        v.extend(((tags.len() as u32 + 4) << 8 | 4).to_le_bytes());
    }
    v.extend(((tags.len() as u32) << 8 | 2).to_le_bytes());
    v.extend(&tags);
    v.extend([0xee; 40]);
    v
}
fn pack(chips: &[(u32, u32, &[u8], &[u8])]) -> Vec<u8> {
    let mut head = Pack::MAGIC.to_le_bytes().to_vec();
    head.extend((chips.len() as u32).to_le_bytes());
    let mut data = Vec::new();
    let base = 8 + 24 * chips.len();
    for (soc, product, p, n) in chips {
        for w in [*soc, *product, (base + data.len()) as u32, p.len() as u32, (base + data.len() + p.len()) as u32, n.len() as u32] {
            head.extend(w.to_le_bytes());
        }
        data.extend_from_slice(p);
        data.extend_from_slice(n);
    }
    head.extend(data);
    head
}

/// The chip end of the line. It believes only what it can hear: a byte sent
/// at another rate than its own is noise, and one sent before the pulse is lost.
struct Fake {
    now: u32,
    /// Some: a real clock, which moves on while a pass runs.
    moves: Option<std::cell::Cell<u32>>,
    host: u32,
    flow: bool,
    going: Option<Vec<u8>>,
    until: u32,
    to_host: VecDeque<u8>,
    // the chip
    supplied: bool,
    awake: bool,
    rate: u32,
    soc: u32,
    vendor_event: bool,
    files: Vec<u8>,
    segments: Vec<usize>,
    mode: u8,
    patch_len: usize,
    nvm_len: usize,
    log: Vec<u16>,
    deaf: bool,
    fails: u32,
    top_rate: u32,
    refuse_supply: bool,
    product: u8,
}
impl Fake {
    fn new() -> Fake {
        Fake { now: 0, moves: None, host: 0, flow: false, going: None, until: 0, to_host: VecDeque::new(), supplied: false, awake: false,
            rate: 0, soc: SOC, vendor_event: true, files: vec![], segments: vec![], mode: 3, patch_len: 1000, nvm_len: 0,
            log: vec![], deaf: false, fails: 0, top_rate: 3_200_000, refuse_supply: false, product: 0x0a }
    }
    fn say(&mut self, p: &[u8]) {
        self.to_host.extend(p);
    }
    fn complete(&mut self, op: u16, status: u8, data: &[u8]) {
        let [l, h] = op.to_le_bytes();
        let mut p = vec![4, 0x0e, 4 + data.len() as u8, 1, l, h, status];
        p.extend(data);
        self.say(&p);
    }
    fn vendor(&mut self, kind: u8, data: &[u8]) {
        if self.vendor_event {
            let mut p = vec![4, 0xff, 2 + data.len() as u8, 0, kind];
            p.extend(data);
            self.say(&p);
        } else {
            let mut d = vec![if kind == 2 { 0x19 } else { 0x1e }];
            if kind == 2 { d.push(0x0c) }
            d.extend(data);
            self.complete(0xfc00, 0, &d);
        }
    }
    fn hear(&mut self, p: Vec<u8>) {
        if !self.supplied { return; }
        if p == [0xc0] && self.host == 2400 { self.awake = false; self.rate = 0; return; }
        if p == [0xfc] && self.host == 115_200 {
            assert!(!self.flow, "flow control is off for the pulse");
            if self.fails > 0 { self.fails -= 1; return; }
            self.awake = true; self.rate = 115_200; self.files.clear(); self.segments.clear();
            self.say(&[0]); // the line rising
            return;
        }
        if !self.awake || self.rate != self.host || self.deaf { return; }
        if self.rate > self.top_rate { return; }
        assert_eq!(p[0], 1);
        assert_eq!(p.len(), 4 + p[3] as usize);
        let op = u16::from_le_bytes([p[1], p[2]]);
        self.log.push(op);
        match (op, p.get(4)) {
            (0xfc00, Some(0x19)) => {
                let mut v = vec![self.product, 0, 0, 0, 2, 0, 0x01, 0x02];
                v.extend(self.soc.to_le_bytes());
                self.vendor(2, &v);
            }
            (0xfc48, Some(17)) => { self.rate = 3_200_000; self.vendor(0x92, &[]); }
            (0xfc48, Some(16)) => { self.rate = 1_600_000; self.vendor(0x92, &[]); }
            (0xfc00, Some(0x1e)) => {
                assert_eq!(p[5] as usize, p.len() - 6);
                self.files.extend(&p[6..]);
                self.segments.push(p.len() - 6);
                let n = self.files.len();
                let quiet = n < self.patch_len && matches!(self.mode, 1 | 3);
                if !quiet { self.vendor(4, if self.vendor_event { &[0] } else { &[] }); }
            }
            (0x0c03, _) => {
                assert_eq!(self.files.len(), self.patch_len + self.nvm_len, "reset before the files were there");
                self.complete(op, 0, &[]);
            }
            (0x1009, _) => {
                let a = self.files[self.patch_len..].to_vec();
                let t = Tags::read(&a).unwrap();
                let at = format!("{t:?}").split("address: ").nth(1).unwrap().split(',').next().unwrap().parse::<usize>().unwrap();
                self.complete(op, 0, &a[at..at + 6].to_vec());
            }
            (0x1001, _) => self.complete(op, 0, &[10, 0, 0, 10, 29, 0, 1, 2]),
            _ => self.complete(op, 0, &[]),
        }
    }
    fn tick(&mut self, ms: u32) {
        self.now += ms;
        if self.going.is_some() && self.now >= self.until {
            let p = self.going.take().unwrap();
            self.hear(p);
        }
    }
}
impl Port for Fake {
    fn now(&self) -> u32 {
        self.now + self.moves.as_ref().map_or(0, |m| { m.set(m.get() + 1); m.get() })
    }
    fn supplies(&mut self) -> bool { self.supplied = !self.refuse_supply; self.supplied }
    fn baud(&mut self, b: u32) -> bool { assert!(self.going.is_none(), "rate changed under a byte"); self.host = b; true }
    fn flow(&mut self, on: bool) { self.flow = on }
    fn send(&mut self, p: &[u8]) -> bool {
        if self.going.is_some() { return false; }
        self.until = self.now + 1 + p.len() as u32 * 10_000 / self.host;
        self.going = Some(p.to_vec());
        true
    }
    fn sent(&mut self) -> bool { self.going.is_none() }
    fn clear(&mut self) { self.going = None; self.to_host.clear() }
    fn receive(&mut self) -> Option<u8> { self.to_host.pop_front() }
}

fn run(c: &mut Chip, f: &mut Fake, pack: &[u8], ms: u32) {
    let end = f.now + ms;
    while f.now < end {
        c.poll(f, Pack(pack), Some([0x02, 0x11, 0x22, 0x33, 0x44, 0x55]));
        f.tick(1);
    }
}
fn started(wrapped: bool, mode: u8, vendor_event: bool) -> (Chip, Fake, Vec<u8>) {
    let (p, n) = (patch(1000, mode), nvm(wrapped));
    let pk = pack(&[(1, 10, &p, &n), (SOC, 10, &p, &n)]);
    let mut f = Fake { mode, vendor_event, nvm_len: n.len(), ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 3000);
    (c, f, pk)
}

#[test]
fn starts_every_kind_of_chip() {
    for wrapped in [false, true] {
        for mode in [0, 1, 2, 3] {
            for vendor_event in [true, false] {
                let (c, f, _) = started(wrapped, mode, vendor_event);
                assert!(c.on(), "{wrapped} {mode} {vendor_event}: {:?} {:#x}", c.step, c.error);
                assert_eq!((c.soc, c.product, c.rom), (SOC, 10, 0x201));
                assert_eq!(c.address, [0x02, 0x11, 0x22, 0x33, 0x44, 0x55]);
                assert_eq!(f.host, 3_200_000);
                assert_eq!(f.files[..1000], patch(1000, mode)[..]);
                assert_eq!((c.tries, c.restarts, c.error), (0, 0, 0));
                assert!(f.segments[..4].iter().all(|&n| n == 243) && f.flow);
            }
        }
    }
}
/// The first handset boot: a millisecond that passed inside one pass put a
/// step's start after the pass's own time, and that read as a long wait.
#[test]
fn time_passing_within_a_pass_is_no_timeout() {
    let (p, n) = (patch(100_000, 3), nvm(true));
    let pk = pack(&[(SOC, 10, &p, &n)]);
    let mut f = Fake { mode: 3, vendor_event: true, patch_len: p.len(), nvm_len: n.len(), moves: Some(Default::default()), ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    for _ in 0..3000 {
        c.poll(&mut f, Pack(&pk), None);
        f.tick(1);
        assert_eq!((c.tries.min(2), c.error), (!c.on() as u32, 0), "at {:?}", c.step);
    }
    assert!(c.on());
}
#[test]
fn changes_only_the_tags_it_means_to() {
    for wrapped in [false, true] {
        let (_, f, _) = started(wrapped, 3, true);
        let (was, now) = (nvm(wrapped), &f.files[1000..]);
        let changed: Vec<_> = (0..was.len()).filter(|&k| was[k] != now[k]).map(|k| (was[k], now[k])).collect();
        // sleep off in the transport, the address, deep sleep off; the rate was already 17
        assert_eq!(changed, [(0x82, 0x02), (1, 0x55), (2, 0x44), (3, 0x33), (4, 0x22), (5, 0x11), (6, 0x02), (1, 0)]);
    }
}
#[test]
fn slower_after_two_failures() {
    let (p, n) = (patch(1000, 3), nvm(false));
    let pk = pack(&[(SOC, 10, &p, &n)]);
    let mut f = Fake { nvm_len: n.len(), top_rate: 1_600_000, ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 12_000);
    assert!(c.on());
    assert_eq!(f.host, 1_600_000);
    // The NVM names the rate in use.
    assert!(f.files[1000..].windows(5).any(|w| w == [0x02, 1, 16, 8, 4]));
}
#[test]
fn a_missed_pulse_is_sent_again_and_a_dead_chip_given_up() {
    let (p, n) = (patch(1000, 3), nvm(false));
    let pk = pack(&[(SOC, 10, &p, &n)]);
    let mut f = Fake { nvm_len: n.len(), fails: 1, ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 6000);
    assert!(c.on());

    let mut f = Fake { nvm_len: n.len(), fails: 3, ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 10_000);
    assert_eq!((c.step, c.error, c.tries), (Step::Failed, (Step::Version as u32) << 16 | error::TIMEOUT, 3));
    // Asking on does not try before half a minute; then it does.
    c.power_on(&mut f);
    assert_eq!(c.step, Step::Failed);
    f.tick(30_000);
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 3000);
    assert!(c.on());
}
#[test]
fn an_unknown_chip_and_a_bad_pack() {
    let (p, n) = (patch(1000, 3), nvm(false));
    let mut bad = n.clone();
    bad[1] = 0xff;
    bad[2] = 0xff; // longer than the file
    for (pk, why) in [(pack(&[(1, 10, &p, &n)]), error::NO_FIRMWARE), (vec![0; 64], error::NO_FIRMWARE), (vec![], error::NO_FIRMWARE),
        (pack(&[(SOC, 10, &p, &bad)]), error::BAD_FIRMWARE)] {
        let mut f = Fake::new();
        let mut c = Chip::new();
        c.power_on(&mut f);
        run(&mut c, &mut f, &pk, 3000);
        assert_eq!((c.step, c.error & 0xffff), (Step::Failed, why));
        assert_eq!(c.soc, SOC);
        assert!(!f.awake, "left on");
    }
    let mut f = Fake { refuse_supply: true, ..Fake::new() };
    let mut c = Chip::new();
    c.power_on(&mut f);
    assert_eq!((c.step, c.error & 0xffff), (Step::Failed, error::SUPPLY));
    // Files whose spans leave the pack are not found.
    let mut pk = pack(&[(SOC, 10, &p, &n)]);
    pk[16..20].copy_from_slice(&u32::MAX.to_le_bytes());
    assert_eq!(Pack(&pk).find(SOC, 10), None);
    assert!(Pack(&pack(&[(SOC, 10, &p, &n)])).find(SOC, 11).is_none());
}
#[test]
fn running_it_passes_packets_whole_and_keeps_the_vendors_own() {
    let (mut c, mut f, _) = started(false, 3, true);
    f.say(&[4, 0xff, 2, 9, 9]); // a vendor event
    f.say(&[2, 0xdc, 0x2e, 3, 0, 1, 2, 3]); // the vendor's log
    f.say(&[0xfe]); // in-band sleep: dropped
    f.say(&[4, 0x13, 5, 1, 1, 0, 1]);
    assert!(c.packet(&mut f).is_none(), "half a packet");
    f.say(&[0, 2, 0x40, 0x20, 2, 0, 0xaa, 0xbb]);
    // No room for it yet: it stays the next one, and what follows waits.
    for _ in 0..3 {
        assert_eq!(c.packet(&mut f), Some(&[4, 0x13, 5, 1, 1, 0, 1, 0][..]));
    }
    c.taken();
    assert_eq!(c.packet(&mut f), Some(&[2, 0x40, 0x20, 2, 0, 0xaa, 0xbb][..]));
    c.taken();
    assert!(c.packet(&mut f).is_none());
    // a wake request is acknowledged
    f.say(&[0xfd]);
    assert!(c.packet(&mut f).is_none());
    assert_eq!(f.going, Some(vec![0xfc]));
    assert_eq!(c.restarts, 0);
}
#[test]
fn a_stopped_controller_is_started_again() {
    for how in 0..3 {
        let (mut c, mut f, pk) = started(false, 3, true);
        match how {
            0 => f.say(&[4, 0x10, 1, 0]),
            1 => f.say(&[0x77; 100]),
            _ => {
                f.deaf = true;
                assert!(c.write(&mut f, &[1, 3, 0x0c, 0]));
                f.tick(5001);
                f.deaf = false;
            }
        }
        assert!(c.packet(&mut f).is_none());
        assert!(!c.on());
        run(&mut c, &mut f, &pk, 3000);
        assert!(c.on(), "{how}");
        assert_eq!(c.restarts, 1);
    }
    // A command with no answer by design does not count as silence.
    let (mut c, mut f, _) = started(false, 3, true);
    f.deaf = true;
    assert!(c.write(&mut f, &[1, 0x35, 0x0c, 5, 1, 1, 0, 1, 0]));
    f.tick(9000);
    assert!(c.packet(&mut f).is_none() && c.on());
}
#[test]
fn off_is_off() {
    let (mut c, mut f, pk) = started(false, 3, true);
    c.power_off(&mut f);
    f.tick(10);
    assert!(!f.awake && c.step == Step::Off);
    c.power_on(&mut f);
    run(&mut c, &mut f, &pk, 3000);
    assert!(c.on());
}

#[cfg(test)]
mod engine {
    use super::uart::{Bus, Uart};
    use super::Port;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    /// A GENI engine that moves its FIFOs at the rate its divider gives.
    struct Geni {
        regs: Vec<u32>,
        us: f64,
        clock: f64,
        tx: VecDeque<u32>,
        rx: VecDeque<u8>,
        left: u32,
        part: Vec<u8>,
        credit: f64,
        line: Vec<u8>,
        cts_high: bool,
        overrun: bool,
    }
    struct Fake(RefCell<Geni>);
    impl Geni {
        fn step(&mut self, us: f64) {
            self.us += us;
            let div = (self.regs[0x48 / 4] >> 4).max(1) as f64;
            self.credit += us * self.clock / 16.0 / div / 10.0 / 1e6;
            while self.credit >= 1.0 {
                self.credit -= 1.0;
                let held = self.cts_high && self.regs[0x25c / 4] & 2 == 0;
                if self.left == 0 || held { continue; }
                if self.part.is_empty() {
                    let Some(w) = self.tx.pop_front() else { continue };
                    self.part = w.to_le_bytes()[..self.left.min(4) as usize].to_vec();
                }
                let b = self.part.remove(0);
                self.left -= 1;
                if self.left == 0 { self.regs[0x610 / 4] |= 1; self.regs[0x40 / 4] &= !1; }
                if self.regs[0x22c / 4] == 3 {
                    if self.rx.len() == 16 { self.overrun = true } else { self.rx.push_back(b) }
                } else {
                    self.line.push(b)
                }
            }
        }
    }
    impl Bus for Fake {
        fn read(&self, at: usize) -> u32 {
            let mut g = self.0.borrow_mut();
            g.step(0.2);
            match at {
                0x800 => g.tx.len() as u32,
                0x804 => g.rx.len() as u32,
                0x780 => g.rx.pop_front().unwrap() as u32,
                _ => g.regs[at / 4],
            }
        }
        fn write(&self, at: usize, v: u32) {
            let mut g = self.0.borrow_mut();
            g.step(0.2);
            match at {
                0x618 => g.regs[0x610 / 4] &= !v,
                0x600 => { g.left = g.regs[0x270 / 4]; g.regs[0x40 / 4] |= 1; }
                0x604 => { g.left = 0; g.tx.clear(); g.part.clear(); g.regs[0x40 / 4] &= !1; }
                0x630 => g.regs[0x40 / 4] |= 1 << 12,
                0x634 => g.regs[0x40 / 4] &= !(1 << 12),
                0x700 => { assert!(g.tx.len() < 16, "send FIFO overrun"); g.tx.push_back(v) }
                _ => g.regs[at / 4] = v,
            }
        }
        fn ms(&self) -> u32 { (self.0.borrow().us / 1000.0) as u32 }
        fn us(&self) -> u32 { let mut g = self.0.borrow_mut(); g.step(0.2); g.us as u32 }
        fn supplies(&self) -> bool { true }
    }
    fn engine(clock: f64, protocol: u32) -> Uart<Fake> {
        let mut regs = vec![0; 1024];
        regs[0x68 / 4] = protocol << 8;
        regs[0xe24 / 4] = 32 << 24 | 16 << 16;
        regs[0xe28 / 4] = 32 << 24 | 16 << 16;
        Uart::new(Fake(RefCell::new(Geni { regs, us: 0.0, clock, tx: VecDeque::new(), rx: VecDeque::new(), left: 0, part: vec![],
            credit: 0.0, line: vec![], cts_high: false, overrun: false })))
    }
    #[test]
    fn measures_its_clock_and_refuses_a_wrong_one() {
        let mut u = engine(51.2e6, 2);
        assert!(u.baud(115_200), "{}", u.measured);
        assert!((112_000..116_600).contains(&u.measured), "{}", u.measured);
        for clock in [19.2e6, 48.0e6, 102.4e6] {
            let mut u = engine(clock, 2);
            assert!(!u.baud(115_200), "{clock}: {}", u.measured);
            assert!(!u.send(&[1]));
        }
        assert!(!engine(51.2e6, 1).baud(115_200), "an engine without the UART firmware");
    }
    #[test]
    fn the_rates_and_a_long_packet() {
        let mut u = engine(51.2e6, 2);
        for (baud, div) in [(2400, 1333), (115_200, 28), (3_200_000, 1), (1_600_000, 2)] {
            assert!(u.baud(baud));
            assert_eq!(u.bus.0.borrow().regs[0x48 / 4], 1 | div << 4);
        }
        u.baud(3_200_000);
        u.flow(true);
        let p: Vec<u8> = (0..1028).map(|k| (k * 7) as u8).collect();
        assert!(u.send(&p));
        assert!(!u.send(&[1]), "one at a time");
        while !u.sent() {}
        assert_eq!(u.bus.0.borrow().line, p);
        // The chip says wait: nothing leaves, and clear gives the line back.
        u.bus.0.borrow_mut().cts_high = true;
        assert!(u.send(&[1, 2, 3, 4, 5]));
        for _ in 0..1000 { assert!(!u.sent()) }
        u.clear();
        assert!(u.sent());
        assert_eq!(u.bus.0.borrow().line.len(), 1028);
        assert!(!u.bus.0.borrow().overrun);
    }
}

/// bt.rs writes these addresses out; the loader and the supervisor have them
/// from C. A difference would be a fault at start, or another board's pages.
#[test]
fn the_addresses_agree() {
    let define = |text: &str, name: &str| {
        let line = text.lines().find(|l| l.contains(name) && l.contains("0x")).unwrap_or_else(|| panic!("{name}"));
        let hex = line.split("0x").nth(1).unwrap();
        u32::from_str_radix(&hex.chars().take_while(|c| c.is_ascii_hexdigit()).collect::<String>(), 16).unwrap()
    };
    let (memory, rust) = (include_str!("wlan/memory.h"), include_str!("bt.rs"));
    let constant = |name: &str| {
        let line = rust.lines().find(|l| l.starts_with(&format!("const {name}: usize"))).unwrap();
        u32::from_str_radix(&line.split("0x").nth(1).unwrap().trim_end_matches(';').replace('_', ""), 16).unwrap()
    };
    assert_eq!(constant("ENGINE"), define(memory, "define FG_RADIO_BT_UART_VA"));
    assert_eq!(constant("SW_CTRL"), define(memory, "define FG_RADIO_BT_SW_CTRL_VA") + 4);
    let bytes = define(memory, "define FG_BT_PACK_BYTES");
    assert_eq!(constant("PACK_SIZE"), bytes);
    assert_eq!(constant("PACK"), define(memory, "define FG_WLAN_FIRMWARE ") + define(memory, "define FG_WLAN_FW_BYTES") - bytes);
    assert_eq!(constant("DIAG"), constant("BASE") + 0x2000);
}
/// With BT_PACK naming a pack bt_firmware.py made: every chip in it starts.
#[test]
fn the_factory_files_start_every_chip() {
    let Some(path) = std::env::var_os("BT_PACK") else { return };
    let pk = std::fs::read(path).unwrap();
    let count = u32::from_le_bytes(pk[4..8].try_into().unwrap()) as usize;
    assert!(count >= 10);
    for k in 0..count {
        let w = |i: usize| u32::from_le_bytes(pk[8 + 24 * k + 4 * i..][..4].try_into().unwrap());
        let product = w(1);
        let mut f = Fake { soc: w(0), patch_len: w(3) as usize, nvm_len: w(5) as usize, product: product as u8, ..Fake::new() };
        let mut c = Chip::new();
        c.power_on(&mut f);
        run(&mut c, &mut f, &pk, 4000);
        assert!(c.on(), "{:#x}: {:?} {:#x}", w(0), c.step, c.error);
        assert_eq!(c.address, [0x02, 0x11, 0x22, 0x33, 0x44, 0x55]);
        println!("{:#x}: on after {} pieces", w(0), f.segments.len());
    }
}

#[test]
fn wait_for_wlan_init_before_pulsing_the_shared_chip() {
    assert!(!can_power_on([0; 6], 0));
    assert!(!can_power_on([0xff; 6], 29_999));
    assert!(can_power_on([2, 1, 2, 3, 4, 5], 1));
    assert!(can_power_on([0; 6], 30_000));
}
