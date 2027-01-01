//! Whole-display screen access for the paired Violet Agent,
//! governed solely by Settings > Agent > Allow screen access: off until the
//! person says yes on Display's own sheet, for the Mac that is paired then,
//! kept across restarts and reboots by Display and not by the Open Runtime,
//! and immediate denial without any per-app or per-shot prompts when off.
use crate::open::sysui::Mode;
use crate::world::*;

const BLUE: u32 = 0xff22_44ee;
const GREEN: u32 = 0xff11_cc55;
const RED: u32 = 0xffee_2211;
const DISPLAY_FILE: &str = crate::open::snapshot::PATH;

fn phone() -> (World, usize) {
    let mut w = World::boot(
        Image::new()
            .app("fingerid", "caps: biometrics\n")
            .app("bitchat", "caps: hci\n")
            .app("calc", ""),
    );
    let agent = w.start("/apps/agent", None).expect("agent starts");
    (w, agent)
}

fn answer_display(w: &mut World, allow: bool) {
    use crate::display::trusted;
    let [x, y, width, height] = trusted::snapshot_rect(if allow { trusted::ALLOW } else { trusted::DENY });
    w.advance_ms(800);
    assert_eq!(w.tap((x + width / 2) as i32, (y + height / 2) as i32), None);
}

fn composed(w: &World) -> Vec<u8> {
    use crate::protocol::{SNAPSHOT_H, SNAPSHOT_W};
    (0..SNAPSHOT_H).flat_map(|y| {
        (0..SNAPSHOT_W).flat_map(move |x| {
            let p = w.screen.pixel(x * 2, y * 2);
            [(p >> 16) as u8, (p >> 8) as u8, p as u8]
        })
    }).collect()
}

fn assert_display_frame(w: &mut World, agent: usize, expected: &[u8]) {
    let mut app = w.app(agent);
    let fd = app.open(DISPLAY_FILE, O_RDONLY).unwrap();
    for (i, row) in expected.chunks(4096).enumerate() {
        let actual = app.read(fd, 4096).unwrap();
        assert!(actual == row, "composed frame differs in page {i}");
    }
    assert!(app.read(fd, 4096).unwrap().is_empty());
    app.close(fd).unwrap();
}

fn write_pairing(w: &mut World, agent: usize, peer: char, generation: char) -> String {
    let peer = peer.to_string().repeat(64);
    let generation = generation.to_string().repeat(32);
    w.app(agent).write_file("/data/agent", format!("peer {peer}\npairing {generation}\n").as_bytes()).unwrap();
    format!("{peer}{generation}")
}

fn paired_capture(w: &mut World, agent: usize, pairing: &str) -> String {
    let reply = w.app(agent).sys(&format!("screenshot display paired {pairing}"));
    reply.strip_prefix("pending ").expect("trusted Display accepted the request").to_string()
}

fn enable_screen_access(w: &mut World, settings: usize) {
    assert_eq!(w.app(settings).sys("screen-access on"), "pending");
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    w.answer_prompt(true);
    assert_eq!(w.mode(), Mode::Prompt, "ordinary app approval coordinates cannot enable the grant");
    answer_display(w, true);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=1 save_failed=0");
    w.present(settings, GREEN);
}

/// A paired Mac which the person has let see the screen, in Settings.
fn allowed_pairing(w: &mut World, agent: usize) -> (String, usize) {
    let pairing = write_pairing(w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    enable_screen_access(w, settings);
    (pairing, settings)
}

fn assert_standing_capture(w: &mut World, agent: usize, pairing: &str, expected_mode: Mode) {
    let expected = composed(w);
    let id = paired_capture(w, agent, pairing);
    assert_eq!(w.mode(), expected_mode, "standing capture must never raise a prompt");
    assert_eq!(w.app(agent).sys(&format!("screenshot display {id}")), "ok 360 800 720 1600 display");
    assert_display_frame(w, agent, &expected);
    assert_eq!(w.app(agent).sys(&format!("screen-access release {id}")), "ok");
    assert_eq!(w.app(agent).sys(&format!("screen-access release {id}")), "error revoked");
}

#[test]
fn an_allowed_pairing_captures_whole_display_across_surfaces() {
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet off"), "ok");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");
    assert_eq!(w.app(settings).sys("screen-access on"), "pending");
    answer_display(&mut w, false);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys("screenshot display"), "error denied");
    assert_eq!(w.mode(), Mode::App, "unpaired display capture denies without prompting");

    // Pairing a Mac is not letting it see the screen: that is asked, once.
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    w.settle();
    assert_eq!(w.mode(), Mode::App);
    enable_screen_access(&mut w, settings);
    assert_eq!(w.app(agent).sys("screen-access on"), "error not allowed");

    // Captures Settings, Home (with system band), installed apps, and app switches without prompts.
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);

    let home = w.open_app("home");
    w.present(home, BLUE);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
    assert_eq!(w.app(home).read_file(DISPLAY_FILE), Err(ENOENT));

    w.install("myapp", "caps: net\n");
    w.install("other", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
    let other = w.open_app("other");
    w.present(other, RED);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);

    // Captures a settled permission prompt without answering it.
    w.front(Some(app));
    w.present(app, BLUE);
    assert!(w.app(app).sys("consent net").starts_with("pending"));
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    assert_standing_capture(&mut w, agent, &pairing, Mode::Prompt);
    w.answer_prompt(false);
    assert_eq!(w.mode(), Mode::App);

    // Survives Agent restart and full phone reboot.
    w.rt.end(agent, 0);
    let agent = w.start("/apps/agent", None).expect("Agent reconnects with its saved pairing");
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
    let mut w = w.reboot();
    let agent = w.start("/apps/agent", None).expect("paired Agent starts");
    let home = w.open_app("home");
    w.present(home, BLUE);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
}

#[test]
fn full_display_uses_the_committed_hardware_layer() {
    let (mut w, agent) = phone();
    let (pairing, _) = allowed_pairing(&mut w, agent);
    let home = w.open_app("home");
    crate::display::with(|_, b| b.layer_capable = true);
    w.present(home, GREEN);
    assert!(crate::display::with(|_, b| b.layer.is_some()));
    let expected = composed(&w);
    assert_eq!(&expected[expected.len() - 3..], &[0x11, 0xcc, 0x55]);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
}

#[test]
fn explicit_off_denies_without_prompts_and_persists_across_restart_and_reboot() {
    let (mut w, agent) = phone();
    let (pairing, settings) = allowed_pairing(&mut w, agent);

    // Revoking cancels pending and staged captures immediately.
    let pending = paired_capture(&mut w, agent, &pairing);
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screenshot display {pending}")), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");

    // When OFF, every capture command denies immediately with zero prompts.
    for cmd in [
        format!("screenshot display paired {pairing}"),
        String::from("screenshot display"),
        String::from("screenshot"),
        String::from("screenshot app"),
        String::from("screenshot once"),
    ] {
        assert_eq!(w.app(agent).sys(&cmd), "error denied", "cmd={cmd}");
        w.settle();
        assert_eq!(w.mode(), Mode::App, "no prompt allowed when Off for cmd={cmd}");
        assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
        assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
    }

    // Explicit Off survives Agent restart and full phone reboot (never silently re-enabled).
    w.rt.end(agent, 0);
    let agent = w.start("/apps/agent", None).expect("Agent restarts");
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    assert_eq!(w.mode(), Mode::App);

    let mut w = w.reboot();
    let agent = w.start("/apps/agent", None).expect("Agent starts after reboot");
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    assert_eq!(w.mode(), Mode::App);

    // Re-enabling in Settings requires Display confirmation and restores whole-display access.
    enable_screen_access(&mut w, settings);
    let staged = paired_capture(&mut w, agent, &pairing);
    assert!(w.app(agent).sys(&format!("screenshot display {staged}")).starts_with("ok "));
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screen-access release {staged}")), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
}

#[test]
fn legacy_global_off_file_is_preserved_until_explicit_reenable_or_new_pairing() {
    let (mut w, agent) = phone();
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    // Simulate a phone upgraded from an older OS build where /data/.screen-share held b"off".
    *w.rt.fs.writable("/data/.screen-share", true, true, 0).unwrap() = b"off".to_vec();
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    assert_eq!(w.mode(), Mode::App);

    // Unpairing (`forget`) clears the record, and a brand-new Mac is asked for anew.
    w.app(agent).write_file("/data/agent", b"").unwrap();
    assert_eq!(w.app(agent).sys("screen-access forget"), "error pairing unavailable");
    assert_eq!(w.rt.fs.contents("/data/.screen-share"), Some(b"off".as_slice()));
    let cleared = format!("seed {}\nname Violet\n", "a".repeat(64));
    w.app(agent).write_file("/data/agent", cleared.as_bytes()).unwrap();
    assert_eq!(w.app(agent).sys("screen-access forget"), "ok");
    assert!(w.rt.fs.stat("/data/.screen-share").is_none());
    let fresh = write_pairing(&mut w, agent, 'b', '2');
    enable_screen_access(&mut w, settings);
    assert_standing_capture(&mut w, agent, &fresh, Mode::App);
}

#[test]
fn pair_replacement_revokes_old_pairing_and_the_new_one_is_asked_for() {
    let (mut w, agent) = phone();
    let (pairing, settings) = allowed_pairing(&mut w, agent);

    // A staged frame from the old pairing is revoked immediately when replaced.
    let staged = paired_capture(&mut w, agent, &pairing);
    assert!(w.app(agent).sys(&format!("screenshot display {staged}")).starts_with("ok "));
    let replacement = write_pairing(&mut w, agent, 'a', '2');
    assert_eq!(w.app(agent).sys(&format!("screen-access release {staged}")), "error revoked");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error revoked");
    // The yes was for the old one.
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {replacement}")), "error denied");
    let third = write_pairing(&mut w, agent, 'a', '3');
    enable_screen_access(&mut w, settings);
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {replacement}")), "error revoked");
    assert_standing_capture(&mut w, agent, &third, Mode::App);
}

#[test]
fn legacy_per_app_screenshot_never_prompts_and_non_agent_apps_are_blocked() {
    let (mut w, agent) = phone();
    let _pairing = write_pairing(&mut w, agent, 'a', '1');
    w.install("myapp", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    // Direct legacy screenshot commands never raise a per-app prompt.
    assert_eq!(w.app(agent).sys("screenshot"), "error denied");
    assert_eq!(w.app(agent).sys("screenshot once"), "error denied");
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));

    // Non-agent apps cannot call screenshot or screenshot display.
    let home = w.rt.home.unwrap();
    let settings = w.open_app("settings");
    assert!(w.app(app).sys("screenshot").starts_with("error"));
    assert!(w.app(home).sys("screenshot display").starts_with("error only the agent"));
    assert!(w.app(settings).sys("screenshot display").starts_with("error only the agent"));
}

#[test]
fn standing_display_shows_pristine_lock_and_blocks_active_passcode_entry() {
    let (mut w, agent) = phone();
    let (pairing, settings) = allowed_pairing(&mut w, agent);
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Entry);

    // Empty passcode pad can be captured; active digit entry is blocked as credential_active.
    assert_standing_capture(&mut w, agent, &pairing, Mode::Entry);
    w.key(0);
    assert_eq!(
        w.app(agent).sys(&format!("screenshot display paired {pairing}")),
        "error credential_active"
    );
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));

    // Finish setting passcode and lock: pristine lock screen can be captured.
    for digit in [1, 2, 3, 11] {
        w.key(digit);
    }
    w.enter("1234");
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(settings).sys("lock"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Lock);
    assert_standing_capture(&mut w, agent, &pairing, Mode::Lock);
}

#[test]
fn screen_access_status_reuses_cached_pairing_during_storage_commit() {
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");

    // While a Storage commit is in flight, `screen-access status` must not read `/data/agent`
    // (which would stall the Open Runtime serve loop on `data::settle()`).
    crate::open::data::set_commit_in_flight(true);
    let _ = write_pairing(&mut w, agent, 'a', '1');
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");

    // Once the commit finishes, the next status poll reads `/data/agent` fresh.
    crate::open::data::set_commit_in_flight(false);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
}

#[test]
fn only_status_reports_reuse_the_pairing_and_only_one_that_was_read() {
    // Never read before: a report reads it although a commit is in flight.
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    write_pairing(&mut w, agent, 'a', '1');
    crate::open::data::set_commit_in_flight(true);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");

    // Unpaired during the commit: the report is behind, a decision is not.
    w.app(agent).write_file("/data/agent", b"").unwrap();
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(settings).sys("screen-access on"), "pending");
    answer_display(&mut w, false);
    crate::open::data::set_commit_in_flight(false);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");

    // Paired anew, turned off, then paired anew while the re-enable question is open:
    // the old pairing's confirm is cancelled.
    write_pairing(&mut w, agent, 'a', '1');
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(settings).sys("screen-access on"), "pending");
    crate::open::data::set_commit_in_flight(true);
    write_pairing(&mut w, agent, 'b', '2');
    answer_display(&mut w, true);
    // The old confirm was cancelled rather than turning anything on.
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    crate::open::data::set_commit_in_flight(false);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
}

#[test]
fn malformed_screen_preference_denies_at_every_capture_boundary() {
    let (mut w, agent) = phone();
    let (pairing, settings) = allowed_pairing(&mut w, agent);
    let path = "/data/.screen-share";
    let request = format!("screenshot display paired {pairing}");
    let pending = paired_capture(&mut w, agent, &pairing);
    for bad in [b"".as_slice(), b"of", b"off ", b"on", &[b'f'; 95], &[b'!'; 96],
                &[b'A'; 96], &[b'a'; 101], format!("off {}", "z".repeat(96)).as_bytes()] {
        *w.rt.fs.writable(path, true, true, 0).unwrap() = bad.to_vec();
        assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
        assert_eq!(w.app(agent).sys(&request), "error denied");
        assert_eq!(w.mode(), Mode::App);
    }
    assert_eq!(w.app(agent).sys(&format!("screenshot display {pending}")), "error revoked");
    // Back as it was, it is on: Display never took it back. A bad read must not release an already staged frame.
    *w.rt.fs.writable(path, true, true, 0).unwrap() = pairing.as_bytes().to_vec();
    let staged = paired_capture(&mut w, agent, &pairing);
    assert!(w.app(agent).sys(&format!("screenshot display {staged}")).starts_with("ok "));
    *w.rt.fs.writable(path, true, true, 0).unwrap() = b"off broken".to_vec();
    assert_eq!(w.app(agent).sys(&format!("screen-access release {staged}")), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
    enable_screen_access(&mut w, settings);
    assert_standing_capture(&mut w, agent, &pairing, Mode::App);
}

#[test]
fn screen_preference_bridge_faults_are_not_absence() {
    use crate::filebridge::{self as fb, bridge::proto};
    let (mut rt, b) = fb::phone(vec![]);
    let path = "/data/.screen-share";
    let read = || fb::data::read_record(path, 100);
    assert_eq!(read(), Ok(None));
    b.borrow_mut().fault_next = true;
    assert_eq!(read(), Err(()));
    assert_eq!(read(), Ok(None));

    let off = format!("off {}", "a".repeat(96)).into_bytes();
    assert!(rt.fs.replace(path, &off, 0));
    assert!(fb::data::sync(&mut rt.fs));
    fb::power_cut(&b, &mut rt);
    assert_eq!(read(), Ok(Some(off.clone())));
    for op in [proto::STAT, proto::READ] {
        b.borrow_mut().fault_op = Some(op);
        assert_eq!(read(), Err(()));
        assert_eq!(read(), Ok(Some(off.clone())));
    }
    assert!(rt.fs.replace(path, &[b'f'; 101], 0));
    assert_eq!(read(), Err(()));
}

/// My Violet says how it stands, and can change nothing of it; no other application hears it.
#[test]
fn who_may_know_whether_the_agent_sees_the_screen() {
    let mut w = World::boot(Image::new().app("calc", "").app("myviolet", "caps: phone-data install-apps\n"));
    let agent = w.start("/apps/agent", None).expect("agent starts");
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    write_pairing(&mut w, agent, 'a', '1');
    enable_screen_access(&mut w, settings);
    let mine = w.open_app("myviolet");
    assert_eq!(w.app(mine).sys("screen-access status"), "paired=1 on=1 save_failed=0");
    for word in ["on", "off", "forget", "release 1"] {
        assert_eq!(w.app(mine).sys(&format!("screen-access {word}")), "error not allowed", "{word}");
    }
    let calc = w.open_app("calc");
    assert_eq!(w.app(calc).sys("screen-access status"), "error not allowed");
    w.rt.set_foreground(Some(settings));
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=1 save_failed=0");
}

/// The record in /data is the Open Runtime's to write, so it turns nothing on: not one that an
/// earlier build kept, and not one that says yes where Display never heard it.
#[test]
fn a_record_without_displays_approval_is_not_one() {
    let (mut w, agent) = phone();
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    *w.rt.fs.writable("/data/.screen-share", true, true, 0).unwrap() = pairing.as_bytes().to_vec();
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    // Asked of Display itself, past the Open Runtime's own check.
    let mut m = crate::protocol::Message::new(crate::protocol::EXECUTE, crate::protocol::SCREEN_SNAPSHOT, crate::protocol::SNAPSHOT_BEGIN_GRANTED);
    m.data[..4].copy_from_slice(&77u32.to_le_bytes());
    assert_eq!(crate::open::trusted_ui::call(m).op, crate::protocol::DENIED);
    assert_eq!(w.mode(), Mode::App);
}

#[test]
fn phone_agent_uses_the_same_grant_and_release_with_or_without_mac() {
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(agent).sys("screenshot display phone"), "error denied");
    assert_eq!(w.app(settings).sys("screen-access on"), "pending");
    answer_display(&mut w, true);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=1 save_failed=0");
    w.present(settings, GREEN);
    let r = w.app(agent).sys("screenshot display phone");
    let id = r.strip_prefix("pending ").unwrap();
    assert!(w.app(agent).sys(&format!("screenshot display {id}")).starts_with("ok "));
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screen-access release {id}")), "error revoked");
    assert_eq!(w.app(agent).sys("screenshot display phone"), "error denied");
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    enable_screen_access(&mut w, settings);
    assert!(w.app(agent).sys("screenshot display phone").starts_with("pending "));
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error denied");
    assert_eq!(w.app(agent).sys("screenshot display phone"), "error denied");
}

#[test]
fn agent_waits_for_home_to_present_before_warming_voice() {
    let (mut w, agent) = phone();
    let home = w.open_app("home");
    assert_eq!(w.app(agent).sys("front home-ready"), "pending");
    w.present(home, BLUE);
    assert_eq!(w.app(home).write_file("/tmp/.home-tiles", b"ground 0xff000000\n"), Ok(()));
    assert_eq!(w.app(agent).sys("front home-ready"), "ok ready");
    assert_eq!(w.app(agent).sys("front"), "ok home");
    w.open_app("calc");
    assert_eq!(w.app(agent).sys("front home-ready"), "pending");
}

#[cfg(fogona_vulkan)]
#[test]
fn developer_games_require_the_confirmed_mac_key_and_pairing() {
    let (mut w, agent) = phone();
    let id = write_pairing(&mut w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    let first = format!("game-trust offer {id} 04{}", "ac".repeat(64));
    let second = format!("game-trust offer {id} 04{}", "bd".repeat(64));
    assert_eq!(w.app(settings).sys(&first), "error not allowed");
    assert_eq!(w.app(agent).sys(&first), "ok");
    let status = w.app(settings).sys("game-trust status");
    assert!(status.starts_with("offer "), "{status}");
    let allow = format!("game-trust allow {}", &status[6..]);
    assert_eq!(w.app(agent).sys(&allow), "error not allowed");
    assert_eq!(w.app(agent).sys(&second), "ok");
    assert_eq!(w.app(settings).sys(&allow), "error changed");
    assert_eq!(w.app(agent).sys(&first), "ok");
    assert_eq!(w.app(settings).sys(&allow), "ok");
    assert_eq!(w.app(settings).sys("game-trust status"), "on");
    assert_eq!(w.app(agent).read_file("/data/.game-key"), Err(ENOENT));
    let mut w = w.reboot();
    let agent = w.start("/apps/agent", None).unwrap();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("game-trust status"), "on");
    assert_eq!(w.app(agent).sys(&first), "ok");
    assert_eq!(w.app(settings).sys("game-trust off"), "ok");
    assert_eq!(w.app(settings).sys("game-trust status"), status);
    assert_eq!(w.app(settings).sys(&allow), "ok");
    assert_eq!(w.app(agent).sys("game-trust forget"), "ok");
    assert_eq!(w.app(settings).sys("game-trust status"), "unavailable");
    assert_eq!(w.app(agent).sys(&first), "ok");
    assert_eq!(w.app(settings).sys(&allow), "ok");
    assert_eq!(w.app(agent).sys(&second), "ok");
    assert_ne!(w.app(settings).sys("game-trust status"), "on");
    assert_eq!(w.app(agent).sys(&first), "ok");
    assert_eq!(w.app(settings).sys(&allow), "ok");
    write_pairing(&mut w, agent, 'a', '2');
    assert_eq!(w.app(settings).sys("game-trust status"), "unavailable");
    assert_eq!(w.app(agent).sys(&first), "error key");
    assert_eq!(w.app(settings).sys(&allow), "error changed");
}
