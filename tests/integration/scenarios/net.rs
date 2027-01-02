//! Open apps' sockets: what targets/qemu/test_net.py checked with the
//! nethog, netpeer and netserve apps, against the shipped slots.rs,
//! names.rs, loopback.rs, sockaddr.rs and the policy. Radio's own side
//! (lwIP: a connect that never answers ends in ETIMEDOUT, a slot reused
//! mid-stream) is `make test-net-lwip`; a real TCP stream through the relay
//! is `make test-open` (pynet, gonet).
use crate::kernel::clock;
use crate::open::channels::{self, Party};
use crate::open::loopback::{self, Budget, Listener, Serves, Standing, SERVE_APPS, SERVE_LAN};
use crate::open::names::{self, Lookup};
use crate::open::{slots, sockaddr};
use crate::world::*;

#[path = "../../../targets/moto-g-play-2024/wlan/scan.rs"]
mod fogona_scan;

#[test]
fn fogona_advertises_only_joinable_access_points_as_wpa2() {
    use crate::protocol::SCAN_WPA2;
    use fogona_scan::passive_scan::{AccessPoint, Results, MAX_APS};
    let ap = AccessPoint {
        bssid: [2, 5, 6, 7, 8, 9],
        ssid: *b"violet-test                     ",
        ssid_len: 11,
        channel: 36,
        wpa2_psk_ccmp: true,
        akm: 2,
        mfp: 1,
        ..AccessPoint::default()
    };
    let mut results = Results {
        aps: [AccessPoint::default(); MAX_APS],
        ap_count: 2,
        preferred_ssid: [0; 32],
        preferred_len: 0,
        frames: 0,
        name: [0; 32],
        name_len: 0,
        channels: 0,
    };
    results.aps[0] = ap;
    results.aps[1] = AccessPoint { bssid: [2, 0, 0, 0, 0, 1], mfp: 2, ..ap };
    let row = fogona_scan::scan_entry(&results, 0);
    assert_eq!(row.arg, 36 | SCAN_WPA2);
    assert_eq!(&row.text()[..11], b"violet-test");
    let unavailable = fogona_scan::scan_entry(&results, 1);
    assert_eq!(unavailable.arg, 36);
    assert!(fogona_scan::select(&results, &[], unavailable.value).is_none());
    results.aps.swap(0, 1);
    assert_eq!(fogona_scan::scan_entry(&results, 0).value, row.value);
    let (selected, id) = fogona_scan::select(&results, &[], row.value).unwrap();
    assert_eq!((selected.bssid, selected.mfp, id), (ap.bssid, 0, row.value));
    assert_eq!(fogona_scan::scan_entry(&results, 2).value, 0);
}

#[test]
fn fogona_joins_a_dual_band_network_on_5_ghz_dfs_included() {
    use crate::protocol::SCAN_WPA2;
    use fogona_scan::passive_scan::{AccessPoint, Results, MAX_APS};
    let slow = AccessPoint {
        bssid: [2, 5, 6, 7, 8, 9],
        ssid: *b"violet-home                     ",
        ssid_len: 11,
        channel: 6,
        wpa2_psk_ccmp: true,
        akm: 2,
        ..AccessPoint::default()
    };
    // The same network's 5 GHz radio on DFS channel 132, and another network there.
    let fast = AccessPoint { bssid: [2, 5, 6, 7, 8, 10], channel: 132, ..slow };
    let other = AccessPoint { bssid: [2, 5, 6, 7, 8, 11], ssid: *b"violet-away                     ", ..fast };
    let mut results = Results {
        aps: [AccessPoint::default(); MAX_APS],
        ap_count: 3,
        preferred_ssid: [0; 32],
        preferred_len: 0,
        frames: 0,
        name: [0; 32],
        name_len: 0,
        channels: 0,
    };
    results.aps[..3].copy_from_slice(&[slow, other, fast]);
    // Settings lists 5 GHz rows first, so the network's row is its 5 GHz radio.
    assert_eq!(fogona_scan::scan_entry(&results, 0).arg, 132 | SCAN_WPA2);
    assert_eq!(fogona_scan::scan_entry(&results, 2).arg, 6 | SCAN_WPA2);
    // A network saved on its 2.4 GHz radio is joined on its 5 GHz one.
    let (joined, _) = fogona_scan::select(&results, &[], slow.profile_id()).unwrap();
    assert_eq!((joined.bssid, fogona_scan::frequency(&joined).unwrap()), (fast.bssid, 5660));
    results.aps[2].rssi = -83;
    results.aps[0].rssi = -65;
    let (joined, _) = fogona_scan::select(&results, &[], fast.profile_id()).unwrap();
    assert_eq!(joined.bssid, slow.bssid);
    assert_eq!(fogona_scan::next_candidate(&results, &joined, Some(&joined)).unwrap().bssid, fast.bssid);
    assert_eq!((fogona_scan::scan_entry(&results, 1).arg >> 8) & 255, 63);
    // Without a 5 GHz radio of the same name (and security), the 2.4 GHz one.
    results.aps[2] = AccessPoint { akm: 6, ..fast };
    let (joined, _) = fogona_scan::select(&results, &[], slow.profile_id()).unwrap();
    assert_eq!((joined.bssid, fogona_scan::frequency(&joined).unwrap()), (slow.bssid, 2437));
    // A stronger open AP sharing the secured network's name stays a separate candidate.
    results.aps[2] = AccessPoint { open: true, akm: 0, wpa2_psk_ccmp: false, ..fast };
    assert_eq!(fogona_scan::select(&results, &[], slow.profile_id()).unwrap().0.bssid, slow.bssid);
    assert!(fogona_scan::select(&results, &[], fast.profile_id()).unwrap().0.open);
    // Settings still has the former 2.4 GHz row when only a replacement radio remains.
    let previous = [fogona_scan::ScanIdentity::from_ap(&slow)];
    results.aps[0] = AccessPoint { bssid: [2, 0, 0, 0, 0, 99], ..slow };
    let (selected, replacement_id) = fogona_scan::select(&results, &previous, slow.profile_id()).unwrap();
    assert_eq!(selected.bssid, results.aps[0].bssid);
    assert_eq!(replacement_id, selected.profile_id());
    // Only the open namesake remains, or the old ID now names a different ESS.
    results.aps[0] = other;
    assert!(fogona_scan::select(&results, &previous, slow.profile_id()).is_none());
    results.aps[0] = AccessPoint { bssid: slow.bssid, ..other };
    assert!(fogona_scan::select(&results, &previous, slow.profile_id()).is_none());
    // DFS channels outside the scan are not joined.
    results.aps[2] = AccessPoint { channel: 169, ..fast };
    assert!(fogona_scan::select(&results, &[], results.aps[2].profile_id()).is_none());
}

const AF_INET: u32 = 2;
const AF_INET6: u32 = 10;
const STREAM: u32 = 1;
const DGRAM: u32 = 2;
const NET: &str = "caps: net\n";

fn phone() -> (World, usize, usize) {
    let mut w = World::boot(Image::new().app("nethog", NET).app("netpeer", NET).app("netserve", "caps: net\nserve: apps lan\n"));
    let hog = w.open_app("nethog");
    let peer = w.open_app("netpeer");
    (w, hog, peer)
}
fn v4(ip: [u8; 4], port: u16) -> Vec<u8> {
    let mut b = vec![2, 0];
    b.extend_from_slice(&port.to_be_bytes());
    b.extend_from_slice(&ip);
    b.extend_from_slice(&[0; 8]);
    b
}
fn v6(addr: [u8; 16], port: u16) -> Vec<u8> {
    let mut b = vec![10, 0];
    b.extend_from_slice(&port.to_be_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(&addr);
    b.extend_from_slice(&[0; 4]);
    b
}
fn mapped(ip: [u8; 4]) -> [u8; 16] {
    let mut a = [0u8; 16];
    a[10] = 0xff;
    a[11] = 0xff;
    a[12..].copy_from_slice(&ip);
    a
}
const LOCALHOST6: [u8; 16] = [0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];

#[test]
fn the_resolver_is_bounded_and_a_stale_address_goes_nowhere() {
    // nethog: 300 names get 300 addresses in 198.18.0.0/15; the table keeps
    // 256 an app; an address whose name was dropped is no host at all.
    let (mut w, hog, peer) = phone();
    let (hog_pid, peer_pid) = (w.app(hog).pid(), w.app(peer).pid());
    let n = &mut w.rt.names;
    let mut addrs = Vec::new();
    for k in 0..300 {
        let ip = n.resolve(hog_pid, &format!("host{k}.violet.test"), &mut |_| false).expect("resolved");
        assert!(names::is_stand_in(ip) && ip >> 17 == names::BASE >> 17, "{ip:#x} is outside 198.18.0.0/15");
        addrs.push(ip);
    }
    addrs.sort();
    addrs.dedup();
    assert_eq!(addrs.len(), 300);
    assert_eq!(n.count(hog_pid), names::PER_OWNER);
    // The first names were dropped: their addresses are stale (EHOSTUNREACH), the last still name a host.
    let first = n.resolve(peer_pid, "elsewhere.test", &mut |_| false).unwrap();
    assert!(matches!(n.lookup(hog_pid, addrs[0]), Lookup::Stale));
    assert!(matches!(n.lookup(hog_pid, *addrs.last().unwrap()), Lookup::Name("host299.violet.test")));
    // Another app's address means nothing to this one, and a literal is a literal.
    assert!(matches!(n.lookup(hog_pid, first), Lookup::Stale));
    assert!(matches!(n.lookup(hog_pid, 0x0808_0808), Lookup::Literal));
    // A name that cannot be one is refused; the hog's churn cost the peer nothing.
    assert_eq!(n.resolve(hog_pid, "bad name!", &mut |_| false), Err(names::NXDOMAIN));
    assert_eq!(n.resolve(hog_pid, &"a".repeat(300), &mut |_| false), Err(names::NXDOMAIN));
    assert_eq!(n.count(peer_pid), 1);
    assert!(n.len() <= names::CAP);
    // An app that ends takes its names with it.
    w.rt.end(hog, 0);
    assert_eq!(w.rt.names.count(hog_pid), 0);
}

#[test]
fn one_app_holds_its_share_of_the_slots_and_no_more() {
    // nethog opens sockets until refused: 9 of 32 with the emulator's eight
    // apps (slots.rs `share`), then EMFILE; netpeer still gets its own at once.
    let (mut w, hog, peer) = phone();
    assert_eq!(slots::share(slots::SLOTS, w.rt.app_limit()), 9);
    let mut held = Vec::new();
    let error = loop {
        match w.app(hog).socket(AF_INET, STREAM) {
            Ok(fd) => held.push(fd),
            Err(e) => break e,
        }
    };
    assert_eq!((held.len(), error), (9, slots::EMFILE));
    // A connect that never answers keeps one of them busy: nobody else waits on it.
    let before = clock::now_ns();
    for _ in 0..slots::APP_FLOOR {
        assert!(w.app(peer).socket(AF_INET, STREAM).is_ok(), "netpeer's sockets beside a hog");
    }
    assert!(w.app(peer).socket(AF_INET, DGRAM).is_ok());
    assert_eq!(clock::now_ns(), before, "no call of netpeer's waited");
    // Closing one gives the hog exactly one more.
    assert_eq!(w.app(hog).close(held.pop().unwrap()), Ok(0));
    assert!(w.app(hog).socket(AF_INET, STREAM).is_ok());
    assert_eq!(w.app(hog).socket(AF_INET, STREAM), Err(slots::EMFILE));
    // Every app that may run keeps its floor however many the others take.
    let (mut total, mut apps) = (0, vec![hog, peer]);
    for name in ["netserve", "nethog", "netpeer", "netserve", "nethog"] {
        apps.push(w.open_app(name));
    }
    for &a in &apps {
        let pid = w.app(a).pid();
        let mut mine = w.rt.slots.held(pid);
        while w.app(a).socket(AF_INET, STREAM).is_ok() {
            mine += 1;
        }
        assert!(mine >= slots::APP_FLOOR, "an app was left below its floor");
        total += mine;
    }
    assert!(total <= slots::SLOTS - slots::RESERVED, "the system's reserve was taken: {total}");
}

/// The loopback join of sockets.rs, for these tests: listeners by port, and
/// a connect that goes through sockaddr.rs and loopback.rs's rules.
struct Lo {
    budget: Budget,
    listeners: Vec<(String, u16, Serves, Listener)>,
    /// Owners that are installed apps (sockets.rs `serves` gives them `Standing::Public`); the rest are the image's.
    installed: Vec<&'static str>,
}
impl Lo {
    fn listen(&mut self, owner: &str, manifest: &str, port: u16, system: bool) -> Result<u16, i32> {
        loopback::may_bind(port, system)?;
        let port = if port == 0 { loopback::ephemeral(0, &mut |p| self.listeners.iter().any(|l| l.1 == p)).unwrap() } else { port };
        let standing = if self.installed.contains(&owner) { Standing::Public } else { Standing::System };
        self.listeners.push((owner.to_string(), port, Serves::of(loopback::serve_words(manifest), standing), Listener::new(8)));
        Ok(port)
    }
    /// connect(): Ok(the client's end), or the errno.
    fn connect(&mut self, owner: &str, addr: &[u8], v6: bool, from: u16) -> Result<loopback::End, i32> {
        let (ip, port) = sockaddr::parse(addr, v6)?;
        if !loopback::is_loopback(ip) {
            return Err(ENETUNREACH); // not this test's: the network, through Radio
        }
        let now = clock::now_ns();
        let Some(l) = self.listeners.iter_mut().find(|l| l.1 == port && channels::loopback_stream(Party { owner, pid: 0 }, Party { owner: &l.0, pid: 0 }, l.2, port, loopback::ladybird(owner, true, None)).is_some()) else { return Err(ECONNREFUSED) };
        let (mine, theirs) = self.budget.open(owner)?;
        l.3.offer(theirs, (sockaddr::LOOPBACK, from), now)?;
        Ok(mine)
    }
}

#[test]
fn ordinary_app_tcp_does_not_enter_the_private_model_listener() {
    let mut lo = Lo { budget: Budget::new(), listeners: Vec::new(), installed: vec!["storeapp"] };
    lo.listen("agent", "serve: apps\n", loopback::AGENT_PORT, true).unwrap();
    for owner in ["notes", "agent"] {
        assert_eq!(lo.connect(owner, &v4([127, 0, 0, 1], loopback::AGENT_PORT), false, 57344).err(), Some(ECONNREFUSED));
    }
    assert_eq!(lo.listeners[0].3.waiting(), 0);
    let ordinary = lo.listen("helper", "serve: apps\n", 8080, false).unwrap();
    assert!(lo.connect("notes", &v4([127, 0, 0, 1], ordinary), false, 57344).is_ok());
    // Decision 3: the same words in an installed app's manifest open nothing to another app, the browser included.
    let installed = lo.listen("storeapp", "serve: apps ladybird lan\n", 8081, false).unwrap();
    for owner in ["notes", "ladybird", "home", "agent"] {
        assert_eq!(lo.connect(owner, &v4([127, 0, 0, 1], installed), false, 57344).err(), Some(ECONNREFUSED), "{owner}");
    }
    assert!(lo.connect("storeapp", &v4([127, 0, 0, 1], installed), false, 57344).is_ok(), "its own processes");
    assert!(lo.listeners.last().unwrap().2.lan(), "and the network word is still its own");
}

/// The Agent's page service (apps/open/agent/src/glass.rs, port 7842), under the manifest it ships with.
#[test]
fn the_agents_page_service_answers_ladybird_alone() {
    let manifest = include_str!("../../../apps/open/agent/manifest.txt");
    assert_eq!(loopback::serve_words(manifest), loopback::SERVE_LADYBIRD, "not every app, and not the network");
    let serves = Serves::of(loopback::serve_words(manifest), Standing::System);
    let mut lo = Lo { budget: Budget::new(), listeners: Vec::new(), installed: vec!["storeapp"] };
    lo.listen("agent", manifest, 7842, false).unwrap();
    for owner in ["notes", "browser", "ladybird2", "home", ""] {
        assert_eq!(lo.connect(owner, &v4([127, 0, 0, 1], 7842), false, 57344).err(), Some(ECONNREFUSED), "{owner}: looks closed");
    }
    assert!(lo.connect("ladybird", &v4([127, 0, 0, 1], 7842), false, 57344).is_ok());
    assert!(lo.connect("agent", &v4([127, 0, 0, 1], 7842), false, 57345).is_ok(), "its own");
    // Which app is Ladybird: the image's, or the App Store's from Ladybird's repository. One that was sent over USB, or that the
    // Store has from another repository, only has the name.
    let repo = loopback::LADYBIRD_REPO;
    assert!(include_str!("../../../store/names.json").contains(&format!("\"{repo}\": \"ladybird\"")));
    assert!(loopback::ladybird("ladybird", true, None) && loopback::ladybird("ladybird", false, Some(repo)));
    assert!(!loopback::ladybird("ladybird", false, None) && !loopback::ladybird("ladybird", false, Some(repo + 1)));
    assert!(!loopback::ladybird("notes", true, None) && !loopback::ladybird("notes", false, Some(repo)));
    // Its word opens nothing else: not the model's listener, not a datagram.
    assert!(!loopback::may_reach_tcp(false, serves, loopback::AGENT_PORT, true));
    assert!(!loopback::may_reach(false, serves));
}

#[test]
fn the_sign_in_callback_is_reserved_and_the_browser_must_match() {
    assert!(loopback::may_bind(loopback::AUTH_PORT, false).is_err());
    assert!(loopback::may_bind(loopback::AUTH_PORT, true).is_ok());
    assert!(!loopback::auth_browser("violet-auth", false));
    assert!(!loopback::auth_browser("another", true));
    assert!(loopback::auth_browser("violet-auth", true));
}

#[test]
fn an_app_serves_on_loopback_over_ipv4_and_ipv6() {
    // netserve: a server on the phone's loopback, reached at 127.0.0.1, ::1
    // and ::ffff:127.0.0.1; a refused port; ENETUNREACH for a real IPv6 address.
    let mut lo = Lo { budget: Budget::new(), listeners: Vec::new(), installed: vec!["storeapp"] };
    let port = lo.listen("netserve", "caps: net\nserve: apps\n", 8080, false).unwrap();
    for (addr, six) in [(v4([127, 0, 0, 1], port), false), (v6(LOCALHOST6, port), true), (v6(mapped([127, 0, 0, 1]), port), true), (v4([127, 0, 0, 1], port), true)] {
        let client = lo.connect("netserve", &addr, six, 57344).expect("connects");
        let (server, peer) = lo.listeners[0].3.take().expect("accepted");
        assert_eq!(peer, (sockaddr::LOOPBACK, 57344), "accept reports the client's address");
        assert_eq!(client.write(b"GET / HTTP/1.0\r\n\r\n", 0), Ok(18));
        assert_eq!(server.read(64).unwrap(), b"GET / HTTP/1.0\r\n\r\n");
        assert_eq!(server.write(b"HTTP/1.0 200 OK\r\n\r\nhello", 0), Ok(24));
        assert_eq!(client.read(64).unwrap(), b"HTTP/1.0 200 OK\r\n\r\nhello");
        server.shutdown();
        assert_eq!(client.read(64).unwrap(), b"", "end of stream");
    }
    assert_eq!(lo.connect("netserve", &v4([127, 0, 0, 1], 8081), false, 1).err(), Some(ECONNREFUSED), "nobody listens there");
    // An AF_INET socket takes no AF_INET6 address; a real IPv6 address has no route.
    assert_eq!(sockaddr::parse(&v6(LOCALHOST6, 80), false), Err(sockaddr::EAFNOSUPPORT));
    let real = [0x20, 0x01, 0x0d, 0xb8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1];
    assert_eq!(sockaddr::parse(&v6(real, 80), true), Err(sockaddr::ENETUNREACH));
    assert_eq!(sockaddr::parse(&v6([0; 16], 80), true), Ok((0, 80)), "the dual-stack wildcard");
    // An address reads back in its socket's family.
    let (b, len) = sockaddr::encode((sockaddr::LOOPBACK, 8080), true);
    assert_eq!((len, &b[8..24]), (28, &LOCALHOST6[..]));
    assert_eq!(sockaddr::parse(&b[..len], true), Ok((sockaddr::LOOPBACK, 8080)));
}

#[test]
fn another_app_reaches_a_loopback_server_only_if_its_manifest_serves_apps() {
    let mut lo = Lo { budget: Budget::new(), listeners: Vec::new(), installed: vec!["storeapp"] };
    let private = lo.listen("notes", "caps: net\n", 9000, false).unwrap();
    let public = lo.listen("netserve", "caps: net\nserve: apps\n", 9001, false).unwrap();
    let lan_only = lo.listen("printer", "caps: net\nserve: lan\n", 9002, false).unwrap();
    assert!(lo.connect("notes", &v4([127, 0, 0, 1], private), false, 1).is_ok(), "its own server");
    assert_eq!(lo.connect("probe", &v4([127, 0, 0, 1], private), false, 1).err(), Some(ECONNREFUSED), "looks closed to another app");
    assert!(lo.connect("probe", &v4([127, 0, 0, 1], public), false, 1).is_ok());
    assert_eq!(lo.connect("probe", &v4([127, 0, 0, 1], lan_only), false, 1).err(), Some(ECONNREFUSED));
    assert_eq!(loopback::serve_words("serve: lan apps everything\n"), SERVE_LAN | SERVE_APPS);
    assert_eq!(loopback::serve_words("caps: net\nserving: apps\n# serve: apps\n"), 0);
    // Ports below 1024 are the system's; port 0 gets one from the upper dynamic range.
    assert_eq!(lo.listen("probe", "", 80, false), Err(EACCES));
    assert!(lo.listen("probe", "", 0, false).unwrap() >= loopback::EPHEMERAL);
    // The backlog is bounded: with eight connections waiting, the next is refused.
    let mut waiting = Vec::new();
    for (k, client) in ["a", "b", "c", "d"].iter().cycle().take(loopback::MAX_BACKLOG - lo.listeners[1].3.waiting()).enumerate() {
        waiting.push(lo.connect(client, &v4([127, 0, 0, 1], public), false, 100 + k as u16).expect("room in the backlog"));
    }
    assert_eq!(lo.listeners[1].3.waiting(), loopback::MAX_BACKLOG);
    assert!(lo.connect("e", &v4([127, 0, 0, 1], public), false, 99).is_err());
}

#[test]
fn loopback_pipes_are_budgeted_per_app() {
    // One app cannot take every pipe: APP_PIPES each, MAX_PIPES in all, with a floor kept for the others.
    let budget = Budget::new();
    let mut held = Vec::new();
    let error = loop {
        match budget.open("nethog") {
            Ok(pair) => held.push(pair),
            Err(e) => break e,
        }
    };
    assert_eq!(held.len(), loopback::APP_PIPES);
    assert!(error < 0);
    assert!(budget.open("netpeer").is_ok(), "another app still gets a pipe");
    drop(held);
    assert_eq!(budget.held("nethog"), 0);
    // A full pipe pushes back instead of growing: the writer waits (EAGAIN).
    let (a, b) = budget.open("nethog").unwrap();
    let mut sent = 0;
    while let Ok(n) = a.write(&[7; 4096], 0) {
        sent += n;
    }
    assert_eq!(sent, loopback::CAP);
    assert_eq!(b.read(loopback::CAP).unwrap().len(), loopback::CAP);
    assert!(a.write(b"more", 0).is_ok());
}

#[test]
fn udp_on_loopback_goes_only_to_the_socket_bound_to_the_port() {
    // netserve: UDP on loopback, with the sender's port.
    let bound = (0, 5353);
    assert!(loopback::takes_datagram(bound, None, 5353, 60000));
    assert!(!loopback::takes_datagram(bound, None, 5354, 60000));
    assert!(!loopback::takes_datagram((0, 0), None, 0, 60000), "an unbound socket is no destination");
    assert!(!loopback::takes_datagram((0x0a00_0001, 5353), None, 5353, 60000), "bound to another interface");
    // A connected socket takes only its peer's datagrams, as Linux filters.
    let peer = Some((sockaddr::LOOPBACK, 60000));
    assert!(loopback::takes_datagram(bound, peer, 5353, 60000));
    assert!(!loopback::takes_datagram(bound, peer, 5353, 60001));
}

#[test]
fn only_ipv4_answers_for_a_name() {
    // netserve: AAAA has no records (so programs fall back to A); localhost has both.
    let (mut w, hog, _) = phone();
    let pid = w.app(hog).pid();
    let question = |name: &str, qtype: u16| {
        let mut q = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
        for label in name.split('.') {
            q.push(label.len() as u8);
            q.extend_from_slice(label.as_bytes());
        }
        q.push(0);
        q.extend_from_slice(&qtype.to_be_bytes());
        q.extend_from_slice(&[0, 1]);
        q
    };
    let answers = |reply: &[u8]| u16::from_be_bytes([reply[6], reply[7]]);
    let a = names::answer(&mut w.rt.names, pid, &question("example.test", 1), &mut |_| false).unwrap();
    let aaaa = names::answer(&mut w.rt.names, pid, &question("example.test", 28), &mut |_| false).unwrap();
    assert_eq!((answers(&a), answers(&aaaa)), (1, 0));
    assert_eq!(a[3] & 0xf, 0);
    let ip = u32::from_be_bytes(a[a.len() - 4..].try_into().unwrap());
    assert!(names::is_stand_in(ip));
    let local6 = names::answer(&mut w.rt.names, pid, &question("localhost", 28), &mut |_| false).unwrap();
    assert_eq!(answers(&local6), 1);
    assert_eq!(&local6[local6.len() - 16..], &LOCALHOST6);
    assert!(names::answer(&mut w.rt.names, pid, &[0; 5], &mut |_| false).is_none(), "not a DNS question");
}

#[test]
fn seqpacket_records_truncation_peek_empty_and_eof_are_distinct() {
    use crate::open::seqpacket;
    let budget = Budget::new();
    let (a, b) = seqpacket::pair(&budget, "qa", false).unwrap();
    assert_eq!(b.recv(10, false).err(), Some(-11));
    a.send(b"first", 1).unwrap();
    a.send(b"next", 2).unwrap();
    assert_eq!(b.recv(2, true).unwrap().data, b"fi");
    let truncated = b.recv(2, false).unwrap();
    assert_eq!(truncated.data, b"fi");
    assert_eq!(truncated.length, 5);
    assert!(truncated.truncated());
    assert_eq!(b.recv(20, false).unwrap().data, b"next");
    a.send(b"", 3).unwrap();
    assert_ne!(b.poll() & 1, 0);
    assert_eq!(b.pending(), 0);
    let zero = b.recv(0, false).unwrap();
    assert!(zero.record);
    assert_eq!(zero.length, 0);
    assert_eq!(b.recv(0, false).err(), Some(-11));
    a.send(b"last", 4).unwrap();
    drop(a);
    assert_ne!(b.poll() & 0x10, 0);
    assert_eq!(b.recv(20, false).unwrap().data, b"last");
    assert!(!b.recv(20, false).unwrap().record);
    assert_eq!(b.send(b"x", 5).err(), Some(-32));
    drop(b);
    assert_eq!(budget.live(), 0);
}
#[test]
fn seqpacket_atomic_limits_empty_record_limit_and_shared_budget() {
    use crate::open::seqpacket;
    let budget = Budget::new();
    let (a, b) = seqpacket::pair(&budget, "qa", false).unwrap();
    assert_eq!(budget.held("qa"), 1);
    assert_eq!(a.send(&vec![0; loopback::CAP + 1], 0).err(), Some(-90));
    assert_eq!(b.recv(1, false).err(), Some(-11));
    a.send(&vec![1; loopback::CAP], 0).unwrap();
    assert_eq!(a.poll() & 4, 0);
    assert_eq!(a.send(b"x", 0).err(), Some(-11));
    assert_eq!(
        b.recv(loopback::CAP, false).unwrap().data.len(),
        loopback::CAP
    );
    assert_ne!(a.poll() & 4, 0);
    for _ in 0..seqpacket::MAX_RECORDS {
        a.send(b"", 0).unwrap();
    }
    assert_eq!(a.send(b"", 0).err(), Some(-11));
    assert_eq!(a.poll() & 4, 0);
    b.recv(0, false).unwrap();
    a.send(b"", 0).unwrap();
    let mut held = vec![];
    for _ in 1..loopback::APP_PIPES {
        held.push(budget.open("qa").unwrap());
    }
    assert_eq!(seqpacket::pair(&budget, "qa", false).err(), Some(-24));
    drop(a);
    drop(b);
    assert!(seqpacket::pair(&budget, "qa", false).is_ok());
}
#[test]
fn seqpacket_duplicate_description_lifetime_and_shutdown() {
    use crate::open::seqpacket;
    use std::rc::Rc;
    let budget = Budget::new();
    let (a, b) = seqpacket::pair(&budget, "qa", false).unwrap();
    let a = Rc::new(a);
    let inherited = a.clone();
    drop(a);
    assert_eq!(budget.live(), 1);
    assert_eq!(b.recv(1, false).err(), Some(-11));
    inherited.send(b"before shutdown", 0).unwrap();
    inherited.shutdown(1).unwrap();
    assert_ne!(b.poll() & 1, 0);
    assert_ne!(b.poll() & 0x2000, 0);
    assert_eq!(b.recv(20, false).unwrap().data, b"before shutdown");
    assert!(!b.recv(20, false).unwrap().record);
    assert_eq!(inherited.send(b"x", 0).err(), Some(-32));
    b.send(b"response", 0).unwrap();
    assert_eq!(inherited.recv(20, false).unwrap().data, b"response");
    b.shutdown(0).unwrap();
    assert_eq!(inherited.send(b"x", 0).err(), Some(-32));
    assert_eq!(b.shutdown(3).err(), Some(-22));
    drop(inherited);
    assert_ne!(b.poll() & 0x10, 0);
    drop(b);
    assert_eq!(budget.live(), 0);
}
#[test]
fn seqpacket_vectored_transfer_preserves_one_record_and_copy_failures() {
    use crate::open::seqpacket::{self, Buffer, Memory, MSG_EOR, MSG_PEEK, MSG_TRUNC};
    struct Bytes(Vec<u8>);
    impl Memory for Bytes {
        fn read(&mut self, a: u64, b: &mut [u8]) -> bool {
            let Some(s) = self.0.get(a as usize..(a as usize).saturating_add(b.len())) else {
                return false;
            };
            b.copy_from_slice(s);
            true
        }
        fn write(&mut self, a: u64, b: &[u8]) -> bool {
            let Some(s) = self
                .0
                .get_mut(a as usize..(a as usize).saturating_add(b.len()))
            else {
                return false;
            };
            s.copy_from_slice(b);
            true
        }
    }
    let budget = Budget::new();
    let (a, b) = seqpacket::pair(&budget, "qa", false).unwrap();
    let mut m = Bytes(b"abcXYZ..........".to_vec());
    let v = [
        Buffer {
            address: 0,
            length: 3,
        },
        Buffer {
            address: 3,
            length: 3,
        },
    ];
    assert_eq!(
        seqpacket::transfer(&a, &v, &mut m, true, 0, 0)
            .unwrap()
            .value,
        6
    );
    let bad = [Buffer {
        address: 999,
        length: 1,
    }];
    assert_eq!(
        seqpacket::transfer(&b, &bad, &mut m, false, 0, 0).err(),
        Some(-14)
    );
    assert_eq!(b.pending(), 6);
    let v = [
        Buffer {
            address: 8,
            length: 1,
        },
        Buffer {
            address: 10,
            length: 2,
        },
    ];
    let r = seqpacket::transfer(&b, &v, &mut m, false, MSG_PEEK | MSG_TRUNC, 0).unwrap();
    assert_eq!(r.value, 6);
    assert_eq!(r.flags, MSG_EOR | MSG_TRUNC);
    assert_eq!(&m.0[8..9], b"a");
    assert_eq!(&m.0[10..12], b"bc");
    assert_eq!(b.pending(), 6);
    let r = seqpacket::transfer(&b, &v, &mut m, false, 0, 0).unwrap();
    assert_eq!(r.value, 3);
    assert_eq!(b.recv(1, false).err(), Some(-11));
    assert_eq!(
        seqpacket::transfer(&a, &bad, &mut m, true, 0, 0).err(),
        Some(-14)
    );
    assert_eq!(b.recv(1, false).err(), Some(-11));
    assert_eq!(
        seqpacket::transfer(&a, &[], &mut m, true, 0x8000_0000, 0).err(),
        Some(-95)
    );
}
