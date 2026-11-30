#![no_std]
#![allow(dead_code)]

#[path = "../../targets/moto-g-pure/passive_scan.rs"]
mod passive_scan;
#[path = "../../targets/moto-g-pure/station.rs"]
mod station;

use core::{ptr::addr_of_mut, slice};
use passive_scan::{AccessPoint, Results};

static mut RESULTS: Results = unsafe { core::mem::zeroed() };
static mut SELECTED: AccessPoint = unsafe { core::mem::zeroed() };

// The diagnostic polls the firmware and USB on one core. The C callers pass
// their own bounded buffers, with no concurrent access to these two objects.
#[no_mangle]
pub unsafe extern "C" fn fogona_station_beacon(data: *const u8, count: usize) {
    if (36..=768).contains(&count) {
        (*addr_of_mut!(RESULTS)).frame(slice::from_raw_parts(data, count));
    }
}

#[no_mangle]
pub unsafe extern "C" fn fogona_station_select(
    ssid: *const u8,
    len: usize,
    bssid: *mut u8,
    frequency: *mut u32,
) -> u32 {
    if !(1..=32).contains(&len) {
        return 0;
    }
    let wanted = slice::from_raw_parts(ssid, len);
    let results = &*addr_of_mut!(RESULTS);
    for ap in &results.aps[..results.ap_count] {
        if ap.ssid_len != len || ap.ssid[..len] != *wanted {
            continue;
        }
        if ap.akm != 2 || !ap.wpa2_psk_ccmp || ap.mfp == 2 {
            continue;
        }
        let mhz = match ap.channel {
            1..=11 => 2407 + u32::from(ap.channel) * 5,
            36 | 40 | 44 | 48 | 149 | 153 | 157 | 161 | 165 => 5000 + u32::from(ap.channel) * 5,
            _ => continue,
        };
        let mut ap = *ap;
        ap.akm = 2;
        ap.mfp = 0;
        *addr_of_mut!(SELECTED) = ap;
        core::ptr::copy_nonoverlapping(ap.bssid.as_ptr(), bssid, 6);
        *frequency = mhz;
        return 1;
    }
    if results.aps[..results.ap_count].iter().any(|ap| ap.ssid_len == len && ap.ssid[..len] == *wanted) {
        2
    } else {
        0
    }
}

#[no_mangle]
pub unsafe extern "C" fn fogona_station_request(
    mac: *const [u8; 6],
    associate: u32,
    out: *mut [u8; 128],
) -> usize {
    station::request(&*addr_of_mut!(SELECTED), *mac, associate != 0, &mut *out)
}

#[no_mangle]
pub unsafe extern "C" fn fogona_station_response(
    data: *const u8,
    count: usize,
    mac: *const [u8; 6],
    associate: u32,
) -> u32 {
    let bytes = slice::from_raw_parts(data, count);
    match station::response(bytes, &*addr_of_mut!(SELECTED), *mac, associate != 0) {
        Some(Ok(aid)) => 1 + u32::from(aid),
        Some(Err(_)) => u32::MAX,
        None => 0,
    }
}

#[no_mangle]
pub unsafe extern "C" fn fogona_station_rates(out: *mut u8) -> usize {
    let ap = &*addr_of_mut!(SELECTED);
    core::ptr::copy_nonoverlapping(ap.rates.as_ptr(), out, ap.rate_count);
    ap.rate_count
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo<'_>) -> ! {
    unsafe { fogona_station_failure() }
}

extern "C" {
    fn fogona_station_failure() -> !;
}
