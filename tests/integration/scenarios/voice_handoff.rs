//! Real Agent path policy and the real network bridge, with the clock, radio
//! and reachability observations supplied in memory. No network or microphone.
#[path = "../../../apps/open/agent/src/handoff.rs"]
mod handoff;
use crate::netbridge::{bridge, net, netlink, radio};
use handoff::{Heartbeat, Paths, Stability, Step};
use std::io::ErrorKind::{ResourceBusy, TimedOut};
use std::time::{Duration, Instant};

const WIFI: &str = "connected=9 hosting=0 rssi=-24";
const CELL: &str = "available=1 enabled=1 probe=0 default=0 state=online wds=1";
const PID: u32 = 201;

#[test]
fn voice_handoff_stalled_while_associated_uses_only_one_cellular_slot() {
    let _server = bridge(1, 32);
    let mut stack = netlink::Net::new(true);
    let other = stack.connect_for(203, 12, 0xcb007101, 443).unwrap();
    let t = Instant::now();
    let mut monitor = Heartbeat::default();
    assert_eq!(monitor.poll(t, true), Step::Ping);
    assert_eq!(monitor.poll(t + Duration::from_secs(3), true), Step::Retry);
    let paths = Paths::from_status(WIFI, CELL);
    assert_eq!(paths.wifi, Some(9));
    assert!(paths.retry_mobile(true, false, TimedOut));
    let slot = stack.voice_cell_for(PID, 12, 0xcb007109, 443).unwrap();
    radio::pass();
    netlink::linger_tick(1);
    assert_eq!((radio::owner(slot), radio::command(slot)), (PID, net::CMD_VOICE_CELL));
    assert_eq!(radio::command(other), net::CMD_CONNECT);
    assert_eq!(stack.state(slot).0, net::OPEN);
    assert_eq!(stack.send(slot, b"current"), 7);
    radio::pass();
    netlink::linger_tick(2);
    assert_eq!(stack.recv(slot, 10), b"current");
    assert_eq!(stack.send(slot, b"old"), 3);
    netlink::close(slot);
    assert!(!net::in_use(slot), "a dropped voice path must not linger");
    assert!(net::in_use(other));
}

#[test]
fn voice_handoff_loss_and_disabled_or_unavailable_data_respect_user_settings() {
    let lost = "connected=0 hosting=0";
    let default = CELL.replace("default=0", "default=1");
    let paths = Paths::from_status(lost, &default);
    assert!(paths.wifi.is_none() && paths.retry_mobile(true, false, TimedOut));
    assert!(!paths.retry_mobile(false, false, TimedOut), "no TLS");
    assert!(!paths.retry_mobile(true, true, TimedOut), "failed mobile retries normal route");
    assert!(paths.retry_mobile(true, true, ResourceBusy), "a busy relay leaves a mobile call on mobile");
    assert!(!Paths::from_status(WIFI, CELL).retry_mobile(true, false, ResourceBusy), "no reason to leave Wi-Fi");
    for invalid in ["available=1", "enabled=1", "probe=0", "state=online", "wds=1"] {
        let status = CELL.replace(invalid, "unknown");
        let paths = Paths::from_status(WIFI, &status);
        assert!(!paths.retry_mobile(true, false, TimedOut));
        assert!(!paths.retry_mobile(true, true, ResourceBusy), "lost or disabled during backoff");
    }
    assert!(!Paths::from_status("connected=7 hosting=1", CELL).retry_mobile(true, false, TimedOut));
    assert!(!Paths::from_status(WIFI, "error denied").retry_mobile(true, false, TimedOut));
}

#[test]
fn voice_handoff_accepts_native_ipv4_dual_stack_or_active_clat_only() {
    for (bearer, expected) in [
        ("wds=1 clat=0", true),
        ("wds=3 clat=0", true),
        ("wds=2 clat=1", true),
        ("wds=2 clat=0", false),
        ("wds=2", false),
        ("wds=2 clat=unknown", false),
        ("wds=0 clat=1", false),
        ("wds=5 clat=1", false),
        ("wds=unknown", false),
        ("", false),
    ] {
        let status = CELL.replace("wds=1", bearer);
        let paths = Paths::from_status(WIFI, &status);
        assert_eq!(paths.retry_mobile(true, false, TimedOut), expected, "{bearer}");
    }
}

#[test]
fn voice_handoff_transient_signal_changes_and_recovery_need_path_evidence() {
    let t = Instant::now();
    let mut heartbeat = Heartbeat::default();
    assert_eq!(heartbeat.poll(t, false), Step::Wait);
    assert_eq!(heartbeat.poll(t, true), Step::Ping);
    for i in 1..=12 {
        let status = format!("connected=9 hosting=0 rssi=-{}", if i % 2 == 0 { 95 } else { 40 });
        assert_eq!(Paths::from_status(&status, CELL).wifi, Some(9));
        heartbeat.pong();
        assert_eq!(heartbeat.poll(t + Duration::from_secs(i), true), Step::Ping);
    }
    let mut recovery = Stability::default();
    for (sec, reachable, expected) in [
        (5, Some(9), false),
        (10, Some(9), false),
        (15, None, false),
        (20, Some(9), false),
        (25, Some(3), false),
        (30, Some(3), false),
        (35, Some(3), true),
    ] {
        assert_eq!(recovery.update(t + Duration::from_secs(sec), reachable), expected);
    }
}
