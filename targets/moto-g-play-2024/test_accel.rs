//! Host unit tests (`make test-unit`) for fogona accelerometer decoding and GENI packing.
#![allow(dead_code)]

#[path = "accel.rs"]
mod accel;
#[path = "geni.rs"]
mod geni;

use accel::{Chip, ChipKind, I2cBus};
use std::collections::BTreeMap;

struct MockI2c {
    regs: BTreeMap<(u8, u8), u8>,
    writes: Vec<(u8, u8, u8)>,
    nack_addr: Option<u8>,
}

impl MockI2c {
    fn new() -> Self {
        Self {
            regs: BTreeMap::new(),
            writes: Vec::new(),
            nack_addr: None,
        }
    }

    fn set_bytes(&mut self, addr: u8, start_reg: u8, data: &[u8]) {
        for (i, &b) in data.iter().enumerate() {
            self.regs.insert((addr, start_reg.wrapping_add(i as u8)), b);
        }
    }
}

impl I2cBus for MockI2c {
    fn read_bytes(&mut self, addr: u8, reg: u8, out: &mut [u8]) -> bool {
        if self.nack_addr == Some(addr) {
            return false;
        }
        for (i, slot) in out.iter_mut().enumerate() {
            let Some(&val) = self.regs.get(&(addr, reg.wrapping_add(i as u8))) else {
                return false;
            };
            *slot = val;
        }
        true
    }

    fn write_byte(&mut self, addr: u8, reg: u8, val: u8) -> bool {
        if self.nack_addr == Some(addr) {
            return false;
        }
        self.writes.push((addr, reg, val));
        self.regs.insert((addr, reg), val);
        true
    }
}

#[test]
fn geni_tx_rx_packing_matches_i2c_frames() {
    let mut words = [0u32; 4];
    assert_eq!(geni::pack_tx_words(&[0x0f, 0x05], &mut words), 1);
    assert_eq!(words[0], 0x0000_050f);

    assert_eq!(geni::pack_tx_words(&[0x12, 0x34, 0x56], &mut words), 1);
    assert_eq!(words[0], 0x0056_3412);

    assert_eq!(geni::rx_word_count(1), 1);
    assert_eq!(geni::rx_word_count(2), 1);
    assert_eq!(geni::rx_word_count(4), 1);
    assert_eq!(geni::rx_word_count(6), 2);

    let mut burst = [0u8; 6];
    geni::unpack_rx_words(&[0xdead_beef, 0x0000_2001], &mut burst);
    assert_eq!(burst, [0xef, 0xbe, 0xad, 0xde, 0x01, 0x20]);
}

#[test]
fn stk83xx_probe_init_mask_and_orientation() {
    let mut bus = MockI2c::new();
    bus.set_bytes(0x0f, 0x00, &[0x23]);
    let chip = accel::probe(&mut bus).expect("stk83xx PID 0x23");
    assert_eq!(chip, Chip { kind: ChipKind::Stk83xx, id: 0x23 });
    assert!(accel::init(&mut bus, chip));
    assert_eq!(bus.writes, vec![(0x0f, 0x0f, 0x05), (0x0f, 0x10, 0x0a), (0x0f, 0x11, 0x00)]);

    // Raw sensor axes: X=+0.5g (0x1001 w/ new_data), Y=-1.0g (0xe001), Z=+1.0g (0x2001).
    let sx = 0x1001i16.to_le_bytes();
    let sy = (-0x2000i16 | 1).to_le_bytes();
    let sz = 0x2001i16.to_le_bytes();
    bus.set_bytes(0x0f, 0x02, &[sx[0], sx[1], sy[0], sy[1], sz[0], sz[1]]);

    let r = accel::sample(&mut bus, chip).expect("sample stk83xx");
    assert_eq!(r.raw_x, 0x1000);
    assert_eq!(r.raw_y, -0x2000);
    assert_eq!(r.raw_z, 0x2000);
    // stk83xx phone transform: (+y, -x, +z) -> (-1g, -0.5g, +1g).
    assert_eq!(r.x_um_s2, -9_806_650);
    assert_eq!(r.y_um_s2, -4_903_325);
    assert_eq!(r.z_um_s2, 9_806_650);

    // 16-bit PID 0x86 keeps low 4 bits.
    let chip16 = Chip { kind: ChipKind::Stk83xx, id: 0x86 };
    bus.set_bytes(0x0f, 0x00, &[0x86]);
    assert_eq!(accel::probe(&mut bus), Some(chip16));
    assert_eq!(accel::raw_sample_mask(chip16), !0);
}

#[test]
fn lis2doc_probe_init_and_orientation() {
    let mut bus = MockI2c::new();
    bus.set_bytes(0x18, 0x0f, &[0x44]);
    let chip = accel::probe(&mut bus).expect("lis2doc WHO_AM_I 0x44");
    assert_eq!(chip, Chip { kind: ChipKind::Lis2doc, id: 0x44 });
    assert!(accel::init(&mut bus, chip));
    assert_eq!(bus.writes, vec![(0x18, 0x21, 0x0c), (0x18, 0x25, 0x10), (0x18, 0x20, 0x54)]);

    // Raw sensor axes: X=+0.5g (4096), Y=-1.0g (-8192), Z=+1.0g (+8192).
    let sx = 4096i16.to_le_bytes();
    let sy = (-8192i16).to_le_bytes();
    let sz = 8192i16.to_le_bytes();
    bus.set_bytes(0x18, 0x28, &[sx[0], sx[1], sy[0], sy[1], sz[0], sz[1]]);

    let r = accel::sample(&mut bus, chip).expect("sample lis2doc");
    // lis2doc transform: (-y, +x, +z) -> (+1g, +0.5g, +1g).
    assert_eq!(r.x_um_s2, 9_806_650);
    assert_eq!(r.y_um_s2, 4_903_325);
    assert_eq!(r.z_um_s2, 9_806_650);
}

#[test]
fn bma2x2_variants_masking_and_probe_disambiguation() {
    let mut bus = MockI2c::new();
    // Simulate BMA2x2 where reg 0x0F (PMU_RANGE) is 0x05 (!= 0x44) and reg 0x00 is 0xF8 (BMA280).
    bus.set_bytes(0x18, 0x0f, &[0x05]);
    bus.set_bytes(0x18, 0x00, &[0xf8]);
    let chip = accel::probe(&mut bus).expect("bma280 0xf8");
    assert_eq!(chip, Chip { kind: ChipKind::Bma2x2, id: 0xf8 });
    assert!(accel::init(&mut bus, chip));

    // BMA280 14-bit masks low 2 bits (`new_data`), while BMA222E 8-bit masks low byte.
    let burst = [0x01, 0x20, 0xff, 0xe0, 0x03, 0x20];
    let r280 = accel::decode_burst(chip, &burst);
    assert_eq!(r280.raw_x, 0x2000);
    assert_eq!(r280.raw_y, -0x1f04);
    assert_eq!(r280.raw_z, 0x2000);
    assert_eq!(r280.z_um_s2, 9_806_650);

    let r222 = accel::decode_burst(Chip { kind: ChipKind::Bma2x2, id: 0xf9 }, &burst);
    assert_eq!(r222.raw_x, 0x2000);
    assert_eq!(r222.raw_y, -0x2000);
    assert_eq!(r222.raw_z, 0x2000);
    // bma2x2 transform: (-y, +x, +z) -> (+1g, +1g, +1g).
    assert_eq!(r222.x_um_s2, 9_806_650);
    assert_eq!(r222.y_um_s2, 9_806_650);
    assert_eq!(r222.z_um_s2, 9_806_650);
}

#[test]
fn missing_sensor_and_telemetry_packing() {
    let mut bus = MockI2c::new();
    assert_eq!(accel::probe(&mut bus), None);
    assert_eq!(accel::sample(&mut bus, Chip { kind: ChipKind::None, id: 0 }), None);

    let r = accel::Reading {
        chip: ChipKind::Stk83xx as u8,
        id: 0x23,
        raw_x: -16,
        raw_y: 8192,
        raw_z: 0,
        x_um_s2: 9_806_650,
        y_um_s2: -19_153,
        z_um_s2: 0,
    };
    let words = accel::pack_telemetry_words(accel::STATE_OK, 7, &r, 0x0003_0000);
    assert_eq!(words[0], accel::STATE_OK);
    assert_eq!(words[1], 0x0123);
    assert_eq!(words[2], 7);
    assert_eq!(words[3] as i32, 9_806_650);
    assert_eq!(words[4] as i32, -19_153);
    assert_eq!(words[5] as i32, 0);
    assert_eq!(words[6], ((-16i16 as u16) as u32) | ((8192u32) << 16));
    assert_eq!(words[7], 0);
    assert_eq!(words[8], 0x0003_0000);
}
