use super::*;
use crate::tests::{connected_agent, drain_json};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Disk {
    staged: Vec<u8>,
    installed: Vec<u8>,
    max_piece: usize,
    pushes: usize,
    aborts: usize,
    fail_write: bool,
    review: Option<&'static str>,
    finishes: usize,
}
fn bundle(size: usize) -> Vec<u8> {
    bundle_install::format::encode_with(
        "bin/game",
        "caps: audio-out\n",
        &[("bin/game", 0o755, &vec![0x5a; size])],
        true,
    )
    .unwrap()
}
fn begin(raw: &[u8], request: &str) -> Value {
    json!({"t":"install", "encoding":"vbdl1", "name":"game", "title":"Game", "request":request,
        "size":raw.len(), "bytes":raw.len(), "sha256":secure::hex(&secure::sha256(&[raw]))})
}
fn end(request: &str) -> Value {
    json!({"t":"install_end", "encoding":"vbdl1", "name":"game", "request":request})
}
fn wire(offset: usize, bytes: &[u8]) -> Vec<u8> {
    let mut frame = vec![0x30];
    frame.extend_from_slice(&(offset as u32).to_le_bytes());
    frame.extend_from_slice(bytes);
    frame
}
fn fake(a: &mut Agent, auto: bool) -> Arc<Mutex<Disk>> {
    let disk = Arc::new(Mutex::new(Disk {
        installed: b"prior-installed".to_vec(),
        ..Disk::default()
    }));
    a.bundle_stage_path = std::env::temp_dir()
        .join(format!(
            "agent-bundle-{}-{}.stage",
            std::process::id(),
            secure::hex(&secure::random::<8>())
        ))
        .display()
        .to_string();
    let stage = a.bundle_stage_path.clone();
    let shared = disk.clone();
    a.sys_hook = Box::new(move |cmd| {
        if cmd == "get fp.agentAutoApps" {
            return if auto { "on\n" } else { "off\n" }.into();
        }
        if cmd == "usb" {
            return "on=1 busy=0 here=1 wait=0\n".into();
        }
        let mut disk = shared.lock().unwrap();
        if cmd.starts_with("install-app .bundle-chunk ") {
            if disk.fail_write {
                return "error write failed\n".into();
            }
            let bytes = std::fs::read(&stage).unwrap();
            let words = cmd.split_whitespace().collect::<Vec<_>>();
            assert_eq!(words[3].parse::<usize>().unwrap(), disk.staged.len());
            disk.pushes += 1;
            disk.max_piece = disk.max_piece.max(bytes.len());
            disk.staged.extend_from_slice(&bytes);
            return "ok\n".into();
        }
        if cmd.starts_with("install-app .bundle-end ") {
            let words = cmd.split_whitespace().collect::<Vec<_>>();
            if disk.staged.len() != words[3].parse::<usize>().unwrap()
                || secure::hex(&secure::sha256(&[&disk.staged])) != words[4]
                || bundle_install::format::parse_metadata(&disk.staged).is_err()
            {
                return "error download changed\n".into();
            }
            disk.finishes += 1;
            if let Some(answer) = disk.review {
                return format!("error {answer}\n");
            }
            disk.installed = disk.staged.clone();
            return "ok\n".into();
        }
        if cmd.starts_with("install-app .bundle-abort ") {
            disk.staged.clear();
            disk.aborts += 1;
            return "ok\n".into();
        }
        "ok\n".into()
    });
    disk
}
#[test]
fn bundle_send_large_stop_and_wait_then_verified_success_only() {
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, true);
    let raw = bundle((8 << 20) + 8192);
    a.on_json(begin(&raw, "req-large"));
    assert!(a.install.is_none());
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "install_progress" && m["offset"] == 0 && m["stream"] == true));
    for (i, part) in raw.chunks(14336).enumerate() {
        a.on_record(&wire(i * 14336, part));
        let msgs = drain_json(&rx, &mut mac);
        assert!(msgs.iter().any(|m| m["t"] == "install_progress"
            && m["request"] == "req-large"
            && m["offset"] == ((i * 14336 + part.len()) as u64)));
        assert!(!msgs
            .iter()
            .any(|m| m["t"] == "installed" && m["ok"] == true));
    }
    assert_eq!(disk.lock().unwrap().installed, b"prior-installed");
    a.on_json(end("stale-request"));
    assert!(a.bundle_install.is_some());
    assert!(std::mem::size_of_val(a.bundle_install.as_ref().unwrap()) < 1024);
    a.on_json(end("req-large"));
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "installed" && m["request"] == "req-large" && m["ok"] == true));
    assert!(msgs.iter().any(|m| m["t"] == "installed"
        && m["ok"] == true
        && m["sha256"] == secure::hex(&secure::sha256(&[&raw]))
        && m["bytes"] == raw.len() as u64));
    let disk = disk.lock().unwrap();
    assert_eq!(disk.installed, raw);
    assert_eq!(disk.max_piece, 14336);
    assert!(!std::path::Path::new(&a.bundle_stage_path).exists());
}
#[test]
fn bundle_send_preserves_auto_apps_and_explicit_offer_approval() {
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, false);
    let raw = bundle(4096);
    a.on_json(begin(&raw, "req-off"));
    assert!(a.bundle_install.is_none());
    assert_eq!(disk.lock().unwrap().pushes, 0);
    assert!(drain_json(&rx, &mut mac)
        .iter()
        .any(|m| m["t"] == "installed" && m["ok"] == false));
    a.on_json(json!({"t":"staged_offer","offer_id":"req-off","kind":"app","target_name":"game","title":"Game"}));
    a.on_json(begin(&raw, "req-off"));
    assert!(a.bundle_install.is_none());
    a.handle_agent_cmd("offer_accept");
    assert!(a.staged_offer.as_ref().unwrap().accepted);
    a.on_json(begin(&raw, "req-off"));
    assert!(a.bundle_install.is_some());
    a.on_json(json!({"t":"clear_offer"}));
    assert!(a.bundle_install.is_none());
    assert_eq!(disk.lock().unwrap().aborts, 1);
}
#[test]
fn bundle_send_corruption_failure_cancel_disconnect_and_timeout_keep_prior() {
    for mode in 0..8 {
        let (mut a, rx, mut mac, _, _, _) = connected_agent();
        let disk = fake(&mut a, true);
        let mut raw = bundle(4096);
        a.on_json(begin(&raw, "req-fail"));
        let _ = drain_json(&rx, &mut mac);
        match mode {
            0 => {
                a.on_record(&wire(512, &raw[..512]));
            }
            1 => {
                disk.lock().unwrap().fail_write = true;
                a.on_record(&wire(0, &raw[..512]));
            }
            2 => {
                a.on_record(&wire(0, &raw[..512]));
                a.on_json(end("req-fail"));
            }
            3 => {
                *raw.last_mut().unwrap() ^= 1;
                for (i, p) in raw.chunks(14336).enumerate() {
                    a.on_record(&wire(i * 14336, p));
                }
                a.on_json(end("req-fail"));
            }
            4 => {
                a.on_record(&wire(0, &raw[..512]));
                a.on_json(json!({"t":"install_cancel","encoding":"vbdl1","name":"game","request":"wrong"}));
                assert!(a.bundle_install.is_some());
                a.on_json(json!({"t":"install_cancel","encoding":"vbdl1","name":"game","request":"req-fail"}));
            }
            5 => {
                a.on_record(&wire(0, &raw[..512]));
                a.on_net(link::Net::PeerDown);
            }
            6 => {
                a.on_record(&wire(0, &raw[..512]));
                a.poll_bundle_install(Instant::now() + bundle_install::IDLE_TIMEOUT);
            }
            _ => {
                a.on_record(&wire(0, &raw[..512]));
                a.on_net(link::Net::Lost("test disconnect".into()));
            }
        }
        assert!(a.bundle_install.is_none(), "mode {mode}");
        let disk = disk.lock().unwrap();
        assert_eq!(disk.installed, b"prior-installed");
        assert!(disk.staged.is_empty());
        assert!(!drain_json(&rx, &mut mac)
            .iter()
            .any(|m| m["t"] == "installed" && m["ok"] == true));
        assert!(!std::path::Path::new(&a.bundle_stage_path).exists());
    }
}
#[test]
fn bundle_send_legacy_and_overlay_switch_cannot_finish_a_stale_stream() {
    let (mut a, _, _, _, _, _) = connected_agent();
    let disk = fake(&mut a, true);
    let raw = bundle(4096);
    a.on_json(begin(&raw, "req-old"));
    a.on_record(&wire(0, &raw[..512]));
    a.on_json(json!({"t":"install","name":"python","title":"Python","size":4,"bytes":4,"request":"legacy","sha256":"none"}));
    assert!(a.bundle_install.is_none());
    assert!(a.install.is_some());
    a.on_json(end("req-old"));
    assert!(a.install.is_some());
    assert_eq!(disk.lock().unwrap().installed, b"prior-installed");
}
#[test]
fn bundle_send_advertises_capability_and_rejects_invalid_header_without_writing() {
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, true);
    a.say_hello();
    assert!(drain_json(&rx, &mut mac)
        .iter()
        .any(|m| m["t"] == "hello" && m["app_bundle_stream"] == 1));
    let mut raw = bundle(4096);
    a.on_json(begin(&raw, "req-header"));
    raw[0] = 0;
    a.on_record(&wire(0, &raw[..512]));
    assert!(a.bundle_install.is_none());
    assert_eq!(disk.lock().unwrap().pushes, 0);
}

#[test]
fn pending_review_keeps_the_exact_upload_until_a_terminal_answer() {
    for outcome in ["allow", "deny", "expire", "cancel"] {
        let (mut a, rx, mut mac, ..) = connected_agent();
        let disk = fake(&mut a, true);
        let raw = bundle(4096);
        disk.lock().unwrap().review = Some("install approval pending");
        a.on_json(begin(&raw, "review"));
        for (i, part) in raw.chunks(14336).enumerate() {
            a.on_record(&wire(i * 14336, part));
        }
        a.on_json(end("review"));
        let now = Instant::now();
        for m in drain_json(&rx, &mut mac) {
            assert_ne!(m["t"], "installed", "{m}");
        }
        let pushes = raw.chunks(14336).count();
        a.on_json(end("review"));
        a.on_json(end("stale"));
        assert_eq!(disk.lock().unwrap().finishes, 1);
        a.poll_bundle_install(now + Duration::from_secs(61));
        assert!(drain_json(&rx, &mut mac).is_empty());
        {
            let mut d = disk.lock().unwrap();
            assert_eq!((d.finishes, d.pushes, d.aborts), (2, pushes, 0));
            assert_eq!(d.staged, raw);
            assert_eq!(d.installed, b"prior-installed");
            match outcome {
                "allow" => d.review = None,
                "deny" => d.review = Some("install approval denied"),
                _ => {}
            }
        }
        if outcome == "cancel" {
            a.on_json(json!({"t":"install_cancel","encoding":"vbdl1","name":"game","request":"review"}));
        }
        let seconds = if outcome == "expire" { 121 } else { 63 };
        a.poll_bundle_install(now + Duration::from_secs(seconds));
        a.poll_bundle_install(now + Duration::from_secs(130));
        assert!(a.bundle_install.is_none());
        let replies = drain_json(&rx, &mut mac);
        let installed: Vec<_> = replies.iter().filter(|m| m["t"] == "installed").collect();
        assert_eq!(installed.len(), 1);
        assert_eq!(installed[0]["request"], "review");
        assert_eq!(installed[0]["ok"], outcome == "allow");
        let d = disk.lock().unwrap();
        assert_eq!(d.pushes, pushes);
        if outcome == "allow" {
            assert_eq!(d.installed, raw);
            assert_eq!(d.aborts, 0);
        } else {
            assert_eq!(d.installed, b"prior-installed");
            assert_eq!(d.aborts, 1);
            assert!(d.staged.is_empty());
        }
    }
}

fn begin_for_offer(raw: &[u8], request: &str, offer_id: &str) -> Value {
    let mut msg = begin(raw, request);
    msg["offer_id"] = json!(offer_id);
    msg
}
fn send_rest(a: &mut Agent, raw: &[u8], start: usize) {
    for (i, part) in raw[start..].chunks(4096).enumerate() {
        a.on_record(&wire(start + i * 4096, part));
    }
}

#[test]
fn dismiss_staged_offer_aborts_matching_bundle_install() {
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, false);
    let raw = bundle(4096);
    a.on_json(json!({
        "t": "staged_offer",
        "offer_id": "offer-1",
        "kind": "app",
        "target_name": "game",
        "title": "Game"
    }));
    a.handle_agent_cmd("offer_accept");
    a.on_json(begin_for_offer(&raw, "req-delivery-1", "offer-1"));
    a.on_record(&wire(0, &raw[..512]));
    assert!(a.bundle_install.is_some());

    a.dismiss_staged_offer();
    assert!(a.bundle_install.is_none());
    assert!(a.staged_offer.is_none());
    {
        let disk = disk.lock().unwrap();
        assert_eq!(disk.aborts, 1);
        assert!(disk.staged.is_empty());
        assert_eq!(disk.installed, b"prior-installed");
    }

    a.on_json(end("req-delivery-1"));
    assert_eq!(disk.lock().unwrap().installed, b"prior-installed");
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "dismiss_offer" && m["offer_id"] == "offer-1"));
    assert!(!msgs
        .iter()
        .any(|m| m["t"] == "installed" && m["ok"] == true));
}

#[test]
fn explicit_offer_id_completes_clears_card_and_preserves_unrelated_installs() {
    let raw = bundle(4096);

    // 1. Successful delivery with distinct offer_id and request clears the staged offer card.
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, false);
    a.on_json(json!({
        "t": "staged_offer",
        "offer_id": "offer-ok",
        "kind": "app",
        "target_name": "game",
        "title": "Game"
    }));
    a.handle_agent_cmd("offer_accept");
    a.on_json(begin_for_offer(&raw, "req-delivery-ok", "offer-ok"));
    a.on_record(&wire(0, &raw[..512]));
    send_rest(&mut a, &raw, 512);
    a.on_json(end("req-delivery-ok"));
    assert!(a.staged_offer.is_none());
    assert_eq!(disk.lock().unwrap().installed, raw);
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "offer_status" && m["offer_id"] == "offer-ok" && m["state"] == "installed"));

    // 2. A different offer for the same app does not abort an earlier offer's active transfer.
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, false);
    a.on_json(json!({
        "t": "staged_offer",
        "offer_id": "offer-1",
        "kind": "app",
        "target_name": "game",
        "title": "Game"
    }));
    a.handle_agent_cmd("offer_accept");
    a.on_json(begin_for_offer(&raw, "req-delivery-1", "offer-1"));
    a.on_record(&wire(0, &raw[..512]));
    a.on_json(json!({
        "t": "staged_offer",
        "offer_id": "offer-2",
        "kind": "app",
        "target_name": "game",
        "title": "Game"
    }));
    a.dismiss_staged_offer();
    assert!(a.bundle_install.is_some());
    assert_eq!(disk.lock().unwrap().aborts, 0);
    send_rest(&mut a, &raw, 512);
    a.on_json(end("req-delivery-1"));
    assert_eq!(disk.lock().unwrap().installed, raw);
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "installed" && m["request"] == "req-delivery-1" && m["ok"] == true));

    // 3. Dismissing an accepted building offer does not abort an independent manual install of the same app.
    let (mut a, rx, mut mac, _, _, _) = connected_agent();
    let disk = fake(&mut a, true);
    a.on_json(json!({
        "t": "staged_offer",
        "offer_id": "offer-3",
        "kind": "app",
        "state": "building",
        "target_name": "game",
        "title": "Game"
    }));
    a.handle_agent_cmd("offer_accept");
    a.on_json(begin(&raw, "req-manual"));
    a.on_record(&wire(0, &raw[..512]));
    a.dismiss_staged_offer();
    assert!(a.bundle_install.is_some());
    assert_eq!(disk.lock().unwrap().aborts, 0);
    send_rest(&mut a, &raw, 512);
    a.on_json(end("req-manual"));
    assert_eq!(disk.lock().unwrap().installed, raw);
    let msgs = drain_json(&rx, &mut mac);
    assert!(msgs
        .iter()
        .any(|m| m["t"] == "installed" && m["request"] == "req-manual" && m["ok"] == true));
}
