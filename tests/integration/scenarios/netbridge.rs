//! The network bridge (component 28, services/net): open apps' sockets and
//! the resolver out of the Open Runtime, on AArch64. The shipped bridge
//! (server.rs over net.rs) and the shipped Open Runtime side (netlink.rs)
//! through an in-memory link, a stand-in Radio on the socket pages.
//!
//! What the split is for: the Open Runtime maps no socket page and keeps no
//! resolver table; whatever it asks, a request about a slot is served only
//! for the owner the slot was opened for, so one app's calls are confined
//! to its own sockets; and the sockets and names work as they did.
use crate::kernel::clock;
use crate::netbridge::{ask, bridge, names, net, netlink, proto, radio};

const A: u32 = 101;
const B: u32 = 102;

/// A DNS question for `name`'s A record.
fn question(name: &str) -> Vec<u8> {
    let mut q = vec![0x12, 0x34, 1, 0, 0, 1, 0, 0, 0, 0, 0, 0];
    for label in name.split('.') {
        q.push(label.len() as u8);
        q.extend_from_slice(label.as_bytes());
    }
    q.extend_from_slice(&[0, 0, 1, 0, 1]);
    q
}
fn address_of(answer: &[u8]) -> u32 {
    u32::from_be_bytes(answer[answer.len() - 4..].try_into().unwrap())
}
fn none() -> names::Live {
    names::Live { addresses: vec![], all: false }
}

#[test]
fn a_name_resolved_connected_and_echoed_through_the_bridge() {
    let _b = bridge(1, 32);
    let mut n = netlink::Net::new(true);
    assert_eq!(n.online(), 1);
    // The question goes to the bridge's resolver: a stand-in address.
    let answer = n.answer_dns(A, &question("example.com"), &none()).expect("an answer");
    let ip = address_of(&answer);
    assert!(names::is_stand_in(ip));
    assert_eq!(n.host_of(A, ip).as_deref(), Some("example.com"));
    // Another app has no name behind that address.
    assert_eq!(n.host_of(B, ip), None);
    // A connect to it hands Radio the name, under the app's pid.
    let s = n.connect_for(A, 12, ip, 443).expect("a slot");
    assert!(netlink::in_use(s) && netlink::owner(s) == Some(A));
    assert_eq!(n.state(s).0, net::CONNECTING, "nothing is open before Radio takes the command");
    radio::pass();
    netlink::linger_tick(clock::now_ns()); // the next pass of the runtime's loop
    assert_eq!((radio::name(s), radio::owner(s), radio::command(s)), ("example.com".to_string(), A, net::CMD_CONNECT));
    assert_eq!(n.state(s).0, net::OPEN);
    assert_eq!(n.send(s, b"hello bridge"), 12);
    radio::pass();
    netlink::linger_tick(clock::now_ns());
    assert_eq!(n.rx_ready(s), 12);
    assert_eq!(n.recv(s, 64), b"hello bridge");
    // Closed with nothing left to send: the slot is free at once.
    netlink::close(s);
    assert!(!netlink::in_use(s) && !net::in_use(s));
    radio::pass();
    assert_eq!(radio::command(s), net::CMD_CLOSE);
}

#[test]
fn a_request_about_a_slot_is_served_only_for_its_owner() {
    let _b = bridge(1, 32);
    let mut n = netlink::Net::new(true);
    let a = n.connect_for(A, 12, 0x0a00_0001, 80).unwrap();
    let b = n.connect_for(B, 12, 0x0a00_0002, 80).unwrap();
    let listener = n.listen_for(B, 12, 8080, 4).unwrap();
    radio::pass();
    // An Open Runtime that names app A as the owner of B's slots, as a bug
    // in its descriptor tables could: every request is refused.
    for (op, arg) in [(proto::STATUS, 0), (proto::SEND, 4), (proto::RECV, 64), (proto::SEND_DATAGRAM, 4), (proto::RECV_DATAGRAM, 0), (proto::SHUTDOWN, 0), (proto::CLOSE, 0)] {
        let r = ask(op, A, b as u32, arg, &[0x0a00_0002, 80, A]);
        assert_eq!(r.op as i32, proto::EBADF, "request {op} about B's slot as A");
    }
    // Nor may A take a connection waiting on B's listener.
    let r = ask(proto::OPEN, A, net::CMD_ACCEPT, 12, &[0, listener as u32, 0]);
    assert_eq!(r.op as i32, proto::EBADF);
    // A slot past the table, or one nobody holds, is no one's.
    assert_eq!(ask(proto::STATUS, A, 40, 0, &[]).op as i32, proto::EBADF);
    assert_eq!(ask(proto::SEND, A, 31, 4, &[]).op as i32, proto::EBADF);
    assert!(net::in_use(b) && net::owner(b) == Some(B), "B's slot was touched");
    // A's own slot answers, and RELEASE ends A's slots only.
    assert_eq!(ask(proto::STATUS, A, a as u32, 0, &[]).op, 0);
    assert_eq!(ask(proto::RELEASE, A, 0, 0, &[]).op, 0);
    assert!(!net::in_use(a));
    assert!(net::in_use(b) && net::in_use(listener));
    // A closed slot is not served again under its old owner, nor once
    // another owner has it.
    netlink::close(b);
    radio::pass();
    assert!(!net::in_use(b));
    assert_eq!(ask(proto::STATUS, B, b as u32, 0, &[]).op as i32, proto::EBADF);
    let reused = (0..3).map(|k| n.connect_for(A, 12, 0x0a00_0010 + k, 80).unwrap()).find(|&s| s == b);
    assert_eq!(reused, Some(b), "the slot was not taken again");
    assert_eq!(ask(proto::STATUS, B, b as u32, 0, &[]).op as i32, proto::EBADF);
    assert_eq!(ask(proto::CLOSE, B, b as u32, 0, &[]).op as i32, proto::EBADF);
    assert!(net::owner(b) == Some(A));
}

#[test]
fn the_resolver_never_gives_a_live_address_to_another_name() {
    let _b = bridge(1, 32);
    let mut n = netlink::Net::new(true);
    let first = address_of(&n.answer_dns(A, &question("one.example"), &none()).unwrap());
    // Fill A's share of names while `first` is held by a socket: it is
    // never evicted or handed to another name.
    let live = names::Live { addresses: vec![first], all: false };
    for k in 0..names::PER_OWNER + 8 {
        let ip = address_of(&n.answer_dns(A, &question(&format!("n{k}.example")), &live).unwrap());
        assert_ne!(ip, first, "a live address went to n{k}.example");
    }
    assert_eq!(n.host_of(A, first).as_deref(), Some("one.example"));
    // With every address counted live (a socket the runtime could not look
    // at), a full table refuses instead of evicting.
    let all = names::Live { addresses: vec![], all: true };
    let refused = n.answer_dns(A, &question("more.example"), &all).unwrap();
    assert_eq!(refused[3] & 0xf, names::SERVFAIL);
    // The app ends: its names go.
    n.forget(A);
    assert_eq!(n.host_of(A, first), None);
}

#[test]
fn a_close_with_bytes_unsent_lingers_in_the_bridge_until_they_go() {
    let _b = bridge(1, 32);
    let mut n = netlink::Net::new(true);
    let s = n.connect_for(A, 12, 0x0a00_0001, 80).unwrap();
    radio::pass();
    netlink::linger_tick(clock::now_ns());
    assert_eq!(n.send(s, b"last words"), 10);
    netlink::close(s);
    // The runtime's descriptor is gone; the bridge keeps the slot to deliver.
    assert!(!netlink::in_use(s));
    assert!(net::in_use(s), "a close dropped bytes the app had sent");
    radio::pass(); // Radio sends them
    netlink::linger_tick(clock::now_ns()); // the loop's next pass asks the bridge to finish
    assert!(!net::in_use(s));
    radio::pass();
    assert_eq!(radio::command(s), net::CMD_CLOSE);
}

#[test]
fn the_open_runtime_maps_no_socket_page_on_aarch64() {
    // Its sockets go to the bridge: on AArch64 net is netlink.rs, which
    // names no page of the socket window, and the supervisor maps the
    // window to the bridge whenever it runs, Bluetooth pages aside.
    let runtime = include_str!("../../../runtime/open/mod.rs");
    assert!(runtime.contains("#[cfg_attr(target_arch = \"aarch64\", path = \"netlink.rs\")]\npub mod net;"));
    let link = include_str!("../../../runtime/open/netlink.rs");
    assert!(!link.contains("0x0940") && !link.contains("Names::new"), "netlink.rs reaches the socket pages or keeps a resolver");
    let supervisor = include_str!("../../../system/supervisor/supervisor.c");
    assert!(supervisor.contains("map_shared(frame, net_task(t), 0x09400000 + off, seL4_AllRights);"));
    assert!(supervisor.contains("if (d.id == OPEN_RT && net_page(d.va)) t = net_task(t);"));
    assert!(supervisor.contains("if (VM_AARCH64 && found[OPEN_RT] && !found[NET])"));
}
