//! RFC SKELETON (non-compiling): Preemptible Open Runtime WifiManager & telemetry.

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum LinkHealth { Down, Connecting, Up, Reconnecting, Unavailable }

pub struct LinkInfo {
    pub health: LinkHealth,
    pub connected_id: u32,
    pub ssid: Vec<u8>,
    pub bssid: [u8; 6],
    pub channel: u8,
    pub rssi_dbm: i8,
    pub ipv4: [u8; 4],
    pub gateway: [u8; 4],
    pub dns: [u8; 4],
    pub gtk_rekeys: u32,
    pub last_deauth_reason: u16,
}

pub struct PreviousLink {
    pub id: u32,
    pub ssid: Vec<u8>,
    pub pmk: Option<[u8; 32]>,
    pub credential: Option<Vec<u8>>,
}

impl Wifi {
    /// User commands preempt an in-flight background auto-connector job instead of
    /// returning "error busy" and dropping taps in Settings.
    fn start_user(&mut self, steps: Vec<(Step, Message)>) -> String {
        self.poll();
        if self.job.is_some() {
            if self.auto_job {
                // Cancel remaining auto steps; wait for current ticket to settle, then run user chain.
                self.queue.clear();
                self.auto_job = false;
                self.auto.scanned = false;
                self.pending_user = Some(steps);
                return String::from("ok\n");
            }
            return String::from("error busy\n");
        }
        self.last = None;
        self.queue.extend(steps);
        self.poll();
        String::from("ok\n")
    }

    /// Non-destructive network switch:
    ///   - Do NOT leave network A before verifying target B in scan results.
    ///   - Snapshot network A so a failed switch (out-of-range / timeout) can
    ///     optionally restore A instead of stranding the user offline.
    fn cmd_switch_or_join(&mut self, id: u32, pmk: Option<[u8; 32]>, cred: Option<Vec<u8>>) -> String {
        let mut steps = Vec::new();
        if self.connected != 0 && self.connected != id {
            self.rollback = self.snapshot_active_network();
            steps.push((Step::Leave, Message::new(EXECUTE, PROFILE, 0)));
            // On targets that support connected scan (updated Fogona), RESULTS is already fresh;
            // only force a re-scan if the cached scan is older than 15 s.
            if self.scan_age_ms() > 15_000 {
                steps.push((Step::Scan, Message::new(EXECUTE, RADIO, 1)));
            }
        }
        steps.extend(before_join(cred.as_deref()));
        steps.push((Step::Join, join_message(id, pmk, self.wall_s)));
        self.start_user(steps)
    }

    /// Extended `wifi state` (backwards-compatible key=value format):
    /// adds `auto=`, `link=`, `rssi=`, `channel=` and never blocks on synchronous IPC.
    fn format_state(&self) -> String {
        let info = &self.cached_info; // Updated from async Step::Check or shared status page
        format!(
            "state={} auto={} link={} connected={} ssid={} hosting={} \
             rssi={} channel={} last={} result={} reason={} keys={} td={}\n",
            self.busy_label(),
            self.auto_job as u8,
            info.health.as_str(),
            info.connected_id,
            hex(&info.ssid),
            (info.connected_id == HOSTING) as u8,
            info.rssi_dbm,
            info.channel,
            self.last_name(),
            self.last_result(),
            self.last_reason(),
            self.keys.0,
            self.keys.1,
        )
    }

    /// New `wifi info` command for Settings › Wi-Fi › Details diagnostics.
    fn format_info(&self) -> String {
        let i = &self.cached_info;
        format!(
            "ip={}.{}.{}.{} gw={}.{}.{}.{} dns={}.{}.{}.{} \
             bssid={:02x}:{:02x}:{:02x}:{:02x}:{:02x}:{:02x} \
             channel={} rssi={} rekeys={} deauth={}\n",
            i.ipv4[0], i.ipv4[1], i.ipv4[2], i.ipv4[3],
            i.gateway[0], i.gateway[1], i.gateway[2], i.gateway[3],
            i.dns[0], i.dns[1], i.dns[2], i.dns[3],
            i.bssid[0], i.bssid[1], i.bssid[2], i.bssid[3], i.bssid[4], i.bssid[5],
            i.channel, i.rssi_dbm, i.gtk_rekeys, i.last_deauth_reason,
        )
    }
}
