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
    ranked_candidate(results, &first.ssid[..first.ssid_len], first.open, after)
}

fn ranked_candidate<const N: usize>(results: &ScanResults<N>, ssid: &[u8], open: bool, after: Option<&AccessPoint>) -> Option<AccessPoint> {
    results.aps[..results.ap_count].iter()
        .filter(|ap| ap.open == open && &ap.ssid[..ap.ssid_len] == ssid && frequency(ap).is_some())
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

/// Retain only the identity of each previous scan row. A stale tap can
/// follow its ESS to a new BSSID without using old RF or security parameters.
#[derive(Clone, Copy, PartialEq)]
pub struct ScanIdentity {
    id: u32,
    ssid: [u8; 32],
    len: u8,
    mode: u8,
}

impl ScanIdentity {
    pub fn from_ap(ap: &AccessPoint) -> Self {
        let mut ssid = [0; 32];
        ssid[..ap.ssid_len].copy_from_slice(&ap.ssid[..ap.ssid_len]);
        Self {
            id: ap.profile_id(), ssid, len: ap.ssid_len as u8,
            mode: if frequency(ap).is_none() { 0 } else if ap.open { 1 } else { 2 },
        }
    }
}

/// Return the ranked AP and a profile ID present in the current results.
pub fn select<const N: usize>(results: &ScanResults<N>, previous: &[ScanIdentity], id: u32) -> Option<(AccessPoint, u32)> {
    let current = &results.aps[..results.ap_count];
    let mut rows = current.iter().filter(|ap| ap.profile_id() == id).map(ScanIdentity::from_ap);
    let mut old = previous.iter().filter(|p| p.id == id).copied();
    let now = rows.next();
    let before = old.next();
    if rows.next().is_some() || old.next().is_some() || matches!((now, before), (Some(a), Some(b)) if a != b) {
        return None;
    }
    let target = now.or(before)?;
    if target.mode == 0 || target.len == 0 { return None; }
    let mut ap = ranked_candidate(results, &target.ssid[..target.len as usize], target.mode == 1, None)?;
    let current_id = if now.is_some() { id } else { ap.profile_id() };
    ap.mfp = 0;
    Some((ap, current_id))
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
