//! L2CAP on a BR/EDR link (Core v5.4 Vol 3 Part A): the signalling
//! channel (CID 1) that opens and configures the dynamic channels AVDTP and
//! RFCOMM run on, in basic mode. Pure: C-frames in, C-frames and events out.
use alloc::vec::Vec;

pub const SIGNALLING: u16 = 0x0001;
pub const PSM_RFCOMM: u16 = 0x0003;
pub const PSM_AVDTP: u16 = 0x0019;

const COMMAND_REJECT: u8 = 0x01;
const CONNECTION_REQUEST: u8 = 0x02;
const CONNECTION_RESPONSE: u8 = 0x03;
const CONFIGURE_REQUEST: u8 = 0x04;
const CONFIGURE_RESPONSE: u8 = 0x05;
const DISCONNECTION_REQUEST: u8 = 0x06;
const DISCONNECTION_RESPONSE: u8 = 0x07;
const INFORMATION_REQUEST: u8 = 0x0a;
const INFORMATION_RESPONSE: u8 = 0x0b;

/// The MTU this side takes on its channels.
pub const MTU: u16 = 1017;

fn le16(b: &[u8], at: usize) -> u16 {
    b.get(at..at + 2).map_or(0, |s| u16::from_le_bytes([s[0], s[1]]))
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    /// Channel `local` (to the peer's `remote`) for `psm` is open both ways.
    Open { local: u16, remote: u16, psm: u16, mtu: u16 },
    Closed { local: u16 },
    /// A connection the peer asked for and this side refused.
    Refused { psm: u16 },
}

#[derive(Debug)]
struct Chan {
    psm: u16,
    local: u16,
    remote: u16,
    peer_mtu: u16,
    /// Our configuration accepted; theirs accepted.
    ours: bool,
    theirs: bool,
    open: bool,
}

pub struct Signalling {
    chans: Vec<Chan>,
    next: u16,
    ident: u8,
    /// PSMs this side accepts connections on.
    pub accepts: Vec<u16>,
    /// Signalling C-frames for the peer (the payload of CID 1).
    pub out: Vec<Vec<u8>>,
}

fn frame(code: u8, ident: u8, data: &[u8]) -> Vec<u8> {
    let mut f = Vec::from([code, ident]);
    f.extend_from_slice(&(data.len() as u16).to_le_bytes());
    f.extend_from_slice(data);
    f
}

impl Signalling {
    pub fn new(accepts: &[u16]) -> Signalling {
        Signalling { chans: Vec::new(), next: 0x40, ident: 0, accepts: accepts.to_vec(), out: Vec::new() }
    }
    fn ident(&mut self) -> u8 {
        self.ident = self.ident % 255 + 1;
        self.ident
    }
    fn configure(&mut self, remote: u16) {
        let id = self.ident();
        let mut d = remote.to_le_bytes().to_vec();
        d.extend_from_slice(&[0, 0, 0x01, 2]);
        d.extend_from_slice(&MTU.to_le_bytes());
        self.out.push(frame(CONFIGURE_REQUEST, id, &d));
    }
    /// Opens a channel to `psm`: its local CID.
    pub fn connect(&mut self, psm: u16) -> u16 {
        let local = self.next;
        self.next += 1;
        self.chans.push(Chan { psm, local, remote: 0, peer_mtu: 672, ours: false, theirs: false, open: false });
        let id = self.ident();
        let mut d = psm.to_le_bytes().to_vec();
        d.extend_from_slice(&local.to_le_bytes());
        self.out.push(frame(CONNECTION_REQUEST, id, &d));
        local
    }
    pub fn disconnect(&mut self, local: u16) {
        if let Some(c) = self.chans.iter().find(|c| c.local == local) {
            let mut d = c.remote.to_le_bytes().to_vec();
            d.extend_from_slice(&local.to_le_bytes());
            let id = self.ident();
            self.out.push(frame(DISCONNECTION_REQUEST, id, &d));
        }
    }
    pub fn remote_of(&self, local: u16) -> Option<u16> {
        self.chans.iter().find(|c| c.local == local && c.open).map(|c| c.remote)
    }
    pub fn local_of(&self, remote: u16) -> Option<u16> {
        self.chans.iter().find(|c| c.remote == remote).map(|c| c.local)
    }
    fn opened(&mut self, i: usize, ev: &mut Vec<Event>) {
        let c = &mut self.chans[i];
        if c.ours && c.theirs && !c.open {
            c.open = true;
            ev.push(Event::Open { local: c.local, remote: c.remote, psm: c.psm, mtu: c.peer_mtu });
        }
    }

    /// One signalling C-frame from the peer.
    pub fn receive(&mut self, p: &[u8]) -> Vec<Event> {
        let mut ev = Vec::new();
        if p.len() < 4 || p.len() != 4 + le16(p, 2) as usize {
            return ev;
        }
        let (code, id, d) = (p[0], p[1], &p[4..]);
        match code {
            CONNECTION_REQUEST if d.len() == 4 => {
                let (psm, scid) = (le16(d, 0), le16(d, 2));
                if !self.accepts.contains(&psm) {
                    // PSM not supported.
                    self.out.push(frame(CONNECTION_RESPONSE, id, &[0, 0, d[2], d[3], 2, 0, 0, 0]));
                    ev.push(Event::Refused { psm });
                    return ev;
                }
                let local = self.next;
                self.next += 1;
                self.chans.push(Chan { psm, local, remote: scid, peer_mtu: 672, ours: false, theirs: false, open: false });
                let mut r = local.to_le_bytes().to_vec();
                r.extend_from_slice(&scid.to_le_bytes());
                r.extend_from_slice(&[0, 0, 0, 0]);
                self.out.push(frame(CONNECTION_RESPONSE, id, &r));
                self.configure(scid);
            }
            CONNECTION_RESPONSE if d.len() == 8 => {
                let (dcid, scid, result) = (le16(d, 0), le16(d, 2), le16(d, 4));
                match result {
                    0 => {
                        if let Some(c) = self.chans.iter_mut().find(|c| c.local == scid) {
                            c.remote = dcid;
                            self.configure(dcid);
                        }
                    }
                    // Pending: a final response follows.
                    1 => {}
                    _ => {
                        self.chans.retain(|c| c.local != scid);
                        ev.push(Event::Closed { local: scid });
                    }
                }
            }
            CONFIGURE_REQUEST if d.len() >= 4 => {
                let dcid = le16(d, 0);
                let Some(i) = self.chans.iter().position(|c| c.local == dcid) else {
                    // Invalid CID in request.
                    self.out.push(frame(COMMAND_REJECT, id, &[2, 0, d[0], d[1], 0, 0]));
                    return ev;
                };
                // Options: the MTU is taken; others are hints or refused as unknown.
                let mut at = 4;
                let mut unknown = Vec::new();
                while at + 2 <= d.len() {
                    let (t, l) = (d[at], d[at + 1] as usize);
                    let v = d.get(at + 2..at + 2 + l).unwrap_or(&[]);
                    match t & 0x7f {
                        0x01 if l == 2 => self.chans[i].peer_mtu = le16(v, 0).max(48),
                        // Flush timeout and QoS: accepted as given.
                        0x02 | 0x03 => {}
                        _ if t & 0x80 != 0 => {}
                        _ => unknown.push(t),
                    }
                    at += 2 + l;
                }
                let remote = self.chans[i].remote;
                let mut r = remote.to_le_bytes().to_vec();
                r.extend_from_slice(&[0, 0]);
                if unknown.is_empty() {
                    r.extend_from_slice(&[0, 0]);
                    self.chans[i].theirs = true;
                } else {
                    r.extend_from_slice(&[3, 0]);
                    for t in unknown {
                        r.extend_from_slice(&[t, 0]);
                    }
                }
                self.out.push(frame(CONFIGURE_RESPONSE, id, &r));
                self.opened(i, &mut ev);
            }
            CONFIGURE_RESPONSE if d.len() >= 6 => {
                let (scid, result) = (le16(d, 0), le16(d, 4));
                if let Some(i) = self.chans.iter().position(|c| c.local == scid) {
                    if result == 0 {
                        self.chans[i].ours = true;
                        self.opened(i, &mut ev);
                    }
                }
            }
            DISCONNECTION_REQUEST if d.len() == 4 => {
                let (dcid, scid) = (le16(d, 0), le16(d, 2));
                self.out.push(frame(DISCONNECTION_RESPONSE, id, d));
                if self.chans.iter().any(|c| c.local == dcid && c.remote == scid) {
                    self.chans.retain(|c| c.local != dcid);
                    ev.push(Event::Closed { local: dcid });
                }
            }
            DISCONNECTION_RESPONSE if d.len() == 4 => {
                let scid = le16(d, 2);
                self.chans.retain(|c| c.local != scid);
                ev.push(Event::Closed { local: scid });
            }
            INFORMATION_REQUEST if d.len() == 2 => {
                // Extended features: none beyond basic mode; fixed channels: signalling.
                let r: Vec<u8> = match le16(d, 0) {
                    2 => Vec::from([2, 0, 0, 0, 0, 0, 0, 0]),
                    3 => Vec::from([3, 0, 0, 0, 0x02, 0, 0, 0, 0, 0, 0, 0]),
                    t => {
                        let b = t.to_le_bytes();
                        Vec::from([b[0], b[1], 1, 0])
                    }
                };
                self.out.push(frame(INFORMATION_RESPONSE, id, &r));
            }
            COMMAND_REJECT | INFORMATION_RESPONSE => {}
            // Command not understood.
            _ => self.out.push(frame(COMMAND_REJECT, id, &[0, 0])),
        }
        ev
    }
}
