//! RETUS AW88261 speaker pair and primary MI2S pad configuration.
#![no_std]
#[path = "../se2.rs"]
mod se2;
mod speaker_dma;
const BUS: se2::Bus = se2::Bus {
    sda: 0x0050_6000,
    scl: 0x0050_7000,
    branch: 0x0141_f3a4,
    vote: 0x0147_900c,
    engine: 0x04a8_8000,
};
#[no_mangle]
pub extern "C" fn fogona_amp_word(address: u8, register: u8) -> u32 {
    if !matches!(address, 0x34 | 0x35) || !BUS.configure() {
        return u32::MAX;
    }
    BUS.word(address, register)
        .map_or(u32::MAX, |w| u32::from(w.swap_bytes()))
}

/// Sample the digital receiver with hardware mute and amplifier power-down asserted.
#[no_mangle]
pub extern "C" fn fogona_speaker_clock(address: u8) -> u32 {
    if fogona_amp_word(address, 0) != 0x2113 {
        return u32::MAX;
    }
    #[cfg(fogona_music)]
    if !configure_music(address) {
        return u32::MAX;
    }
    let Some(original) = BUS.word(address, 4).map(u16::swap_bytes) else {
        return u32::MAX;
    };
    if original & 3 != 3 {
        return u32::MAX;
    }
    let muted = (original | 0x102) & !1;
    let result = if BUS.write_be_word(address, 4, muted) {
        let mut status = u32::MAX;
        for _ in 0..100 {
            if let Some(sample) = BUS.word(address, 1) {
                status = u32::from(sample.swap_bytes());
                if status & 0x11 == 0x11 {
                    break;
                }
            }
        }
        status
    } else {
        u32::MAX
    };
    if !BUS.write_be_word(address, 4, original)
        || BUS.word(address, 4) != Some(original.swap_bytes())
    {
        return u32::MAX;
    }
    result
}

// The active state in RETUS selects function 2, 8 mA, no pull on LPASS pins 6..9.
// Access only between a successful PRM hardware-core vote and its release.
#[no_mangle]
pub extern "C" fn fogona_i2s_pins(enable: u32) -> u32 {
    static mut SAVED: [u32; 4] = [0; 4];
    static mut ACTIVE: bool = false;
    let mut observed = 0;
    unsafe {
        if enable == 0 && !ACTIVE {
            return 0;
        }
        for i in 0..4 {
            let cfg = (0x0a7c_6000usize + i * 0x1000) as *mut u32;
            let original = cfg.read_volatile();
            let slot = core::ptr::addr_of_mut!(SAVED).cast::<u32>().add(i);
            let value = if enable != 0 {
                slot.write(original);
                (original & !0x3ff) | (1 << 9) | (3 << 6) | (2 << 2)
            } else {
                slot.read()
            };
            cfg.write_volatile(value);
            core::arch::asm!("dsb sy", options(nostack, preserves_flags));
            if cfg.read_volatile() == value {
                observed |= 1 << i
            }
        }
        ACTIVE = enable != 0;
    }
    observed
}

#[cfg(fogona_music)]
fn configure_music(address: u8) -> bool {
    extern "C" {
        static speaker_music_0: [u16; 114];
        static speaker_music_1: [u16; 114];
    }
    let read = |reg| BUS.word(address, reg).map(u16::swap_bytes);
    if !matches!(read(4), Some(ctrl) if ctrl & 3 == 3) {
        return false;
    }
    let profile = unsafe {
        if address == 0x35 {
            &speaker_music_0
        } else {
            &speaker_music_1
        }
    };
    for pair in profile.chunks_exact(2) {
        let reg = pair[0] as u8;
        let value = match reg {
            0x04 => pair[1] | 0x4103, // Mute and power down the output during configuration.
            0x05 => (pair[1] & !0x3ff) | (15 << 6), // -90 dB
            0x08 => pair[1] & !(1 << 6), // feedback TX disabled
            0x50 => continue,         // Vcalb derives from this individual chip
            _ => pair[1],
        };
        if !BUS.write_be_word(address, reg, value) {
            return false;
        }
    }
    let trim = |high, low| -> Option<i32> {
        let bits = (read(high)? & read(low)?) & 0x3ff;
        Some(i32::from(((bits << 6) as i16) >> 6))
    };
    let (Some(current), Some(voltage)) = (trim(0x78, 0x7c), trim(0x79, 0x7d)) else {
        return false;
    };
    let Ok(calibration) = u16::try_from(8192 * (1000 + current) / (1000 + voltage)) else {
        return false;
    };
    BUS.write_be_word(address, 0x50, calibration) && read(0x50) == Some(calibration)
}

#[cfg(fogona_music)]
fn change(address: u8, reg: u8, mask: u16, value: u16) -> bool {
    BUS.word(address, reg).is_some_and(|old| {
        BUS.write_be_word(address, reg, (old.swap_bytes() & !mask) | (value & mask))
    })
}

#[cfg(fogona_music)]
fn start_output(address: u8) -> bool {
    if !configure_music(address) || !change(address, 4, 1, 0) {
        return false;
    }
    let wait_pll = || {
        (0..40).any(|_| {
            BUS.word(address, 1)
                .is_some_and(|v| v.swap_bytes() & 0x11 == 0x11)
        })
    };
    if !wait_pll() || !change(address, 4, 2, 0) {
        return false;
    }
    let ready = (0..80).any(|_| {
        BUS.word(address, 1).is_some_and(|v| {
            let s = v.swap_bytes();
            s & 0x311 == 0x311 && s & 0x482a == 0
        })
    });
    if !ready {
        return false;
    }
    let (Some(h), Some(l)) = (BUS.word(address, 0x79), BUS.word(address, 0x7d)) else {
        return false;
    };
    if (h.swap_bytes() & l.swap_bytes()) & 0x7c00 == 0 {
        for (reg, mask, value) in [
            (0x62, 0x1000, 0x1000),
            (0x64, 7, 4),
            (0x65, 3, 2),
            (0x66, 0xc000, 0x8000),
            (0x67, 8, 0),
            (0x68, 0x380, 0x100),
        ] {
            if !change(address, reg, mask, value) {
                return false;
            }
        }
    }
    change(address, 8, 1 << 6, 1 << 6)
        && change(address, 5, 0x3ff, 2 << 6)
        && change(address, 4, 0x4100, 0)
}

#[no_mangle]
pub extern "C" fn fogona_output_enable() -> u32 {
    #[cfg(fogona_music)]
    {
        if start_output(0x35) && start_output(0x34) {
            return 1;
        }
        fogona_output_disable();
    }
    0
}

#[no_mangle]
pub extern "C" fn fogona_output_disable() {
    #[cfg(fogona_music)]
    for address in [0x34, 0x35] {
        change(address, 4, 0x4103, 0x4103);
        change(address, 8, 1 << 6, 0);
    }
}
