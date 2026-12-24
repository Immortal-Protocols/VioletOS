//! The agent's eyes and hands on this phone, for Rose's phone tasks and
//! look_at_screen (companion/mac/voice/violet_voice/phone.py). The paired Mac sends
//! {"t":"phone","id":N,"action":...}; the answer is {"t":"phone_result","id":N,
//! "result":{...}} in the shapes Rose's vision controller reads: a screenshot
//! is {"status":"ok","imageBase64":PNG,"width","height","displayWidth",
//! "displayHeight","packageName","screenshotId"}; a gesture is
//! {"status":"gesture_dispatched"}. The Open Runtime does the seeing and
//! touching (`screenshot` and `gesture` in /dev/violet/sys, agent only).
use serde_json::{json, Value};
use std::time::Duration;

/// Maximum raw PNG bytes before base64 so the JSON record stays safely under
/// the Chariot relay's 1 MiB message limit (680 KiB * 4/3 ≈ 907 KiB).
const MAX_PNG_BYTES: usize = 680 * 1024;
/// How long to wait for the user to answer Display's trusted consent prompt.
const CONSENT_WAIT_POLLS: usize = 60;
const CONSENT_POLL_MS: u64 = 200;

/// The answer to one phone command.
pub fn run(action: &str, args: &Value, shot: &mut u64, pairing: Option<&str>, connected: impl Fn() -> bool) -> Value {
    match action {
        "screenshot_display" => screenshot_display(shot, pairing, connected),
        "screenshot" if args["mode"].as_str() == Some("display") => screenshot_display(shot, pairing, connected),
        "screenshot" => {
            let mode = args["mode"].as_str().unwrap_or("app");
            screenshot(shot, mode)
        }
        "screen_share_stop" => {
            let r = violet::sys("screen-share stop");
            if r.starts_with("ok") {
                json!({"status": "ok", "sharing": false})
            } else {
                json!({"status": "failed", "reason": r.trim_start_matches("error ").trim()})
            }
        }
        "screen_share_status" => {
            let r = violet::sys("screen-share status");
            let f: Vec<&str> = r.split_whitespace().collect();
            match f.as_slice() {
                ["active", app, mode, ..] => json!({"status": "ok", "sharing": true, "app": app, "mode": mode}),
                ["off", ..] => json!({"status": "ok", "sharing": false}),
                _ => json!({"status": "unavailable", "errorCode": r.trim()}),
            }
        }
        "gesture" => gesture(args),
        "open_app" => {
            let name = args["app"].as_str().unwrap_or("");
            if !crate::secure_name(name) && name != "agent" {
                return json!({"status": "rejected", "reason": "not an app name"});
            }
            let r = violet::sys(&format!("open /apps/{name}"));
            if !r.starts_with("ok") {
                return json!({"status": "failed", "reason": r.trim_start_matches("error ").trim()});
            }
            std::thread::sleep(Duration::from_millis(900));
            json!({"status": "opened", "observation": screenshot(shot, "app")})
        }
        "home" => {
            violet::sys("home");
            std::thread::sleep(Duration::from_millis(500));
            json!({"status": "action_accepted"})
        }
        "list_apps" => json!({"status": "ok", "apps": apps()}),
        // The app in front, without capturing pixels: Rose's life works in apps only while the phone sits on Home.
        "front" => {
            let r = violet::sys("front");
            let f: Vec<&str> = r.split_whitespace().collect();
            match f.as_slice() {
                ["ok", front, ..] => json!({"status": "ok", "packageName": front}),
                _ => json!({"status": "unavailable", "errorCode": r.trim()}),
            }
        }
        // Semantic UI Tree (`violet.ui_tree.v1`) parity across Physical Device & Emulator.
        "ui_tree" => {
            let r = violet::sys("ui-tree");
            let trimmed = r.trim();
            if trimmed.starts_with('{') {
                serde_json::from_str(trimmed)
                    .unwrap_or_else(|_| json!({"status": "unavailable", "errorCode": "invalid_ui_tree"}))
            } else {
                json!({"status": "unavailable", "errorCode": trimmed})
            }
        }
        "tap_element" => tap_element(args),
        // Inspect the active "From your Mac" staged offer (if any).
        "offer_status" => {
            if let Ok(raw) = std::fs::read_to_string("/tmp/.agent-offer.json") {
                if let Ok(offer) = serde_json::from_str::<Value>(&raw) {
                    return json!({"status": "ok", "offer": offer});
                }
            }
            json!({"status": "ok", "offer": Value::Null})
        }
        _ => json!({"status": "unsupported", "reason": format!("{action} is not available on VioletOS")}),
    }
}

/// Map a `/dev/violet/sys` screenshot refusal to a structured protocol response.
fn screenshot_error(raw: &str) -> Value {
    let code = raw.trim().strip_prefix("error ").unwrap_or(raw.trim());
    match code {
        "credential_active" => json!({"status": "restricted", "errorCode": code, "reason": "Finish or cancel credential entry or Bluetooth pairing before sharing."}),
        "display_busy" => json!({"status": "unavailable", "errorCode": code, "reason": "The display is off or changing. Try again with the screen awake and steady."}),
        "denied" => json!({"status": "denied", "errorCode": "consent_denied", "reason": "Screen sharing was declined on the phone."}),
        "consent_required" | "pending" => json!({"status": "consent_required", "errorCode": "consent_timeout", "reason": "Approve the screen-sharing prompt on your phone and try again."}),
        "sensitive_ui" => json!({"status": "restricted", "errorCode": "sensitive_ui", "reason": "Sensitive system screens cannot be shared."}),
        "wrong_app" => json!({"status": "restricted", "errorCode": "wrong_app", "reason": "Screen sharing is limited to the authorized app. Switch back to that app or stop sharing first."}),
        "revoked" => json!({"status": "revoked", "errorCode": "revoked", "reason": "Screen sharing was revoked."}),
        "locked" => json!({"status": "locked", "errorCode": "locked", "reason": "Unlock the phone before sharing."}),
        "busy" => json!({"status": "unavailable", "errorCode": "overlay_active", "reason": "A system overlay is covering the display. Finish or dismiss it before sharing."}),
        "the open apps are not on screen" => json!({"status": "unavailable", "errorCode": "app_not_visible", "reason": "The app is not on screen. Bring it to the front before sharing."}),
        _ => json!({"status": "unavailable", "errorCode": code, "reason": code}),
    }
}

/// Downsample an RGB image by 2x in each dimension.
fn downsample2(w: u32, h: u32, rgb: &[u8]) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = ((w / 2).max(1), (h / 2).max(1));
    let mut out = Vec::with_capacity((nw * nh * 3) as usize);
    for y in 0..nh {
        let sy = (y * 2) as usize;
        for x in 0..nw {
            let sx = (x * 2) as usize;
            let at = (sy * w as usize + sx) * 3;
            out.extend_from_slice(&rgb[at..at + 3]);
        }
    }
    (nw, nh, out)
}

/// Encode an RGB frame as PNG, stepping down once if needed to fit the relay message cap.
fn encode_png_bounded(w: u32, h: u32, rgb: &[u8]) -> (u32, u32, Vec<u8>) {
    let data = png(w, h, rgb);
    if data.len() <= MAX_PNG_BYTES || w < 2 || h < 2 {
        return (w, h, data);
    }
    let (nw, nh, small) = downsample2(w, h, rgb);
    (nw, nh, png(nw, nh, &small))
}

/// What the explicitly authorized foreground app shows, as a PNG at half size.
fn screenshot(shot: &mut u64, mode: &str) -> Value {
    let cmd = if mode == "once" { "screenshot once" } else { "screenshot" };
    let mut r = violet::sys(cmd);
    let mut polls = 0;
    while matches!(r.trim(), "error consent_required" | "error pending") && polls < CONSENT_WAIT_POLLS {
        std::thread::sleep(Duration::from_millis(CONSENT_POLL_MS));
        r = violet::sys(cmd);
        polls += 1;
    }
    read_screenshot(shot, &r, "/tmp/.agent-screen")
}

fn screenshot_display(shot: &mut u64, pairing: Option<&str>, connected: impl Fn() -> bool) -> Value {
    const PATH: &str = "/tmp/.agent-display";
    static CAPTURE: std::sync::Mutex<()> = std::sync::Mutex::new(());
    let Ok(_capture) = CAPTURE.try_lock() else { return screenshot_error("error display_busy") };
    let _ = std::fs::remove_file(PATH);
    let Some(pairing) = pairing else { return screenshot_error("error revoked") };
    let begin_command = format!("screenshot display paired {pairing}");
    let mut begin = String::new();
    for _ in 0..10 {
        if !connected() {
            return screenshot_error("error revoked");
        }
        begin = violet::sys(&begin_command);
        if begin.trim() != "error display_busy" {
            break;
        }
        std::thread::sleep(Duration::from_millis(37));
    }
    let Some(id) = begin.trim().strip_prefix("pending ").and_then(|s| s.parse::<u32>().ok()) else {
        return screenshot_error(&begin);
    };
    let cmd = format!("screenshot display {id}");
    for _ in 0..CONSENT_WAIT_POLLS {
        std::thread::sleep(Duration::from_millis(CONSENT_POLL_MS));
        if !connected() {
            break;
        }
        let r = violet::sys(&cmd);
        if r.starts_with("pending ") {
            continue;
        }
        if connected() {
            let mut result = read_screenshot(shot, &r, PATH);
            if result["status"] == "ok" {
                result["releaseTicket"] = json!(id);
            }
            return result;
        }
        break;
    }
    violet::sys(&format!("{cmd} cancel"));
    let _ = std::fs::remove_file(PATH);
    screenshot_error(if connected() { "error pending" } else { "error revoked" })
}

/// Recheck the grant at the point the main loop hands the result to the paired link.
pub fn release_display(result: &mut Value) {
    if let Some(id) = result.as_object_mut().and_then(|fields| fields.remove("releaseTicket")).and_then(|v| v.as_u64()) {
        if violet::sys(&format!("screen-access release {id}")) != "ok" {
            *result = screenshot_error("error revoked");
        }
    }
}

fn read_screenshot(shot: &mut u64, r: &str, path: &str) -> Value {
    let f: Vec<&str> = r.split_whitespace().collect();
    if f.first() != Some(&"ok") || f.len() < 6 {
        let _ = std::fs::remove_file(path);
        return screenshot_error(r);
    }
    let num = |i: usize| f[i].parse::<u32>().unwrap_or(0);
    let (w, h, dw, dh) = (num(1), num(2), num(3), num(4));
    let rgb = std::fs::read(path);
    let _ = std::fs::remove_file(path);
    let Ok(rgb) = rgb else {
        return json!({"status": "unavailable", "errorCode": "no screen image"});
    };
    if rgb.len() != (w * h * 3) as usize {
        return json!({"status": "unavailable", "errorCode": "short screen image"});
    }
    let (ew, eh, encoded) = encode_png_bounded(w, h, &rgb);
    *shot += 1;
    json!({"status": "ok", "imageBase64": base64(&encoded), "width": ew, "height": eh,
           "displayWidth": dw, "displayHeight": dh, "packageName": f[5], "screenshotId": format!("violet-{shot}"),
           "scope": if path == "/tmp/.agent-display" { "phone_display" } else { "app" }, "mimeType": "image/png"})
}

/// A tap ([x, y]) or a swipe ([x1, y1, x2, y2]) in display pixels.
fn gesture(args: &Value) -> Value {
    let p: Vec<i64> = args["points"].as_array().map(|a| a.iter().filter_map(|v| v.as_i64()).collect()).unwrap_or_default();
    let (cmd, wait) = match p.as_slice() {
        [x, y] => (format!("gesture {x} {y} {x} {y} 80"), 250),
        [x1, y1, x2, y2] => (format!("gesture {x1} {y1} {x2} {y2} 350"), 550),
        _ => return json!({"status": "rejected", "reason": "points must be [x, y] or [x1, y1, x2, y2]"}),
    };
    let r = violet::sys(&cmd);
    if !r.starts_with("ok") {
        return json!({"status": "failed", "reason": r.trim_start_matches("error ").trim()});
    }
    std::thread::sleep(Duration::from_millis(wait));
    json!({"status": "gesture_dispatched"})
}

/// A resolved semantic UI element tap target in display pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResolvedTap {
    pub id: String,
    pub role: String,
    pub label: String,
    pub point: [i64; 2],
    pub active_app: String,
}

/// Parse a `violet.ui_tree.v1` payload from `/dev/violet/sys` (`ui-tree`) and resolve a tap target.
pub fn resolve_element_tap(ui_tree_json: &str, args: &Value) -> Result<ResolvedTap, Value> {
    let trimmed = ui_tree_json.trim();
    if !trimmed.starts_with('{') {
        let code = trimmed.strip_prefix("error ").unwrap_or(trimmed).trim();
        let code = if code.is_empty() { "no_ui_tree" } else { code };
        return Err(json!({
            "status": "unavailable",
            "errorCode": code,
            "reason": format!("UI tree unavailable: {code}"),
        }));
    }
    let root: Value = serde_json::from_str(trimmed).map_err(|_| {
        json!({
            "status": "unavailable",
            "errorCode": "invalid_ui_tree",
            "reason": "The UI tree response could not be parsed.",
        })
    })?;
    if root.get("ok").and_then(Value::as_bool) == Some(false) {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "ui_tree_unavailable",
            "reason": "The UI tree is unavailable.",
        }));
    }
    if root["locked"].as_bool() == Some(true) {
        return Err(json!({
            "status": "locked",
            "errorCode": "locked",
            "reason": "Unlock the phone before tapping elements.",
        }));
    }
    if root["covers"].as_bool() == Some(true) {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "overlay_active",
            "reason": "A system overlay is covering the display.",
        }));
    }
    if root["asleep"].as_bool() == Some(true) {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "display_asleep",
            "reason": "The display is asleep.",
        }));
    }
    if root["focused"].as_bool() != Some(true) {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "not_focused",
            "reason": "The foreground app is not focused.",
        }));
    }
    let active_app = root["active_app"]
        .as_str()
        .or_else(|| root.get("tree").and_then(|t| t["app"].as_str()))
        .unwrap_or("")
        .to_string();
    if let Some(expected_app) = args
        .get("expectedApp")
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
    {
        if active_app != expected_app {
            return Err(json!({
                "status": "stale_screen",
                "errorCode": "stale_ui_tree",
                "expectedApp": expected_app,
                "activeApp": active_app,
                "reason": format!("Active app changed from '{expected_app}' to '{active_app}'. Refresh the UI tree before tapping."),
            }));
        }
    }
    let Some(elements) = root
        .get("tree")
        .and_then(|t| t.get("elements"))
        .and_then(Value::as_array)
    else {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "no_ui_tree",
            "reason": "The active app did not publish a semantic UI tree.",
        }));
    };

    let parse_screen = |v: &Value| -> Option<(i64, i64)> {
        let arr = v.as_array()?;
        if arr.len() != 2 {
            return None;
        }
        let sw = arr[0].as_i64()?;
        let sh = arr[1].as_i64()?;
        (sw > 0 && sh > 0).then_some((sw, sh))
    };
    let Some((sw, sh)) = parse_screen(&root["screen"])
        .or_else(|| root.get("tree").and_then(|t| parse_screen(&t["screen"])))
    else {
        return Err(json!({
            "status": "unavailable",
            "errorCode": "invalid_ui_tree",
            "reason": "The UI tree is missing valid screen dimensions.",
        }));
    };

    let want_id = args["id"].as_str().map(str::trim).filter(|s| !s.is_empty());
    let want_label = args["label"].as_str().map(str::trim).filter(|s| !s.is_empty());

    let matched = if let Some(id) = want_id {
        match elements.iter().find(|el| el["id"].as_str() == Some(id)) {
            Some(el) => el,
            None => {
                return Err(json!({
                    "status": "not_found",
                    "errorCode": "element_not_found",
                    "reason": format!("No UI element with id '{id}' was found."),
                }));
            }
        }
    } else if let Some(label) = want_label {
        let needle = label.to_lowercase();
        let matches: Vec<&Value> = elements
            .iter()
            .filter(|el| {
                el["visible"].as_bool() == Some(true)
                    && el["label"]
                        .as_str()
                        .map(|s| s.trim().to_lowercase() == needle)
                        .unwrap_or(false)
            })
            .collect();
        match matches.as_slice() {
            [] => {
                return Err(json!({
                    "status": "not_found",
                    "errorCode": "element_not_found",
                    "reason": format!("No visible UI element with label '{label}' was found."),
                }));
            }
            [only] => *only,
            many => {
                let candidates: Vec<&str> = many
                    .iter()
                    .filter_map(|el| el["id"].as_str().filter(|s| !s.is_empty()))
                    .collect();
                return Err(json!({
                    "status": "ambiguous",
                    "errorCode": "ambiguous_element",
                    "candidates": candidates,
                    "reason": format!("Multiple visible UI elements match label '{label}'. Specify an exact id."),
                }));
            }
        }
    } else {
        return Err(json!({
            "status": "rejected",
            "reason": "tap_element requires a non-empty id or label",
        }));
    };

    let id = matched["id"].as_str().unwrap_or("").to_string();
    let role = matched["role"].as_str().unwrap_or("").to_string();
    let label = matched["label"].as_str().unwrap_or("").to_string();

    if let Some(expected_label) = args.get("expectedLabel").and_then(Value::as_str) {
        if label.trim() != expected_label.trim() {
            return Err(json!({
                "status": "stale_screen",
                "errorCode": "stale_ui_tree",
                "id": id,
                "expectedLabel": expected_label,
                "actualLabel": label,
                "reason": format!("Element '{id}' label changed from '{expected_label}' to '{label}'. Refresh the UI tree before tapping."),
            }));
        }
    }

    if matched["visible"].as_bool() != Some(true) {
        return Err(json!({
            "status": "not_visible",
            "errorCode": "element_not_visible",
            "id": id,
            "reason": "The matched UI element is not visible.",
        }));
    }

    let rect = matched["rect"].as_array().and_then(|a| {
        if a.len() != 4 {
            return None;
        }
        Some([a[0].as_i64()?, a[1].as_i64()?, a[2].as_i64()?, a[3].as_i64()?])
    });
    let Some([x, y, w, h]) = rect else {
        return Err(json!({
            "status": "not_visible",
            "errorCode": "invalid_bounds",
            "id": id,
            "reason": "The matched UI element has no valid rect.",
        }));
    };
    if w <= 0 || h <= 0 {
        return Err(json!({
            "status": "not_visible",
            "errorCode": "invalid_bounds",
            "id": id,
            "reason": "The matched UI element has empty bounds.",
        }));
    }

    let cx = x.saturating_add(w / 2).clamp(0, sw - 1);
    let cy = y.saturating_add(h / 2).clamp(0, sh - 1);

    Ok(ResolvedTap {
        id,
        role,
        label,
        point: [cx, cy],
        active_app,
    })
}

/// Resolve a semantic element from live `ui-tree` state and tap its center.
fn tap_element(args: &Value) -> Value {
    let raw = violet::sys("ui-tree");
    let resolved = match resolve_element_tap(&raw, args) {
        Ok(r) => r,
        Err(err) => return err,
    };
    let g = gesture(&json!({"points": [resolved.point[0], resolved.point[1]]}));
    if g["status"] != "gesture_dispatched" {
        return g;
    }
    json!({
        "status": "element_tapped",
        "id": resolved.id,
        "role": resolved.role,
        "label": resolved.label,
        "point": [resolved.point[0], resolved.point[1]],
        "activeApp": resolved.active_app,
    })
}

/// The apps on Home: the built-in titled apps and the installed ones ("name<TAB>title" in /apps/.home).
fn apps() -> Vec<Value> {
    let titles = std::fs::read_to_string("/apps/.home").unwrap_or_default();
    titles
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .filter(|(name, _)| *name != "agent")
        .map(|(name, title)| json!({"package": name, "label": title}))
        .collect()
}

/// An 8-bit RGB PNG: each row unfiltered, the whole zlib-compressed.
pub fn png(w: u32, h: u32, rgb: &[u8]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((w as usize * 3 + 1) * h as usize);
    for row in rgb.chunks_exact(w as usize * 3) {
        raw.push(0);
        raw.extend_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = Vec::new();
    ihdr.extend_from_slice(&w.to_be_bytes());
    ihdr.extend_from_slice(&h.to_be_bytes());
    ihdr.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut out, b"IHDR", &ihdr);
    chunk(&mut out, b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 4));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(kind);
    out.extend_from_slice(data);
    let crc = crc32(&out[start..]);
    out.extend_from_slice(&crc.to_be_bytes());
}

fn crc32(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &b in data {
        crc ^= u32::from(b);
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xedb8_8320 } else { crc >> 1 };
        }
    }
    !crc
}

/// Standard base64 with padding (what Rose's decoder validates).
pub fn base64(data: &[u8]) -> String {
    const A: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(data.len().div_ceil(3) * 4);
    for c in data.chunks(3) {
        let n = (u32::from(c[0]) << 16) | (u32::from(*c.get(1).unwrap_or(&0)) << 8) | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= c.len() { A[(n >> (18 - 6 * i)) as usize & 63] as char } else { '=' });
        }
    }
    s
}

#[cfg(test)]
mod tests {
    #[test]
    fn base64_matches_the_standard() {
        assert_eq!(super::base64(b"Rose"), "Um9zZQ==");
        assert_eq!(super::base64(b"Violet"), "VmlvbGV0");
    }
    #[test]
    fn png_has_its_chunks() {
        let p = super::png(2, 1, &[255, 0, 0, 0, 0, 255]);
        assert!(p.starts_with(b"\x89PNG\r\n\x1a\n"));
        assert_eq!(&p[12..16], b"IHDR");
        assert!(p.ends_with(&[0xae, 0x42, 0x60, 0x82])); // IEND's CRC
    }
    #[test]
    fn screenshot_error_maps_consent_and_isolation_codes() {
        assert_eq!(super::screenshot_error("error denied")["errorCode"], "consent_denied");
        assert_eq!(super::screenshot_error("error consent_required")["status"], "consent_required");
        assert_eq!(super::screenshot_error("error sensitive_ui")["errorCode"], "sensitive_ui");
        assert_eq!(super::screenshot_error("error wrong_app")["errorCode"], "wrong_app");
        assert_eq!(super::screenshot_error("error revoked")["errorCode"], "revoked");
        assert_eq!(super::screenshot_error("error locked")["status"], "locked");
        assert_eq!(super::screenshot_error("error busy")["status"], "unavailable");
        assert_eq!(super::screenshot_error("error busy")["errorCode"], "overlay_active");
        assert_eq!(super::screenshot_error("error the open apps are not on screen")["errorCode"], "app_not_visible");
    }
    #[test]
    fn downsample2_halves_dimensions() {
        let rgb = vec![10u8; 4 * 6 * 3];
        let (w, h, out) = super::downsample2(4, 6, &rgb);
        assert_eq!((w, h, out.len()), (2, 3, 2 * 3 * 3));
    }

    fn sample_ui_tree() -> String {
        serde_json::json!({
            "ok": true,
            "schema": "violet.ui_tree.v1",
            "active_app": "settings",
            "focused": true,
            "locked": false,
            "covers": false,
            "asleep": false,
            "frame_seq": 42,
            "screen": [720, 1600],
            "tree": {
                "schema": "violet.ui_tree.v1",
                "app": "settings",
                "screen": [720, 1600],
                "elements": [
                    {"id": "settings.wifi", "role": "row", "label": "Wi-Fi", "rect": [24, 200, 672, 96], "visible": true},
                    {"id": "settings.bt", "role": "row", "label": "Bluetooth", "rect": [24, 310, 672, 96], "visible": true},
                    {"id": "settings.hidden", "role": "button", "label": "Hidden", "rect": [24, 1700, 200, 80], "visible": false},
                    {"id": "settings.empty_rect", "role": "button", "label": "Zero", "rect": [10, 10, 0, 40], "visible": true},
                    {"id": "settings.dup_a", "role": "button", "label": "Toggle", "rect": [10, 500, 100, 60], "visible": true},
                    {"id": "settings.dup_b", "role": "button", "label": "toggle", "rect": [10, 600, 100, 60], "visible": true},
                    {"id": "settings.dup_hidden", "role": "button", "label": "Wi-Fi", "rect": [10, 1800, 100, 60], "visible": false},
                    {"id": "settings.edge_left", "role": "button", "label": "Edge Left", "rect": [-100, -50, 80, 40], "visible": true},
                    {"id": "settings.edge_right", "role": "button", "label": "Edge Right", "rect": [700, 1580, 100, 100], "visible": true}
                ]
            }
        })
        .to_string()
    }

    #[test]
    fn resolve_element_tap_by_exact_id_and_case_insensitive_label() {
        let tree = sample_ui_tree();
        let by_id = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.wifi"})).unwrap();
        assert_eq!(by_id, super::ResolvedTap {
            id: "settings.wifi".into(),
            role: "row".into(),
            label: "Wi-Fi".into(),
            point: [360, 248],
            active_app: "settings".into(),
        });

        // Case-insensitive unique visible label match ignores invisible duplicate ("settings.dup_hidden").
        let by_label = super::resolve_element_tap(&tree, &serde_json::json!({"label": "wi-fi"})).unwrap();
        assert_eq!(by_label.id, "settings.wifi");
        assert_eq!(by_label.point, [360, 248]);

        // Empty id falls through to label match.
        let empty_id = super::resolve_element_tap(&tree, &serde_json::json!({"id": "", "label": "BLUETOOTH"})).unwrap();
        assert_eq!(empty_id.id, "settings.bt");
        assert_eq!(empty_id.point, [360, 358]);
    }

    #[test]
    fn resolve_element_tap_clamps_center_to_screen_bounds() {
        let tree = sample_ui_tree();
        let left = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.edge_left"})).unwrap();
        assert_eq!(left.point, [0, 0]);

        let right = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.edge_right"})).unwrap();
        assert_eq!(right.point, [719, 1599]);
    }

    #[test]
    fn resolve_element_tap_rejects_locked_covered_asleep_unfocused_and_missing_tree() {
        let locked = serde_json::json!({"ok": true, "active_app": "home", "focused": true, "locked": true, "covers": false, "asleep": false, "screen": [720, 1600]}).to_string();
        assert_eq!(super::resolve_element_tap(&locked, &serde_json::json!({"id": "a"})).unwrap_err()["status"], "locked");

        let covered = serde_json::json!({"ok": true, "active_app": "home", "focused": true, "locked": false, "covers": true, "asleep": false, "screen": [720, 1600]}).to_string();
        assert_eq!(super::resolve_element_tap(&covered, &serde_json::json!({"id": "a"})).unwrap_err()["status"], "unavailable");

        let asleep = serde_json::json!({"ok": true, "active_app": "home", "focused": true, "locked": false, "covers": false, "asleep": true, "screen": [720, 1600]}).to_string();
        assert_eq!(super::resolve_element_tap(&asleep, &serde_json::json!({"id": "a"})).unwrap_err()["status"], "unavailable");

        let unfocused = serde_json::json!({"ok": true, "active_app": "home", "focused": false, "locked": false, "covers": false, "asleep": false, "screen": [720, 1600]}).to_string();
        assert_eq!(super::resolve_element_tap(&unfocused, &serde_json::json!({"id": "a"})).unwrap_err()["status"], "unavailable");

        let no_tree = serde_json::json!({"ok": true, "active_app": "game", "focused": true, "locked": false, "covers": false, "asleep": false, "screen": [720, 1600]}).to_string();
        let err = super::resolve_element_tap(&no_tree, &serde_json::json!({"id": "a"})).unwrap_err();
        assert_eq!(err["status"], "unavailable");
        assert_eq!(err["errorCode"], "no_ui_tree");

        let bad_json = "{not json";
        let err = super::resolve_element_tap(bad_json, &serde_json::json!({"id": "a"})).unwrap_err();
        assert_eq!(err["status"], "unavailable");
        assert_eq!(err["errorCode"], "invalid_ui_tree");

        let sys_err = "error only the agent may query ui-tree\n";
        let err = super::resolve_element_tap(sys_err, &serde_json::json!({"id": "a"})).unwrap_err();
        assert_eq!(err["status"], "unavailable");
    }

    #[test]
    fn resolve_element_tap_handles_ambiguous_not_found_not_visible_and_missing_args() {
        let tree = sample_ui_tree();

        let ambig = super::resolve_element_tap(&tree, &serde_json::json!({"label": "Toggle"})).unwrap_err();
        assert_eq!(ambig["status"], "ambiguous");
        assert_eq!(ambig["candidates"], serde_json::json!(["settings.dup_a", "settings.dup_b"]));

        let missing_id = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.nope", "label": "Wi-Fi"})).unwrap_err();
        assert_eq!(missing_id["status"], "not_found");

        let missing_label = super::resolve_element_tap(&tree, &serde_json::json!({"label": "Hidden"})).unwrap_err();
        assert_eq!(missing_label["status"], "not_found");

        let invisible_id = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.hidden"})).unwrap_err();
        assert_eq!(invisible_id["status"], "not_visible");

        let zero_rect = super::resolve_element_tap(&tree, &serde_json::json!({"id": "settings.empty_rect"})).unwrap_err();
        assert_eq!(zero_rect["status"], "not_visible");

        let empty_args = super::resolve_element_tap(&tree, &serde_json::json!({})).unwrap_err();
        assert_eq!(empty_args["status"], "rejected");
    }

    #[test]
    fn resolve_element_tap_rejects_stale_expected_app_or_label() {
        let tree = sample_ui_tree();

        // Matching expectedApp and expectedLabel succeeds.
        let ok = super::resolve_element_tap(
            &tree,
            &serde_json::json!({"id": "settings.wifi", "expectedApp": "settings", "expectedLabel": "Wi-Fi"}),
        )
        .unwrap();
        assert_eq!(ok.id, "settings.wifi");

        // App transition between get_ui_tree and tap_element fails closed with stale_screen.
        let wrong_app = super::resolve_element_tap(
            &tree,
            &serde_json::json!({"id": "settings.wifi", "expectedApp": "coin-flip", "expectedLabel": "Wi-Fi"}),
        )
        .unwrap_err();
        assert_eq!(wrong_app["status"], "stale_screen");
        assert_eq!(wrong_app["errorCode"], "stale_ui_tree");

        // Label swap on a reused element ID fails closed with stale_screen.
        let wrong_label = super::resolve_element_tap(
            &tree,
            &serde_json::json!({"id": "settings.wifi", "expectedApp": "settings", "expectedLabel": "Continue"}),
        )
        .unwrap_err();
        assert_eq!(wrong_label["status"], "stale_screen");
        assert_eq!(wrong_label["errorCode"], "stale_ui_tree");

        // Empty expectedLabel also rejects when live label became non-empty.
        let empty_to_nonempty = super::resolve_element_tap(
            &tree,
            &serde_json::json!({"id": "settings.wifi", "expectedApp": "settings", "expectedLabel": ""}),
        )
        .unwrap_err();
        assert_eq!(empty_to_nonempty["status"], "stale_screen");
        assert_eq!(empty_to_nonempty["errorCode"], "stale_ui_tree");
    }
}
