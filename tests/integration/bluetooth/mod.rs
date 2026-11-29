//! The air around the phone's Bluetooth controller: a fake LE controller
//! under the shipped HCI multiplexer (runtime/open/hcimux.rs), and remote
//! devices on the same air, each a Bluetooth host of its own over a
//! controller of its own.
//!
//! The phone's side is the shipped stack: runtime/open/bluetooth.rs's
//! `Service` over the shipped `Host`, as one client of the shipped `Mux`,
//! reached through `Edge` (here `Phone`). A remote device is the shipped
//! `Host` too (a GATT server, a keyboard, a computer that pairs), given its
//! role through the same text lines apps use: so the two ends of every
//! L2CAP, ATT and SMP exchange are independent instances, and the SMP
//! arithmetic itself is checked against the Core specification's sample
//! data (scenarios/bluetooth.rs). The controller models what a real one does
//! with the commands the hosts send: advertising, scanning and reports,
//! connections in both roles, the LTK handshake of encryption (Encryption
//! Change only when both sides gave the same key), disconnection, and
//! ACL carried in 27-byte fragments.
use crate::open::bluetooth::bt::host::Host;
use crate::open::bluetooth::bt::text::Addr;
use crate::open::bluetooth::{Edge, Sent, Service};
use crate::open::hcimux::Mux;
use std::collections::VecDeque;

pub const PHONE: [u8; 6] = [0x01, 0x63, 0x76, 0x46, 0x00, 0x00];
const ACL: usize = 27;

fn le16(b: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([b[at], b[at + 1]])
}
fn ev(code: u8, params: &[u8]) -> Vec<u8> {
    let mut p = vec![4, code, params.len() as u8];
    p.extend_from_slice(params);
    p
}
fn complete(op: u16, status: u8, ret: &[u8]) -> Vec<u8> {
    let mut b = vec![1, op as u8, (op >> 8) as u8, status];
    b.extend_from_slice(ret);
    ev(0x0e, &b)
}
fn status(op: u16, st: u8) -> Vec<u8> {
    ev(0x0f, &[st, 1, op as u8, (op >> 8) as u8])
}
fn conn_complete(h: u16, central: bool, peer: Addr) -> Vec<u8> {
    let mut e = vec![0x01, 0];
    e.extend_from_slice(&h.to_le_bytes());
    e.push(!central as u8);
    e.push(peer.kind);
    e.extend_from_slice(&peer.b);
    e.extend_from_slice(&[0x18, 0, 0, 0, 0xf4, 0x01, 0]);
    ev(0x3e, &e)
}
/// ACL for `h` as the controller hands it up: in pieces of at most 27 bytes.
fn acl_up(h: u16, data: &[u8]) -> Vec<Vec<u8>> {
    data.chunks(ACL)
        .enumerate()
        .map(|(i, piece)| {
            let flags: u16 = if i == 0 { 0x2000 } else { 0x1000 };
            let mut p = vec![2];
            p.extend_from_slice(&(h | flags).to_le_bytes());
            p.extend_from_slice(&(piece.len() as u16).to_le_bytes());
            p.extend_from_slice(piece);
            p
        })
        .collect()
}

/// One side's advertising as its controller holds it.
#[derive(Default, Clone)]
pub struct Adv {
    pub on: bool,
    pub data: Vec<u8>,
    pub rsp: Vec<u8>,
}

pub struct Remote {
    pub addr: Addr,
    pub host: Host,
    pub adv: Adv,
    /// The client (text lines) the test drives this device through.
    pub api: u8,
    /// Every line its client got.
    pub heard: Vec<String>,
    /// Answer its pairing prompts yes (a computer's user clicking Pair).
    pub accept: bool,
    /// A keyboard: type the digits the phone shows.
    pub types: bool,
    /// Random bytes its generator has given so far.
    drawn: u32,
    /// Its controller's pending scan and connection.
    scanning: bool,
    connecting: Option<Addr>,
}

struct Link {
    handle: u16,
    remote: usize,
    /// The phone is the central.
    phone_central: bool,
    /// The LTK the central's Start Encryption gave, until the peripheral answers.
    ltk: Option<[u8; 16]>,
}

pub struct Air {
    pub mux: Mux,
    pub remotes: Vec<Remote>,
    phone_adv: Adv,
    phone_scan: bool,
    phone_connecting: Option<Addr>,
    links: Vec<Link>,
    next_handle: u16,
    /// Controller to multiplexer.
    up: VecDeque<Vec<u8>>,
    pub now_ms: u64,
    /// Every opcode the phone's controller was sent, in order.
    pub commands: Vec<u16>,
    /// The phone's controller is on.
    pub on: bool,
    seed: u64,
    last_adv: u64,
    /// Connections the phone makes that fail to be established (0x3e), as
    /// the handset's controller's first attempts often do.
    pub fail_next: u8,
    /// The phone's generator is not seeded yet: its random bytes are refused
    /// (services/bluetooth/process.rs `random` before seed.rs has seeded it).
    pub unseeded: bool,
}

impl Air {
    pub fn new() -> Air {
        Air {
            mux: Mux::new(0),
            remotes: Vec::new(),
            phone_adv: Adv::default(),
            phone_scan: false,
            phone_connecting: None,
            links: Vec::new(),
            next_handle: 0x40,
            up: VecDeque::new(),
            now_ms: 0,
            commands: Vec::new(),
            on: true,
            seed: 7,
            last_adv: 0,
            fail_next: 0,
            unseeded: false,
        }
    }

    /// A device on the air; it boots its host and runs `setup` lines (its role).
    pub fn add(&mut self, addr: Addr, setup: &[&str]) -> usize {
        let mut host = Host::new();
        // Its own address type (the phone's is public: Read BD_ADDR).
        host.address.kind = addr.kind;
        host.feed(&remote_random(addr, 0, 512));
        let api = host.open(true, b"remote").unwrap();
        host.up(self.now_ms);
        self.remotes.push(Remote { addr, host, adv: Adv::default(), api, heard: Vec::new(), accept: true, types: false, drawn: 512, scanning: false, connecting: None });
        let i = self.remotes.len() - 1;
        self.settle_remote(i);
        for l in setup {
            self.remote_line(i, l);
        }
        i
    }
    pub fn remote_line(&mut self, i: usize, line: &str) {
        let now = self.now_ms;
        let api = self.remotes[i].api;
        self.remotes[i].host.line_in(api, line, now);
        self.settle_remote(i);
    }
    /// The remote's own controller answers what its host sent.
    pub fn settle_remote(&mut self, i: usize) {
        // A device's own generator never runs out (the phone's refuses until
        // it is seeded: `unseeded`); the host takes no zeros in its place.
        while self.remotes[i].host.wants_random() {
            let r = &mut self.remotes[i];
            r.host.feed(&remote_random(r.addr, r.drawn, 64));
            r.drawn += 64;
        }
        for _ in 0..64 {
            let Some(p) = self.remotes[i].host.out.pop_front() else { break };
            self.remote_packet(i, &p);
        }
        let api = self.remotes[i].api;
        while let Some(l) = self.remotes[i].host.take(api) {
            self.remotes[i].heard.push(l);
        }
        // A remote's user: pairing prompts.
        if let Some(a) = self.remotes[i].host.ask.clone() {
            if self.remotes[i].types {
                // The keyboard waits for `type_passkey`.
            } else if self.remotes[i].accept {
                self.remotes[i].host.answer(a.link, true);
                self.settle_remote(i);
            }
        }
    }
    /// A keyboard's user types the six digits.
    pub fn type_passkey(&mut self, i: usize, digits: u32) {
        let link = self.links.iter().find(|l| l.remote == i).map(|l| l.handle).unwrap();
        self.remotes[i].host.entered(link, digits);
        self.settle_remote(i);
    }

    fn to_remote(&mut self, i: usize, p: Vec<u8>) {
        let now = self.now_ms;
        self.remotes[i].host.receive(&p, now);
        self.settle_remote(i);
    }

    fn remote_packet(&mut self, i: usize, p: &[u8]) {
        if p[0] == 2 {
            let h = le16(p, 1) & 0xfff;
            if self.links.iter().any(|l| l.handle == h && l.remote == i) {
                self.l2cap_to_phone(h, p);
            }
            return;
        }
        let op = le16(p, 1);
        let params = p[4..].to_vec();
        let r = &mut self.remotes[i];
        let now = self.now_ms;
        let reply = |r: &mut Remote, pk: Vec<u8>| r.host.receive(&pk, now);
        match op {
            0x1009 => {
                let b = r.addr.b;
                reply(r, complete(op, 0, &b));
            }
            0x1003 => reply(r, complete(op, 0, &[0xff, 0xff, 0x8f, 0xfe, 0xdb, 0xff, 0x5b, 0x87])),
            0x2002 => reply(r, complete(op, 0, &[27, 0, 8])),
            0x2006 | 0x2008 | 0x2009 => {
                if op == 0x2008 {
                    r.adv.data = params[1..1 + params[0] as usize].to_vec();
                }
                if op == 0x2009 {
                    r.adv.rsp = params[1..1 + params[0] as usize].to_vec();
                }
                reply(r, complete(op, 0, &[]));
            }
            0x200a => {
                r.adv.on = params[0] == 1;
                reply(r, complete(op, 0, &[]));
            }
            0x200c => {
                r.scanning = params[0] == 1;
                reply(r, complete(op, 0, &[]));
            }
            0x200d => {
                let mut a = Addr { kind: params[5], b: [0; 6] };
                a.b.copy_from_slice(&params[6..12]);
                r.connecting = Some(a);
                reply(r, status(op, 0));
                self.remote_connects(i);
            }
            0x2019 => {
                // A remote central encrypts its link to the phone.
                reply(r, status(op, 0));
                let h = le16(&params, 0);
                let mut ltk = [0u8; 16];
                ltk.copy_from_slice(&params[12..28]);
                if let Some(l) = self.links.iter_mut().find(|l| l.handle == h) {
                    l.ltk = Some(ltk);
                }
                let mut e = vec![0x05];
                e.extend_from_slice(&params[..12]);
                self.up.push_back(ev(0x3e, &e));
            }
            0x201a | 0x201b => {
                reply(r, complete(op, 0, &params[..2]));
                let h = le16(&params, 0);
                let given = (op == 0x201a).then(|| params[2..18].to_vec());
                self.encrypt_answer(h, given);
            }
            0x0406 => {
                reply(r, status(op, 0));
                let h = le16(&params, 0);
                self.disconnect(h, 0x13);
            }
            _ => reply(r, complete(op, 0, &[])),
        }
    }

    /// The peripheral side gave its LTK (or none): Encryption Change for both.
    fn encrypt_answer(&mut self, h: u16, given: Option<Vec<u8>>) {
        let Some(l) = self.links.iter_mut().find(|l| l.handle == h) else { return };
        let ok = given.is_some_and(|g| l.ltk.is_some_and(|k| k[..] == g[..]));
        l.ltk = None;
        let (remote, phone_central) = (l.remote, l.phone_central);
        let change = |st: u8| {
            let mut e = vec![st];
            e.extend_from_slice(&h.to_le_bytes());
            e.push((st == 0) as u8);
            ev(0x08, &e)
        };
        let st = if ok { 0 } else { 0x06 };
        // The central hears the failure; both hear success.
        if ok || phone_central {
            self.up.push_back(change(st));
        }
        if ok || !phone_central {
            self.to_remote(remote, change(st));
        }
    }

    fn l2cap_to_phone(&mut self, h: u16, p: &[u8]) {
        // Reassemble the remote's PDU, then send it up in 27-byte pieces.
        let data = &p[5..];
        let first = le16(p, 1) >> 12 & 3 != 1;
        thread_local!(static RX: std::cell::RefCell<Vec<(u16, Vec<u8>)>> = const { std::cell::RefCell::new(Vec::new()) });
        RX.with(|rx| {
            let mut rx = rx.borrow_mut();
            if first {
                rx.retain(|e| e.0 != h);
                rx.push((h, data.to_vec()));
            } else if let Some(e) = rx.iter_mut().find(|e| e.0 == h) {
                e.1.extend_from_slice(data);
            }
            let i = rx.iter().position(|e| e.0 == h).unwrap();
            let pdu = &rx[i].1;
            if pdu.len() >= 4 && pdu.len() == le16(pdu, 0) as usize + 4 {
                let pdu = rx.remove(i).1;
                for piece in acl_up(h, &pdu) {
                    self.up.push_back(piece);
                }
            }
        });
    }

    fn remote_connects(&mut self, i: usize) {
        let Some(target) = self.remotes[i].connecting else { return };
        if target.b != PHONE || !self.phone_adv.on {
            return;
        }
        self.remotes[i].connecting = None;
        self.phone_adv.on = false;
        let h = self.next_handle;
        self.next_handle += 1;
        self.links.push(Link { handle: h, remote: i, phone_central: false, ltk: None });
        let addr = self.remotes[i].addr;
        self.up.push_back(conn_complete(h, false, addr));
        self.to_remote(i, conn_complete(h, true, Addr { kind: 0, b: PHONE }));
    }

    fn disconnect(&mut self, h: u16, reason: u8) {
        let Some(at) = self.links.iter().position(|l| l.handle == h) else { return };
        let l = self.links.remove(at);
        let mut e = vec![0];
        e.extend_from_slice(&h.to_le_bytes());
        e.push(reason);
        self.up.push_back(ev(0x05, &e));
        self.to_remote(l.remote, ev(0x05, &e));
    }
    /// The phone's controller is reset with its multiplexer gone (the
    /// Bluetooth service started again after a fault, hci.rs `restart`): its
    /// links end at the remotes, it neither scans nor advertises, and a new
    /// multiplexer starts; nothing of the old one's packets comes up.
    pub fn reset(&mut self) {
        let hs: Vec<u16> = self.links.iter().map(|l| l.handle).collect();
        for h in hs {
            self.disconnect(h, 0x16);
        }
        self.phone_adv = Adv::default();
        self.phone_scan = false;
        self.phone_connecting = None;
        self.up.clear();
        self.mux = Mux::new(self.now_ms);
    }
    /// The remote walks out of range: the link drops (supervision timeout).
    pub fn out_of_range(&mut self, i: usize) {
        let hs: Vec<u16> = self.links.iter().filter(|l| l.remote == i).map(|l| l.handle).collect();
        for h in hs {
            self.disconnect(h, 0x08);
        }
    }

    /// One command or ACL packet from the multiplexer to the phone's controller.
    fn phone_packet(&mut self, p: &[u8]) {
        if p[0] == 2 {
            let h = le16(p, 1) & 0xfff;
            let Some(l) = self.links.iter().find(|l| l.handle == h) else { return };
            let i = l.remote;
            // The remote's controller hands it up as it came.
            let mut q = p.to_vec();
            let flags = le16(p, 1) & 0x3000;
            let fixed = (h | if flags == 0x1000 { 0x1000 } else { 0x2000 }).to_le_bytes();
            q[1] = fixed[0];
            q[2] = fixed[1];
            self.to_remote(i, q);
            // Number of Completed Packets: the buffer is free again.
            let mut e = vec![1];
            e.extend_from_slice(&h.to_le_bytes());
            e.extend_from_slice(&1u16.to_le_bytes());
            self.up.push_back(ev(0x13, &e));
            return;
        }
        let op = le16(p, 1);
        self.commands.push(op);
        let params = p[4..].to_vec();
        match op {
            0x1009 => self.up.push_back(complete(op, 0, &PHONE)),
            // The MediaTek controller's LMP features: LE and BR/EDR both supported.
            0x1003 => self.up.push_back(complete(op, 0, &[0xbf, 0xfe, 0x0f, 0xfe, 0xdb, 0xff, 0x7b, 0x87])),
            0x2002 => self.up.push_back(complete(op, 0, &[27, 0, 8])),
            0x1005 => self.up.push_back(complete(op, 0, &[0xfd, 3, 0x40, 8, 0, 0, 0])),
            0x200b => self.up.push_back(complete(op, 0, &[])),
            0x200c => {
                self.phone_scan = params[0] == 1;
                self.up.push_back(complete(op, 0, &[]));
            }
            0x2006 | 0x2008 | 0x2009 => {
                if op == 0x2008 {
                    self.phone_adv.data = params[1..1 + params[0] as usize].to_vec();
                }
                if op == 0x2009 {
                    self.phone_adv.rsp = params[1..1 + params[0] as usize].to_vec();
                }
                self.up.push_back(complete(op, 0, &[]));
            }
            0x200a => {
                self.phone_adv.on = params[0] == 1;
                self.up.push_back(complete(op, 0, &[]));
                for i in 0..self.remotes.len() {
                    self.remote_connects(i);
                }
            }
            0x200d => {
                let mut a = Addr { kind: params[5] & 1, b: [0; 6] };
                a.b.copy_from_slice(&params[6..12]);
                self.phone_connecting = Some(a);
                self.up.push_back(status(op, 0));
            }
            0x200e => {
                self.up.push_back(complete(op, if self.phone_connecting.is_some() { 0 } else { 0x0c }, &[]));
                if let Some(a) = self.phone_connecting.take() {
                    let mut e = vec![0x01, 0x02, 0, 0, 0, a.kind];
                    e.extend_from_slice(&a.b);
                    e.extend_from_slice(&[0; 7]);
                    self.up.push_back(ev(0x3e, &e));
                }
            }
            0x2019 => {
                self.up.push_back(status(op, 0));
                let h = le16(&params, 0);
                let mut ltk = [0u8; 16];
                ltk.copy_from_slice(&params[12..28]);
                let Some(l) = self.links.iter_mut().find(|l| l.handle == h) else { return };
                l.ltk = Some(ltk);
                let i = l.remote;
                let mut e = vec![0x05];
                e.extend_from_slice(&params[..12]);
                self.to_remote(i, ev(0x3e, &e));
            }
            0x201a | 0x201b => {
                self.up.push_back(complete(op, 0, &params[..2]));
                let h = le16(&params, 0);
                let given = (op == 0x201a).then(|| params[2..18].to_vec());
                self.encrypt_answer(h, given);
            }
            0x0406 => {
                self.up.push_back(status(op, 0));
                let h = le16(&params, 0);
                self.disconnect(h, 0x16);
            }
            0x0c03 => self.up.push_back(complete(op, 0, &[])),
            0x0401 => {
                // An inquiry: a BR/EDR computer answers, then it completes.
                self.up.push_back(status(op, 0));
                let mut r = vec![1, 0x11, 0x22, 0x33, 0x44, 0x55, 0x66, 1, 0, 0x0c, 0x01, 0x1c, 0, 0, 0xc4];
                r.truncate(15);
                self.up.push_back(ev(0x22, &r));
                self.up.push_back(ev(0x01, &[0]));
            }
            _ => self.up.push_back(complete(op, 0, &[])),
        }
    }

    /// The controller's own time: advertising reports while the phone scans,
    /// a connection once the phone's create meets an advertiser.
    fn air_tick(&mut self) {
        if let Some(a) = self.phone_connecting {
            if let Some(i) = self.remotes.iter().position(|r| r.addr == a && r.adv.on) {
                self.phone_connecting = None;
                let h = self.next_handle;
                self.next_handle += 1;
                if self.fail_next > 0 {
                    // Connected, then nothing heard from the peer: 0x3e, and it keeps advertising.
                    self.fail_next -= 1;
                    self.up.push_back(conn_complete(h, true, a));
                    let mut e = vec![0];
                    e.extend_from_slice(&h.to_le_bytes());
                    e.push(0x3e);
                    self.up.push_back(ev(0x05, &e));
                    return;
                }
                self.remotes[i].adv.on = false;
                self.links.push(Link { handle: h, remote: i, phone_central: true, ltk: None });
                self.up.push_back(conn_complete(h, true, a));
                self.to_remote(i, conn_complete(h, false, Addr { kind: 0, b: PHONE }));
            }
        }
        if self.phone_scan && self.now_ms >= self.last_adv + 100 {
            self.last_adv = self.now_ms;
            for r in self.remotes.iter().filter(|r| r.adv.on) {
                for (kind, data) in [(0u8, &r.adv.data), (4u8, &r.adv.rsp)] {
                    let mut e = vec![0x02, 1, kind, r.addr.kind];
                    e.extend_from_slice(&r.addr.b);
                    e.push(data.len() as u8);
                    e.extend_from_slice(data);
                    e.push((-50i8) as u8);
                    self.up.push_back(ev(0x3e, &e));
                }
            }
        }
    }

    /// The multiplexer and controller exchange everything waiting.
    pub fn exchange(&mut self) {
        for _ in 0..200 {
            let out: Vec<Vec<u8>> = self.mux.out.drain(..).collect();
            let mut any = !out.is_empty();
            for p in out {
                if self.on {
                    self.phone_packet(&p);
                }
            }
            if !self.on {
                self.up.clear();
            }
            while let Some(p) = self.up.pop_front() {
                any = true;
                self.mux.receive(&p, self.now_ms);
            }
            self.mux.poll(self.now_ms);
            if !any {
                break;
            }
        }
        self.air_tick();
    }
    pub fn rand(&mut self) -> u8 {
        self.seed = self.seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.seed >> 33) as u8
    }
}

/// The phone's edge: the multiplexer on this air, /data/.bluetooth as `store`.
pub struct Phone<'a> {
    pub air: &'a mut Air,
    pub store: &'a mut Option<Vec<u8>>,
    pub log: &'a mut Vec<String>,
}
impl Edge for Phone<'_> {
    fn up(&self) -> bool {
        self.air.on
    }
    fn open(&mut self) -> Option<u8> {
        self.air.mux.open(0, b"bluetooth", true)
    }
    fn close(&mut self, c: u8) {
        let now = self.air.now_ms;
        self.air.mux.close(c, now);
    }
    fn send(&mut self, c: u8, p: &[u8]) -> Sent {
        let now = self.air.now_ms;
        let r = match self.air.mux.write(c, p, now) {
            Ok(()) => Sent::Taken,
            Err(crate::open::hcimux::Refusal::Full) => Sent::Full,
            Err(_) => Sent::Refused,
        };
        self.air.exchange();
        r
    }
    fn take(&mut self, c: u8) -> Option<Vec<u8>> {
        self.air.exchange();
        self.air.mux.take(c)
    }
    fn random(&mut self, out: &mut [u8]) -> bool {
        if self.air.unseeded {
            return false;
        }
        for b in out.iter_mut() {
            *b = self.air.rand();
        }
        true
    }
    fn load(&mut self) -> Option<Vec<u8>> {
        Some(self.store.clone().unwrap_or_default())
    }
    fn store(&mut self, bytes: &[u8]) {
        *self.store = Some(bytes.to_vec());
    }
    fn log(&mut self, line: &str) {
        self.log.push(line.to_string());
    }
}

/// A phone with its Bluetooth service on an air, without the rest of the
/// runtime (scenarios that need the trusted UI use `World`).
pub struct Bench {
    pub air: Air,
    pub svc: Service,
    pub store: Option<Vec<u8>>,
    pub log: Vec<String>,
    /// The app's client of /dev/violet/bluetooth and what it read.
    pub app: Option<u8>,
    pub heard: Vec<String>,
}
impl Bench {
    pub fn new(store: Option<Vec<u8>>) -> Bench {
        Bench { air: Air::new(), svc: Service::new(), store, log: Vec::new(), app: None, heard: Vec::new() }
    }
    pub fn poll(&mut self) {
        let now = self.air.now_ms;
        let mut e = Phone { air: &mut self.air, store: &mut self.store, log: &mut self.log };
        self.svc.poll(&mut e, now);
        if let Some(c) = self.app {
            while let Some(l) = self.svc.host.take(c) {
                self.heard.push(l);
            }
        }
    }
    pub fn run_ms(&mut self, ms: u64) {
        for _ in 0..ms / 10 {
            self.air.now_ms += 10;
            self.poll();
            for i in 0..self.air.remotes.len() {
                let now = self.air.now_ms;
                self.air.remotes[i].host.tick(now);
                self.air.settle_remote(i);
            }
        }
    }
    pub fn open(&mut self, system: bool) -> u8 {
        self.poll();
        let c = self.svc.host.open(system, if system { b"settings" } else { b"app" }).unwrap();
        self.app = Some(c);
        self.run_ms(50);
        c
    }
    pub fn say(&mut self, line: &str) {
        let now = self.air.now_ms;
        self.svc.host.line_in(self.app.unwrap(), line, now);
        self.run_ms(20);
    }
    /// The first line the app heard that starts with `head`.
    pub fn heard(&self, head: &str) -> Option<String> {
        self.heard.iter().find(|l| l.starts_with(head)).cloned()
    }
    pub fn logged(&self, what: &str) -> bool {
        self.log.iter().any(|l| l.contains(what))
    }
}

/// A remote device's random bytes `from`.. (`from` + `n`), the same for the same address.
fn remote_random(addr: Addr, from: u32, n: u32) -> Vec<u8> {
    (from..from + n).map(|i| (i.wrapping_mul(2_654_435_761).rotate_left(addr.b[0] as u32 % 31) >> 13) as u8 ^ addr.b[1]).collect()
}
