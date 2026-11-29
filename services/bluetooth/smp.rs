//! The Security Manager (Bluetooth Core v5.4, Vol 3 Part H): LE Secure
//! Connections pairing on one link, in either role. Pure: SMP PDUs in, SMP
//! PDUs and decisions out; random bytes and the user's answer are handed in.
//!
//! - Only LE Secure Connections. A peer that does not set the SC bit (legacy
//!   pairing, whose keys a passive listener can recover) is refused with
//!   Authentication Requirements; so is a peer in debug mode (its public
//!   key is the specification's debug key) and a public key not on P-256.
//! - This side is DisplayYesNo with MITM and bonding: numeric comparison
//!   with phones and computers, Just Works with mice (the user still says
//!   yes on the trusted UI: `Out::Ask`), and passkey entry, this side
//!   showing the six digits, with keyboards.
//! - Keys: the LTK comes from the Diffie-Hellman key (f5); each side may
//!   send its identity (IRK and identity address). No CSRK, no legacy keys.
use super::crypto::{self, f4, f5, f6, g2, rev, same, KeyPair};
use alloc::vec::Vec;

pub const CID: u16 = 6;

pub const PAIRING_REQUEST: u8 = 0x01;
pub const PAIRING_RESPONSE: u8 = 0x02;
pub const CONFIRM: u8 = 0x03;
pub const RANDOM: u8 = 0x04;
pub const FAILED: u8 = 0x05;
pub const IDENTITY_INFO: u8 = 0x08;
pub const IDENTITY_ADDRESS: u8 = 0x09;
pub const SECURITY_REQUEST: u8 = 0x0b;
pub const PUBLIC_KEY: u8 = 0x0c;
pub const DHKEY_CHECK: u8 = 0x0d;

// Pairing Failed reasons.
pub const PASSKEY_FAILED: u8 = 0x01;
pub const AUTH_REQUIREMENTS: u8 = 0x03;
pub const CONFIRM_FAILED: u8 = 0x04;
pub const NOT_SUPPORTED: u8 = 0x05;
pub const KEY_SIZE: u8 = 0x06;
pub const UNSPECIFIED: u8 = 0x08;
pub const INVALID: u8 = 0x0a;
pub const DHKEY_FAILED: u8 = 0x0b;
pub const NUMERIC_FAILED: u8 = 0x0c;

pub const IO_DISPLAY_ONLY: u8 = 0;
pub const IO_DISPLAY_YES_NO: u8 = 1;
pub const IO_KEYBOARD_ONLY: u8 = 2;
pub const IO_NONE: u8 = 3;
pub const IO_KEYBOARD_DISPLAY: u8 = 4;

pub const AUTH_BOND: u8 = 0x01;
pub const AUTH_MITM: u8 = 0x04;
pub const AUTH_SC: u8 = 0x08;
pub const KEY_ID: u8 = 0x02;

/// What this side says it can do.
pub const OUR_IO: u8 = IO_DISPLAY_YES_NO;
pub const OUR_AUTH: u8 = AUTH_BOND | AUTH_MITM | AUTH_SC;

/// SMP gives up after 30 s without progress (Vol 3 Part H 3.4).
pub const TIMEOUT_MS: u64 = 30_000;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Method {
    JustWorks,
    Numeric,
    /// Passkey entry: this side shows the digits, the peer types them.
    Passkey,
}

/// The association model for these IO capabilities (Vol 3 Part H Table
/// 2.8, LE Secure Connections). Passkey entry where this side would have
/// to type is not offered: this side is DisplayYesNo, so it never types.
pub fn method(init_io: u8, init_auth: u8, resp_io: u8, resp_auth: u8) -> Method {
    if (init_auth | resp_auth) & AUTH_MITM == 0 {
        return Method::JustWorks;
    }
    let display = |io: u8| matches!(io, IO_DISPLAY_YES_NO | IO_KEYBOARD_DISPLAY);
    if init_io == IO_NONE || resp_io == IO_NONE {
        Method::JustWorks
    } else if display(init_io) && display(resp_io) {
        Method::Numeric
    } else if init_io == IO_KEYBOARD_ONLY || resp_io == IO_KEYBOARD_ONLY || init_io == IO_KEYBOARD_DISPLAY || resp_io == IO_KEYBOARD_DISPLAY {
        Method::Passkey
    } else {
        Method::JustWorks
    }
}

/// What the host should do.
#[derive(Debug, PartialEq)]
pub enum Out {
    /// An SMP PDU for the peer.
    Send(Vec<u8>),
    /// Ask the user on the trusted UI: Some(digits) to compare or (passkey)
    /// to type on the peer, None for Just Works. `user` gives the answer.
    Ask(Method, Option<u32>),
    /// Initiator: start encryption with this LTK (most significant byte first).
    Encrypt([u8; 16]),
    /// Responder: the LTK the controller will ask for.
    Ltk([u8; 16]),
    /// Paired; the keys for the bond.
    Done(Keys),
    /// Pairing ended with this reason (sent to the peer too, when ours).
    Failed(u8),
}

#[derive(Clone, Debug, PartialEq, Default)]
pub struct Keys {
    pub ltk: [u8; 16],
    pub irk: Option<[u8; 16]>,
    /// The peer's identity: address type and address (wire order).
    pub identity: Option<(u8, [u8; 6])>,
    /// Numeric comparison or passkey: a man in the middle was excluded.
    pub authenticated: bool,
    /// Both sides asked for a bond.
    pub bond: bool,
}

#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    Idle,
    Response,
    PeerKey,
    Confirm,
    Random,
    User,
    Check,
    Encrypted,
    Keys,
    Done,
    Failed,
}

/// One link's pairing.
pub struct Smp {
    pub initiator: bool,
    /// This side's IO capability (the phone is always DisplayYesNo; a
    /// keyboard-only side types the peer's digits: `entered`).
    pub io: u8,
    step: Step,
    /// The pairing request and response, as sent (code first).
    req: [u8; 7],
    rsp: [u8; 7],
    pub method: Method,
    key: Option<KeyPair>,
    peer_x: [u8; 32],
    peer_y: [u8; 32],
    dhkey: [u8; 32],
    /// This side's nonce and the peer's (for passkey entry, the round's).
    ours: [u8; 16],
    theirs: [u8; 16],
    peer_confirm: [u8; 16],
    /// Passkey entry: the six digits and the round (0..20).
    passkey: u32,
    round: u8,
    /// The user's answer, and (responder) the initiator's check value if it came first.
    answered: Option<bool>,
    early_check: Option<[u8; 16]>,
    pending_round: Option<Vec<u8>>,
    mac_key: [u8; 16],
    ltk: [u8; 16],
    /// Our address and the peer's: type, then 6 bytes in wire order.
    local: (u8, [u8; 6]),
    peer: (u8, [u8; 6]),
    /// This side's identity, sent in key distribution.
    our_irk: [u8; 16],
    keys: Keys,
    /// Keys still to come from the peer, still to send (KEY_ID bits).
    expect: u8,
    give: u8,
    pub started_ms: u64,
}

fn addr7(a: &(u8, [u8; 6])) -> [u8; 7] {
    let mut out = [0u8; 7];
    out[0] = a.0 & 1;
    out[1..].copy_from_slice(&rev::<6>(&a.1));
    out
}

impl Smp {
    /// `local`, `peer`: (address type, address in wire order) of each side.
    pub fn new(initiator: bool, local: (u8, [u8; 6]), peer: (u8, [u8; 6]), our_irk: [u8; 16], now_ms: u64) -> Smp {
        Smp {
            initiator,
            io: OUR_IO,
            step: Step::Idle,
            req: [0; 7],
            rsp: [0; 7],
            method: Method::JustWorks,
            key: None,
            peer_x: [0; 32],
            peer_y: [0; 32],
            dhkey: [0; 32],
            ours: [0; 16],
            theirs: [0; 16],
            peer_confirm: [0; 16],
            passkey: 0,
            round: 0,
            answered: None,
            early_check: None,
            pending_round: None,
            mac_key: [0; 16],
            ltk: [0; 16],
            local,
            peer,
            our_irk,
            keys: Keys::default(),
            expect: 0,
            give: 0,
            started_ms: now_ms,
        }
    }
    pub fn busy(&self) -> bool {
        !matches!(self.step, Step::Done | Step::Failed)
    }
    pub fn failed(&self) -> bool {
        self.step == Step::Failed
    }

    fn fail(&mut self, reason: u8, out: &mut Vec<Out>) {
        if self.step != Step::Failed {
            self.step = Step::Failed;
            out.push(Out::Send(Vec::from([FAILED, reason])));
            out.push(Out::Failed(reason));
        }
    }

    /// The host refuses this pairing (`reason` to the peer).
    pub fn abort(&mut self, reason: u8) -> Vec<Out> {
        let mut out = Vec::new();
        if self.busy() {
            self.fail(reason, &mut out);
        }
        out
    }

    /// Initiator: the pairing request.
    pub fn start(&mut self) -> Vec<Out> {
        self.req = [PAIRING_REQUEST, self.io, 0, OUR_AUTH, 16, KEY_ID, KEY_ID];
        self.step = Step::Response;
        Vec::from([Out::Send(self.req.to_vec())])
    }

    fn keypair(&mut self, random: &mut dyn FnMut(&mut [u8])) -> bool {
        for _ in 0..8 {
            let mut d = [0u8; 32];
            random(&mut d);
            if let Some(k) = KeyPair::from_private(d) {
                self.key = Some(k);
                return true;
            }
        }
        false
    }
    fn public_key(&self) -> Vec<u8> {
        let k = self.key.as_ref().unwrap();
        let mut p = Vec::with_capacity(65);
        p.push(PUBLIC_KEY);
        p.extend_from_slice(&rev::<32>(&k.x));
        p.extend_from_slice(&rev::<32>(&k.y));
        p
    }
    /// PKax, PKbx: the initiator's and the responder's X.
    fn xs(&self) -> ([u8; 32], [u8; 32]) {
        let ours = self.key.as_ref().map_or([0; 32], |k| k.x);
        if self.initiator { (ours, self.peer_x) } else { (self.peer_x, ours) }
    }
    /// Na, Nb.
    fn nonces(&self) -> ([u8; 16], [u8; 16]) {
        if self.initiator { (self.ours, self.theirs) } else { (self.theirs, self.ours) }
    }
    /// The bit of the passkey this round commits to.
    fn r_bit(&self) -> u8 {
        0x80 | (self.passkey >> self.round & 1) as u8
    }
    fn confirm_of(&self, nonce: &[u8; 16], ours: bool) -> [u8; 16] {
        let (pa, pb) = self.xs();
        let z = if self.method == Method::Passkey { self.r_bit() } else { 0 };
        // Cx = f4(PKx, PKy, Nx, z): x the side that made the nonce.
        let mine_first = ours == self.initiator;
        if mine_first { f4(&pa, &pb, nonce, z) } else { f4(&pb, &pa, nonce, z) }
    }
    fn send_confirm(&mut self, random: &mut dyn FnMut(&mut [u8]), out: &mut Vec<Out>) {
        random(&mut self.ours);
        let c = self.confirm_of(&self.ours, true);
        let mut p = Vec::from([CONFIRM]);
        p.extend_from_slice(&rev::<16>(&c));
        out.push(Out::Send(p));
    }
    fn send_random(&self, out: &mut Vec<Out>) {
        let mut p = Vec::from([RANDOM]);
        p.extend_from_slice(&rev::<16>(&self.ours));
        out.push(Out::Send(p));
    }
    fn io(&self, initiator: bool) -> [u8; 3] {
        let p = if initiator { &self.req } else { &self.rsp };
        [p[3], p[2], p[1]]
    }
    fn r(&self) -> [u8; 16] {
        let mut r = [0u8; 16];
        if self.method == Method::Passkey {
            r[12..].copy_from_slice(&self.passkey.to_be_bytes());
        }
        r
    }
    /// Ea (initiator's) or Eb.
    fn check_value(&self, initiator: bool) -> [u8; 16] {
        let (na, nb) = self.nonces();
        let (a, b) = if self.initiator { (addr7(&self.local), addr7(&self.peer)) } else { (addr7(&self.peer), addr7(&self.local)) };
        if initiator {
            f6(&self.mac_key, &na, &nb, &self.r(), &self.io(true), &a, &b)
        } else {
            f6(&self.mac_key, &nb, &na, &self.r(), &self.io(false), &b, &a)
        }
    }
    fn derive(&mut self) {
        let (na, nb) = self.nonces();
        let (a, b) = if self.initiator { (addr7(&self.local), addr7(&self.peer)) } else { (addr7(&self.peer), addr7(&self.local)) };
        let (mac, ltk) = f5(&self.dhkey, &na, &nb, &a, &b);
        self.mac_key = mac;
        self.ltk = ltk;
    }
    fn send_check(&self, initiator: bool, out: &mut Vec<Out>) {
        let mut p = Vec::from([DHKEY_CHECK]);
        p.extend_from_slice(&rev::<16>(&self.check_value(initiator)));
        out.push(Out::Send(p));
    }
    /// Numeric comparison's six digits.
    pub fn digits(&self) -> u32 {
        let (pa, pb) = self.xs();
        let (na, nb) = self.nonces();
        g2(&pa, &pb, &na, &nb) % 1_000_000
    }

    /// A keyboard-only side: the digits the user typed. The initiator then
    /// commits to the first round.
    pub fn entered(&mut self, passkey: u32, random: &mut dyn FnMut(&mut [u8])) -> Vec<Out> {
        let mut out = Vec::new();
        if self.method == Method::Passkey && self.io == IO_KEYBOARD_ONLY && self.step == Step::Confirm && self.answered.is_none() {
            self.passkey = passkey % 1_000_000;
            self.answered = Some(true);
            if self.initiator {
                self.send_confirm(random, &mut out);
            } else if let Some(c) = self.pending_round.take() {
                return self.receive(&c, random);
            }
        }
        out
    }

    /// The user's answer on the trusted UI.
    pub fn user(&mut self, yes: bool) -> Vec<Out> {
        let mut out = Vec::new();
        if self.step != Step::User && !(self.method == Method::Passkey && self.busy()) {
            return out;
        }
        if !yes {
            let reason = match self.method {
                Method::Numeric => NUMERIC_FAILED,
                Method::Passkey => PASSKEY_FAILED,
                Method::JustWorks => UNSPECIFIED,
            };
            self.fail(reason, &mut out);
            return out;
        }
        self.answered = Some(true);
        if self.step != Step::User {
            return out;
        }
        self.stage2(&mut out);
        out
    }
    /// After the nonces (and the user's yes): the DHKey check.
    fn stage2(&mut self, out: &mut Vec<Out>) {
        self.derive();
        self.step = Step::Check;
        if self.initiator {
            self.send_check(true, out);
        } else if let Some(ea) = self.early_check.take() {
            self.peer_check(ea, out);
        }
    }
    /// Responder: the initiator's Ea.
    fn peer_check(&mut self, ea: [u8; 16], out: &mut Vec<Out>) {
        if !same(&ea, &self.check_value(true)) {
            return self.fail(DHKEY_FAILED, out);
        }
        self.send_check(false, out);
        self.step = Step::Encrypted;
        out.push(Out::Ltk(self.ltk));
    }

    /// The link is encrypted with the new LTK: key distribution.
    pub fn encrypted(&mut self) -> Vec<Out> {
        let mut out = Vec::new();
        if self.step != Step::Encrypted {
            return out;
        }
        let (init_dist, resp_dist) = (self.rsp[5], self.rsp[6]);
        self.keys.ltk = self.ltk;
        self.keys.authenticated = self.method != Method::JustWorks;
        self.keys.bond = self.req[3] & self.rsp[3] & AUTH_BOND != 0;
        (self.expect, self.give) = if self.initiator { (resp_dist & KEY_ID, init_dist & KEY_ID) } else { (init_dist & KEY_ID, resp_dist & KEY_ID) };
        self.step = Step::Keys;
        // The responder distributes first.
        if !self.initiator {
            self.distribute(&mut out);
        }
        self.finish(&mut out);
        out
    }
    fn distribute(&mut self, out: &mut Vec<Out>) {
        if self.give & KEY_ID != 0 {
            let mut p = Vec::from([IDENTITY_INFO]);
            p.extend_from_slice(&rev::<16>(&self.our_irk));
            out.push(Out::Send(p));
            let mut p = Vec::from([IDENTITY_ADDRESS, self.local.0 & 1]);
            p.extend_from_slice(&self.local.1);
            out.push(Out::Send(p));
        }
        self.give = 0;
    }
    fn finish(&mut self, out: &mut Vec<Out>) {
        if self.step == Step::Keys && self.expect == 0 {
            if self.initiator {
                self.distribute(out);
            }
            if self.give == 0 {
                self.step = Step::Done;
                out.push(Out::Done(self.keys.clone()));
            }
        }
    }

    /// No progress for TIMEOUT_MS.
    pub fn tick(&mut self, now_ms: u64) -> Vec<Out> {
        let mut out = Vec::new();
        if self.busy() && self.step != Step::Idle && now_ms.saturating_sub(self.started_ms) > TIMEOUT_MS {
            self.fail(UNSPECIFIED, &mut out);
        }
        out
    }

    /// One SMP PDU from the peer.
    pub fn receive(&mut self, p: &[u8], random: &mut dyn FnMut(&mut [u8])) -> Vec<Out> {
        let mut out = Vec::new();
        let Some(&code) = p.first() else { return out };
        if self.step == Step::Failed || self.step == Step::Done {
            return out;
        }
        let len_ok = |n: usize| p.len() == n;
        match (code, self.step) {
            (FAILED, _) => {
                self.step = Step::Failed;
                out.push(Out::Failed(p.get(1).copied().unwrap_or(UNSPECIFIED)));
            }
            // Responder: a request.
            (PAIRING_REQUEST, Step::Idle) if !self.initiator && len_ok(7) => {
                self.req.copy_from_slice(p);
                if p[3] & AUTH_SC == 0 {
                    self.fail(AUTH_REQUIREMENTS, &mut out);
                } else if p[4] < 16 {
                    // Full-length keys only.
                    self.fail(KEY_SIZE, &mut out);
                } else if p[1] > IO_KEYBOARD_DISPLAY {
                    self.fail(INVALID, &mut out);
                } else {
                    self.rsp = [PAIRING_RESPONSE, self.io, 0, OUR_AUTH, 16, p[5] & KEY_ID, p[6] & KEY_ID];
                    self.method = method(p[1], p[3], self.io, OUR_AUTH);
                    out.push(Out::Send(self.rsp.to_vec()));
                    self.step = Step::PeerKey;
                }
            }
            // Initiator: the response.
            (PAIRING_RESPONSE, Step::Response) if self.initiator && len_ok(7) => {
                self.rsp.copy_from_slice(p);
                if p[3] & AUTH_SC == 0 {
                    self.fail(AUTH_REQUIREMENTS, &mut out);
                } else if p[4] < 16 {
                    self.fail(KEY_SIZE, &mut out);
                } else if p[1] > IO_KEYBOARD_DISPLAY {
                    self.fail(INVALID, &mut out);
                } else if !self.keypair(random) {
                    self.fail(UNSPECIFIED, &mut out);
                } else {
                    // The response may only take away key bits we asked for.
                    self.rsp[5] &= self.req[5];
                    self.rsp[6] &= self.req[6];
                    self.method = method(self.io, OUR_AUTH, p[1], p[3]);
                    out.push(Out::Send(self.public_key()));
                    self.step = Step::PeerKey;
                }
            }
            (PUBLIC_KEY, Step::PeerKey) if len_ok(65) => {
                self.peer_x = rev::<32>(&p[1..33]);
                self.peer_y = rev::<32>(&p[33..65]);
                if same(&self.peer_x, &crypto::DEBUG_X) || (!self.initiator && !self.keypair(random)) {
                    return { self.fail(AUTH_REQUIREMENTS, &mut out); out };
                }
                // Our own key reflected back gives the attacker the DHKey.
                if self.key.as_ref().is_some_and(|k| same(&k.x, &self.peer_x)) {
                    return { self.fail(INVALID, &mut out); out };
                }
                let Some(dh) = self.key.as_ref().unwrap().shared(&self.peer_x, &self.peer_y) else {
                    return { self.fail(DHKEY_FAILED, &mut out); out };
                };
                self.dhkey = dh;
                if !self.initiator {
                    out.push(Out::Send(self.public_key()));
                }
                if self.method == Method::Passkey && self.io == IO_KEYBOARD_ONLY {
                    // This side types the digits the peer shows (`entered`).
                    self.round = 0;
                    self.step = Step::Confirm;
                    self.answered = None;
                    out.push(Out::Ask(Method::Passkey, None));
                    return out;
                } else if self.method == Method::Passkey {
                    let mut b = [0u8; 4];
                    random(&mut b);
                    self.passkey = u32::from_le_bytes(b) % 1_000_000;
                    self.round = 0;
                    out.push(Out::Ask(Method::Passkey, Some(self.passkey)));
                    if self.initiator {
                        self.send_confirm(random, &mut out);
                    }
                } else if !self.initiator {
                    // The responder commits to its nonce first.
                    self.send_confirm(random, &mut out);
                    self.step = Step::Random;
                    return out;
                }
                self.step = Step::Confirm;
            }
            (CONFIRM, Step::Confirm) if self.io == IO_KEYBOARD_ONLY && self.method == Method::Passkey && self.answered.is_none() && len_ok(17) => {
                // The initiator committed before the digits were typed here.
                self.pending_round = Some(p.to_vec());
            }
            (CONFIRM, Step::Confirm) if len_ok(17) => {
                self.peer_confirm = rev::<16>(&p[1..]);
                if self.initiator {
                    if self.method != Method::Passkey {
                        random(&mut self.ours);
                    }
                    self.send_random(&mut out);
                } else {
                    // Passkey entry, responder: commit to this round's nonce.
                    self.send_confirm(random, &mut out);
                }
                self.step = Step::Random;
            }
            (RANDOM, Step::Random) if len_ok(17) => {
                self.theirs = rev::<16>(&p[1..]);
                let checks = if self.initiator || self.method == Method::Passkey {
                    same(&self.confirm_of(&self.theirs, false), &self.peer_confirm)
                } else {
                    true
                };
                if !checks {
                    return { self.fail(CONFIRM_FAILED, &mut out); out };
                }
                if !self.initiator {
                    self.send_random(&mut out);
                }
                if self.method == Method::Passkey {
                    self.round += 1;
                    if self.round < 20 {
                        self.step = Step::Confirm;
                        if self.initiator {
                            self.send_confirm(random, &mut out);
                        }
                        return out;
                    }
                    // The digits were shown; the rounds proved the peer typed them.
                    self.step = Step::User;
                    if self.answered != Some(false) {
                        self.stage2(&mut out);
                    }
                    return out;
                }
                self.step = Step::User;
                let shown = (self.method == Method::Numeric).then(|| self.digits());
                out.push(Out::Ask(self.method, shown));
            }
            (DHKEY_CHECK, Step::User) if !self.initiator && len_ok(17) => {
                // The initiator's user said yes before ours did.
                self.early_check = Some(rev::<16>(&p[1..]));
            }
            (DHKEY_CHECK, Step::Check) if len_ok(17) => {
                let e = rev::<16>(&p[1..]);
                if self.initiator {
                    if !same(&e, &self.check_value(false)) {
                        return { self.fail(DHKEY_FAILED, &mut out); out };
                    }
                    self.step = Step::Encrypted;
                    out.push(Out::Encrypt(self.ltk));
                } else {
                    self.peer_check(e, &mut out);
                }
            }
            (IDENTITY_INFO, Step::Keys) if self.expect & KEY_ID != 0 && len_ok(17) => {
                self.keys.irk = Some(rev::<16>(&p[1..]));
            }
            (IDENTITY_ADDRESS, Step::Keys) if self.expect & KEY_ID != 0 && len_ok(8) => {
                let mut a = [0u8; 6];
                a.copy_from_slice(&p[2..8]);
                self.keys.identity = Some((p[1] & 1, a));
                self.expect &= !KEY_ID;
                self.finish(&mut out);
            }
            (SECURITY_REQUEST, _) => {}
            // Anything out of order ends the pairing.
            _ => self.fail(if p.len() > 65 { INVALID } else { UNSPECIFIED }, &mut out),
        }
        out
    }
}
