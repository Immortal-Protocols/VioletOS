//! Cold-reset request for the RETUS PM6125 Gen2 primary PON.
pub fn prepare(mut read: impl FnMut(u8) -> Option<u8>, mut write_verified: impl FnMut(u8, u8) -> bool) -> bool {
    const EXTRA: u8 = 0x8d;  // DVDD_RB_SPARE, Motorola reboot_bl bit
    const REASON: u8 = 0x8f; // SOFT_RB_SPARE, Gen2 reason in bits 7:1
    if read(0x05) != Some(4) { return false; }
    let (Some(extra), Some(reason)) = (read(EXTRA), read(REASON)) else { return false; };
    if write_verified(REASON, (reason & 1) | (2 << 1)) && write_verified(EXTRA, extra | 4) {
        return true;
    }
    // A failed readback can follow a successful write. Restore both original bytes.
    write_verified(EXTRA, extra);
    write_verified(REASON, reason);
    false
}
