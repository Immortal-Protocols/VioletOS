//! ATT and GATT (Bluetooth Core v5.4, Vol 3 Parts F and G) on L2CAP
//! channel 4: the phone's attribute server, shared by the system and the
//! apps that serve characteristics through /dev/violet/bluetooth, and the
//! client procedures the host runs on a peer's server (MTU exchange,
//! discovery of services, characteristics and descriptors, reads, long
//! reads, writes, notifications and indications). Pure: PDUs in, PDUs and
//! events out.
use alloc::string::String;
use alloc::vec::Vec;

pub const CID: u16 = 4;
/// The ATT MTU this side offers (and the most a value read here may be).
pub const MTU: u16 = 247;

pub const ERROR: u8 = 0x01;
pub const MTU_REQ: u8 = 0x02;
pub const MTU_RSP: u8 = 0x03;
pub const FIND_INFO: u8 = 0x04;
pub const FIND_INFO_RSP: u8 = 0x05;
pub const FIND_BY_TYPE: u8 = 0x06;
pub const FIND_BY_TYPE_RSP: u8 = 0x07;
pub const READ_BY_TYPE: u8 = 0x08;
pub const READ_BY_TYPE_RSP: u8 = 0x09;
pub const READ: u8 = 0x0a;
pub const READ_RSP: u8 = 0x0b;
pub const READ_BLOB: u8 = 0x0c;
pub const READ_BLOB_RSP: u8 = 0x0d;
pub const READ_BY_GROUP: u8 = 0x10;
pub const READ_BY_GROUP_RSP: u8 = 0x11;
pub const WRITE_REQ: u8 = 0x12;
pub const WRITE_RSP: u8 = 0x13;
pub const PREPARE: u8 = 0x16;
pub const PREPARE_RSP: u8 = 0x17;
pub const EXECUTE: u8 = 0x18;
pub const EXECUTE_RSP: u8 = 0x19;
pub const NOTIFY: u8 = 0x1b;
pub const INDICATE: u8 = 0x1d;
pub const CONFIRM: u8 = 0x1e;
pub const WRITE_CMD: u8 = 0x52;

pub const INVALID_HANDLE: u8 = 0x01;
pub const READ_NOT_PERMITTED: u8 = 0x02;
pub const WRITE_NOT_PERMITTED: u8 = 0x03;
pub const INVALID_PDU: u8 = 0x04;
pub const INSUFFICIENT_AUTHENTICATION: u8 = 0x05;
pub const NOT_SUPPORTED: u8 = 0x06;
pub const INVALID_OFFSET: u8 = 0x07;
pub const QUEUE_FULL: u8 = 0x09;
pub const NOT_FOUND: u8 = 0x0a;
pub const NOT_LONG: u8 = 0x0b;
pub const BAD_LENGTH: u8 = 0x0d;
pub const INSUFFICIENT_ENCRYPTION: u8 = 0x0f;
pub const UNSUPPORTED_GROUP: u8 = 0x10;

pub const PRIMARY: u16 = 0x2800;
pub const CHARACTERISTIC: u16 = 0x2803;
pub const CCCD: u16 = 0x2902;

// Characteristic properties.
pub const P_READ: u8 = 0x02;
pub const P_WRITE_NR: u8 = 0x04;
pub const P_WRITE: u8 = 0x08;
pub const P_NOTIFY: u8 = 0x10;
pub const P_INDICATE: u8 = 0x20;

/// The owner of the attributes the host itself serves.
pub const HOST: u8 = 0xff;

fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

/// A UUID: 16-bit, or 128-bit in wire order (least significant byte first).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Uuid {
    Short(u16),
    Long([u8; 16]),
}
const BASE: [u8; 16] = [0xfb, 0x34, 0x9b, 0x5f, 0x80, 0x00, 0x00, 0x80, 0x00, 0x10, 0x00, 0x00, 0, 0, 0, 0];
impl Uuid {
    /// From 2 or 16 bytes off the wire; a 128-bit form of a 16-bit UUID is the 16-bit one.
    pub fn from_wire(b: &[u8]) -> Option<Uuid> {
        match b.len() {
            2 => Some(Uuid::Short(le16(b, 0))),
            16 => {
                let mut a = [0u8; 16];
                a.copy_from_slice(b);
                if a[..12] == BASE[..12] && a[14..] == [0, 0] {
                    Some(Uuid::Short(le16(&a, 12)))
                } else {
                    Some(Uuid::Long(a))
                }
            }
            _ => None,
        }
    }
    pub fn wire(&self) -> Vec<u8> {
        match self {
            Uuid::Short(s) => s.to_le_bytes().to_vec(),
            Uuid::Long(l) => l.to_vec(),
        }
    }
    pub fn len(&self) -> usize {
        match self {
            Uuid::Short(_) => 2,
            Uuid::Long(_) => 16,
        }
    }
    /// "180f" or "f47b5e2d-4a9e-4c5a-9b3f-8e1d2c3a4b5c".
    pub fn parse(s: &str) -> Option<Uuid> {
        let hex: Vec<u8> = s.bytes().filter(|&b| b != b'-').collect();
        let digits = super::text::unhex(core::str::from_utf8(&hex).ok()?)?;
        match digits.len() {
            2 => Some(Uuid::Short(u16::from_be_bytes([digits[0], digits[1]]))),
            16 => {
                let mut w = [0u8; 16];
                for i in 0..16 {
                    w[i] = digits[15 - i];
                }
                Uuid::from_wire(&w)
            }
            _ => None,
        }
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        match self {
            Uuid::Short(v) => super::text::hex_into(&mut s, &v.to_be_bytes()),
            Uuid::Long(l) => {
                for (i, b) in l.iter().rev().enumerate() {
                    if matches!(i, 4 | 6 | 8 | 10) {
                        s.push('-');
                    }
                    super::text::hex_into(&mut s, &[*b]);
                }
            }
        }
        s
    }
}

/// Who may read or write an attribute, beyond its properties.
pub const PERM_READ: u8 = 1;
pub const PERM_WRITE: u8 = 2;
/// Only over an encrypted link.
pub const PERM_ENCRYPTED: u8 = 4;

pub struct Attr {
    pub handle: u16,
    pub typ: Uuid,
    pub value: Vec<u8>,
    pub perm: u8,
    pub owner: u8,
}

/// What a request did that someone must hear of.
#[derive(Debug, PartialEq)]
pub enum Served {
    /// A peer wrote a value of `owner`'s characteristic.
    Written { owner: u8, handle: u16, value: Vec<u8> },
    /// A peer changed a client configuration: the characteristic's value
    /// handle and the new bits (1 notify, 2 indicate).
    Subscribed { owner: u8, handle: u16, bits: u16 },
    /// MTU exchanged.
    Mtu(u16),
    /// The peer confirmed an indication.
    Confirmed,
}

/// The phone's attribute database.
pub struct Server {
    pub attrs: Vec<Attr>,
    /// Client configurations: (link, CCCD handle, bits).
    pub cccd: Vec<(u16, u16, u16)>,
    /// Queued prepared writes: (link, handle, offset, bytes).
    prepared: Vec<(u16, u16, u16, Vec<u8>)>,
}

impl Server {
    /// GAP (the device name, the appearance "phone") and GATT (Service Changed).
    pub fn new(name: &str) -> Server {
        let mut s = Server { attrs: Vec::new(), cccd: Vec::new(), prepared: Vec::new() };
        s.service(HOST, Uuid::Short(0x1800));
        let h = s.characteristic(HOST, Uuid::Short(0x2a00), P_READ, false);
        s.set(HOST, h, name.as_bytes());
        let h = s.characteristic(HOST, Uuid::Short(0x2a01), P_READ, false);
        s.set(HOST, h, &0x0040u16.to_le_bytes());
        s.service(HOST, Uuid::Short(0x1801));
        s.characteristic(HOST, Uuid::Short(0x2a05), P_INDICATE, false);
        s
    }
    fn next_handle(&self) -> u16 {
        self.attrs.last().map_or(1, |a| a.handle + 1)
    }
    fn push(&mut self, typ: Uuid, value: Vec<u8>, perm: u8, owner: u8) -> u16 {
        let handle = self.next_handle();
        self.attrs.push(Attr { handle, typ, value, perm, owner });
        handle
    }
    /// A primary service; its handle.
    pub fn service(&mut self, owner: u8, uuid: Uuid) -> Option<u16> {
        (self.attrs.len() < 400).then(|| self.push(Uuid::Short(PRIMARY), uuid.wire(), PERM_READ, owner))
    }
    /// A characteristic of the last service: its value handle (0 if full).
    pub fn characteristic(&mut self, owner: u8, uuid: Uuid, props: u8, encrypted: bool) -> u16 {
        if self.attrs.len() >= 400 || self.attrs.last().map_or(true, |a| a.owner != owner) {
            return 0;
        }
        let value = self.next_handle() + 1;
        let mut decl = Vec::from([props]);
        decl.extend_from_slice(&value.to_le_bytes());
        decl.extend_from_slice(&uuid.wire());
        self.push(Uuid::Short(CHARACTERISTIC), decl, PERM_READ, owner);
        let mut perm = 0;
        if props & P_READ != 0 {
            perm |= PERM_READ;
        }
        if props & (P_WRITE | P_WRITE_NR) != 0 {
            perm |= PERM_WRITE;
        }
        if encrypted {
            perm |= PERM_ENCRYPTED;
        }
        self.push(uuid, Vec::new(), perm, owner);
        if props & (P_NOTIFY | P_INDICATE) != 0 {
            self.push(Uuid::Short(CCCD), Vec::new(), PERM_READ | PERM_WRITE | (perm & PERM_ENCRYPTED), owner);
        }
        value
    }
    /// A descriptor of the last characteristic (a Report Reference, say).
    pub fn descriptor(&mut self, owner: u8, uuid: Uuid, value: &[u8], perm: u8) -> u16 {
        if self.attrs.len() >= 400 || self.attrs.last().map_or(true, |a| a.owner != owner) {
            return 0;
        }
        self.push(uuid, value.to_vec(), perm, owner)
    }
    /// Removes every attribute of `owner` (an app closed its device).
    pub fn remove(&mut self, owner: u8) {
        let gone: Vec<u16> = self.attrs.iter().filter(|a| a.owner == owner).map(|a| a.handle).collect();
        self.attrs.retain(|a| a.owner != owner);
        self.cccd.retain(|c| !gone.contains(&c.1));
    }
    /// A link went: its configurations and queued writes go with it.
    pub fn link_gone(&mut self, link: u16) {
        self.cccd.retain(|c| c.0 != link);
        self.prepared.retain(|p| p.0 != link);
    }
    pub fn set(&mut self, owner: u8, handle: u16, value: &[u8]) -> bool {
        match self.attrs.iter_mut().find(|a| a.handle == handle && a.owner == owner && a.typ != Uuid::Short(CHARACTERISTIC)) {
            Some(a) if value.len() <= 512 => {
                a.value = value.to_vec();
                true
            }
            _ => false,
        }
    }
    /// The characteristic (value handle) a CCCD belongs to.
    fn char_of(&self, cccd: u16) -> u16 {
        cccd - 1
    }
    /// The configuration bits a peer set on link `link` for the
    /// characteristic whose value is at `handle`.
    pub fn subscribed(&self, link: u16, handle: u16) -> u16 {
        self.cccd.iter().find(|c| c.0 == link && c.1 == handle + 1).map_or(0, |c| c.2)
    }
    pub fn owner_of(&self, handle: u16) -> Option<u8> {
        self.attrs.iter().find(|a| a.handle == handle).map(|a| a.owner)
    }

    fn get(&self, h: u16) -> Option<&Attr> {
        self.attrs.iter().find(|a| a.handle == h)
    }
    /// End of the group (service) that starts at `h`.
    fn group_end(&self, h: u16) -> u16 {
        let next = self.attrs.iter().find(|a| a.handle > h && a.typ == Uuid::Short(PRIMARY));
        next.map_or(0xffff, |n| n.handle - 1)
    }
    fn value_of(&self, link: u16, a: &Attr) -> Vec<u8> {
        if a.typ == Uuid::Short(CCCD) {
            let v = self.cccd.iter().find(|c| c.0 == link && c.1 == a.handle).map_or(0, |c| c.2);
            return v.to_le_bytes().to_vec();
        }
        a.value.clone()
    }
    fn may(a: &Attr, need: u8, encrypted: bool, bonded: bool) -> Result<(), u8> {
        if a.perm & need == 0 {
            return Err(if need == PERM_READ { READ_NOT_PERMITTED } else { WRITE_NOT_PERMITTED });
        }
        if a.perm & PERM_ENCRYPTED != 0 && !encrypted {
            // A peer with keys need only encrypt; one without must pair.
            return Err(if bonded { INSUFFICIENT_ENCRYPTION } else { INSUFFICIENT_AUTHENTICATION });
        }
        Ok(())
    }

    /// One request (or command) from the peer on `link`; the reply, if one
    /// is due, and what it changed.
    pub fn request(&mut self, link: u16, mtu: u16, encrypted: bool, bonded: bool, p: &[u8]) -> (Option<Vec<u8>>, Option<Served>) {
        let Some(&op) = p.first() else { return (None, None) };
        let err = |h: u16, code: u8| {
            let mut e = Vec::from([ERROR, op]);
            e.extend_from_slice(&h.to_le_bytes());
            e.push(code);
            (Some(e), None)
        };
        let room = mtu as usize;
        let range = || {
            let (s, e) = (le16(p, 1), le16(p, 3));
            (s, e, s != 0 && s <= e)
        };
        match op {
            MTU_REQ if p.len() == 3 => {
                let theirs = le16(p, 1).max(23);
                let mut r = Vec::from([MTU_RSP]);
                r.extend_from_slice(&MTU.to_le_bytes());
                (Some(r), Some(Served::Mtu(theirs.min(MTU))))
            }
            FIND_INFO if p.len() == 5 => {
                let (s, e, ok) = range();
                if !ok {
                    return err(s, INVALID_HANDLE);
                }
                let mut r = Vec::from([FIND_INFO_RSP, 0]);
                for a in self.attrs.iter().filter(|a| a.handle >= s && a.handle <= e) {
                    let size = a.typ.len();
                    if r[1] == 0 {
                        r[1] = if size == 2 { 1 } else { 2 };
                    } else if (r[1] == 1) != (size == 2) {
                        break;
                    }
                    if r.len() + 2 + size > room {
                        break;
                    }
                    r.extend_from_slice(&a.handle.to_le_bytes());
                    r.extend_from_slice(&a.typ.wire());
                }
                if r[1] == 0 { err(s, NOT_FOUND) } else { (Some(r), None) }
            }
            FIND_BY_TYPE if p.len() >= 7 => {
                let (s, e, ok) = range();
                if !ok {
                    return err(s, INVALID_HANDLE);
                }
                let (typ, value) = (le16(p, 5), &p[7..]);
                let mut r = Vec::from([FIND_BY_TYPE_RSP]);
                for a in self.attrs.iter().filter(|a| a.handle >= s && a.handle <= e && a.typ == Uuid::Short(typ)) {
                    let matches = if typ == PRIMARY {
                        Uuid::from_wire(&a.value) == Uuid::from_wire(value)
                    } else {
                        a.value == value
                    };
                    if !matches {
                        continue;
                    }
                    if r.len() + 4 > room {
                        break;
                    }
                    r.extend_from_slice(&a.handle.to_le_bytes());
                    let end = if typ == PRIMARY { self.group_end(a.handle) } else { a.handle };
                    r.extend_from_slice(&end.to_le_bytes());
                }
                if r.len() == 1 { err(s, NOT_FOUND) } else { (Some(r), None) }
            }
            READ_BY_TYPE | READ_BY_GROUP if p.len() == 7 || p.len() == 21 => {
                let (s, e, ok) = range();
                if !ok {
                    return err(s, INVALID_HANDLE);
                }
                let Some(typ) = Uuid::from_wire(&p[5..]) else { return err(s, INVALID_PDU) };
                if op == READ_BY_GROUP && typ != Uuid::Short(PRIMARY) {
                    return err(s, UNSUPPORTED_GROUP);
                }
                let mut r = Vec::from([op + 1, 0]);
                for a in self.attrs.iter().filter(|a| a.handle >= s && a.handle <= e && a.typ == typ) {
                    if let Err(code) = Self::may(a, PERM_READ, encrypted, bonded) {
                        if r[1] == 0 {
                            return err(a.handle, code);
                        }
                        break;
                    }
                    let value = self.value_of(link, a);
                    let head = if op == READ_BY_GROUP { 4 } else { 2 };
                    // Every entry the same length, the first one's (cut to fit).
                    let max = (room - 2 - head).min(255 - head);
                    let len = value.len().min(max);
                    if r[1] == 0 {
                        r[1] = (head + len) as u8;
                    } else if r[1] as usize != head + len || r.len() + head + len > room {
                        break;
                    }
                    r.extend_from_slice(&a.handle.to_le_bytes());
                    if op == READ_BY_GROUP {
                        r.extend_from_slice(&self.group_end(a.handle).to_le_bytes());
                    }
                    r.extend_from_slice(&value[..len]);
                    if op == READ_BY_TYPE && len == max {
                        break;
                    }
                }
                if r[1] == 0 { err(s, NOT_FOUND) } else { (Some(r), None) }
            }
            READ | READ_BLOB if (op == READ && p.len() == 3) || (op == READ_BLOB && p.len() == 5) => {
                let h = le16(p, 1);
                let Some(a) = self.get(h) else { return err(h, INVALID_HANDLE) };
                if let Err(code) = Self::may(a, PERM_READ, encrypted, bonded) {
                    return err(h, code);
                }
                let value = self.value_of(link, a);
                let offset = if op == READ_BLOB { le16(p, 3) as usize } else { 0 };
                if offset > value.len() {
                    return err(h, INVALID_OFFSET);
                }
                let mut r = Vec::from([op + 1]);
                let end = value.len().min(offset + room - 1);
                r.extend_from_slice(&value[offset..end]);
                (Some(r), None)
            }
            WRITE_REQ | WRITE_CMD if p.len() >= 3 => {
                let h = le16(p, 1);
                let quiet = op == WRITE_CMD;
                let result = self.write(link, h, &p[3..], encrypted, bonded);
                match result {
                    Ok(served) => (if quiet { None } else { Some(Vec::from([WRITE_RSP])) }, served),
                    Err(_) if quiet => (None, None),
                    Err(code) => err(h, code),
                }
            }
            PREPARE if p.len() >= 5 => {
                let h = le16(p, 1);
                let Some(a) = self.get(h) else { return err(h, INVALID_HANDLE) };
                if let Err(code) = Self::may(a, PERM_WRITE, encrypted, bonded) {
                    return err(h, code);
                }
                let queued: usize = self.prepared.iter().filter(|q| q.0 == link).map(|q| q.3.len()).sum();
                if queued + p.len() - 5 > 512 || self.prepared.len() >= 64 {
                    return err(h, QUEUE_FULL);
                }
                self.prepared.push((link, h, le16(p, 3), p[5..].to_vec()));
                let mut r = p.to_vec();
                r[0] = PREPARE_RSP;
                (Some(r), None)
            }
            EXECUTE if p.len() == 2 => {
                let mine: Vec<(u16, u16, u16, Vec<u8>)> = self.prepared.iter().filter(|q| q.0 == link).cloned().collect();
                self.prepared.retain(|q| q.0 != link);
                if p[1] == 0 || mine.is_empty() {
                    return (Some(Vec::from([EXECUTE_RSP])), None);
                }
                // One characteristic, its pieces in order (as long writes are).
                let h = mine[0].1;
                let mut value = Vec::new();
                for (_, qh, offset, bytes) in &mine {
                    if *qh != h || *offset as usize != value.len() {
                        return err(*qh, INVALID_OFFSET);
                    }
                    value.extend_from_slice(bytes);
                }
                match self.write(link, h, &value, encrypted, bonded) {
                    Ok(served) => (Some(Vec::from([EXECUTE_RSP])), served),
                    Err(code) => err(h, code),
                }
            }
            CONFIRM => (None, Some(Served::Confirmed)),
            // Responses, notifications and indications are the client's (`Client`).
            ERROR | MTU_RSP | FIND_INFO_RSP | FIND_BY_TYPE_RSP | READ_BY_TYPE_RSP | READ_RSP | READ_BLOB_RSP | READ_BY_GROUP_RSP | WRITE_RSP
            | PREPARE_RSP | EXECUTE_RSP | NOTIFY | INDICATE => (None, None),
            // Commands (bit 6) get no answer, unknown ones included.
            _ if op & 0x40 != 0 => (None, None),
            _ => err(0, if p.len() < 3 { INVALID_PDU } else { NOT_SUPPORTED }),
        }
    }
    fn write(&mut self, link: u16, h: u16, value: &[u8], encrypted: bool, bonded: bool) -> Result<Option<Served>, u8> {
        let Some(a) = self.attrs.iter().find(|a| a.handle == h) else { return Err(INVALID_HANDLE) };
        Self::may(a, PERM_WRITE, encrypted, bonded)?;
        let owner = a.owner;
        if a.typ == Uuid::Short(CCCD) {
            if value.len() != 2 {
                return Err(BAD_LENGTH);
            }
            let bits = le16(value, 0) & 3;
            self.cccd.retain(|c| !(c.0 == link && c.1 == h));
            if bits != 0 {
                self.cccd.push((link, h, bits));
            }
            return Ok(Some(Served::Subscribed { owner, handle: self.char_of(h), bits }));
        }
        if value.len() > 512 {
            return Err(BAD_LENGTH);
        }
        if owner == HOST {
            return Err(WRITE_NOT_PERMITTED);
        }
        // The app keeps its own copy; what the host serves for reads is what it last set.
        Ok(Some(Served::Written { owner, handle: h, value: value.to_vec() }))
    }
}

/// A peer's characteristic, as discovered.
#[derive(Clone, Debug, PartialEq)]
pub struct Char {
    pub decl: u16,
    pub value: u16,
    pub props: u8,
    pub uuid: Uuid,
    /// The last handle of its service.
    pub end: u16,
}

/// What the client procedures found or finished, for whoever asked (`who`).
#[derive(Debug, PartialEq)]
pub enum Found {
    Service { who: u8, start: u16, end: u16, uuid: Uuid },
    Char { who: u8, c: Char },
    Desc { who: u8, handle: u16, uuid: Uuid },
    Discovered { who: u8 },
    Value { who: u8, handle: u16, value: Vec<u8> },
    Written { who: u8, handle: u16 },
    Error { who: u8, op: u8, handle: u16, code: u8 },
    /// A notification (false) or indication (true) from the peer.
    Notified { handle: u16, value: Vec<u8>, indication: bool },
    Mtu(u16),
}

#[derive(Clone, Debug)]
enum Op {
    Mtu,
    Services { who: u8, from: u16 },
    Chars { who: u8, svc: usize, from: u16 },
    Descs { who: u8, ch: usize, from: u16 },
    Read { who: u8, handle: u16, acc: Vec<u8> },
    Write { who: u8, handle: u16, value: Vec<u8>, response: bool },
}

/// The client side of one link: one request at a time (ATT allows no more).
pub struct Client {
    pub mtu: u16,
    queue: Vec<Op>,
    pending: Option<(Op, u64)>,
    pub services: Vec<(u16, u16, Uuid)>,
    pub chars: Vec<Char>,
    pub descs: Vec<(u16, Uuid, u16)>,
}

/// A peer that does not answer a request in 30 s has broken ATT (Vol 3 Part F 3.3.3).
pub const TIMEOUT_MS: u64 = 30_000;

impl Client {
    pub fn new() -> Client {
        Client { mtu: 23, queue: Vec::new(), pending: None, services: Vec::new(), chars: Vec::new(), descs: Vec::new() }
    }
    pub fn mtu(&mut self) {
        self.queue.push(Op::Mtu);
    }
    pub fn discover(&mut self, who: u8) {
        self.services.clear();
        self.chars.clear();
        self.descs.clear();
        self.queue.push(Op::Services { who, from: 1 });
    }
    pub fn read(&mut self, who: u8, handle: u16) {
        self.queue.push(Op::Read { who, handle, acc: Vec::new() });
    }
    pub fn write(&mut self, who: u8, handle: u16, value: &[u8], response: bool) {
        self.queue.push(Op::Write { who, handle, value: value.to_vec(), response });
    }
    /// The CCCD of the characteristic whose value is at `value`, if discovered.
    pub fn cccd_of(&self, value: u16) -> Option<u16> {
        let c = self.chars.iter().find(|c| c.value == value)?;
        let next = self.chars.iter().map(|o| o.decl).filter(|&d| d > c.value).min().unwrap_or(c.end.saturating_add(1));
        self.descs.iter().find(|d| d.0 > c.value && d.0 < next && d.1 == Uuid::Short(CCCD)).map(|d| d.0)
    }
    pub fn busy(&self) -> bool {
        self.pending.is_some() || !self.queue.is_empty()
    }
    pub fn timed_out(&self, now: u64) -> bool {
        self.pending.as_ref().is_some_and(|p| now.saturating_sub(p.1) > TIMEOUT_MS)
    }

    /// The next request to send, if none is outstanding. A write command
    /// goes at once and needs no answer.
    pub fn next(&mut self, now: u64, out: &mut Vec<Found>) -> Option<Vec<u8>> {
        while self.pending.is_none() && !self.queue.is_empty() {
            let op = self.queue.remove(0);
            let pdu = self.pdu(&op);
            match pdu {
                Some(p) => {
                    if let Op::Write { response: false, who, handle, .. } = op {
                        out.push(Found::Written { who, handle });
                        return Some(p);
                    }
                    self.pending = Some((op, now));
                    return Some(p);
                }
                None => self.advance(op, out),
            }
        }
        None
    }
    fn pdu(&self, op: &Op) -> Option<Vec<u8>> {
        let mut p = Vec::new();
        match op {
            Op::Mtu => {
                p.push(MTU_REQ);
                p.extend_from_slice(&MTU.to_le_bytes());
            }
            Op::Services { from, .. } => {
                p.push(READ_BY_GROUP);
                p.extend_from_slice(&from.to_le_bytes());
                p.extend_from_slice(&0xffffu16.to_le_bytes());
                p.extend_from_slice(&PRIMARY.to_le_bytes());
            }
            Op::Chars { svc, from, .. } => {
                let (_, end, _) = *self.services.get(*svc)?;
                if *from > end || *from == 0 {
                    return None;
                }
                p.push(READ_BY_TYPE);
                p.extend_from_slice(&from.to_le_bytes());
                p.extend_from_slice(&end.to_le_bytes());
                p.extend_from_slice(&CHARACTERISTIC.to_le_bytes());
            }
            Op::Descs { ch, from, .. } => {
                let c = self.chars.get(*ch)?;
                let end = self.chars.get(ch + 1).filter(|n| n.decl <= c.end).map_or(c.end, |n| n.decl - 1);
                if *from > end || *from == 0 {
                    return None;
                }
                p.push(FIND_INFO);
                p.extend_from_slice(&from.to_le_bytes());
                p.extend_from_slice(&end.to_le_bytes());
            }
            Op::Read { handle, acc, .. } => {
                p.push(if acc.is_empty() { READ } else { READ_BLOB });
                p.extend_from_slice(&handle.to_le_bytes());
                if !acc.is_empty() {
                    p.extend_from_slice(&(acc.len() as u16).to_le_bytes());
                }
            }
            Op::Write { handle, value, response, .. } => {
                p.push(if *response { WRITE_REQ } else { WRITE_CMD });
                p.extend_from_slice(&handle.to_le_bytes());
                let n = value.len().min(self.mtu as usize - 3);
                p.extend_from_slice(&value[..n]);
            }
        }
        Some(p)
    }
    /// A procedure step that sends nothing: on to the next.
    fn advance(&mut self, op: Op, out: &mut Vec<Found>) {
        match op {
            Op::Chars { who, svc, .. } => {
                if svc + 1 < self.services.len() {
                    self.queue.insert(0, Op::Chars { who, svc: svc + 1, from: self.services[svc + 1].0 });
                } else if !self.chars.is_empty() {
                    self.queue.insert(0, Op::Descs { who, ch: 0, from: self.chars[0].value + 1 });
                } else {
                    out.push(Found::Discovered { who });
                }
            }
            Op::Descs { who, ch, .. } => {
                if ch + 1 < self.chars.len() {
                    self.queue.insert(0, Op::Descs { who, ch: ch + 1, from: self.chars[ch + 1].value + 1 });
                } else {
                    out.push(Found::Discovered { who });
                }
            }
            Op::Services { who, .. } => {
                if self.services.is_empty() {
                    out.push(Found::Discovered { who });
                } else {
                    self.queue.insert(0, Op::Chars { who, svc: 0, from: self.services[0].0 });
                }
            }
            _ => {}
        }
    }

    /// One PDU from the peer's server: a response to our request, or a
    /// notification or indication. Returns the confirmation an indication needs.
    pub fn receive(&mut self, p: &[u8], out: &mut Vec<Found>) -> Option<Vec<u8>> {
        let &op = p.first()?;
        if op == NOTIFY || op == INDICATE {
            if p.len() >= 3 {
                out.push(Found::Notified { handle: le16(p, 1), value: p[3..].to_vec(), indication: op == INDICATE });
            }
            return (op == INDICATE).then(|| Vec::from([CONFIRM]));
        }
        let (pending, _) = self.pending.take()?;
        let error = (op == ERROR && p.len() == 5).then(|| (p[1], le16(p, 2), p[4]));
        match pending {
            Op::Mtu => {
                if op == MTU_RSP && p.len() == 3 {
                    self.mtu = le16(p, 1).clamp(23, MTU);
                    out.push(Found::Mtu(self.mtu));
                }
            }
            Op::Services { who, from } => {
                let mut last = 0xffff;
                if op == READ_BY_GROUP_RSP && p.len() >= 2 && p[1] >= 6 {
                    let n = p[1] as usize;
                    for e in p[2..].chunks_exact(n) {
                        let (start, end) = (le16(e, 0), le16(e, 2));
                        if let Some(uuid) = Uuid::from_wire(&e[4..]) {
                            if start >= 1 && end >= start && self.services.len() < 64 {
                                self.services.push((start, end, uuid));
                                out.push(Found::Service { who, start, end, uuid });
                            }
                        }
                        last = end;
                    }
                }
                if error.is_none() && last != 0xffff && last >= from {
                    self.queue.insert(0, Op::Services { who, from: last + 1 });
                } else {
                    self.advance(Op::Services { who, from: 0 }, out);
                }
            }
            Op::Chars { who, svc, from } => {
                let end = self.services.get(svc).map_or(0, |s| s.1);
                let mut last = None;
                if op == READ_BY_TYPE_RSP && p.len() >= 2 && (p[1] == 7 || p[1] == 21) {
                    for e in p[2..].chunks_exact(p[1] as usize) {
                        let decl = le16(e, 0);
                        if let Some(uuid) = Uuid::from_wire(&e[5..]) {
                            let c = Char { decl, value: le16(e, 3), props: e[2], uuid, end };
                            if self.chars.len() < 128 && last.map_or(true, |l| decl > l) {
                                out.push(Found::Char { who, c: c.clone() });
                                self.chars.push(c);
                            }
                        }
                        last = Some(decl);
                    }
                }
                match last {
                    Some(l) if error.is_none() && l < end && l >= from => self.queue.insert(0, Op::Chars { who, svc, from: l + 1 }),
                    _ => self.advance(Op::Chars { who, svc, from: 0 }, out),
                }
            }
            Op::Descs { who, ch, from } => {
                let mut last = None;
                if op == FIND_INFO_RSP && p.len() >= 2 {
                    let n = if p[1] == 1 { 4 } else { 18 };
                    let value = self.chars.get(ch).map_or(0, |c| c.value);
                    for e in p[2..].chunks_exact(n) {
                        let h = le16(e, 0);
                        if let Some(uuid) = Uuid::from_wire(&e[2..]) {
                            if self.descs.len() < 256 {
                                self.descs.push((h, uuid, value));
                                out.push(Found::Desc { who, handle: h, uuid });
                            }
                        }
                        last = Some(h);
                    }
                }
                let end = self.chars.get(ch).map_or(0, |c| self.chars.get(ch + 1).filter(|n| n.decl <= c.end).map_or(c.end, |n| n.decl - 1));
                match last {
                    Some(l) if error.is_none() && l < end && l >= from => self.queue.insert(0, Op::Descs { who, ch, from: l + 1 }),
                    _ => self.advance(Op::Descs { who, ch, from: 0 }, out),
                }
            }
            Op::Read { who, handle, mut acc } => {
                if let Some((_, _, code)) = error {
                    // A long read that reaches the end may be told it is not long.
                    if !acc.is_empty() && (code == NOT_LONG || code == INVALID_OFFSET) {
                        out.push(Found::Value { who, handle, value: acc });
                    } else {
                        out.push(Found::Error { who, op: READ, handle, code });
                    }
                } else if op == READ_RSP || op == READ_BLOB_RSP {
                    let piece = &p[1..];
                    acc.extend_from_slice(piece);
                    // A full piece may mean more: read on with Read Blob, up to 512 bytes.
                    if piece.len() == self.mtu as usize - 1 && acc.len() < 512 {
                        self.queue.insert(0, Op::Read { who, handle, acc });
                    } else {
                        out.push(Found::Value { who, handle, value: acc });
                    }
                }
            }
            Op::Write { who, handle, .. } => match error {
                Some((_, _, code)) => out.push(Found::Error { who, op: WRITE_REQ, handle, code }),
                None if op == WRITE_RSP => out.push(Found::Written { who, handle }),
                None => {}
            },
        }
        None
    }
}
