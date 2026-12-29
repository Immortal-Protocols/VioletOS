//! The page Power shares with the supervisor and Audio, where more than one
//! writer in Power meets. The other words: gauge.rs, power.rs `publish_diag`,
//! and fogona_supervisor.h `fg_power_sample`.

/// The keys, as Audio reads them: 4 valid, 1 up, 2 down.
pub const KEYS: usize = 1;
/// Counts the battery's readings (fogona_supervisor.h `FG_POWER_SAMPLES`).
pub const SAMPLES: usize = 17;

/// 1 while the phone rests: the screen off and no wake lock held. The
/// supervisor then takes the CPU clusters off their top point (cpu_rest.h
/// `FG_POWER_REST`).
pub const REST: usize = 18;

/// Whether the phone rests, from what Power last decided.
pub fn rests(screen_on: bool, locks: u32) -> bool {
    !screen_on && locks == 0
}
#[cfg_attr(not(fogona_power), allow(dead_code))]
pub unsafe fn rest(page: *mut u32, rests: bool) {
    // Written only when it changes: the page is shared, and this runs after every request.
    if page.add(REST).read_volatile() != u32::from(rests) {
        page.add(REST).write_volatile(u32::from(rests));
    }
}

/// The charge left in the cell, mAh (0: this gauge does not say).
pub const MAH: usize = 19;
/// The supervisor's ask to run from the battery with the cable in (USB request
/// 0x5d): a count in the high half, seconds in the low one.
pub const ON_BATTERY: usize = 20;
/// Power's answer: the seconds left of it, 0 when the charger's input is on.
pub const ON_BATTERY_LEFT: usize = 21;

pub unsafe fn charge_left(page: *mut u32, mah: u32) {
    page.add(MAH).write_volatile(mah);
}

/// A reading: charge and voltage, temperature, current, vendor. Then the
/// count, so that a service that stopped is told from a battery that does not
/// change (gpu_ceiling.h).
pub unsafe fn battery(page: *mut u32, [packed, temp, ma, vendor]: [u32; 4]) {
    page.add(0).write_volatile(packed);
    page.add(2).write_volatile(temp);
    page.add(3).write_volatile(ma);
    page.add(4).write_volatile(vendor);
    page.add(SAMPLES).write_volatile(page.add(SAMPLES).read_volatile().wrapping_add(1));
}
/// GPIO5 is active low; volume-down is bit 1 of the PON status.
#[cfg_attr(not(daily_audio), allow(dead_code))]
pub unsafe fn keys(page: *mut u32, up: Option<u32>, pon: Option<u32>) {
    let sample = match (up, pon) {
        (Some(gpio), Some(pon)) => 4 | u32::from(gpio & 1 == 0) | (pon & 2),
        _ => 0,
    };
    page.add(KEYS).write_volatile(sample);
}
