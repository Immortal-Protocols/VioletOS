//! RFCOMM (Bluetooth RFCOMM 1.2, on 3GPP TS 07.10 basic mode) for HFP:
//! frames with their FCS, the multiplexer on DLCI 0, parameter negotiation
//! (PN), modem status (MSC), one data channel, without credit-based flow
//! control (PN offers none). Pure: the payload of the RFCOMM L2CAP channel
//! in and out.
use alloc::vec::Vec;

pub const SABM: u8 = 0x2f;
pub const UA: u8 = 0x63;
pub const DM: u8 = 0x0f;
pub const DISC: u8 = 0x43;
pub const UIH: u8 = 0xef;
const PF: u8 = 0x10;

const PN: u8 = 0x20;
const MSC: u8 = 0x38;

/// The frame check sequence (TS 07.10 5.2.1.6): CRC-8, x^8 + x^2 + x + 1,
/// reflected, over the address and control (and length, except for UIH).
pub fn fcs(data: &[u8]) -> u8 {
    let mut crc: u8 = 0xff;
    for &b in data {
        crc ^= b;
        for _ in 0..8 {
            crc = if crc & 1 != 0 { (crc >> 1) ^ 0xe0 } else { crc >> 1 };
        }
    }
    0xff - crc
}

/// A frame: address (EA, C/R, DLCI), control, length, information, FCS.
pub fn frame(dlci: u8, cr: bool, control: u8, info: &[u8]) -> Vec<u8> {
    let mut f = Vec::from([dlci << 2 | (cr as u8) << 1 | 1, control]);
    if info.len() < 128 {
        f.push((info.len() as u8) << 1 | 1);
    } else {
        f.extend_from_slice(&((info.len() as u16) << 1).to_le_bytes());
    }
    let covered = if control & !PF == UIH { 2 } else { f.len() };
    let check = fcs(&f[..covered]);
    f.extend_from_slice(info);
    f.push(check);
    f
}

/// One parsed frame: (dlci, C/R, control, information).
pub fn parse(f: &[u8]) -> Option<(u8, bool, u8, Vec<u8>)> {
    if f.len() < 4 || f[0] & 1 == 0 {
        return None;
    }
    let (len, head) = if f[2] & 1 == 1 { ((f[2] >> 1) as usize, 3) } else { ((u16::from_le_bytes([f[2], f[3]]) >> 1) as usize, 4) };
    if f.len() != head + len + 1 {
        return None;
    }
    let control = f[1];
    let covered = if control & !PF == UIH { 2 } else { head };
    if fcs(&f[..covered]) != f[head + len] {
        return None;
    }
    Some((f[0] >> 2, f[0] >> 1 & 1 == 1, control, f[head..head + len].to_vec()))
}

#[derive(Debug, PartialEq)]
pub enum Event {
    /// The data channel `dlci` is open (both modem statuses exchanged).
    Open(u8),
    Data(u8, Vec<u8>),
    Closed(u8),
}

/// One RFCOMM session on an L2CAP channel. The initiator (the side that
/// opened the L2CAP channel) sets C/R in commands; the responder clears it.
pub struct Session {
    initiator: bool,
    mux: bool,
    /// Data channels: dlci, open, our MSC answered, theirs received.
    chans: Vec<(u8, bool, bool, bool)>,
    /// The channel the initiator wants, until the multiplexer is up.
    want: Option<u8>,
    pub frame_size: u16,
    pub out: Vec<Vec<u8>>,
}

fn mux_msg(kind: u8, cr: bool, value: &[u8]) -> Vec<u8> {
    let mut m = Vec::from([kind << 2 | (cr as u8) << 1 | 1, (value.len() as u8) << 1 | 1]);
    m.extend_from_slice(value);
    m
}

impl Session {
    pub fn new(initiator: bool) -> Session {
        Session { initiator, mux: false, chans: Vec::new(), want: None, frame_size: 127, out: Vec::new() }
    }
    /// The C/R bit of a command we send.
    fn cmd_cr(&self) -> bool {
        self.initiator
    }
    /// Initiator: open server channel `channel` (DLCI = channel << 1, the
    /// initiator's direction bit clear).
    pub fn open(&mut self, channel: u8) {
        let dlci = channel << 1;
        if !self.mux {
            self.want = Some(dlci);
            self.out.push(frame(0, true, SABM | PF, &[]));
            return;
        }
        self.negotiate(dlci);
    }
    fn negotiate(&mut self, dlci: u8) {
        // PN: dlci, no credit flow, priority 7, ack timer 0, frame size, retransmissions 0, window 0.
        let fs = self.frame_size.to_le_bytes();
        let m = mux_msg(PN, true, &[dlci, 0, 7, 0, fs[0], fs[1], 0, 0]);
        self.out.push(frame(0, self.cmd_cr(), UIH, &m));
    }
    pub fn send(&mut self, dlci: u8, data: &[u8]) -> bool {
        if !self.chans.iter().any(|c| c.0 == dlci && c.1) {
            return false;
        }
        for piece in data.chunks(self.frame_size as usize) {
            let f = frame(dlci, self.cmd_cr(), UIH, piece);
            self.out.push(f);
        }
        true
    }
    fn msc(&mut self, dlci: u8, cr: bool) {
        // Modem status: RTC, RTR, DV set.
        let m = mux_msg(MSC, cr, &[dlci << 2 | 0b11, 0x8d]);
        self.out.push(frame(0, self.cmd_cr(), UIH, &m));
    }

    /// One frame from the peer.
    pub fn receive(&mut self, f: &[u8]) -> Vec<Event> {
        let mut ev = Vec::new();
        let Some((dlci, cr, control, info)) = parse(f) else { return ev };
        // Is it a command (C/R is the peer's side: set by the initiator for commands)?
        let command = cr != self.initiator;
        match control & !PF {
            SABM if command => {
                if dlci == 0 {
                    self.mux = true;
                    self.out.push(frame(0, !self.initiator, UA | PF, &[]));
                } else if self.mux {
                    if !self.chans.iter().any(|c| c.0 == dlci) {
                        self.chans.push((dlci, false, false, false));
                    }
                    self.out.push(frame(dlci, !self.initiator, UA | PF, &[]));
                    self.msc(dlci, true);
                } else {
                    self.out.push(frame(dlci, !self.initiator, DM | PF, &[]));
                }
            }
            UA => {
                if dlci == 0 {
                    self.mux = true;
                    if let Some(d) = self.want.take() {
                        self.negotiate(d);
                    }
                } else if let Some(c) = self.chans.iter_mut().find(|c| c.0 == dlci) {
                    let _ = c;
                    self.msc(dlci, true);
                }
            }
            DM => {
                self.chans.retain(|c| c.0 != dlci);
                ev.push(Event::Closed(dlci));
            }
            DISC if command => {
                self.out.push(frame(dlci, !self.initiator, UA | PF, &[]));
                if dlci == 0 {
                    for c in core::mem::take(&mut self.chans) {
                        ev.push(Event::Closed(c.0));
                    }
                    self.mux = false;
                } else {
                    self.chans.retain(|c| c.0 != dlci);
                    ev.push(Event::Closed(dlci));
                }
            }
            UIH if dlci == 0 && info.len() >= 2 => {
                let (kind, mcr, len) = (info[0] >> 2, info[0] >> 1 & 1 == 1, (info[1] >> 1) as usize);
                let value = info.get(2..2 + len).unwrap_or(&[]);
                match kind {
                    PN if mcr && value.len() == 8 => {
                        // Take their frame size if it is smaller; offer no credit flow.
                        let theirs = u16::from_le_bytes([value[4], value[5]]);
                        self.frame_size = self.frame_size.min(theirs.max(23));
                        let fs = self.frame_size.to_le_bytes();
                        let m = mux_msg(PN, false, &[value[0], 0, value[2], 0, fs[0], fs[1], 0, 0]);
                        self.out.push(frame(0, self.cmd_cr(), UIH, &m));
                    }
                    PN if value.len() == 8 => {
                        let size = u16::from_le_bytes([value[4], value[5]]);
                        self.frame_size = self.frame_size.min(size.max(23));
                        let d = value[0];
                        self.chans.push((d, false, false, false));
                        self.out.push(frame(d, true, SABM | PF, &[]));
                    }
                    MSC if value.len() >= 2 => {
                        let d = value[0] >> 2;
                        if mcr {
                            // Their status: answered with the same value.
                            let m = mux_msg(MSC, false, value);
                            self.out.push(frame(0, self.cmd_cr(), UIH, &m));
                            if let Some(c) = self.chans.iter_mut().find(|c| c.0 == d) {
                                c.3 = true;
                            }
                        } else if let Some(c) = self.chans.iter_mut().find(|c| c.0 == d) {
                            c.2 = true;
                        }
                        if let Some(c) = self.chans.iter_mut().find(|c| c.0 == d && c.2 && c.3 && !c.1) {
                            c.1 = true;
                            ev.push(Event::Open(d));
                        }
                    }
                    _ => {}
                }
            }
            UIH if dlci != 0 && self.chans.iter().any(|c| c.0 == dlci && c.1) => ev.push(Event::Data(dlci, info)),
            _ => {}
        }
        ev
    }
}
