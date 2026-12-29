//! DSPP0 colour correction after LM0 on the Moto G Play (DPU 6.10).
//! Register sources and trial restrictions are in system/compositor/night_light.md.

// The supervisor advertises this VA only after checking the boot display.
pub const PAGE: usize = 0x0983_9000;
const MODE: usize = PAGE + 0x700;

/// Program PCC v4 before flushing DSPP0. Each polynomial term occupies
/// three consecutive words (R, G, B outputs). Set only the diagonal linear
/// terms and clear all offsets, cross terms and higher powers.
pub fn program(gains: [u32; 3], mut write: impl FnMut(usize, u32)) {
    if gains == [256; 3] {
        write(MODE, 0);
        return;
    }
    for offset in (4..=0x84).step_by(4) {
        let gain = match offset {
            0x10 => gains[0],
            0x20 => gains[1],
            0x30 => gains[2],
            _ => 0,
        };
        write(MODE + offset, gain << 7); // 8 fractional bits to S3.15
    }
    write(MODE, 1);
}
