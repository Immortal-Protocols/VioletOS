//! Wake locks and Power's governors: what targets/qemu/test_power.py checked
//! with the Power Test app and the emulated sensor, against the shipped
//! runtime/open/powerctl.rs and services/power/policy.rs joined over the
//! fake IPC endpoint. The fake board is the hardware edge: the temperature
//! sensor, the load counter, the regulator and clock, and the power switch.
//!
//! The battery charger: the shipped services/power/charger.rs, run by the
//! policy's sample as on the handset, against a model of the charger's
//! registers (the I2C edge), and read back through `power`.
//!
//! One test: powerctl.rs keeps its holders in a static, as the
//! single-threaded runtime does, so nothing else in this binary may use it.
use crate::charger::{self, Charger};
use crate::kernel::clock;
use crate::power::{self, Board, DvfsStep, Manager, Opp, Reading, Snapshot, Zone, LEVEL_HOT, LEVEL_NORMAL, LEVEL_WARM};
use crate::protocol::*;
use crate::world::*;
use std::cell::RefCell;
use std::rc::Rc;

/// targets/qemu/power.rs
const OPPS: [Opp; 4] = [Opp { khz: 600_000, uv: 650_000 }, Opp { khz: 1_000_000, uv: 750_000 }, Opp { khz: 1_500_000, uv: 850_000 }, Opp { khz: 2_000_000, uv: 950_000 }];
const ZONE: Zone = Zone { warm: 60_000, hot: 75_000, critical: 95_000, hysteresis: 5_000 };

#[derive(Default)]
struct Hardware {
    temperature: Option<Reading>,
    load: Option<u32>,
    khz: u32,
    uv: u32,
    /// Every regulator and clock step, to check the order.
    steps: Vec<DvfsStep>,
    power: Vec<u32>,
    shown: Snapshot,
    /// The charger's registers 0x00-0x0f (a BQ25601 at its defaults until
    /// Power writes them) and how often its watchdog was kicked.
    chip: [u8; 16],
    kicks: u32,
}
impl Hardware {
    /// Power present (REG08 PG, REG0A VBUS_GD) and the chip charging (CHRG_STAT 2).
    fn plug(&mut self, charging: u8) {
        self.chip[0x08] = 0x04 | charging << 3;
        self.chip[0x0a] = 0x80;
    }
}
fn bq25601() -> [u8; 16] {
    let mut r = [0u8; 16];
    r[..7].copy_from_slice(&[0x17, 0x1a, 0xa2, 0x22, 0x58, 0x9f, 0x66]);
    r[0x0b] = 0x02 << 3;
    r
}
/// The I2C edge: one register of the chip.
struct ChipBus<'a>(&'a RefCell<Hardware>);
impl charger::Bus for ChipBus<'_> {
    fn read(&mut self, reg: u8) -> Option<u8> {
        Some(self.0.borrow().chip[reg as usize])
    }
    fn write(&mut self, reg: u8, value: u8) -> Option<()> {
        let mut h = self.0.borrow_mut();
        if reg == charger::REG_CONTROL && value & 0x40 != 0 {
            h.kicks += 1;
        }
        // WD_RST reads back 0.
        h.chip[reg as usize] = if reg == charger::REG_CONTROL { value & !0x40 } else { value };
        Some(())
    }
}
struct Fixture(Rc<RefCell<Hardware>>, Charger);
impl Board for Fixture {
    fn temperature(&mut self) -> Reading {
        self.0.borrow().temperature.unwrap_or(Reading::Absent)
    }
    fn load_percent(&mut self) -> Option<u32> {
        self.0.borrow().load
    }
    fn opps(&self) -> &'static [Opp] {
        &OPPS
    }
    fn apply(&mut self, step: DvfsStep) -> bool {
        let mut h = self.0.borrow_mut();
        match step {
            DvfsStep::Voltage(uv) => h.uv = uv,
            DvfsStep::Frequency(khz) => h.khz = khz,
        }
        // The safety property: never a frequency its voltage cannot carry.
        let need = OPPS.iter().find(|o| o.khz >= h.khz).map_or(u32::MAX, |o| o.uv);
        assert!(h.uv >= need || h.khz == 0, "{} kHz at {} uV", h.khz, h.uv);
        h.steps.push(step);
        true
    }
    fn power(&mut self, command: u32) -> bool {
        self.0.borrow_mut().power.push(command);
        true
    }
    fn screen_peripherals(&mut self, _: bool) {}
    fn publish(&mut self, s: &Snapshot) {
        self.0.borrow_mut().shown = *s;
    }
    // As the handset's backend: the charger once a sample.
    fn charge(&mut self, battery_mc: Option<i32>, now: u64) -> [u32; 2] {
        self.1.tick(&mut ChipBus(&self.0), battery_mc, now).words()
    }
}

#[test]
fn wake_locks_and_governors() {
    let mut w = World::boot(Image::new().app("powertest", "").app("other", ""));
    let hw = Rc::new(RefCell::new(Hardware { khz: 2_000_000, uv: 950_000, chip: bq25601(), ..Hardware::default() }));
    let service = Rc::new(RefCell::new((Manager::new(ZONE, 3), Fixture(hw.clone(), Charger::new()))));
    // Power behind Runtime's endpoint: the lock request, as
    // services/power/process.rs `lock` answers it (LockError::reply).
    let served = service.clone();
    serve_through_runtime(move |m: Message| {
        let now = clock::now_ns() / 1_000_000;
        // The governor's mode, as services/power/process.rs answers POWER_DVFS.
        if (m.op, m.key) == (EXECUTE, POWER) && m.value & !0xff == POWER_DVFS {
            let (manager, board) = &mut *served.borrow_mut();
            return match power::DvfsMode::from_code(m.value & 0xff) {
                Some(mode) if manager.set_dvfs(board, mode, now) => Message::result(manager.dvfs.current as u32),
                _ => Message::error(INVALID),
            };
        }
        // POWER_INFO, as services/power/process.rs `info` builds it (the
        // battery estimate aside): what `power` prints.
        if (m.op, m.key, m.value) == (GET, POWER, POWER_INFO) {
            let (manager, board) = &mut *served.borrow_mut();
            let s = manager.snapshot(board, now);
            let mut r = Message::result(u32::from(s.level));
            r.arg = u32::from(s.sensor) * POWER_INFO_SENSOR | u32::from(s.dvfs) * POWER_INFO_DVFS | u32::from(!s.screen_on) * POWER_INFO_SCREEN_OFF;
            for (i, w) in [s.temperature_mc as u32, s.opp, s.khz, s.blockers, s.locks, u32::MAX, now as u32, 0].into_iter().enumerate() {
                r.data[i * 4..i * 4 + 4].copy_from_slice(&w.to_le_bytes());
            }
            r.tail[..4].copy_from_slice(&s.charge[0].to_le_bytes());
            r.tail[4..].copy_from_slice(&s.charge[1].to_le_bytes());
            return r;
        }
        if (m.op, m.key) != (EXECUTE, POWER) || m.value & !0xff != POWER_LOCK {
            return Message::error(DENIED);
        }
        let (manager, board) = &mut *served.borrow_mut();
        let owner = power::APP_OWNER.saturating_add(m.arg);
        let (action, kind) = ((m.value >> 4) & 0xf, (m.value & 0xf) as u8);
        let result = match action {
            0 | 1 => manager.lock(board, owner, kind, action == 1, now),
            2 => {
                manager.owner_gone(board, owner, now);
                Ok(())
            }
            _ => Err(power::LockError::BadKind),
        };
        match result {
            Ok(()) => Message::result(manager.locks.blockers(now)),
            Err(e) => {
                let (op, arg) = e.reply();
                Message::error(op).with_arg(arg)
            }
        }
    });
    let tick = |w: &mut World, ms: u64| {
        // Power runs its governors when a request arrives; here, every 250 ms.
        for _ in 0..ms / 250 {
            w.advance_ms(250);
            let (manager, board) = &mut *service.borrow_mut();
            manager.tick(board, clock::now_ns() / 1_000_000);
        }
        hw.borrow().shown
    };
    let locks = || service.borrow().0.locks.count();

    // ---- wake locks: accounted to the app, renewed, ended with it ----
    assert_eq!(locks(), 0, "the fixture starts with no locks");
    let app = w.open_app("powertest");
    let pid = w.app(app).pid();
    assert_eq!(w.app(app).sys("wakelock 1"), "ok");
    assert_eq!(w.app(app).sys("wakelock 1"), "ok", "a renewal");
    assert_eq!(w.app(app).sys("wakelock 2"), "error", "a bad argument");
    assert_eq!(locks(), 1);
    assert_eq!(w.logged(&format!("wakelock: pid {pid} powertest took a lock")), 1, "{}", w.log());
    assert_eq!(tick(&mut w, 1000).locks, 1);
    // Another app's lock is its own.
    let other = w.open_app("other");
    assert_eq!(w.app(other).sys("wakelock 1"), "ok");
    assert_eq!(locks(), 2);
    assert_eq!(w.app(other).sys("wakelock 0"), "ok");
    assert_eq!(locks(), 1);

    // ---- no sensor: reported as absent, never as cool; no load figure: full speed ----
    let s = tick(&mut w, 1000);
    assert!(!s.sensor && s.level == LEVEL_NORMAL);
    assert_eq!((s.opp, s.khz, s.uv), (3, 2_000_000, 950_000));

    // ---- the operating point follows the load ----
    hw.borrow_mut().load = Some(0);
    let s = tick(&mut w, 2000);
    assert_eq!((s.opp, s.khz, s.uv), (0, 600_000, 650_000), "idle");
    hw.borrow_mut().load = Some(50);
    assert_eq!(tick(&mut w, 2000).khz, 1_500_000, "half load");
    hw.borrow_mut().load = Some(100);
    let s = tick(&mut w, 2000);
    assert_eq!((s.opp, s.uv), (3, 950_000), "full load");
    assert_eq!((hw.borrow().khz, hw.borrow().uv), (2_000_000, 950_000), "the board is where Power says");

    // ---- the governor's mode: only the cable or a system app may set it ----
    assert_eq!(w.app(app).sys("power dvfs 1"), "error not allowed");
    assert_eq!(w.app(app).sys("power hw"), "error not allowed", "the raw hardware too");
    let home = w.open_app("home");
    assert_eq!(w.app(home).sys("power dvfs 1"), "ok opp=1", "Home has the system capability");
    hw.borrow_mut().load = Some(100);
    assert_eq!(tick(&mut w, 1000).opp, 1, "pinned, whatever the load");
    assert_eq!(w.app(home).sys("power dvfs 9"), "error", "no such point");
    assert_eq!(w.app(home).sys("power dvfs auto"), "ok opp=3");
    w.front(Some(app));

    // ---- heat caps it at once and lets go slowly ----
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let s = tick(&mut w, 1500);
    assert!(s.sensor && s.temperature_mc == 40_000 && s.level == LEVEL_NORMAL);
    hw.borrow_mut().temperature = Some(Reading::Ok(65_000));
    let s = tick(&mut w, 1500);
    assert_eq!((s.level, s.opp), (LEVEL_WARM, 2));
    hw.borrow_mut().temperature = Some(Reading::Ok(80_000));
    let s = tick(&mut w, 1500);
    assert_eq!((s.level, s.opp, s.khz), (LEVEL_HOT, 1, 1_000_000));
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let cooled = clock::now_ns();
    let mut s = tick(&mut w, 250);
    while s.level != LEVEL_NORMAL {
        assert!(clock::now_ns() - cooled < 20_000_000_000, "the level never fell");
        s = tick(&mut w, 250);
    }
    let took = (clock::now_ns() - cooled) / 1_000_000;
    assert!(took >= 2 * power::DWELL_MS - 1500, "the level fell from hot to normal in {took} ms (two dwells of 5 s expected)");
    assert_eq!(tick(&mut w, 1000).opp, 3);

    // ---- a sensor that stops answering is treated as hot, says so, and powers nothing off ----
    hw.borrow_mut().temperature = Some(Reading::Failed);
    let s = tick(&mut w, 5000);
    assert!(s.sensor_failed && s.level == LEVEL_HOT && s.opp == 1);
    assert!(hw.borrow().power.is_empty(), "a failing sensor powered the machine off");
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    let s = tick(&mut w, 12_000);
    assert!(!s.sensor_failed && s.level < LEVEL_HOT);

    // ---- the charger: by the source and the battery's temperature ----
    let charge = |w: &mut World| {
        let line = w.app(app).sys("power");
        line.split(' ').filter(|f| ["charge", "source", "input_ma", "charge_ma", "vreg_mv"].iter().any(|k| f.starts_with(&format!("{k}=")))).collect::<Vec<_>>().join(" ")
    };
    let chip = |reg: usize| hw.borrow().chip[reg];
    // Unplugged: driven (the chip answered) but nothing to say.
    tick(&mut w, 1000);
    assert_eq!(charge(&mut w), "charge=unplugged source=none input_ma=500 charge_ma=1980 vreg_mv=4352");
    // A source appears: 500 mA until it is known; 4.352 V, 1.98 A at 40 °C.
    hw.borrow_mut().plug(2);
    tick(&mut w, 1000);
    assert_eq!(charge(&mut w), "charge=charging source=detecting input_ma=500 charge_ma=1980 vreg_mv=4352");
    assert_eq!((chip(0) & 0x9f, chip(1) & 0x30, chip(2) & 0x3f, chip(4) >> 3), (4, 0x10, 33, 15), "500 mA in, charging, 1.98 A, 4.352 V");
    assert_eq!(chip(5) & 0x38, 0x10, "a 40 s watchdog, no safety timer");
    // Nothing enumerated for ten seconds: a wall charger, 2 A.
    tick(&mut w, charger::ENUMERATE_MS);
    assert_eq!(charge(&mut w), "charge=charging source=adapter input_ma=2000 charge_ma=1980 vreg_mv=4352");
    assert_eq!(chip(0) & 0x1f, 19);
    // USB Diagnostics says a host configured the phone (POWER_USB_HOST): 500 mA.
    service.borrow_mut().1 .1.usb_host(true);
    tick(&mut w, 1000);
    assert_eq!(charge(&mut w), "charge=charging source=usb input_ma=500 charge_ma=1980 vreg_mv=4352");
    // The chip lost its settings (its watchdog expired): they are put back.
    let plugged = (chip(8), chip(10));
    {
        let mut h = hw.borrow_mut();
        h.chip = bq25601();
        (h.chip[8], h.chip[10]) = plugged;
    }
    tick(&mut w, 1000);
    assert_eq!((chip(0) & 0x1f, chip(2) & 0x3f, chip(4) >> 3), (4, 33, 15));
    // Too hot: off at 50 °C (below this test zone's warm trip), back on below 47 °C.
    hw.borrow_mut().temperature = Some(Reading::Ok(51_000));
    tick(&mut w, 1000);
    assert_eq!(charge(&mut w), "charge=too-hot source=usb input_ma=500 charge_ma=0 vreg_mv=4352");
    assert_eq!(chip(1) & 0x10, 0, "charging off");
    hw.borrow_mut().temperature = Some(Reading::Ok(48_000));
    tick(&mut w, 1000);
    assert!(charge(&mut w).starts_with("charge=too-hot"));
    hw.borrow_mut().temperature = Some(Reading::Ok(46_000));
    tick(&mut w, 1000);
    assert_eq!(charge(&mut w), "charge=charging source=usb input_ma=500 charge_ma=960 vreg_mv=4208", "45-50 °C: 1 A to 4.208 V");
    // Too cold, then a sensor that stops answering: no charging.
    hw.borrow_mut().temperature = Some(Reading::Ok(-3_000));
    tick(&mut w, 1000);
    assert!(charge(&mut w).starts_with("charge=too-cold"));
    assert_eq!(chip(1) & 0x10, 0);
    hw.borrow_mut().temperature = Some(Reading::Failed);
    tick(&mut w, 5000);
    assert!(charge(&mut w).starts_with("charge=no-temperature"));
    assert_eq!(chip(1) & 0x10, 0);
    hw.borrow_mut().temperature = Some(Reading::Ok(40_000));
    tick(&mut w, 2000);
    // Done: the chip terminated the charge.
    hw.borrow_mut().plug(3);
    tick(&mut w, 1000);
    assert!(charge(&mut w).starts_with("charge=full"));
    assert_eq!(chip(1) & 0x10, 0x10, "left on, for the chip's recharge");
    // The cable comes out: a later source is detected again.
    {
        let mut h = hw.borrow_mut();
        h.chip[8] = 0;
        h.chip[10] = 0;
    }
    tick(&mut w, 1000);
    assert!(charge(&mut w).starts_with("charge=unplugged source=none"));
    let kicks = hw.borrow().kicks;
    assert!(kicks >= 20, "the watchdog was kicked {kicks} times");

    // ---- the lock ends with its app ----
    assert_eq!(locks(), 1);
    assert_eq!(w.app(app).syscall(248, [0; 6]), 0);
    assert_eq!(locks(), 0, "the lock outlived its app");
    assert_eq!(w.logged(&format!("wakelock: pid {pid} ended holding its lock")), 1);

    // ---- a critical temperature powers the machine off, once ----
    hw.borrow_mut().temperature = Some(Reading::Ok(96_000));
    tick(&mut w, 3000);
    assert_eq!(hw.borrow().power, [2]);
    assert!(service.borrow().0.powering_off());
    // Every change raised the supply before the clock and lowered the clock
    // before the supply (checked at each step by the fixture).
    assert!(hw.borrow().steps.len() >= 8);
}
