//! Settings \u203a System \u203a hold the version: what only helps somebody who repairs the phone (694 of the canvas). Every line of it stood on a page somebody else came to for something
//! else: the channel under Wi-Fi, the sensor's number under the fingers, the kernel under About (docs/design/os-store/settings.md). It is asked for while that page is open.
use crate::{bluetooth, faceplate::{address_value, capital, model_name, usb_line}, fingerprint, pages::Status, wifi};

pub type Facts = Vec<(&'static str, Vec<(String, String)>)>;

pub fn facts(st: &Status, fingers: &mut fingerprint::App, bt: &bluetooth::App) -> Facts {
    let fact = |name: &str, value: String| (name.to_string(), value);
    let mut system = vec![fact("Version", st.version.map_or("\u{2013}".into(), |v| v.to_string())), fact("Kernel", "seL4".into()), fact("Phone", model_name()), fact("Relay", st.relay_at.clone())];
    system.extend(st.usb_phase.map(|p| fact("USB start", usb_line(p))));
    let mut mobile = Vec::new();
    if st.cell_available {
        if st.cell_rsrp != 0 {
            mobile.push(fact("Signal", format!("{} dBm", st.cell_rsrp)));
        }
        mobile.push(fact("Address", address_value(st)));
        if let Some((i, _)) = st.cell_iccid.char_indices().rev().nth(3) {
            mobile.push(fact("SIM card", format!("{}, \u{2026}{}", capital(&st.cell_sim), &st.cell_iccid[i..])));
        }
    }
    let mut battery = vec![fact("Power source", match st.source.as_str() {
        "usb" => "Computer",
        "adapter" => "Charger",
        "detecting" => "\u{2026}",
        _ => "None",
    }
    .into())];
    if st.charge_ma > 0 {
        battery.push(fact("Current", format!("{}.{} A", st.charge_ma / 1000, st.charge_ma % 1000 / 100)));
    }
    battery.extend(st.warm.map(|warm| fact("Temperature", format!("{warm} \u{b0}C"))));
    let shield = if st.shield_on { vec![fact("Mac", if st.shield_linked { "Connected" } else { "Not connected" }.into()), fact("Rules", st.shield_rules.to_string())] } else { Vec::new() };
    let mut all = vec![("System", system), ("Wi-Fi", wifi::App::facts()), ("Mobile data", mobile), ("Bluetooth", bt.facts()), ("Fingers", fingers.facts()), ("Battery", battery), ("Violet Shield", shield)];
    all.retain(|g| !g.1.is_empty());
    all
}
