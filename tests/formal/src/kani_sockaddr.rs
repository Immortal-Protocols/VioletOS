//! Kani harnesses for runtime/open/sockaddr.rs.
//!
//! The shipped file is the root module crate::sockaddr (lib.rs names it by
//! #[path]), so these harnesses call the code the phone runs.
//!
//! Bound used by every harness on `parse`: the input is any slice of 0 to
//! CAP (32) bytes with any contents, and either socket family. The runtime
//! hands parse at most MAX (28) bytes, so CAP covers every length it can
//! see and four bytes more. Lengths above 32 are not covered by Kani. parse
//! reads no byte past index 23, which kani_sockaddr_parse_ignores_the_tail
//! shows for the lengths in the bound.
//!
//! `encode` and `udp_name` take fixed-size values, so their harnesses cover
//! every input with no bound at all.

use crate::sockaddr::{
    encode, parse, udp_name, AF_INET, AF_INET6, EAFNOSUPPORT, EINVAL, ENETUNREACH, LOOPBACK, MAX,
};

/// The longest input a harness gives parse.
const CAP: usize = 32;

/// Any bytes and any length up to CAP.
fn any_input() -> ([u8; CAP], usize) {
    let b: [u8; CAP] = kani::any();
    let n: usize = kani::any();
    kani::assume(n <= CAP);
    (b, n)
}

/// What parse must answer, written from the file's header comment and not
/// from its code: byte by byte, with no slices and no iterators.
fn spec(b: &[u8; CAP], n: usize, v6: bool) -> Result<(u32, u16), i32> {
    if n < 8 {
        return Err(EINVAL);
    }
    let family = (b[0] as u32) | ((b[1] as u32) << 8);
    let port = ((b[2] as u16) << 8) | (b[3] as u16);
    if family == AF_INET {
        let ip = ((b[4] as u32) << 24) | ((b[5] as u32) << 16) | ((b[6] as u32) << 8) | (b[7] as u32);
        return Ok((ip, port));
    }
    if family != AF_INET6 || !v6 {
        return Err(EAFNOSUPPORT);
    }
    if n < 24 {
        return Err(EINVAL);
    }
    let mut i = 8;
    let mut zeros10 = true;
    while i < 18 {
        if b[i] != 0 {
            zeros10 = false;
        }
        i += 1;
    }
    let low = ((b[20] as u32) << 24) | ((b[21] as u32) << 16) | ((b[22] as u32) << 8) | (b[23] as u32);
    if zeros10 && b[18] == 0xff && b[19] == 0xff {
        return Ok((low, port));
    }
    if zeros10 && b[18] == 0 && b[19] == 0 && low == 0 {
        return Ok((0, port));
    }
    if zeros10 && b[18] == 0 && b[19] == 0 && low == 1 {
        return Ok((LOOPBACK, port));
    }
    Err(ENETUNREACH)
}

// Bound: any 0..=32 bytes, both socket families. Unwind 17 covers the two
// all-zero scans in parse (10 and 12 bytes) and the scan in spec.
// Covers G4 for parse (no panic, no overflow, no read out of bounds, ends)
// and that the answer is exactly the documented one for every such input.
// Does not cover inputs longer than 32 bytes.
#[kani::proof]
#[kani::unwind(17)]
fn kani_sockaddr_parse_matches_spec() {
    let (b, n) = any_input();
    let v6: bool = kani::any();
    assert_eq!(parse(&b[..n], v6), spec(&b, n, v6));
}

// Bound: as above. A refusal is one of the three documented error numbers,
// an input shorter than 8 bytes is always EINVAL, and an AF_INET socket
// never accepts an AF_INET6 address.
#[kani::proof]
#[kani::unwind(17)]
fn kani_sockaddr_parse_refusals_are_the_documented_ones() {
    let (b, n) = any_input();
    let v6: bool = kani::any();
    let r = parse(&b[..n], v6);
    if let Err(e) = r {
        assert!(e == EINVAL || e == EAFNOSUPPORT || e == ENETUNREACH);
    }
    if n < 8 {
        assert_eq!(r, Err(EINVAL));
    }
    if n >= 8 && !v6 && u16::from_le_bytes([b[0], b[1]]) as u32 == AF_INET6 {
        assert_eq!(r, Err(EAFNOSUPPORT));
    }
    // An AF_INET6 socket accepts everything an AF_INET socket accepts.
    if let Ok(a) = parse(&b[..n], false) {
        assert_eq!(parse(&b[..n], true), Ok(a));
    }
}

// Bound: two inputs of any lengths 0..=32. The answer depends only on the
// bytes parse is entitled to read: the first 8 of an AF_INET address, the
// first 24 of an AF_INET6 one. Two inputs that agree there, and are both
// long enough, get the same answer. So flowinfo's neighbours past byte 23
// (the scope id) and any stale bytes after the address cannot change it.
// Unwind 25 covers the harness's own 24-byte comparison.
#[kani::proof]
#[kani::unwind(25)]
fn kani_sockaddr_parse_ignores_the_tail() {
    let (a, n) = any_input();
    let (b, m) = any_input();
    let v6: bool = kani::any();
    kani::assume(n >= 8 && m >= 8);
    let mut i = 0;
    let mut same8 = true;
    let mut same24 = true;
    while i < 24 {
        if a[i] != b[i] {
            same24 = false;
            if i < 8 {
                same8 = false;
            }
        }
        i += 1;
    }
    let family = u16::from_le_bytes([a[0], a[1]]) as u32;
    if same8 && (family != AF_INET6 || !v6) {
        assert_eq!(parse(&a[..n], v6), parse(&b[..m], v6));
    }
    if same24 && n >= 24 && m >= 24 {
        assert_eq!(parse(&a[..n], v6), parse(&b[..m], v6));
    }
}

// No bound: every address, every port, both families. What encode writes
// is the right length for the family, lies inside its buffer, names the
// family, carries the port, and is zero wherever no field lives (so no
// stale byte reaches the app).
#[kani::proof]
#[kani::unwind(29)]
fn kani_sockaddr_encode_is_well_formed() {
    let ip: u32 = kani::any();
    let port: u16 = kani::any();
    let v6: bool = kani::any();
    let (b, n) = encode((ip, port), v6);
    assert!(n <= MAX);
    assert_eq!(n, if v6 { 28 } else { 16 });
    let family = u16::from_le_bytes([b[0], b[1]]) as u32;
    assert_eq!(family, if v6 { AF_INET6 } else { AF_INET });
    assert_eq!(u16::from_be_bytes([b[2], b[3]]), port);
    // IPv4: the address, then sin_zero and the unused tail are zero.
    // IPv6: flowinfo (4..8) and the scope id (24..28) are zero.
    let mut i = 0;
    while i < MAX {
        let field = if v6 { i < 4 || (8..24).contains(&i) } else { i < 8 };
        if !field {
            assert_eq!(b[i], 0);
        }
        i += 1;
    }
    if !v6 {
        assert_eq!(u32::from_be_bytes([b[4], b[5], b[6], b[7]]), ip);
    }
}

// No bound: every address, every port, both families. An address the
// runtime gives an app parses back to the same address, on a socket of the
// family it was written for. The IPv4 form also parses on an AF_INET6
// socket, and the IPv6 form is refused by an AF_INET socket.
#[kani::proof]
#[kani::unwind(17)]
fn kani_sockaddr_encode_round_trips() {
    let ip: u32 = kani::any();
    let port: u16 = kani::any();
    let v6: bool = kani::any();
    let (b, n) = encode((ip, port), v6);
    assert_eq!(parse(&b[..n], v6), Ok((ip, port)));
    if v6 {
        assert_eq!(parse(&b[..n], false), Err(EAFNOSUPPORT));
        // The 24-byte form (RFC 2133, no scope id) reads the same.
        assert_eq!(parse(&b[..24], true), Ok((ip, port)));
    } else {
        assert_eq!(parse(&b[..n], true), Ok((ip, port)));
        // The whole buffer reads the same as the stated length.
        assert_eq!(parse(&b, false), Ok((ip, port)));
    }
}

// Bound: any 0..=32 bytes, both socket families and both families to write
// back. An accepted input, written back and read again, is the address it
// was first read as. parse maps several IPv6 spellings to one IPv4 address
// (::ffff:127.0.0.1 and ::1), so the bytes may differ; the address may not.
#[kani::proof]
#[kani::unwind(17)]
fn kani_sockaddr_accepted_input_round_trips() {
    let (b, n) = any_input();
    let v6: bool = kani::any();
    let out6: bool = kani::any();
    if let Ok(addr) = parse(&b[..n], v6) {
        let (e, len) = encode(addr, out6);
        assert_eq!(parse(&e[..len], out6), Ok(addr));
    }
}

// No bound: every bound address and every network address. getsockname of
// a UDP socket: a socket bound to a real address keeps it; a socket never
// on the network keeps what it was bound to; a wildcard socket on the
// network takes the network's address, and never a port of zero unless it
// was bound to port zero itself.
#[kani::proof]
fn kani_sockaddr_udp_name_keeps_bound_address() {
    let bound: (u32, u16) = kani::any();
    let network: Option<(u32, u16)> = kani::any();
    let name = udp_name(bound, network);
    if bound.0 != 0 || network.is_none() {
        assert_eq!(name, bound);
    }
    if let Some((ip, port)) = network {
        if bound.0 == 0 {
            assert_eq!(name.0, ip);
            assert_eq!(name.1, if port != 0 { port } else { bound.1 });
        }
    }
    // The name's parts come from the two inputs and nowhere else.
    assert!(name.0 == bound.0 || network.map(|n| n.0) == Some(name.0));
    assert!(name.1 == bound.1 || network.map(|n| n.1) == Some(name.1));
    if bound.1 != 0 {
        assert_ne!(name.1, 0);
    }
}
