//! A Wi-Fi network's credential beyond its WPA2 key: the password a WPA3
//! (SAE) join needs, or what an 802.1X (Enterprise) join signs in with.
//!
//! Settings builds it (apps/lib/violet/src/wifi.rs includes this file) and
//! keeps it in /data/networks with the network; the Open Runtime hands it to
//! Radio in pieces (WIFI_SECRET in runtime/protocol.rs) before the join;
//! Radio assembles it in a `Store` and keeps it (to join again after a link
//! failure) until another one starts or the Open Runtime drops it; only the
//! join that comes right after the upload takes it (`take_fresh`).
//!
//! The record is a run of fields, each a tag, a 16-bit little-endian length
//! and the bytes. Unknown tags are skipped, so an older Radio reads a newer
//! record; a field may appear once.
//!
//! Pure `core` code with no allocation: Radio, the host tests and Settings
//! build it unchanged.

/// The largest record (the bytes Radio keeps for it).
pub const MAX: usize = 6144;
/// The bytes of one WIFI_SECRET piece (a message's data and tail).
pub const PIECE: usize = 40;

pub const SSID: u8 = 1;
pub const METHOD: u8 = 2;
/// SAE: the password. PEAP: the account's password.
pub const PASSWORD: u8 = 3;
/// PEAP: the account inside the tunnel. EAP-TLS: the identity.
pub const IDENTITY: u8 = 4;
/// What goes out before the tunnel exists (PEAP), e.g. "anonymous@realm".
/// Without it, the identity is used.
pub const OUTER: u8 = 5;
/// The authority (DER certificate) the server's certificate must chain to.
pub const CA: u8 = 6;
/// The DNS name the server's certificate must carry.
pub const SERVER: u8 = 7;
/// EAP-TLS: the client certificate and its private key (DER: PKCS#1 or SEC1).
pub const CERT: u8 = 8;
pub const KEY: u8 = 9;
/// FLAG_* bits (one byte).
pub const FLAGS: u8 = 10;

/// WPA3-Personal: SAE, with PSK where the access point also offers it and SAE
/// cannot be used (sae.rs `choose`).
pub const METHOD_SAE: u8 = 1;
/// PEAPv0 with EAP-MSCHAPv2.
pub const METHOD_PEAP: u8 = 2;
/// EAP-TLS.
pub const METHOD_TLS: u8 = 3;

/// The network is known to take SAE (joined with it before, or it sent
/// Transition Disable): never PSK there again.
pub const FLAG_SAE_ONLY: u8 = 1;
/// PEAP: refuse a server that does not bind the tunnel (cryptobinding).
pub const FLAG_BINDING: u8 = 2;

/// Field limits: SSID 32 bytes, names (identity, outer, server) 64, a
/// password 128 (SAE allows longer; Settings types at most 63).
pub const NAME_MAX: usize = 64;
pub const PASSWORD_MAX: usize = 128;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Credential<'a> {
    pub ssid: &'a [u8],
    pub method: u8,
    pub password: &'a [u8],
    pub identity: &'a [u8],
    pub outer: &'a [u8],
    pub ca: &'a [u8],
    pub server: &'a [u8],
    pub cert: &'a [u8],
    pub key: &'a [u8],
    pub flags: u8,
}

impl<'a> Credential<'a> {
    pub fn sae(&self) -> bool {
        self.method == METHOD_SAE
    }
    pub fn eap(&self) -> bool {
        matches!(self.method, METHOD_PEAP | METHOD_TLS)
    }
    /// The identity that goes out in the clear.
    pub fn outer_identity(&self) -> &'a [u8] {
        if self.outer.is_empty() { self.identity } else { self.outer }
    }
    /// Whether the fields this method needs are there and within their limits.
    /// An 802.1X credential always names an authority and a server name: there
    /// is no way to ask for a server that is not checked.
    pub fn complete(&self) -> bool {
        let name = |b: &[u8]| !b.is_empty() && b.len() <= NAME_MAX;
        if self.ssid.is_empty() || self.ssid.len() > 32 || self.password.len() > PASSWORD_MAX || self.outer.len() > NAME_MAX {
            return false;
        }
        match self.method {
            METHOD_SAE => !self.password.is_empty(),
            METHOD_PEAP => name(self.identity) && !self.password.is_empty() && !self.ca.is_empty() && name(self.server),
            METHOD_TLS => {
                name(self.identity) && !self.ca.is_empty() && name(self.server) && !self.cert.is_empty() && !self.key.is_empty()
            }
            _ => false,
        }
    }
}

/// Read a record. None: malformed (a field past the end, a field twice, a
/// method or flags field that is not one byte) or incomplete for its method.
pub fn parse(mut bytes: &[u8]) -> Option<Credential<'_>> {
    let mut c = Credential::default();
    let mut seen = 0u32;
    while !bytes.is_empty() {
        let (tag, len) = (*bytes.first()?, u16::from_le_bytes([*bytes.get(1)?, *bytes.get(2)?]) as usize);
        let value = bytes.get(3..3 + len)?;
        bytes = &bytes[3 + len..];
        if tag < 32 {
            if seen & (1 << tag) != 0 {
                return None;
            }
            seen |= 1 << tag;
        }
        match tag {
            SSID => c.ssid = value,
            METHOD if len == 1 => c.method = value[0],
            PASSWORD => c.password = value,
            IDENTITY => c.identity = value,
            OUTER => c.outer = value,
            CA => c.ca = value,
            SERVER => c.server = value,
            CERT => c.cert = value,
            KEY => c.key = value,
            FLAGS if len == 1 => c.flags = value[0],
            METHOD | FLAGS => return None,
            _ => {}
        }
    }
    c.complete().then_some(c)
}

/// Write `c` into `out`: its length, or None if it is incomplete or does not fit.
pub fn build(c: &Credential, out: &mut [u8]) -> Option<usize> {
    if !c.complete() {
        return None;
    }
    let mut at = 0;
    let fields: [(u8, &[u8]); 10] = [
        (SSID, c.ssid),
        (METHOD, core::slice::from_ref(&c.method)),
        (PASSWORD, c.password),
        (IDENTITY, c.identity),
        (OUTER, c.outer),
        (CA, c.ca),
        (SERVER, c.server),
        (CERT, c.cert),
        (KEY, c.key),
        (FLAGS, core::slice::from_ref(&c.flags)),
    ];
    for (tag, value) in fields {
        if value.is_empty() || (tag == FLAGS && c.flags == 0) {
            continue;
        }
        let end = at + 3 + value.len();
        if value.len() > u16::MAX as usize || end > out.len().min(MAX) {
            return None;
        }
        out[at] = tag;
        out[at + 1..at + 3].copy_from_slice(&(value.len() as u16).to_le_bytes());
        out[at + 3..end].copy_from_slice(value);
        at = end;
    }
    Some(at)
}

/// The same record with `flags` set as well (Settings after a join with SAE
/// or a Transition Disable). None if `record` is not one.
pub fn with_flags(record: &[u8], flags: u8, out: &mut [u8]) -> Option<usize> {
    let mut c = parse(record)?;
    c.flags |= flags;
    build(&c, out)
}

fn wipe(b: &mut [u8]) {
    for x in b {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

/// Radio's copy: the record being uploaded, then the one kept for the boot.
pub struct Store {
    bytes: [u8; MAX],
    /// The whole length the upload announced, and how much of it has come.
    total: usize,
    filled: usize,
    /// Whole, and not yet taken by a join request.
    fresh: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Piece {
    /// Taken; more to come.
    More,
    /// The last piece: the record is whole and well formed.
    Complete,
    /// Out of order, too long, or the whole is malformed: the store is empty.
    Refused,
}

impl Store {
    pub const fn new() -> Store {
        Store { bytes: [0; MAX], total: 0, filled: 0, fresh: false }
    }

    /// Drop the credential (and every byte of it).
    pub fn clear(&mut self) {
        wipe(&mut self.bytes[..self.filled.max(self.total).min(MAX)]);
        self.total = 0;
        self.filled = 0;
        self.fresh = false;
    }

    /// For a join request: whether the credential was uploaded whole since the
    /// last join request (it then counts for this join), and from now on not.
    pub fn take_fresh(&mut self) -> bool {
        core::mem::take(&mut self.fresh)
    }

    /// One WIFI_SECRET piece: `offset` (value), `total` (arg), 40 bytes.
    pub fn piece(&mut self, offset: u32, total: u32, data: &[u8; PIECE]) -> Piece {
        let (offset, total) = (offset as usize, total as usize);
        if offset == 0 {
            self.clear();
            if total == 0 || total > MAX {
                return Piece::Refused;
            }
            self.total = total;
        }
        if self.total == 0 || total != self.total || offset != self.filled || offset >= total {
            self.clear();
            return Piece::Refused;
        }
        let n = PIECE.min(total - offset);
        self.bytes[offset..offset + n].copy_from_slice(&data[..n]);
        self.filled += n;
        if self.filled < total {
            return Piece::More;
        }
        if parse(&self.bytes[..total]).is_none() {
            self.clear();
            return Piece::Refused;
        }
        self.fresh = true;
        Piece::Complete
    }

    /// The whole credential, if it is for `ssid`.
    pub fn get(&self, ssid: &[u8]) -> Option<Credential<'_>> {
        if self.total == 0 || self.filled != self.total {
            return None;
        }
        parse(&self.bytes[..self.total]).filter(|c| c.ssid == ssid)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peap<'a>() -> Credential<'a> {
        Credential {
            ssid: b"Office",
            method: METHOD_PEAP,
            password: b"hunter22",
            identity: b"rose@violet.test",
            outer: b"anonymous@violet.test",
            ca: &[0x30, 0x82, 1, 2],
            server: b"radius.violet.test",
            ..Default::default()
        }
    }

    #[test]
    fn a_record_reads_back_as_written() {
        let mut out = [0u8; 512];
        let n = build(&peap(), &mut out).unwrap();
        assert_eq!(parse(&out[..n]), Some(peap()));
        let sae = Credential { ssid: b"Home", method: METHOD_SAE, password: b"correct horse", flags: FLAG_SAE_ONLY, ..Default::default() };
        let n = build(&sae, &mut out).unwrap();
        assert_eq!(parse(&out[..n]).unwrap(), sae);
        assert_eq!(parse(&out[..n]).unwrap().outer_identity(), b"");
        // Flags added later keep everything else.
        let mut more = [0u8; 512];
        let n = build(&peap(), &mut out).unwrap();
        let m = with_flags(&out[..n], FLAG_BINDING, &mut more).unwrap();
        assert_eq!(parse(&more[..m]).unwrap(), Credential { flags: FLAG_BINDING, ..peap() });
    }

    #[test]
    fn an_enterprise_record_always_names_its_server_and_authority() {
        let mut out = [0u8; 512];
        for c in [
            Credential { ca: b"", ..peap() },
            Credential { server: b"", ..peap() },
            Credential { password: b"", ..peap() },
            Credential { identity: b"", ..peap() },
            Credential { method: METHOD_TLS, ..peap() },
            Credential { method: 9, ..peap() },
            Credential { ssid: b"", ..peap() },
            Credential { ssid: &[b'x'; 33], ..peap() },
        ] {
            assert_eq!(build(&c, &mut out), None, "{c:?}");
        }
        let tls = Credential { method: METHOD_TLS, password: b"", cert: b"c", key: b"k", ..peap() };
        assert!(build(&tls, &mut out).is_some());
    }

    #[test]
    fn malformed_records_are_refused() {
        let mut out = [0u8; 512];
        let n = build(&peap(), &mut out).unwrap();
        assert!(parse(&out[..n - 1]).is_none(), "a field past the end");
        let mut twice = out[..n].to_vec();
        twice.extend_from_slice(&[SERVER, 1, 0, b'x']);
        assert!(parse(&twice).is_none(), "a field twice");
        let mut unknown = out[..n].to_vec();
        unknown.extend_from_slice(&[200, 2, 0, 1, 2]);
        assert_eq!(parse(&unknown), Some(peap()), "an unknown field is skipped");
        let mut wide = out[..n].to_vec();
        wide.extend_from_slice(&[FLAGS, 2, 0, 1, 1]);
        assert!(parse(&wide).is_none());
    }

    fn upload(store: &mut Store, record: &[u8]) -> Piece {
        let mut last = Piece::Refused;
        for (i, chunk) in record.chunks(PIECE).enumerate() {
            let mut piece = [0u8; PIECE];
            piece[..chunk.len()].copy_from_slice(chunk);
            last = store.piece((i * PIECE) as u32, record.len() as u32, &piece);
        }
        last
    }

    #[test]
    fn pieces_make_the_record_in_order_only() {
        let mut out = [0u8; 512];
        let n = build(&peap(), &mut out).unwrap();
        let mut store = Store::new();
        assert_eq!(upload(&mut store, &out[..n]), Piece::Complete);
        assert_eq!(store.get(b"Office"), Some(peap()));
        assert_eq!(store.get(b"Other"), None);
        // One join takes it; the next (with no upload before it) does not,
        // though the record stays for a rejoin.
        assert!(store.take_fresh() && !store.take_fresh());
        assert_eq!(store.get(b"Office"), Some(peap()));
        assert_eq!(upload(&mut store, &out[..n]), Piece::Complete);
        store.clear();
        assert!(!store.take_fresh() && store.get(b"Office").is_none());
        // A piece out of order empties the store.
        let mut s2 = Store::new();
        let mut piece = [0u8; PIECE];
        piece.copy_from_slice(&out[..PIECE]);
        assert_eq!(s2.piece(0, n as u32, &piece), Piece::More);
        assert_eq!(s2.piece(80, n as u32, &piece), Piece::Refused);
        assert_eq!(s2.get(b"Office"), None);
        // So does a piece of an upload that was never started.
        assert_eq!(s2.piece(40, n as u32, &piece), Piece::Refused);
        // A new upload replaces the kept one; a malformed one leaves nothing.
        let sae = Credential { ssid: b"Home", method: METHOD_SAE, password: b"pw", ..Default::default() };
        let m = build(&sae, &mut out).unwrap();
        assert_eq!(upload(&mut store, &out[..m]), Piece::Complete);
        assert_eq!(store.get(b"Office"), None);
        assert_eq!(store.get(b"Home"), Some(sae));
        assert_eq!(upload(&mut store, &out[..m - 1]), Piece::Refused);
        assert_eq!(store.get(b"Home"), None);
        assert!(store.bytes.iter().all(|&b| b == 0), "nothing of it is left");
        // Too long, or empty.
        assert_eq!(store.piece(0, (MAX + 1) as u32, &piece), Piece::Refused);
        assert_eq!(store.piece(0, 0, &piece), Piece::Refused);
    }
}
