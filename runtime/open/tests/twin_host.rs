//! Host unit & red-team tests for `runtime/open/twin.rs` (Phone Twin OS boundary).
extern crate alloc;

#[path = "../twin.rs"]
mod twin;

#[test]
fn state_generation_monotonic_across_reboots() {
    let mut s = twin::TwinState::new();
    assert_eq!(s.generation(), 1);
    assert_eq!(s.bump(), 2);
    assert_eq!(s.bump(), 3);
    let saved = s.format_persisted();
    assert_eq!(saved, "3\n");

    // Simulated reboot restores persisted generation and never regresses.
    let mut rebooted = twin::TwinState::new();
    rebooted.load(Some(&saved));
    assert_eq!(rebooted.generation(), 3);
    assert_eq!(rebooted.bump(), 4);

    // Corrupt or zero persisted values never regress generation below 1 or current.
    rebooted.load(Some("0\n"));
    assert_eq!(rebooted.generation(), 4);
    rebooted.load(Some("not-a-number"));
    assert_eq!(rebooted.generation(), 4);

    let mut fresh = twin::TwinState::new();
    fresh.load(Some("0"));
    assert_eq!(fresh.generation(), 1);
}

#[test]
fn base_commit_resolution_and_digest_fallback() {
    let digest = [0xabu8; 32];
    let hex_digest = "ab".repeat(32);

    assert_eq!(
        twin::resolve_base_commit(Some(b"94e87cde1234567890abcdef1234567890abcdef\n"), &digest),
        "94e87cde1234567890abcdef1234567890abcdef"
    );
    assert_eq!(twin::resolve_base_commit(Some(b"unknown\n"), &digest), hex_digest);
    assert_eq!(twin::resolve_base_commit(Some(b"short"), &digest), hex_digest);
    assert_eq!(twin::resolve_base_commit(Some(b"bad commit with spaces"), &digest), hex_digest);
    assert_eq!(twin::resolve_base_commit(None, &digest), hex_digest);
}

#[test]
fn red_team_app_path_filtering() {
    // Legitimate opaque `/apps/` entries (user apps, signed overlays, and Home/manifest metadata).
    for ok in ["/apps/weather", "/apps/my-app_2", "/apps/home", "/apps/v1.2", "/apps/.home", "/apps/.manifests"] {
        assert!(twin::is_mirrorable_app_path(ok), "should allow {ok}");
    }

    // Traversal, unknown dotfiles, transient/staging files, private keys/secrets, and `/apps/agent`.
    for bad in [
        "",
        "/",
        "/apps",
        "/apps/",
        "/apps/agent",
        "/data/agent",
        "/data/.publish-key",
        "/data/networks",
        "/apps/../data/agent",
        "/apps/./foo",
        "/apps//foo",
        "/apps/foo/bar/../../etc/passwd",
        "/apps/.agent-install",
        "/apps/.home.part",
        "/apps/.homex",
        "/apps/.home/x",
        "/apps/.manifests.tmp",
        "/apps/.hidden",
        "/apps/sub/.hidden",
        "/apps/foo.tmp",
        "/apps/foo.TMP",
        "/apps/foo.part",
        "/apps/foo.staging",
        "/apps/foo.bak",
        "/apps/foo.old",
        "/apps/foo.new",
        "/apps/foo.swp",
        "/apps/foo.lock",
        "/apps/foo.key",
        "/apps/foo.pem",
        "/apps/foo.p8",
        "/apps/foo.p12",
        "/apps/foo.pfx",
        "/apps/foo.secret",
        "/apps/foo.token",
        "/apps/foo.cred",
        "/apps/foo.env",
        "/apps/foo\0bar",
        "/apps/foo\\bar",
        "/apps/foo\nbar",
    ] {
        assert!(!twin::is_mirrorable_app_path(bad), "MUST reject {bad:?}");
    }
}

#[test]
fn red_team_prefs_filter_blocks_all_secrets_and_sorts_deterministically() {
    let raw = "\
z.pref=hello
a.pref=world
time.24h=1
time.city=3
fp.edgeRows=three
fp.agentKey=capsule
# malformed line without equals
agent.isle=listening
agent.cmd=1:talk
ui.settings=wifi
sound.music=42
fp.unlock=1
wifi.ssid=HomeNet
wifi.psk=supersecret
net.proxy=http://1.2.3.4
relay=https://relay.example
relay.url=https://relay.example
stun=stun.example:3478
bt.addr=AA:BB:CC
bluetooth.bond=1234
shield.mode=strict
auth.state=ok
my.apiKey=12345
my.api_key=12345
user.password=hunter2
app.passwd=hunter2
app.passcode=1234
app.pin=9999
app.secret=shh
app.token=abc
app.oauth=xyz
app.jwt=123
app.cookie=sid
app.session=abc
app.private_seed=deadbeef
app.signing_key=123
app.hmac=abc
app.cert=xyz
pair.mac=abc
enroll.key=xyz
publish.id=xyz
innocent.jwt=eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig
innocent.openai=sk-proj-1234567890abcdef
innocent.gh=ghp_1234567890abcdef1234567890
innocent.pem=-----BEGIN PRIVATE KEY-----
innocent.url=https://alice:s3cr3t@example.com/api
innocent.hex32=0123456789abcdef0123456789abcdef
innocent.b64=AbCdEfGhIjKlMnOpQrStUvWxYz0123456789
a.pref=updated
";

    let filtered = twin::filter_mirrorable_prefs(raw);
    assert_eq!(
        filtered,
        "a.pref=updated\nfp.agentKey=capsule\nfp.edgeRows=three\ntime.24h=1\ntime.city=3\nz.pref=hello\n"
    );
}

#[test]
fn storage_boundary_path_classification_and_prefs_change_tracking() {
    use twin::TwinPathKind;

    // Directly tracked storage boundary paths (must auto-bump generation on write/rename/unlink).
    for tracked in [
        "/data/home.layout",
        "/apps/weather",
        "/apps/.home",
        "/apps/.manifests",
    ] {
        assert_eq!(twin::classify_twin_path(tracked), TwinPathKind::Tracked, "expected Tracked for {tracked}");
    }

    // Settings boundary (only bumps when mirrorable prefs actually change).
    assert_eq!(twin::classify_twin_path("/data/.settings"), TwinPathKind::Settings);

    // Ignored paths (staging, secrets, generation file itself, agent binary, tmp).
    for ignored in [
        "/data/.twin-gen",
        "/data/home.layout.tmp",
        "/data/agent",
        "/apps/agent",
        "/apps/.weather.part",
        "/apps/weather.tmp",
        "/tmp/foo",
    ] {
        assert_eq!(twin::classify_twin_path(ignored), TwinPathKind::Ignored, "expected Ignored for {ignored}");
    }

    // TwinState mirrored prefs change detection.
    let mut state = twin::TwinState::new();
    let baseline = twin::filter_mirrorable_prefs("fp.theme=light\nwifi.ssid=HomeNet\n");
    state.seed_mirrored_prefs(&baseline);

    // Changing only an excluded key must NOT trigger a bump.
    let excluded_only = twin::filter_mirrorable_prefs("fp.theme=light\nwifi.ssid=OfficeNet\nagent.cmd=1:talk\n");
    assert!(!state.update_mirrored_prefs(&excluded_only));

    // Changing a mirrorable pref MUST trigger a bump, and repeating the same value must not.
    let mirrored_changed = twin::filter_mirrorable_prefs("fp.theme=dark\nwifi.ssid=OfficeNet\n");
    assert!(state.update_mirrored_prefs(&mirrored_changed));
    assert!(!state.update_mirrored_prefs(&mirrored_changed));
}
