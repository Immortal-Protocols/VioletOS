//! RFC SKELETON (non-compiling): Fogona RSSI-ranked scan, multi-BSSID join & relink.

pub const MAX_APS: usize = 64;
const PREFER_5GHZ_MIN_RSSI: i8 = -72;
const RELINK_BACKOFF_MS: &[u32] = &[500, 500, 2_000, 4_000, 8_000, 15_000, 30_000];

#[derive(Clone, Copy)]
pub struct ScanEntry {
    pub bssid: [u8; 6],
    pub ssid: [u8; 32],
    pub ssid_len: usize,
    pub channel: u8,
    pub freq_mhz: u16,
    pub rssi_dbm: i8,
    pub security: SecurityFlags,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    Idle,
    Scanning { connected_before: bool },
    Joining,
    Connected,
    Reconnecting { attempt: u8, next_try_ms: u32 },
    Unavailable,
}

/// Insert/update a beacon into the 64-AP table; when full, evict the weakest RSSI
/// entry (never evicting the currently connected BSSID).
pub fn record_beacon(table: &mut [ScanEntry; MAX_APS], count: &mut usize, ap: ScanEntry, active_bssid: Option<[u8; 6]>) {
    if let Some(slot) = table[..*count].iter_mut().find(|e| e.bssid == ap.bssid) {
        slot.rssi_dbm = ap.rssi_dbm;
        slot.channel = ap.channel;
        return;
    }
    if *count < MAX_APS {
        table[*count] = ap;
        *count += 1;
        return;
    }
    if let Some(victim) = table.iter_mut()
        .filter(|e| Some(e.bssid) != active_bssid)
        .min_by_key(|e| e.rssi_dbm)
    {
        if ap.rssi_dbm > victim.rssi_dbm {
            *victim = ap;
        }
    }
}

/// Order all joinable BSSIDs for `ssid`:
///   1. Strong 5 GHz (rssi >= -72 dBm), strongest first
///   2. 2.4 GHz, strongest first
///   3. Weak 5 GHz (< -72 dBm), strongest first
pub fn join_candidates<'a>(aps: &'a [ScanEntry], ssid: &[u8]) -> Vec<ScanEntry> {
    let mut cands: Vec<ScanEntry> = aps.iter().copied()
        .filter(|ap| ap.ssid_len == ssid.len() && &ap.ssid[..ap.ssid_len] == ssid && ap.joinable())
        .collect();
    let tier = |ap: &ScanEntry| match (ap.channel > 14, ap.rssi_dbm >= PREFER_5GHZ_MIN_RSSI) {
        (true, true) => 0,
        (false, _) => 1,
        (true, false) => 2,
    };
    cands.sort_by(|a, b| tier(a).cmp(&tier(b)).then(b.rssi_dbm.cmp(&a.rssi_dbm)));
    cands
}

/// Fogona Radio service step:
/// - Allows scanning while connected (off-channel WMI scan without tearing down VDEV).
/// - Maps `fg_driver_link_status() == -3` -> `JOIN_AUTH` (52), `-2` -> `JOIN_HANDSHAKE_TIMEOUT` (57).
/// - Iterates all BSSID candidates before failing a join.
/// - Checks both L2 (`fg_driver_link_status()`) and L3 (`station_net_has_ip()`) while connected;
///   on drop, enters `LinkState::Reconnecting` instead of going dark for 30 s.
pub fn radio_join_ssid(radio: &mut Radio, ssid: &[u8], pmk: Option<&[u8; 32]>) -> Result<ScanEntry, u32> {
    let candidates = join_candidates(&radio.results, ssid);
    if candidates.is_empty() {
        return Err(JOIN_NOT_FOUND);
    }
    let mut last_err = JOIN_NO_ANSWER;
    for ap in candidates {
        match radio.try_join_bssid(&ap, pmk) {
            Ok(()) => return Ok(ap),
            Err(JOIN_AUTH) => return Err(JOIN_AUTH), // Wrong password: stop retrying BSSIDs
            Err(code) => last_err = code,            // Try next mesh AP / 2.4 GHz fallback
        }
    }
    Err(last_err)
}

pub fn radio_poll_link(radio: &mut Radio, now_ms: u32) {
    match radio.link {
        LinkState::Connected => {
            if fg_driver_link_status() != 1 || !station_net_has_ip() {
                radio.teardown_for_relink();
                radio.link = LinkState::Reconnecting { attempt: 0, next_try_ms: now_ms + RELINK_BACKOFF_MS[0] };
            } else if now_ms.wrapping_sub(radio.last_activity_ms) >= 30_000 {
                fg_driver_send_null_keepalive();
                radio.last_activity_ms = now_ms;
            }
        }
        LinkState::Reconnecting { attempt, next_try_ms } if now_ms >= next_try_ms => {
            if radio_join_ssid(radio, &radio.joined_ssid, radio.joined_pmk.as_ref()).is_ok() {
                radio.link = LinkState::Connected;
            } else if (attempt as usize) + 1 < RELINK_BACKOFF_MS.len() {
                let next = attempt + 1;
                radio.link = LinkState::Reconnecting { attempt: next, next_try_ms: now_ms + RELINK_BACKOFF_MS[next as usize] };
            } else {
                radio.leave_completely(); // Hand back to Open Runtime auto-connector
            }
        }
        _ => {}
    }
}
