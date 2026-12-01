//! Hardware access shared by the two sides of the MT6765 radio.
use crate::protocol::{ticks, ticks_per_ms};
pub fn rd(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}
pub fn wr(addr: usize, v: u32) {
    unsafe {
        (addr as *mut u32).write_volatile(v);
    }
    barrier();
}
pub fn byte(addr: usize) -> u8 {
    unsafe { (addr as *const u8).read_volatile() }
}
pub fn put(addr: usize, v: u8) {
    unsafe { (addr as *mut u8).write_volatile(v) }
}
pub fn barrier() {
    unsafe {
        core::arch::asm!("dsb sy");
    }
}
pub fn now() -> u32 {
    unsafe { ticks() }
}
pub fn expired(start: u32, ms: u32) -> bool {
    now().wrapping_sub(start) >= unsafe { ticks_per_ms } * ms
}

// Radio and USB share only this telemetry page. Keep data from the first failing transaction.
pub fn trace(slot: usize, value: u32) {
    unsafe {
        (0x09200000 as *mut u32)
            .add(35 + slot)
            .write_volatile(value)
    }
}

pub fn address_entropy(mac: &mut [u8; 6]) -> bool {
    unsafe { super::wpa::radio_random(mac.as_mut_ptr(), mac.len()) == 0 }
}

/// This unit's serial-number hash from the supervisor (RADIO_STATION_ADDRESS,
/// boot/loader/loader.c serial_handoff): the same at every boot, so the
/// Wi-Fi address made from it is too (wlan_axi.rs `stable_address`).
pub fn station_seed() -> Option<u64> {
    use crate::protocol::{Message, GET, OK};
    let r = Message::new(GET, 0x4063, 0).call(7);
    if r.op != OK || r.value != 8 {
        return None;
    }
    Some(u64::from_le_bytes(r.data[..8].try_into().unwrap()))
}
