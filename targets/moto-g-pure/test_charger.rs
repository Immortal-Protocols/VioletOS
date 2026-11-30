//! Host test (`make test-unit`) of the bq25601 charger policy (charger.rs)
//! against a model of the chip's registers, starting from what LK left on
//! ZY22HM97MT (read with `power hw 17`, November 30, 2026).
#![allow(dead_code)]
#[path = "charger.rs"]
mod charger;
use charger::{Charger, Regs, State};

struct Chip {
    regs: [u8; 12],
    writes: Vec<(u8, u8)>,
    answers: bool,
}

impl Regs for Chip {
    fn read(&mut self, reg: u8) -> Option<u8> {
        self.answers.then(|| self.regs[reg as usize])
    }
    fn write(&mut self, reg: u8, value: u8) -> bool {
        if self.answers {
            self.regs[reg as usize] = value;
            self.writes.push((reg, value));
        }
        self.answers
    }
}

/// REG00-REG0B as LK hands over: charging off (REG01 0x0a), 4.4 V (REG04 0x88).
fn from_lk() -> Chip {
    Chip { regs: [0x73, 0x0a, 0xa1, 0x30, 0x88, 0x87, 0x56, 0x4c, 0x24, 0x10, 0x83, 0x14], writes: vec![], answers: true }
}

#[test]
fn switches_charging_on_and_caps_the_voltage() {
    let mut chip = from_lk();
    let mut c = Charger::new();
    c.maintain(&mut chip, Some(28_000));
    assert_eq!(c.state, State::Charging);
    assert_eq!(chip.regs[1], 0x1a, "CHG_CONFIG on, the rest of REG01 kept");
    assert_eq!(chip.regs[4], 0x78, "4.336 V, top-off and recharge bits kept");
    assert_eq!(chip.regs[0], 0x73, "the input limit is LK's");
    assert_eq!(c.writes, 2);
    // A second pass finds nothing to fix.
    c.maintain(&mut chip, Some(28_000));
    assert_eq!(c.writes, 2);
    assert_eq!((c.reg01, c.reg04), (0x1a, 0x78));
}

#[test]
fn puts_back_what_a_reset_undoes() {
    let mut chip = from_lk();
    let mut c = Charger::new();
    c.maintain(&mut chip, Some(25_000));
    // The chip reset to its defaults (REG_RST, a brown-out): high impedance set,
    // charging off again.
    chip.regs[0] |= 0x80;
    chip.regs[1] &= !0x10;
    c.maintain(&mut chip, Some(25_000));
    assert_eq!(chip.regs[0] & 0x80, 0);
    assert_ne!(chip.regs[1] & 0x10, 0);
}

#[test]
fn holds_charging_outside_its_temperatures() {
    let mut chip = from_lk();
    let mut c = Charger::new();
    c.maintain(&mut chip, Some(30_000));
    c.maintain(&mut chip, Some(50_000));
    assert_eq!(c.state, State::TempHold);
    assert_eq!(chip.regs[1] & 0x10, 0);
    // Not back on until under 47 °C, and no reading keeps the decision.
    c.maintain(&mut chip, Some(48_000));
    c.maintain(&mut chip, None);
    assert_eq!(chip.regs[1] & 0x10, 0);
    c.maintain(&mut chip, Some(46_000));
    assert_ne!(chip.regs[1] & 0x10, 0);
    // Cold: off below 0 °C, back on from 6 °C.
    c.maintain(&mut chip, Some(-1_000));
    assert_eq!(chip.regs[1] & 0x10, 0);
    c.maintain(&mut chip, Some(5_000));
    assert_eq!(chip.regs[1] & 0x10, 0);
    c.maintain(&mut chip, Some(6_000));
    assert_ne!(chip.regs[1] & 0x10, 0);
}

#[test]
fn leaves_alone_a_chip_that_is_not_a_bq25601() {
    let mut chip = from_lk();
    chip.regs[11] = 0x48; // another part number
    let mut c = Charger::new();
    c.maintain(&mut chip, Some(25_000));
    assert_eq!(c.state, State::Absent);
    assert!(chip.writes.is_empty());
    let mut silent = Chip { answers: false, ..from_lk() };
    let mut c = Charger::new();
    c.maintain(&mut silent, Some(25_000));
    assert_eq!(c.state, State::Absent);
}

#[test]
fn a_lower_voltage_is_kept() {
    let mut chip = from_lk();
    chip.regs[4] = 0x58; // 4.208 V, the chip's default
    let mut c = Charger::new();
    c.maintain(&mut chip, Some(25_000));
    assert_eq!(chip.regs[4], 0x58);
}
