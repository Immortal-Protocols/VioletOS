//! Explicitly user-authorized, app-scoped screen sharing for Violet Agent,
//! tested end-to-end against the shipped Display compositor/trusted UI,
//! shipped Sentinel policy, shipped Agent manifest, and shipped sysui rules.
use crate::open::sysui::{Mode, BAND_H};
use crate::open::trusted_ui::{SCREEN_SHARE_PILL, SCREEN_SHARE_X0, SCREEN_SHARE_X1};
use crate::world::*;

const BLUE: u32 = 0xff22_44ee;
const GREEN: u32 = 0xff11_cc55;
const RED: u32 = 0xffee_2211;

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

fn set_passcode(w: &mut World, pin: &str) {
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Entry);
    w.enter(pin);
    w.enter(pin);
    assert_eq!(w.mode(), Mode::App);
    w.front(None);
}

fn band_has_scr_pill(w: &World) -> bool {
    (SCREEN_SHARE_X0 as usize..SCREEN_SHARE_X1 as usize).any(|x| (20..44).any(|y| w.screen.pixel(x, y) == SCREEN_SHARE_PILL))
}

#[test]
fn no_capture_without_consent_and_deny_blocks_capture() {
    let (mut w, agent) = phone();
    w.install("myapp", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    // Without user consent, screenshot raises Display's trusted prompt and captures nothing.
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    assert!(!band_has_scr_pill(&w));
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));

    // While the prompt is up, another screenshot call is refused as busy and captures nothing.
    assert_eq!(w.app(agent).sys("screenshot"), "error busy");
    // Anti-tapjacking: an instant tap on ALLOW before QUIET_NS does not authorize.
    w.finger(510, 965, true);
    w.finger(510, 965, false);
    assert_eq!(w.mode(), Mode::Prompt);
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));

    // User explicitly taps DENY.
    w.answer_prompt(false);
    assert_eq!(w.mode(), Mode::App);
    assert!(!band_has_scr_pill(&w));
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert_eq!(w.app(agent).sys("screenshot"), "error denied");
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
}

#[test]
fn app_only_share_captures_authorized_app_and_blocks_unrelated_apps() {
    let (mut w, agent) = phone();
    w.install("myapp", "");
    w.install("other", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    // Request app-only share and approve on Display's trusted prompt.
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    w.answer_prompt(true);
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(agent).sys("screen-share status"), "active myapp app");
    assert!(band_has_scr_pill(&w), "trusted SCR indicator must be visible in Display band");

    // Authorized capture succeeds and returns only myapp's pixels.
    assert_eq!(w.app(agent).sys("screenshot"), "ok 360 800 720 1600 myapp");
    let raw = w.app(agent).read_file("/tmp/.agent-screen").expect("shipped agent reads /tmp/.agent-screen");
    assert_eq!(&raw[..3], &[0x22, 0x44, 0xee]);
    assert_eq!(w.rt.fs.contents("/tmp/.agent-screen").map(|d| d.len()), Some(360 * 800 * 3));

    // Non-agent apps cannot read /tmp/.agent-screen or invoke screenshot.
    assert_eq!(w.app(app).read_file("/tmp/.agent-screen"), Err(ENOENT));
    assert!(w.app(app).sys("screenshot").starts_with("error"));

    // Switching to an unrelated app blocks capture and clears staged pixels.
    let other = w.open_app("other");
    w.present(other, RED);
    assert_eq!(w.app(agent).sys("screenshot"), "error wrong_app");
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
    // No surprise prompt was raised over the unrelated app.
    assert_eq!(w.mode(), Mode::App);

    // Returning to myapp still works while the app-only share is active.
    w.front(Some(app));
    w.present(app, GREEN);
    assert_eq!(w.app(agent).sys("screenshot"), "ok 360 800 720 1600 myapp");
    let raw2 = w.app(agent).read_file("/tmp/.agent-screen").unwrap();
    assert_eq!(&raw2[..3], &[0x11, 0xcc, 0x55]);

    // Ending/replacing myapp revokes the share so a new instance needs fresh consent.
    w.rt.end(app, 0);
    w.settle();
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert!(!band_has_scr_pill(&w));
    let app2 = w.open_app("myapp");
    w.present(app2, BLUE);
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
}

#[test]
fn one_shot_capture_consumes_authorization_immediately() {
    let (mut w, agent) = phone();
    w.install("myapp", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    assert_eq!(w.app(agent).sys("screenshot once"), "error consent_required");
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    w.answer_prompt(true);
    assert_eq!(w.app(agent).sys("screen-share status"), "active myapp once");
    assert!(band_has_scr_pill(&w));

    // First capture succeeds and immediately consumes the one-shot grant.
    assert_eq!(w.app(agent).sys("screenshot once"), "ok 360 800 720 1600 myapp");
    w.settle();
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert!(!band_has_scr_pill(&w), "SCR indicator clears once one-shot is consumed");

    // Second capture requires fresh user consent.
    assert_eq!(w.app(agent).sys("screenshot once"), "error consent_required");
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
}

#[test]
fn revoking_via_trusted_band_indicator_or_stop_blocks_capture() {
    let (mut w, agent) = phone();
    w.install("myapp", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
    w.settle();
    w.answer_prompt(true);
    assert!(band_has_scr_pill(&w));
    assert_eq!(w.app(agent).sys("screenshot"), "ok 360 800 720 1600 myapp");

    // Tapping the SCR pill in Display's trusted band revokes immediately and never reaches the app.
    let tap_x = ((SCREEN_SHARE_X0 + SCREEN_SHARE_X1) / 2) as i32;
    assert_eq!(w.tap(tap_x, (BAND_H / 2) as i32), None);
    w.settle();
    assert!(!band_has_scr_pill(&w));
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
    w.settle();
    w.answer_prompt(true);

    // Explicit screen-share stop also revokes immediately.
    assert_eq!(w.app(agent).sys("screen-share stop"), "ok");
    w.settle();
    assert!(!band_has_scr_pill(&w));
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
}

#[test]
fn lock_and_sleep_revoke_share_and_block_capture_before_and_after_unlock() {
    let (mut w, agent) = phone();
    set_passcode(&mut w, "1357");
    w.install("myapp", "");
    let app = w.open_app("myapp");
    w.present(app, BLUE);

    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
    w.settle();
    w.answer_prompt(true);
    assert_eq!(w.app(agent).sys("screenshot"), "ok 360 800 720 1600 myapp");
    assert!(band_has_scr_pill(&w));

    // Locking immediately revokes screen share and wipes staged pixels.
    let home = w.rt.home.unwrap();
    assert_eq!(w.app(home).sys("lock"), "ok");
    w.settle();
    assert!(w.locked());
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
    assert_eq!(w.app(agent).sys("screenshot"), "error locked");
    assert_eq!(w.app(agent).sys("front"), "error locked");

    // Unlocking does NOT restore the revoked screen share.
    w.enter("1357");
    assert!(!w.locked());
    w.settle();
    assert_eq!(w.app(agent).sys("screen-share status"), "off");
    assert!(!band_has_scr_pill(&w));
    assert_eq!(w.app(agent).sys("screenshot"), "error consent_required");
}

#[test]
fn sensitive_system_ui_can_never_be_captured_or_prompted() {
    let (mut w, agent) = phone();

    // Home (sensitive launcher)
    let home = w.rt.home.unwrap();
    w.front(Some(home));
    w.present(home, BLUE);
    assert_eq!(w.app(agent).sys("screenshot"), "error sensitive_ui");
    assert_eq!(w.mode(), Mode::App, "no prompt raised for sensitive Home");
    assert_eq!(w.app(agent).sys("front"), "ok home");

    // Settings (Wi-Fi credentials, passcode, Shield settings)
    let settings = w.open_app("settings");
    w.present(settings, RED);
    assert_eq!(w.app(agent).sys("screenshot"), "error sensitive_ui");
    assert_eq!(w.mode(), Mode::App);

    // Agent itself (pairing QR secret, private transcript)
    w.front(Some(agent));
    w.present(agent, GREEN);
    assert_eq!(w.app(agent).sys("screenshot"), "error sensitive_ui");
    assert_eq!(w.mode(), Mode::App);

    // FingerID (biometrics)
    let fingerid = w.open_app("fingerid");
    w.present(fingerid, BLUE);
    assert_eq!(w.app(agent).sys("screenshot"), "error sensitive_ui");
    assert_eq!(w.mode(), Mode::App);

    // Privileged built-in app holding raw HCI (bitchat)
    let bitchat = w.open_app("bitchat");
    w.present(bitchat, RED);
    assert_eq!(w.app(agent).sys("screenshot"), "error sensitive_ui");
    assert_eq!(w.mode(), Mode::App);

    // Non-agent privileged apps (Home, Settings) and installed impostors cannot call screenshot.
    let calc = w.open_app("calc");
    w.present(calc, BLUE);
    assert!(w.app(home).sys("screenshot").starts_with("error only the agent"));
    assert!(w.app(settings).sys("screenshot").starts_with("error only the agent"));
    assert_eq!(w.app(agent).read_file("/tmp/.agent-screen"), Err(ENOENT));
}

const DISPLAY_FILE: &str = crate::open::snapshot::PATH;

fn begin_display(w: &mut World, agent: usize) -> String {
    let reply = w.app(agent).sys("screenshot display");
    let id: u32 = reply.strip_prefix("pending ").expect("snapshot pending").parse().unwrap();
    w.settle();
    format!("screenshot display {id}")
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

#[test]
fn full_display_shares_one_frozen_home_frame_with_the_system_band() {
    let (mut w, agent) = phone();
    let home = w.open_app("home");
    w.present(home, BLUE);
    let expected = composed(&w);
    assert!(expected[..720].chunks_exact(3).any(|rgb| rgb != [0x22, 0x44, 0xee]));
    assert!(w.app(home).sys("screenshot display").starts_with("error"));
    let request = begin_display(&mut w, agent);
    assert_eq!(w.mode(), Mode::Prompt);
    assert!(w.app(agent).sys(&request).starts_with("pending "));
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
    // The ordinary consent coordinates cannot confirm this sheet.
    w.answer_prompt(true);
    assert_eq!(w.mode(), Mode::Prompt);
    answer_display(&mut w, true);
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(agent).sys(&request), "ok 360 800 720 1600 display");
    assert_display_frame(&mut w, agent, &expected);
    assert_eq!(w.app(home).read_file(DISPLAY_FILE), Err(ENOENT));
    assert_eq!(w.app(agent).sys(&request), "error revoked");
}

#[test]
fn full_display_can_show_a_pristine_lock_or_passcode_pad_and_blocks_active_entry() {
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Entry);
    let keypad = composed(&w);
    let request = begin_display(&mut w, agent);
    answer_display(&mut w, true);
    assert_eq!(w.mode(), Mode::Entry);
    assert_eq!(w.app(agent).sys(&request), "ok 360 800 720 1600 display");
    assert_display_frame(&mut w, agent, &keypad);
    assert_eq!(w.app(agent).sys("screen-share stop"), "ok");
    w.key(0);
    assert_eq!(w.app(agent).sys("screenshot display"), "error credential_active");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
    for digit in [1, 2, 3, 11] {
        w.key(digit);
    }
    w.enter("1234");
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(settings).sys("lock"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Lock);
    let lock = composed(&w);
    let request = begin_display(&mut w, agent);
    answer_display(&mut w, true);
    assert_eq!(w.mode(), Mode::Lock);
    assert_eq!(w.app(agent).sys(&request), "ok 360 800 720 1600 display");
    assert_display_frame(&mut w, agent, &lock);
}

#[test]
fn full_display_denial_timeout_and_stop_do_not_release_a_frame() {
    let (mut w, agent) = phone();
    let home = w.open_app("home");
    w.present(home, BLUE);
    let request = begin_display(&mut w, agent);
    answer_display(&mut w, false);
    assert_eq!(w.app(agent).sys(&request), "error denied");

    let request = begin_display(&mut w, agent);
    w.advance_secs(13);
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(agent).sys(&request), "error revoked");

    let request = begin_display(&mut w, agent);
    answer_display(&mut w, true);
    assert_eq!(w.app(agent).sys("screen-share stop"), "ok");
    assert_eq!(w.app(agent).sys(&request), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
}

#[test]
fn full_display_uses_the_committed_hardware_layer() {
    let (mut w, agent) = phone();
    let home = w.open_app("home");
    crate::display::with(|_, b| b.layer_capable = true);
    w.present(home, GREEN);
    assert!(crate::display::with(|_, b| b.layer.is_some()));
    let expected = composed(&w);
    assert_eq!(&expected[expected.len() - 3..], &[0x11, 0xcc, 0x55]);
    let request = begin_display(&mut w, agent);
    answer_display(&mut w, true);
    assert_eq!(w.app(agent).sys(&request), "ok 360 800 720 1600 display");
    assert_display_frame(&mut w, agent, &expected);
}

#[test]
fn full_display_shares_an_existing_permission_prompt_without_answering_it() {
    let (mut w, agent) = phone();
    w.install("myapp", "caps: net\n");
    let app = w.open_app("myapp");
    w.present(app, BLUE);
    assert!(w.app(app).sys("consent net").starts_with("pending"));
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    let original = composed(&w);
    let request = begin_display(&mut w, agent);
    answer_display(&mut w, true);
    assert_eq!(w.mode(), Mode::Prompt);
    assert_eq!(w.app(agent).sys(&request), "ok 360 800 720 1600 display");
    assert_display_frame(&mut w, agent, &original);
    w.answer_prompt(false);
    assert_eq!(w.mode(), Mode::App);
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
}

fn assert_standing_capture(w: &mut World, agent: usize, pairing: &str) {
    let expected = composed(w);
    let id = paired_capture(w, agent, pairing);
    assert_eq!(w.mode(), Mode::App);
    assert_eq!(w.app(agent).sys(&format!("screenshot display {id}")), "ok 360 800 720 1600 display");
    assert_display_frame(w, agent, &expected);
    assert_eq!(w.app(agent).sys(&format!("screen-access release {id}")), "ok");
    assert_eq!(w.app(agent).sys(&format!("screen-access release {id}")), "error revoked");
}

#[test]
fn standing_display_is_opt_in_and_survives_agent_restart_and_reboot() {
    let (mut w, agent) = phone();
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=0 on=0 save_failed=0");
    assert_eq!(w.app(settings).sys("screen-access on"), "error pair first");

    let pairing = write_pairing(&mut w, agent, 'a', '1');
    assert_eq!(w.app(agent).sys("screen-access on"), "error not allowed");
    assert_eq!(w.app(agent).read_file("/data/.screen-share"), Err(ENOENT));
    let id = paired_capture(&mut w, agent, &pairing);
    assert_eq!(w.mode(), Mode::Prompt);
    answer_display(&mut w, false);
    assert_eq!(w.app(agent).sys(&format!("screenshot display {id}")), "error denied");

    enable_screen_access(&mut w, settings);
    let home = w.open_app("home");
    w.present(home, BLUE);
    assert_standing_capture(&mut w, agent, &pairing);
    assert_standing_capture(&mut w, agent, &pairing);
    w.rt.end(agent, 0);
    let agent = w.start("/apps/agent", None).expect("Agent can reconnect with its saved pairing");
    assert_standing_capture(&mut w, agent, &pairing);
    let mut w = w.reboot();
    let agent = w.start("/apps/agent", None).expect("paired Agent starts");
    let home = w.open_app("home");
    w.present(home, BLUE);
    assert_standing_capture(&mut w, agent, &pairing);
}

#[test]
fn standing_display_revokes_pending_and_staged_frames_and_does_not_follow_pair_replacement() {
    let (mut w, agent) = phone();
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    enable_screen_access(&mut w, settings);
    let pending = paired_capture(&mut w, agent, &pairing);
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screenshot display {pending}")), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
    let id = paired_capture(&mut w, agent, &pairing);
    assert_eq!(w.mode(), Mode::Prompt);
    answer_display(&mut w, false);
    assert_eq!(w.app(agent).sys(&format!("screenshot display {id}")), "error denied");

    enable_screen_access(&mut w, settings);
    let staged = paired_capture(&mut w, agent, &pairing);
    assert!(w.app(agent).sys(&format!("screenshot display {staged}")).starts_with("ok "));
    assert_eq!(w.app(settings).sys("screen-access off"), "ok");
    assert_eq!(w.app(agent).sys(&format!("screen-access release {staged}")), "error revoked");
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));

    enable_screen_access(&mut w, settings);
    let staged = paired_capture(&mut w, agent, &pairing);
    assert!(w.app(agent).sys(&format!("screenshot display {staged}")).starts_with("ok "));
    let replacement = write_pairing(&mut w, agent, 'a', '2');
    assert_eq!(w.app(agent).sys(&format!("screen-access release {staged}")), "error revoked");
    assert_eq!(w.app(agent).sys(&format!("screenshot display paired {pairing}")), "error revoked");
    assert_eq!(w.app(settings).sys("screen-access status"), "paired=1 on=0 save_failed=0");
    let id = paired_capture(&mut w, agent, &replacement);
    assert_eq!(w.mode(), Mode::Prompt);
    answer_display(&mut w, false);
    assert_eq!(w.app(agent).sys(&format!("screenshot display {id}")), "error denied");
}

#[test]
fn standing_display_still_blocks_active_passcode_entry() {
    let (mut w, agent) = phone();
    let pairing = write_pairing(&mut w, agent, 'a', '1');
    let settings = w.open_app("settings");
    w.present(settings, GREEN);
    enable_screen_access(&mut w, settings);
    assert_eq!(w.app(settings).sys("passcode set"), "ok");
    w.settle();
    assert_eq!(w.mode(), Mode::Entry);
    w.key(0);
    assert_eq!(
        w.app(agent).sys(&format!("screenshot display paired {pairing}")),
        "error credential_active"
    );
    assert_eq!(w.app(agent).read_file(DISPLAY_FILE), Err(ENOENT));
}
