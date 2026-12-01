#[path = "../../moto-g-pure/passive_scan.rs"]
pub mod passive_scan;

use crate::protocol::{Message, SCAN_WPA2};
use passive_scan::{AccessPoint, Results};

pub fn psk_frequency(ap: &AccessPoint) -> Option<u32> {
    if ap.akm != 2 || !ap.wpa2_psk_ccmp || ap.mfp == 2 {
        return None;
    }
    let channel = u32::from(ap.channel);
    match ap.channel {
        1..=11 => Some(2407 + channel * 5),
        // The 5 GHz channels the scan listens on, DFS ones included.
        c if passive_scan::five_ghz(c) => Some(5000 + channel * 5),
        _ => None,
    }
}

/// The access point to join for `ap`: a 5 GHz one with the same name and
/// security when the scan found one (the same passphrase works), else `ap`.
/// A dual-band network saved on its 2.4 GHz radio is joined on its faster
/// 5 GHz one.
fn faster(results: &Results, ap: &AccessPoint) -> AccessPoint {
    if ap.channel > 14 {
        return *ap;
    }
    results.aps[..results.ap_count]
        .iter()
        .filter(|o| o.channel > 14 && psk_frequency(o).is_some())
        .find(|o| o.ssid_len == ap.ssid_len && o.ssid[..o.ssid_len] == ap.ssid[..ap.ssid_len] && o.akm == ap.akm)
        .copied()
        .unwrap_or(*ap)
}

pub fn scan_entry(results: &Results, index: usize) -> Message {
    // Settings shows the first row for each SSID. Prefer a joinable BSSID
    // when the same network name is advertised with different security.
    let aps = &results.aps[..results.ap_count];
    // 5 GHz rows before 2.4 GHz ones, so a dual-band network's row is its
    // faster radio.
    let mut ordered = aps
        .iter()
        .filter(|ap| psk_frequency(ap).is_some() && ap.channel > 14)
        .chain(aps.iter().filter(|ap| psk_frequency(ap).is_some() && ap.channel <= 14))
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
    let first = *matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    psk_frequency(&first)?;
    let mut ap = faster(results, &first);
    let mhz = psk_frequency(&ap)?;
    ap.mfp = 0;
    Some((ap, mhz))
}
