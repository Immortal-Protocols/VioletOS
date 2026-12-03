//! RFC SKELETON (non-compiling): Settings › Wi-Fi UX fixes (switchability & observability).

/// Real signal bars from dBm (replaces hardcoded `bars = 3` in wifi_ui.rs).
pub fn rssi_bars(rssi_dbm: Option<i8>) -> u32 {
    match rssi_dbm {
        Some(r) if r >= -55 => 3,
        Some(r) if r >= -67 => 2,
        Some(r) if r >= -79 => 1,
        Some(_) => 0,
        None => 2, // Unknown (e.g. QEMU virtual AP)
    }
}

pub enum RowAction {
    /// Tapping the row body connects (or opens Details if already connected).
    Select(usize),
    /// Tapping the `(i)` button on ANY saved/visible row opens Details (Forget / Change password).
    Inspect(usize),
    /// Saved network not currently in range: open Details to Forget.
    InspectSaved(usize),
    ToggleRadio,
}

impl SettingsWifiApp {
    /// User taps only block on *user-initiated* joins/leaves, never on background auto-connect.
    fn user_busy(&self) -> bool {
        self.joining.is_some() || self.leaving
    }

    /// Handle tap on a row or its `(i)` affordance.
    pub fn on_action(&mut self, action: RowAction) {
        match action {
            RowAction::ToggleRadio => {
                if self.state.radio_on {
                    let _ = wifi::radio_off(); // EXECUTE RADIO 0
                } else {
                    let _ = wifi::scan();      // EXECUTE RADIO 1
                }
            }
            RowAction::Inspect(i) => {
                if let Some(net) = self.nets.get(i).cloned() {
                    self.page = Page::Details { net, info: wifi::info() };
                }
            }
            RowAction::InspectSaved(i) => {
                if let Some((ssid, _)) = self.saved.0.get(i) {
                    let net = Network::saved_only(ssid.clone());
                    self.page = Page::Details { net, info: None };
                }
            }
            RowAction::Select(i) => {
                if self.user_busy() { return; }
                let Some(net) = self.nets.get(i).cloned() else { return };
                if self.state.is_joined(&net) {
                    self.page = Page::Details { net, info: wifi::info() };
                    return;
                }
                // Preempts any background auto_job in Open Runtime!
                self.connect_or_prompt(net);
            }
        }
    }

    /// Status card always reflects live runtime state—including auto-connect and reconnecting.
    pub fn status_card(&self) -> (String, String, bool /* spinning */) {
        if let Some(j) = &self.joining {
            return ("Connecting…".into(), j.net.name(), true);
        }
        if self.state.auto_busy && self.state.busy.as_deref() == Some("joining") {
            return ("Connecting…".into(), "Saved network".into(), true);
        }
        match self.state.link {
            LinkHealth::Reconnecting => ("Reconnecting…".into(), self.connected_name(), true),
            LinkHealth::Unavailable  => ("Wi-Fi unavailable".into(), "Radio offline — restart may be needed".into(), false),
            LinkHealth::Up           => ("Connected".into(), format!("{} · {} dBm", self.connected_name(), self.state.rssi_dbm), false),
            _ if !self.state.radio_on => ("Wi-Fi is off".into(), "Turn on to see networks".into(), false),
            _ => ("Not connected".into(), self.message.clone().unwrap_or_else(|| "Choose a network below".into()), false),
        }
    }

    /// Fix swallowed errors when user tapped Back from Password while joining, and
    /// refresh `self.nets` whenever a switch ran a scan.
    pub fn on_join_finished(&mut self, j: Joining, ok: bool, code: u32) {
        self.nets = wifi::networks();
        if ok {
            self.saved.put_first(&j.net.ssid, joined_key(j.key, self.state.keys, self.state.transition_disable));
            self.saved.store();
            self.message = None;
            self.page = Page::List;
            return;
        }
        let why = wifi::reason(code).to_string();
        if code == 52 && j.typed.is_none() && self.saved.contains(&j.net.ssid) {
            self.ask_password(j.net, String::new(), Some("The saved password didn't work. Enter it again.".into()));
        } else if let Some(text) = j.typed {
            if let Page::Password { error, text: t, .. } = &mut self.page {
                *error = Some(why);
                *t = text;
            } else {
                // User navigated back to List during join: surface the error instead of dropping it.
                self.message = Some(format!("{}: {why}", j.net.name()));
            }
        } else {
            self.message = Some(format!("{}: {why}", j.net.name()));
        }
    }
}
