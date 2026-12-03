#[path = "../../moto-g-pure/passive_scan.rs"]
pub mod passive_scan;

use crate::protocol::{Message, JOIN_HANDSHAKE_TIMEOUT, JOIN_NO_ADDRESS, JOIN_NO_ANSWER, OK, SCAN_OPEN, SCAN_WPA2};
use passive_scan::{AccessPoint, ScanResults};

pub fn frequency(ap: &AccessPoint) -> Option<u32> {
    if !ap.open && (ap.akm != 2 || !ap.wpa2_psk_ccmp || ap.mfp == 2) {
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

pub type Results = ScanResults<64>;

fn rank(ap: &AccessPoint) -> (u8, i16, [u8; 6]) {
    let tier = if ap.channel <= 14 { 1 } else if ap.rssi == 0 || ap.rssi >= -72 { 0 } else { 2 };
    (tier, if ap.rssi == 0 { 128 } else { -i16::from(ap.rssi) }, ap.bssid)
}

pub fn next_candidate<const N: usize>(results: &ScanResults<N>, first: &AccessPoint, after: Option<&AccessPoint>) -> Option<AccessPoint> {
    results.aps[..results.ap_count].iter()
        .filter(|ap| ap.open == first.open && ap.ssid[..ap.ssid_len] == first.ssid[..first.ssid_len] && frequency(ap).is_some())
        .filter(|ap| after.is_none_or(|last| rank(ap) > rank(last)))
        .min_by_key(|ap| rank(ap)).copied()
}

pub fn scan_entry<const N: usize>(results: &ScanResults<N>, index: usize) -> Message {
    // Settings shows the first row for each SSID. Prefer a joinable BSSID
    // when the same network name is advertised with different security.
    let aps = &results.aps[..results.ap_count];
    if index >= aps.len() { return Message::result(0); }
    let mut order = [0usize; N];
    let order = &mut order[..aps.len()];
    for (i, slot) in order.iter_mut().enumerate() { *slot = i; }
    // For identical names the UI keeps one row. Show a supported secured
    // network before an open one, then use the same ranking as the join.
    order.select_nth_unstable_by_key(index, |&i| {
        let ap = &aps[i];
        (frequency(ap).is_none(), ap.open, rank(ap))
    });
    let ap = &aps[order[index]];
    let flags = if frequency(ap).is_some() {
        if ap.open { SCAN_OPEN } else { SCAN_WPA2 }
    } else {
        0
    };
    let signal = if ap.rssi < 0 { (128 + i32::from(ap.rssi)) as u32 } else { 0 };
    let mut reply = Message::result(ap.profile_id()).with_arg(u32::from(ap.channel) | (signal << 8) | flags);
    reply.put_text(&ap.ssid[..ap.ssid_len]);
    reply
}

pub fn select<const N: usize>(results: &ScanResults<N>, id: u32) -> Option<(AccessPoint, u32)> {
    // IDs survive another scan. Reject collisions instead of choosing a
    // BSSID based on discovery order.
    let mut matches = results.aps[..results.ap_count]
        .iter()
        .filter(|ap| ap.profile_id() == id);
    let first = *matches.next()?;
    if matches.next().is_some() {
        return None;
    }
    frequency(&first)?;
    let mut ap = next_candidate(results, &first, None)?;
    let mhz = frequency(&ap)?;
    ap.mfp = 0;
    Some((ap, mhz))
}

/// Attempt the requested ESS on up to three radios before restoring the old
/// link. A failed switch always returns the target's failure to Settings.
pub fn join_or_restore(
    id: u32, mut candidate: AccessPoint, pmk: &[u8; 32],
    previous: Option<(u32, AccessPoint, &[u8; 32])>,
    mut next: impl FnMut(&AccessPoint) -> Option<AccessPoint>,
    mut attempt: impl FnMut(u32, AccessPoint, &[u8; 32]) -> Message,
) -> Message {
    let mut reply = attempt(id, candidate, pmk);
    for _ in 1..3 {
        if reply.op == OK || !matches!(reply.value, JOIN_NO_ANSWER | JOIN_HANDSHAKE_TIMEOUT | JOIN_NO_ADDRESS) {
            break;
        }
        let Some(ap) = next(&candidate) else { break };
        candidate = ap;
        candidate.mfp = 0;
        reply = attempt(id, candidate, pmk);
    }
    if reply.op != OK {
        if let Some((old_id, ap, key)) = previous { attempt(old_id, ap, key); }
    }
    reply
}
