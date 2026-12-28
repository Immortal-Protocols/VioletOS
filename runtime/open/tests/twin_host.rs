//! Host unit & red-team tests for `runtime/open/twin.rs` (Phone Twin OS boundary).
extern crate alloc;

#[path = "../small.rs"]
mod small;
#[path = "../twin.rs"]
mod twin;

#[allow(dead_code)]
mod syscall {
    pub const ENOENT: i32 = -2;
    pub const EEXIST: i32 = -17;
    pub const ENOTDIR: i32 = -20;
    pub const EISDIR: i32 = -21;
    pub const ENOTEMPTY: i32 = -39;
}

#[allow(dead_code)]
mod vma {
    pub fn resize_file(buf: &mut alloc::vec::Vec<u8>, len: u64, _zero_tail: bool) -> Result<(), i32> {
        let new_len = usize::try_from(len).map_err(|_| -27)?;
        buf.resize(new_len, 0);
        Ok(())
    }
}

#[path = "../sort.rs"]
#[allow(dead_code)]
mod sort;
#[path = "../fs.rs"]
#[allow(dead_code)]
mod fs;
#[path = "../fileops.rs"]
#[allow(dead_code)]
mod fileops;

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

#[test]
fn plan_twin_prefs_preserves_fp_names_even_with_sensitive_tokens_and_clamps_fp_v() {
    let existing = "wifi.ssid=HomeWiFi\nrelay.url=127.0.0.1:8787\nfp.rev=5\nfp.form=studio\n";
    let blob = concat!(
        "fp.rev=2\n",
        "fp.v=19\n",
        "fp.form=faceplate\n",
        "fp.names.wifi-speed=Fast+Net\n",
        "fp.names.lock-screen=Vault\n",
        "fp.names.calculator-advanced=Scientific\n",
        "fp.names.secret=Bearer token_abc\n",
        "twin.not_a_setting=should_not_leak\n",
        "twin.home_layout={\"order\":[\"missions\",\"ladybird\",\"store\"],\"sizes\":{\"ladybird\":\"Half\"}}\n",
    );
    let plan = twin::plan_twin_prefs_apply(existing, blob.as_bytes());
    assert!(!plan.invalid_home_layout);
    assert!(!plan.truncated_settings);
    assert_eq!(plan.bumped_rev, 6);
    assert_eq!(
        plan.home_layout,
        twin::HomeLayoutAction::Replace(String::from(
            "{\"order\":[\"missions\",\"ladybird\",\"store\"],\"sizes\":{\"ladybird\":\"Half\"}}"
        ))
    );
    assert!(plan.merged_settings.contains("fp.rev=6\n"));
    assert!(plan.merged_settings.contains("fp.v=20\n"), "Moto fp.v=19 must clamp >=20 to avoid QEMU migration overwrite");
    assert!(plan.merged_settings.contains("fp.form=faceplate\n"));
    assert!(plan.merged_settings.contains("fp.names.wifi-speed=Fast+Net\n"));
    assert!(plan.merged_settings.contains("fp.names.lock-screen=Vault\n"));
    assert!(plan.merged_settings.contains("fp.names.calculator-advanced=Scientific\n"));
    assert!(!plan.merged_settings.contains("fp.names.secret="));
    assert!(!plan.merged_settings.contains("twin.not_a_setting="));
    assert!(!plan.merged_settings.contains("twin.home_layout="));
    assert!(plan.merged_settings.contains("wifi.ssid=HomeWiFi\n"));
    assert!(plan.merged_settings.contains("relay.url=127.0.0.1:8787\n"));
}

#[test]
fn plan_twin_prefs_partial_vs_reset_and_truncated_json_safety() {
    let existing = "wifi.ssid=Home\nfp.rev=10\nfp.theme=studio\n";

    // Non-empty partial blob omitting `twin.home_layout=` must preserve existing layout.
    let partial = twin::plan_twin_prefs_apply(existing, b"fp.theme=moss\n");
    assert_eq!(partial.home_layout, twin::HomeLayoutAction::Keep);
    assert!(!partial.invalid_home_layout);
    assert!(partial.merged_settings.contains("fp.theme=moss\n"));

    // Explicit absent marker `twin.home_layout=-` or empty `twin.home_layout=` unlinks layout.
    let absent = twin::plan_twin_prefs_apply(existing, b"fp.theme=moss\ntwin.home_layout=-\n");
    assert_eq!(absent.home_layout, twin::HomeLayoutAction::Unlink);
    let empty_val = twin::plan_twin_prefs_apply(existing, b"fp.theme=moss\ntwin.home_layout=\n");
    assert_eq!(empty_val.home_layout, twin::HomeLayoutAction::Unlink);

    // Empty blob (clearPrefs / stock reset) unlinks layout and drops mirrored keys while keeping local keys.
    let cleared = twin::plan_twin_prefs_apply(existing, b"");
    assert_eq!(cleared.home_layout, twin::HomeLayoutAction::Unlink);
    assert!(!cleared.merged_settings.contains("fp.theme="));
    assert!(!cleared.merged_settings.contains("fp.v="));
    assert!(cleared.merged_settings.contains("wifi.ssid=Home\n"));
    assert!(cleared.merged_settings.contains("fp.rev=11\n"));

    // Truncated JSON from an older transport must be rejected cleanly without corrupting disk.
    let truncated = twin::plan_twin_prefs_apply(existing, b"fp.theme=moss\ntwin.home_layout={\"order\":[\"missions\"");
    assert_eq!(truncated.home_layout, twin::HomeLayoutAction::Keep);
    assert!(truncated.invalid_home_layout);

    // Multi-line JSON formatting compacts cleanly and rejects > MAX_HOME_LAYOUT_BYTES.
    let pretty = b"{\n  \"order\": [\"missions\", \"store\"],\n  \"sizes\": {}\n}\n";
    assert_eq!(
        twin::format_home_layout_pref(pretty).as_deref(),
        Some("{  \"order\": [\"missions\", \"store\"],  \"sizes\": {}}")
    );
    let huge = vec![b'{'; twin::MAX_HOME_LAYOUT_BYTES + 1];
    assert!(twin::format_home_layout_pref(&huge).is_none());
}

#[test]
fn plan_twin_prefs_never_truncates_priority_or_excluded_keys_under_capacity() {
    let mut big_blob = String::from("fp.rev=42\nfp.form=studio\nfp.look=Studio\nfp.theme=moss\nfp.appearance=dark\n");
    for i in 0..700 {
        big_blob.push_str(&format!("fp.names.app_{i:03}=Tile+Name+{i:03}\n"));
    }
    let plan = twin::plan_twin_prefs_apply("wifi.ssid=LabNet\n", big_blob.as_bytes());
    assert!(plan.truncated_settings);
    assert!(plan.merged_settings.len() <= twin::MAX_PREFS_BYTES);
    assert!(plan.merged_settings.contains("fp.rev=43\n"));
    assert!(plan.merged_settings.contains("fp.form=studio\n"));
    assert!(plan.merged_settings.contains("fp.look=Studio\n"));
    assert!(plan.merged_settings.contains("fp.theme=moss\n"));
    assert!(plan.merged_settings.contains("fp.appearance=dark\n"));
    assert!(plan.merged_settings.contains("wifi.ssid=LabNet\n"));
}

#[test]
fn fs_home_layout_replace_recovers_from_missing_dir_and_stale_dir_collision() {
    let mut fs = fs::Fs::new(b"");
    let layout = b"{\"order\":[\"missions\",\"ladybird\",\"store\"]}";

    assert!(fs.replace("/data/home.layout", layout, 100));
    assert_eq!(fs.contents("/data/home.layout"), Some(&layout[..]));

    // If `/data/home.layout` collides with a stale directory, `fs.replace` fails;
    // unlinking the conflicting directory and retrying recovers cleanly.
    assert!(fs.unlink("/data/home.layout", false).is_ok());
    assert!(fs.mkdir("/data/home.layout").is_ok());
    assert!(!fs.replace("/data/home.layout", layout, 101));
    assert!(fs.is_dir("/data/home.layout"));
    assert!(fs.unlink("/data/home.layout", true).is_ok());
    assert!(fs.replace("/data/home.layout", layout, 101));
    assert_eq!(fs.contents("/data/home.layout"), Some(&layout[..]));
}

#[test]
fn mirrored_layout_revision_tracks_replace_keep_and_reset() {
    let plan = twin::plan_twin_prefs_apply("fp.rev=7\n", b"twin.home_layout={\"order\":[\"notes\"]}\n");
    assert!(plan.merged_settings.contains("twin.layout_rev=8\n"));
    let partial = twin::plan_twin_prefs_apply(&plan.merged_settings, b"fp.theme=moss\n");
    assert!(partial.merged_settings.contains("twin.layout_rev=8\n"));
    let cleared = twin::plan_twin_prefs_apply(&partial.merged_settings, b"");
    assert!(!cleared.merged_settings.contains("twin.layout_rev="));
    assert!(!twin::filter_mirrorable_prefs(&plan.merged_settings).contains("twin.layout_rev="));
}

#[test]
fn prefs_apply_propagates_write_and_durable_sync_failures() {
    let plan = twin::plan_twin_prefs_apply("fp.rev=7\n", b"twin.home_layout={\"order\":[\"notes\"]}\n");
    for fail_at in 0..3 {
        let mut calls = 0;
        assert!(!twin::apply_prefs_plan(&plan, |_| {
            let ok = calls != fail_at;
            calls += 1;
            ok
        }));
        assert_eq!(calls, fail_at + 1, "stop at the first error");
    }
    let mut paths = Vec::new();
    assert!(twin::apply_prefs_plan(&plan, |op| {
        paths.push(match op {
            twin::PrefsWrite::Replace(path, _) => path.to_string(),
            twin::PrefsWrite::Unlink(path) => path.to_string(),
            twin::PrefsWrite::Sync => "sync".into(),
        });
        true
    }));
    assert_eq!(paths, ["/data/home.layout", "/data/.settings", "sync"]);
    let reset = twin::plan_twin_prefs_apply("fp.rev=8\n", b"");
    let mut writes = 0;
    assert!(!twin::apply_prefs_plan(&reset, |op| {
        writes += 1;
        !matches!(op, twin::PrefsWrite::Unlink(_))
    }));
    assert_eq!(writes, 1, "failed layout reset must not replace settings");
}

#[test]
fn twin_bundle_name_and_size_bounds() {
    assert!(twin::MAX_TWIN_BUNDLE_BYTES >= 17_104_896, "must cover 17.1 MiB dead-west.vbdl");
    assert!(twin::MAX_TWIN_BUNDLE_BYTES <= 64 * 1024 * 1024, "must stay within Mac maxAppBytes");
    for ok in ["v22sand", "dead-west", "night_shift", "sunslip.v22"] {
        assert!(twin::is_mirrorable_bundle_name(ok), "should allow {ok}");
    }
    for bad in ["", "agent", ".home", ".manifests", "..", ".", ".hidden", "a/b", "foo.key", "foo.tmp", "a\0b"] {
        assert!(!twin::is_mirrorable_bundle_name(bad), "MUST reject {bad:?}");
    }
}
