//! The Bluetooth service (component 23, AArch64): the shipped server.rs
//! behind the Open Runtime's shipped btremote.rs (crate::btservice), over
//! the fake controller and remote hosts (crate::bluetooth), with the
//! shipped Display asked for the pairing prompt on the service's own badge.
//! The boundary: the Open Runtime maps no HCI page and runs no host; a
//! pairing is asked and answered between the service and Display only, and
//! nothing the Open Runtime sends answers it; apps' pairing, GATT and raw
//! HCI traffic go through the forwarded calls, each client only for the
//! app it was opened for; the bond store goes through the Open Runtime's
//! file system and back only sealed with Storage's key, and a store the
//! service did not seal (or an older one) is not loaded; a fault restarts
//! the service alone, resets the controller at once and takes its prompt
//! down.
use crate::bluetooth::Air;
use crate::btservice::btremote::{btlink, hci};
use crate::btservice::{self, ask, lines, proto, run_ms, Disk, Svc};
use crate::open::bluetooth::bt::text::Addr;
use crate::open::sysui::{Mode, CAP_PAIR};
use crate::protocol::*;
use crate::world::*;
use std::cell::RefCell;
use std::rc::Rc;

const MAC: &str = "d0:01:02:03:04:05/p";
const SVC: &str = "f47b5e2d-4a9e-4c5a-9b3f-8e1d2c3a4b5c";
const CHR: &str = "a1b2c3d4-e5f6-4a5b-8c9d-0e1f2a3b4c5d";

fn addr(s: &str) -> Addr {
    Addr::parse(s).unwrap()
}
fn number_after(line: &str, k: usize) -> u16 {
    line.split(' ').nth(k).unwrap().parse().unwrap()
}
fn pid(w: &World, i: usize) -> u32 {
    w.rt.apps[i].as_ref().unwrap().pid
}
fn first(heard: &[String], head: &str) -> Option<String> {
    heard.iter().find(|l| l.starts_with(head)).cloned()
}

/// A phone whose Display takes the pairing prompt from the Bluetooth
/// service (as the AArch64 build's, cfg bt_service), Settings in front, and
/// the service with a computer advertising on its air. The service has
/// read the (empty) bond store.
fn phone() -> (World, usize, Rc<RefCell<Svc>>, Disk) {
    let mut w = World::boot(Image::new());
    crate::display::with(|d, _| d.pair_by = crate::display::server::BLUETOOTH);
    let settings = w.open_app("settings");
    w.settle();
    let mut air = Air::new();
    air.add(addr(MAC), &["advertise Mac"]);
    let s = btservice::service(air, true);
    let mut disk = Disk::default();
    run_ms(&s, &mut disk, 50);
    assert!(s.borrow().server.svc.loaded(), "the service read the bond store through the Open Runtime");
    assert_eq!(w.logged("bluetooth: no bond store yet; it is sealed with Storage's key"), 1);
    (w, settings, s, disk)
}

/// Settings asks to pair with the computer: the service's prompt is up on Display.
fn settings_pairs(w: &mut World, settings: usize, s: &Rc<RefCell<Svc>>, disk: &mut Disk) -> u8 {
    let c = btlink::open(pid(w, settings), true, b"settings").expect("a place for Settings");
    // The host starts once something needs it (its first client).
    run_ms(s, disk, 50);
    btlink::write(c, b"scan on\n");
    run_ms(s, disk, 300);
    btlink::write(c, format!("pair {MAC}\n").as_bytes());
    run_ms(s, disk, 200);
    c
}

#[test]
fn the_open_runtime_maps_no_hci_page_and_runs_no_host_on_aarch64() {
    let read = |p: &str| std::fs::read_to_string(p).unwrap();
    let m = read("runtime/open/mod.rs");
    // The HCI transport, the multiplexer and the host are compiled into the
    // Open Runtime on AArch32 only; on AArch64 btremote.rs stands in their names.
    for module in ["pub mod hci;", "pub mod bluetooth;", "pub mod btlink;"] {
        let at = m.find(module).unwrap_or_else(|| panic!("{module}"));
        assert!(m[..at].trim_end().ends_with("#[cfg(not(target_arch = \"aarch64\"))]"), "{module} is AArch32's");
    }
    assert!(m.contains("#[cfg(target_arch = \"aarch64\")]\npub use btremote::{btlink, hci};"));
    let remote = read("runtime/open/btremote.rs");
    assert!(!remote.contains("0x0944") && !remote.contains("hcimux") && !remote.contains("services/bluetooth/mod.rs"), "btremote.rs reaches no HCI page and holds no host");
    // The supervisor maps the HCI pages to the Bluetooth service, and on
    // AArch64 to nobody else, on the handset (open_runtime) and in QEMU (the rows).
    let sup = read("system/supervisor/supervisor.c");
    assert!(sup.contains("return procs[BT].task.pd ? &procs[BT].task : VM_AARCH64 ? 0 : open;"));
    assert!(sup.contains("if (i < 2 && hci) map_shared(frame, hci, BT_HCI + i * PAGE, seL4_AllRights);"));
    assert!(sup.contains("if (d.id == OPEN_RT && bt_page(d.va)) t = bt_task(t);"));
    assert!(sup.contains("if (VM_AARCH64 && found[OPEN_RT] && !found[BT])"));
    // The service's Display capability is its own badge's.
    assert!(sup.contains("grant(&procs[BT].task, BT_SLOT_DISPLAY, procs[DISPLAY].ep, BT, false);"));
    assert_eq!(proto::CAP_PAIR, CAP_PAIR, "proto.rs names Display's pairing prompt");
}

#[test]
fn a_pairing_is_asked_by_the_service_and_answered_to_it_alone() {
    let (mut w, settings, s, mut disk) = phone();
    let c = settings_pairs(&mut w, settings, &s, &mut disk);
    let asked = s.borrow().server.svc.host.ask.clone().unwrap_or_else(|| panic!("the host asks: {:?} {}", lines(c), w.log()));
    assert_eq!(w.logged("bluetooth: pairing prompt on the trusted UI"), 1);
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    let digits = format!("{:06}", asked.digits.unwrap());
    let shown = crate::display::with(|d, _| d.ui.prompt).expect("Display shows it");
    assert_eq!((shown.cap, shown.by, shown.pid), (CAP_PAIR, crate::display::server::BLUETOOTH, pid(&w, settings)));
    assert_eq!(&shown.code, digits.as_bytes());
    assert_eq!(&shown.title[..3], b"Mac");

    // What a compromised Open Runtime can send. A pairing prompt of its own: refused.
    let text = crate::open::bluetooth::prompt_text("Mac", asked.method, asked.digits);
    assert_eq!(crate::open::trusted_ui::prompt(pid(&w, settings), CAP_PAIR, &text).op, DENIED);
    // Withdrawing the service's: not its to withdraw.
    crate::open::trusted_ui::call(Message::new(EXECUTE, SCREEN_PROMPT, 0).with_arg(pid(&w, settings)));
    crate::open::trusted_ui::call(Message::new(EXECUTE, SCREEN_PROMPT, 0));
    assert!(crate::display::with(|d, _| d.ui.prompt).is_some_and(|p| p.by == crate::display::server::BLUETOOTH));
    // The service takes no answer from it: there is no such request, and
    // no line of /dev/violet/bluetooth answers a pairing.
    for op in [0x20, 0x40, 0x7e] {
        assert_eq!(proto::result(&ask_raw(op, pid(&w, settings), 1)), Err(proto::EINVAL));
    }
    btlink::write(c, b"yes\npair-ok\naccept\n");
    // A bond store handed in again (to plant a key) is not taken by a running host.
    btlink::write(c, b"bonds\n");
    run_ms(&s, &mut disk, 50);
    let bonds_before = s.borrow().server.svc.host.bonds.len();
    let n = btservice::btremote::host::with(|l| {
        let b = b"violet-bt 1\n";
        l.window()[..b.len()].copy_from_slice(b);
        b.len() as u32
    });
    assert_eq!(proto::result(&ask(proto::STORE_GIVE, 0, 0, n)), Ok(0));
    run_ms(&s, &mut disk, 50);
    assert_eq!(s.borrow().server.svc.host.bonds.len(), bonds_before);
    assert!(s.borrow().server.svc.host.ask.is_some(), "still waiting for the user");
    let heard = lines(c);
    assert!(first(&heard, "paired").is_none() && first(&heard, "pair-failed").is_none(), "{heard:?}");

    // The user taps PAIR on Display: the answer goes to the service, never
    // to the Open Runtime, and the pairing completes.
    let seen = crate::open::trusted_ui::with(|t| t.answers);
    w.answer_prompt(true);
    assert_eq!(crate::open::trusted_ui::with(|t| t.answers), seen, "Display handed the Open Runtime no answer");
    assert_eq!(w.mode(), Mode::App);
    run_ms(&s, &mut disk, 300);
    assert_eq!(w.logged("bluetooth: pairing confirmed on the trusted UI"), 1);
    let heard = lines(c);
    assert_eq!(first(&heard, "paired"), Some(format!("paired {MAC}")), "{heard:?}");
    assert_eq!(w.logged(&format!("bluetooth: paired {MAC}")), 1, "the host's log line, through the Open Runtime's log");
    // The bond went to /data through the Open Runtime, sealed, and Settings sees it.
    assert!(disk.opened().is_some_and(|b| b.contains(MAC)));
    assert!(!String::from_utf8_lossy(disk.0.as_ref().unwrap()).contains(MAC), "the Open Runtime holds no readable bond");
    assert_eq!(btlink::status(), (true, 1));
    // Another app's request about Settings' client: refused.
    let theirs = ask_raw(proto::BT_WRITE, pid(&w, settings) + 1, 0);
    assert_eq!(proto::result(&theirs), Err(proto::EBADF));
}

/// A raw request about client 0 with `value`.
fn ask_raw(op: u32, owner: u32, value: u32) -> Message {
    ask(op, owner, value, 0)
}

#[test]
fn bitchat_style_gatt_and_raw_hci_go_through_the_forwarded_calls() {
    let mut w = World::boot(Image::new().app("bitchat", "caps: hci net bluetooth"));
    crate::display::with(|d, _| d.pair_by = crate::display::server::BLUETOOTH);
    let chat = w.open_app("bitchat");
    w.settle();
    let mut air = Air::new();
    air.add(addr("c4:11:22:33:44:55/r"), &["advertise Peer"]);
    let s = btservice::service(air, true);
    let mut disk = Disk::default();
    run_ms(&s, &mut disk, 50);
    let me = pid(&w, chat);

    // Raw HCI, as bitchat uses it: a command answered, then a scan that
    // hears the room's advertiser.
    let h = hci::open(me, b"bitchat", true).expect("an HCI place");
    run_ms(&s, &mut disk, 20);
    assert!(hci::up() && hci::writable(h));
    hci::send(h, &[1, 0x01, 0x10, 0]).unwrap();
    let mut got = Vec::new();
    for _ in 0..20 {
        while let Some(p) = hci::take(h, 300) {
            got.push(p);
        }
        run_ms(&s, &mut disk, 10);
    }
    assert!(got.iter().any(|p| p[..2] == [4, 0x0e] && p[4..6] == [0x01, 0x10]), "Read Local Version answered: {got:?}");
    // The event masks (bitchat unmasks LE Meta and the LE events it uses), then the scan.
    hci::send(h, &[1, 0x01, 0x0c, 8, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0x3f]).unwrap();
    hci::send(h, &[1, 0x01, 0x20, 8, 0x1f, 0, 0, 0, 0, 0, 0, 0]).unwrap();
    hci::send(h, &[1, 0x0b, 0x20, 7, 1, 0x10, 0, 0x10, 0, 0, 0]).unwrap();
    hci::send(h, &[1, 0x0c, 0x20, 2, 1, 0]).unwrap();
    let mut reports = 0;
    for _ in 0..30 {
        run_ms(&s, &mut disk, 10);
        while let Some(p) = hci::take(h, 300) {
            reports += (p[..2] == [4, 0x3e] && p[3] == 0x02) as u32;
        }
    }
    assert!(reports > 0, "the advertiser's reports reach the raw client");
    // Another owner's request about this client: refused, nothing taken.
    let theirs = ask(proto::HCI_TAKE, me + 1, 0, 300);
    assert_eq!(proto::result(&theirs), Err(proto::EBADF));
    hci::close(h);
    assert!(!hci::is_open());

    // GATT over /dev/violet/bluetooth: the app serves a characteristic and
    // advertises; a peer (the Mac's bitchat peer) connects, writes and is
    // notified; then it pairs for an encrypted read, confirmed on Display.
    let c = btlink::open(me, false, b"bitchat").expect("a Bluetooth place");
    run_ms(&s, &mut disk, 50);
    btlink::write(c, format!("service {SVC}\nchar {CHR} rwN\nchar 2a19 r encrypted\n").as_bytes());
    run_ms(&s, &mut disk, 20);
    let heard = lines(c);
    let value = number_after(&first(&heard, &format!("char {CHR}")).unwrap(), 2);
    let secret = number_after(&first(&heard, "char 2a19").unwrap(), 2);
    btlink::write(c, format!("set {secret} 64\nadvertise VioletOS {SVC}\n").as_bytes());
    run_ms(&s, &mut disk, 20);
    assert!(first(&lines(c), "advertising on").is_some());
    let mac = {
        let mut sv = s.borrow_mut();
        sv.server.b.air.add(addr("5a:00:00:00:00:02/r"), &["connect 00:00:46:76:63:01/p"])
    };
    run_ms(&s, &mut disk, 50);
    let mut heard = lines(c);
    let link = number_after(&first(&heard, "connected").expect("the peer connects"), 1);
    let theirs = {
        let sv = s.borrow();
        number_after(sv.server.b.air.remotes[mac].heard.iter().find(|l| l.starts_with("connected")).unwrap(), 1)
    };
    s.borrow_mut().server.b.air.remote_line(mac, &format!("write {theirs} {value} 6869"));
    run_ms(&s, &mut disk, 50);
    heard.extend(lines(c));
    assert_eq!(first(&heard, "write "), Some(format!("write {link} {value} 6869")), "{heard:?}");
    s.borrow_mut().server.b.air.remote_line(mac, &format!("discover {theirs}"));
    run_ms(&s, &mut disk, 100);
    s.borrow_mut().server.b.air.remote_line(mac, &format!("subscribe {theirs} {value} notify"));
    run_ms(&s, &mut disk, 50);
    btlink::write(c, format!("notify {link} {value} 6f6b\n").as_bytes());
    run_ms(&s, &mut disk, 50);
    assert!(s.borrow().server.b.air.remotes[mac].heard.iter().any(|l| l == &format!("notified {theirs} {value} 6f6b")), "{:?}", s.borrow().server.b.air.remotes[mac].heard);
    // The encrypted characteristic: the peer pairs, the user confirms on Display.
    s.borrow_mut().server.b.air.remote_line(mac, &format!("secure {theirs}"));
    run_ms(&s, &mut disk, 100);
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);
    w.answer_prompt(true);
    run_ms(&s, &mut disk, 200);
    assert!(first(&lines(c), "encrypted").is_some_and(|l| l.ends_with(" 1")));
    s.borrow_mut().server.b.air.remote_line(mac, &format!("read {theirs} {secret}"));
    run_ms(&s, &mut disk, 50);
    assert!(s.borrow().server.b.air.remotes[mac].heard.iter().any(|l| l == &format!("value {theirs} {secret} 64")));
    assert!(disk.opened().is_some_and(|b| b.contains("5a:00:00:00:00:02/r")));
}

#[test]
fn the_services_prompt_follows_displays_rules() {
    // The screen off: refused at once.
    let (mut w, settings, s, mut disk) = phone();
    crate::open::trusted_ui::screen_off();
    let c = settings_pairs(&mut w, settings, &s, &mut disk);
    run_ms(&s, &mut disk, 50);
    assert!(first(&lines(c), "pair-failed").is_some());
    assert_eq!(w.logged("bluetooth: pairing refused: the trusted UI cannot ask now"), 1);
    crate::open::trusted_ui::screen_on();
    w.settle();

    // A consent prompt up: the pairing waits, then shows over that app...
    w.install("asker", "caps: mic");
    let asker = w.open_app("asker");
    assert_eq!(w.app(asker).sys("consent mic"), "pending");
    w.settle();
    // The computer advertises again (its link to the refused pairing went).
    s.borrow_mut().server.b.air.remote_line(0, "advertise Mac");
    btlink::write(c, format!("pair {MAC}\n").as_bytes());
    run_ms(&s, &mut disk, 300);
    assert!(s.borrow().server.svc.host.ask.is_some());
    assert!(first(&lines(c), "pair-failed").is_none());
    assert_eq!(w.logged("bluetooth: pairing prompt on the trusted UI"), 0);
    w.answer_prompt(false);
    run_ms(&s, &mut disk, 50);
    assert_eq!(w.logged("bluetooth: pairing prompt on the trusted UI"), 1);
    assert!(crate::display::with(|d, _| d.ui.prompt).is_some_and(|p| p.cap == CAP_PAIR && p.pid == pid(&w, asker)));
    // ...and the app leaves the front: Display takes it down, the pairing fails.
    w.front(Some(settings));
    run_ms(&s, &mut disk, 50);
    assert_eq!(w.logged("bluetooth: pairing prompt withdrawn by Display"), 1);
    assert!(first(&lines(c), "pair-failed").is_some());
    w.settle();
    assert_eq!(w.mode(), Mode::App);
}

#[test]
fn a_fault_in_the_bluetooth_service_restarts_it_alone() {
    let (mut w, settings, s, mut disk) = phone();
    let c = settings_pairs(&mut w, settings, &s, &mut disk);
    w.answer_prompt(true);
    run_ms(&s, &mut disk, 300);
    assert_eq!(btlink::status(), (true, 1));
    let h = hci::open(pid(&w, settings), b"settings", true).unwrap();
    lines(c);
    // A second computer's pairing is up on Display when the service faults.
    s.borrow_mut().server.b.air.add(addr("d0:01:02:03:04:06/p"), &["advertise Mac2"]);
    run_ms(&s, &mut disk, 300);
    btlink::write(c, b"pair d0:01:02:03:04:06/p\n");
    run_ms(&s, &mut disk, 200);
    w.settle();
    assert_eq!(w.mode(), Mode::Prompt);

    // The service faults on Settings' next request: that call fails, the
    // supervisor starts the service again, the Open Runtime says so.
    s.borrow_mut().fault_next = true;
    btlink::write(c, b"status\n");
    assert_eq!(w.logged("bluetooth: the Bluetooth service faulted and was started again (1 since boot)"), 1);
    // The new start took the old one's prompt down (no pairing it could answer).
    assert!(crate::display::with(|d, _| d.ui.prompt).is_none());
    w.settle();
    assert_eq!(w.mode(), Mode::App);
    // Its devices end: readable, and a read is the end of the file.
    assert!(btlink::readable(c) && hci::readable(h));
    assert_eq!(btlink::read(c, 100), Some(Vec::new()));
    assert_eq!(hci::take(h, 100), Some(Vec::new()));
    assert!(hci::send(h, &[1, 0x01, 0x10, 0]).is_err());
    // The next passes give the new host the bond store again.
    run_ms(&s, &mut disk, 100);
    assert!(s.borrow().server.svc.loaded());
    assert_eq!(btlink::status().1, 1, "the bond came back, sealed, through the Open Runtime");
    assert_eq!(w.logged("bluetooth: bond store opened with Storage's key (generation "), 1);
    // Settings opens it again and works; closing the old handle touches nothing of the new.
    let c2 = btlink::open(pid(&w, settings), true, b"settings").unwrap();
    btlink::close(c);
    hci::close(h);
    btlink::write(c2, b"bonds\n");
    run_ms(&s, &mut disk, 20);
    assert!(first(&lines(c2), &format!("bond {MAC}")).is_some());
    // The rest of the phone went on: the Open Runtime's apps and Display.
    assert!(w.running(settings));
    assert_eq!(w.mode(), Mode::App);
}

/// The service's sealing key is Storage's (mount.rs `derived`): none before
/// the volume opens, the same for the same root key, another for another.
#[test]
fn the_sealing_key_is_storages_and_not_before_data_opens() {
    use crate::storage::{crypt, mount};
    let mut m = mount::Mount::new();
    m.set_root(mount::Root::Given(crate::storage::root_key()));
    assert_eq!(m.derived(mount::BLUETOOTH_SEAL), None, "nothing before the volume opens");
    let w = World::boot(Image::new());
    let key = crate::storage::bluetooth_key().expect("the World's /data is open");
    assert_eq!(key, crypt::hmac(crate::storage::root_key().expose(), &[mount::BLUETOOTH_SEAL]));
    assert_ne!(key, crypt::hmac(crate::storage::root_key().expose(), &[b"violet sentinel seal v1"]));
    drop(w);
}

#[test]
fn the_bond_store_is_sealed_and_a_planted_or_older_one_is_not_loaded() {
    let (mut w, settings, s, mut disk) = phone();
    let c = settings_pairs(&mut w, settings, &s, &mut disk);
    w.answer_prompt(true);
    run_ms(&s, &mut disk, 300);
    assert_eq!(btlink::status(), (true, 1));
    let bonded = disk.clone();
    let plain = bonded.opened().expect("sealed with Storage's key");
    let store = plain.split_once('\n').unwrap().1.to_string();
    assert!(plain.starts_with("g ") && store.starts_with("violet-bt 1\n") && store.contains(MAC));
    // Settings forgets the computer: a newer store.
    btlink::write(c, format!("forget {MAC}\n").as_bytes());
    run_ms(&s, &mut disk, 50);
    assert_eq!(btlink::status(), (true, 0));
    let refused = "bluetooth: the bond store was not sealed by this phone's Bluetooth service, or is older than one it has seen: no bonds loaded";

    // What a compromised Open Runtime could hand the next start (here after
    // a fault): the older store that still had the bond, the host's own
    // text with that bond, and the same sealed under another key. None is loaded.
    let other = crate::btservice::server::seal(&[7; 32], 99, store.as_bytes());
    for (n, planted) in [bonded.0.clone().unwrap(), store.clone().into_bytes(), other].into_iter().enumerate() {
        disk.0 = Some(planted);
        s.borrow_mut().fault_next = true;
        assert_eq!(btlink::boot(), None, "the request it faulted on");
        assert!(!s.borrow().server.b.prompt_up, "no prompt up, so Display was not called");
        run_ms(&s, &mut disk, 100);
        assert!(s.borrow().server.svc.loaded());
        assert_eq!(w.logged(refused), n + 1);
        assert_eq!(btlink::status().1, 0, "no bond planted ({n})");
        assert!(s.borrow().server.svc.host.bonds.is_empty());
    }
    // The computer, which still holds the key of the old bond, comes back:
    // the phone has no bond for it, so its link is not encrypted with that
    // key and nothing is bonded without the user.
    let c2 = btlink::open(pid(&w, settings), true, b"settings").unwrap();
    btlink::close(c);
    run_ms(&s, &mut disk, 50);
    s.borrow_mut().server.b.air.remote_line(0, "advertise Mac");
    btlink::write(c2, b"scan on\n");
    run_ms(&s, &mut disk, 300);
    btlink::write(c2, format!("pair {MAC}\n").as_bytes());
    run_ms(&s, &mut disk, 300);
    let heard = lines(c2);
    assert!(first(&heard, "paired").is_none() && first(&heard, "encrypted").is_none(), "{heard:?}");
    assert_eq!(btlink::status().1, 0);
    assert!(disk.opened().is_some_and(|b| !b.contains(MAC)));
}

/// Moto G Play 2024's controller is off until it is asked for, and nothing
/// opens a multiplexer to one that is off: the service asks first, and lets
/// go of it once nothing needs it.
#[test]
fn a_controller_that_is_off_until_asked_for_is_asked_for() {
    let (w, settings, s, mut disk) = phone();
    s.borrow_mut().server.b.on_demand = true;
    s.borrow_mut().server.b.air.on = false;
    run_ms(&s, &mut disk, 600);
    assert!(!s.borrow().server.b.air.on, "nobody needs it");
    let c = btlink::open(pid(&w, settings), true, b"settings").expect("a place for Settings");
    run_ms(&s, &mut disk, 600);
    assert!(s.borrow().server.b.air.on);
    btlink::write(c, b"status\n");
    run_ms(&s, &mut disk, 50);
    assert!(first(&lines(c), "status ready").is_some());
    btlink::close(c);
    run_ms(&s, &mut disk, 600);
    assert!(!s.borrow().server.b.air.on, "let go");
}

/// hci.rs itself, over its two pages: after a fault the service resets the
/// controller at once (whatever the old multiplexer left running), drops
/// the power request, and opens no multiplexer until the reset is answered.
#[test]
fn the_controller_is_reset_at_once_after_a_fault() {
    use crate::btservice::{hci, sys};
    let page = hci::pages::base() as *mut u32;
    let word = |i: usize| unsafe { page.add(i).read() };
    let set = |i: usize, v: u32| unsafe { page.add(i).write(v) };
    let tx = |at: u32| unsafe { (page as *const u8).add(2048 + (at % 2048) as usize).read() };
    let event = |bytes: &[u8]| {
        let head = word(6);
        for (k, b) in bytes.iter().enumerate() {
            unsafe { (page as *mut u8).add(4096 + ((head as usize + k) % 4096)).write(*b) };
        }
        set(6, head + bytes.len() as u32);
    };
    // The service asks for a controller that is off (hci.rs `power`).
    hci::power(true);
    assert_eq!(word(3), 1);
    hci::power(false);
    assert_eq!(word(3), 0);
    // Radio has the controller on ("HCI1", ON).
    set(0, 0x3149_4348);
    set(1, 2);
    let c = hci::open(7, b"bitchat", true).expect("a place");
    assert_eq!(word(3), 1, "the power request");
    hci::power(false);
    assert_eq!(word(3), 1, "an open multiplexer keeps it");
    // The app advertises (LE Set Advertising Enable), then the service faults.
    let _ = hci::send(c, &[1, 0x0a, 0x20, 1, 1]);
    sys::advance_ms(5);
    hci::tick();
    let before = word(4);
    hci::restart();
    assert_eq!(word(3), 0, "no power request without a multiplexer");
    assert_eq!(word(4), before + 4, "HCI Reset written at once");
    assert_eq!((0..4).map(|k| tx(before + k)).collect::<Vec<_>>(), [1, 0x03, 0x0c, 0]);
    assert_eq!(hci::clients(), 0);
    // Nothing opens while the reset is unanswered; an event for no one is dropped.
    event(&[4, 0x0e, 4, 1, 0x0a, 0x20, 0]);
    hci::tick();
    assert!(hci::open(7, b"bitchat", true).is_none());
    assert_eq!(word(4), before + 4, "nothing more was sent");
    // The controller answers the reset: the next multiplexer opens.
    event(&[4, 0x0e, 4, 1, 0x03, 0x0c, 0]);
    hci::tick();
    let c = hci::open(7, b"bitchat", true).expect("opens once the reset is answered");
    assert_eq!(word(3), 1);
    hci::close(c);
    // A reset nobody answers holds the next one back for a second at most.
    hci::restart();
    assert!(hci::open(7, b"bitchat", true).is_none());
    sys::advance_ms(1000);
    assert!(hci::open(7, b"bitchat", true).is_some());
}
