use super::BUS;
pub(super) fn change(address: u8, reg: u8, mask: u16, value: u16) -> bool {
    BUS.word(address, reg).is_some_and(|old| {
        BUS.write_be_word(address, reg, (old.swap_bytes() & !mask) | (value & mask))
    })
}

pub(super) fn start_output(address: u8) -> bool {
    if !change(address, 4, 1, 0) {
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
    // Only the standalone tone overrides the factory Music level.
    #[cfg(not(daily_audio))]
    if !change(address, 5, 0x3ff, 2 << 6) {
        return false;
    }
    change(address, 8, 1 << 6, 1 << 6) && change(address, 4, 0x4100, 0)
}
