#[path = "../../moto-g-pure/passive_scan.rs"]
pub mod passive_scan;

use crate::protocol::{Message, SCAN_WPA2};
use passive_scan::{AccessPoint, Results};

pub fn psk_frequency(ap: &AccessPoint) -> Option<u32> {
    if ap.akm != 2 || !ap.wpa2_psk_ccmp || ap.mfp == 2 {
        return None;
    }
    let channel = u32::from(ap.channel);
    match channel {
        1..=11 => Some(2407 + channel * 5),
        36 | 40 | 44 | 48 | 149 | 153 | 157 | 161 | 165 => Some(5000 + channel * 5),
        _ => None,
    }
}

pub fn scan_entry(results: &Results, index: usize) -> Message {
    // Settings shows the first row for each SSID. Prefer a joinable BSSID
    // when the same network name is advertised with different security.
    let aps = &results.aps[..results.ap_count];
    let mut ordered = aps
        .iter()
        .filter(|ap| psk_frequency(ap).is_some())
        .chain(aps.iter().filter(|ap| psk_frequency(ap).is_none()));
    let Some(ap) = ordered.nth(index) else {
        return Message::result(0);
    };
    let flags = if psk_frequency(ap).is_some() {
        SCAN_WPA2
    } else {
        0
    };
    let mut reply = Message::result(ap.profile_id()).with_arg(u32::from(ap.channel) | flags);
    reply.put_text(&ap.ssid[..ap.ssid_len]);
    reply
}

pub fn select(results: &Results, id: u32) -> Option<(AccessPoint, u32)> {
    // IDs survive another scan. Reject collisions instead of choosing a
    // BSSID based on discovery order.
    let mut matches = results.aps[..results.ap_count]
        .iter()
        .filter(|ap| ap.profile_id() == id);
    let mut ap = *matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    let mhz = psk_frequency(&ap)?;
    ap.mfp = 0;
    Some((ap, mhz))
}
