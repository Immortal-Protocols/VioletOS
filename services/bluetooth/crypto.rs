//! The Security Manager's cryptographic functions (Bluetooth Core v5.4,
//! Vol 3 Part H 2.2): AES-CMAC (RFC 4493) over BearSSL's constant-time
//! AES-128, f4, f5, f6, g2, h6 and ah, and P-256 key pairs and
//! Diffie-Hellman from BearSSL (crypto.c).
//!
//! Every value here is in the order the specification writes it: most
//! significant byte first. SMP PDUs carry them least significant byte first;
//! smp.rs reverses them at the edge (`rev`).

extern "C" {
    fn bt_aes128(key: *const u8, block: *mut u8);
    fn bt_p256_public(private: *const u8, out: *mut u8) -> i32;
    fn bt_p256_shared(private: *const u8, peer: *const u8, x: *mut u8) -> i32;
}

/// e(key, block): one AES-128 block.
pub fn aes(key: &[u8; 16], block: &[u8; 16]) -> [u8; 16] {
    let mut b = *block;
    unsafe { bt_aes128(key.as_ptr(), b.as_mut_ptr()) };
    b
}

fn double(b: &[u8; 16]) -> [u8; 16] {
    let mut out = [0u8; 16];
    let mut carry = 0u8;
    for i in (0..16).rev() {
        out[i] = b[i] << 1 | carry;
        carry = b[i] >> 7;
    }
    // Constant time: the reduction is applied by mask, not by branch.
    out[15] ^= 0x87 & 0u8.wrapping_sub(carry);
    out
}

/// AES-CMAC (RFC 4493) of the concatenation of `parts`.
pub fn cmac(key: &[u8; 16], parts: &[&[u8]]) -> [u8; 16] {
    let k1 = double(&aes(key, &[0; 16]));
    let k2 = double(&k1);
    let len: usize = parts.iter().map(|p| p.len()).sum();
    let blocks = if len == 0 { 1 } else { (len + 15) / 16 };
    let mut x = [0u8; 16];
    let mut block = [0u8; 16];
    let mut fill = 0usize;
    let mut bytes = parts.iter().flat_map(|p| p.iter().copied());
    for n in 0..blocks {
        fill = 0;
        block = [0; 16];
        while fill < 16 {
            match bytes.next() {
                Some(b) => {
                    block[fill] = b;
                    fill += 1;
                }
                None => break,
            }
        }
        if n + 1 < blocks {
            for i in 0..16 {
                x[i] ^= block[i];
            }
            x = aes(key, &x);
        }
    }
    // The last block: whole (K1), or padded with 10..0 (K2).
    let sub = if fill == 16 {
        k1
    } else {
        block[fill] = 0x80;
        k2
    };
    for i in 0..16 {
        x[i] ^= block[i] ^ sub[i];
    }
    aes(key, &x)
}

/// f4(U, V, X, Z): the LE Secure Connections confirm value.
pub fn f4(u: &[u8; 32], v: &[u8; 32], x: &[u8; 16], z: u8) -> [u8; 16] {
    cmac(x, &[u, v, &[z]])
}

const SALT: [u8; 16] = [0x6c, 0x88, 0x83, 0x91, 0xaa, 0xf5, 0xa5, 0x38, 0x60, 0x37, 0x0b, 0xdb, 0x5a, 0x60, 0x83, 0xbe];

/// f5(W, N1, N2, A1, A2): (MacKey, LTK) from the Diffie-Hellman key. A1 and
/// A2 are 56 bits: the address type (0 public, 1 random), then the address.
pub fn f5(w: &[u8; 32], n1: &[u8; 16], n2: &[u8; 16], a1: &[u8; 7], a2: &[u8; 7]) -> ([u8; 16], [u8; 16]) {
    let t = cmac(&SALT, &[w]);
    let key = |counter: u8| cmac(&t, &[&[counter], b"btle", n1, n2, a1, a2, &[0x01, 0x00]]);
    (key(0), key(1))
}

/// f6(W, N1, N2, R, IOcap, A1, A2): the DHKey check value.
pub fn f6(w: &[u8; 16], n1: &[u8; 16], n2: &[u8; 16], r: &[u8; 16], io: &[u8; 3], a1: &[u8; 7], a2: &[u8; 7]) -> [u8; 16] {
    cmac(w, &[n1, n2, r, io, a1, a2])
}

/// g2(U, V, X, Y) as 32 bits; the six digits both sides show are this mod 10^6.
pub fn g2(u: &[u8; 32], v: &[u8; 32], x: &[u8; 16], y: &[u8; 16]) -> u32 {
    let m = cmac(x, &[u, v, y]);
    u32::from_be_bytes([m[12], m[13], m[14], m[15]])
}

/// h6(W, keyID): key derivation between transports.
pub fn h6(w: &[u8; 16], key_id: &[u8; 4]) -> [u8; 16] {
    cmac(w, &[key_id])
}

/// ah(k, r): the hash of a resolvable private address, from the 24-bit prand.
pub fn ah(irk: &[u8; 16], prand: u32) -> u32 {
    let mut r = [0u8; 16];
    r[13..].copy_from_slice(&prand.to_be_bytes()[1..]);
    let e = aes(irk, &r);
    u32::from_be_bytes([0, e[13], e[14], e[15]])
}

/// Whether the 6-byte address (most significant byte first) is a resolvable
/// private address made from `irk`.
pub fn resolves(irk: &[u8; 16], addr: &[u8; 6]) -> bool {
    if addr[0] >> 6 != 0b01 {
        return false;
    }
    let prand = u32::from_be_bytes([0, addr[0], addr[1], addr[2]]);
    let hash = u32::from_be_bytes([0, addr[3], addr[4], addr[5]]);
    ah(irk, prand) == hash
}

/// A P-256 key pair: the private scalar and the public point (X, Y), big-endian.
pub struct KeyPair {
    pub private: [u8; 32],
    pub x: [u8; 32],
    pub y: [u8; 32],
}
impl Drop for KeyPair {
    fn drop(&mut self) {
        for b in self.private.iter_mut() {
            unsafe { core::ptr::write_volatile(b, 0) };
        }
    }
}

/// n - 1 for P-256: a private scalar must lie in [1, n - 1].
const N_MINUS_1: [u8; 32] = [
    0xff, 0xff, 0xff, 0xff, 0x00, 0x00, 0x00, 0x00, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xbc, 0xe6, 0xfa, 0xad, 0xa7, 0x17,
    0x9e, 0x84, 0xf3, 0xb9, 0xca, 0xc2, 0xfc, 0x63, 0x25, 0x50,
];

impl KeyPair {
    /// The key pair of 32 random bytes; None when they are not a valid
    /// scalar (zero or at least n: try other bytes).
    pub fn from_private(private: [u8; 32]) -> Option<KeyPair> {
        if private.iter().all(|&b| b == 0) || private > N_MINUS_1 {
            return None;
        }
        let mut out = [0u8; 65];
        if unsafe { bt_p256_public(private.as_ptr(), out.as_mut_ptr()) } != 1 {
            return None;
        }
        let mut k = KeyPair { private, x: [0; 32], y: [0; 32] };
        k.x.copy_from_slice(&out[1..33]);
        k.y.copy_from_slice(&out[33..65]);
        Some(k)
    }
    /// The Diffie-Hellman key with the peer's point; None when the point is
    /// not on the curve.
    pub fn shared(&self, x: &[u8; 32], y: &[u8; 32]) -> Option<[u8; 32]> {
        let mut p = [0u8; 65];
        p[0] = 4;
        p[1..33].copy_from_slice(x);
        p[33..].copy_from_slice(y);
        let mut out = [0u8; 32];
        (unsafe { bt_p256_shared(self.private.as_ptr(), p.as_ptr(), out.as_mut_ptr()) } == 1).then_some(out)
    }
}

/// The public key X of the specification's debug private key (Vol 3 Part H
/// 2.3.5.6.1). A peer that sends it is in debug mode: anyone can decrypt
/// that link, so pairing with it is refused.
pub const DEBUG_X: [u8; 32] = [
    0x20, 0xb0, 0x03, 0xd2, 0xf2, 0x97, 0xbe, 0x2c, 0x5e, 0x2c, 0x83, 0xa7, 0xe9, 0xf9, 0xa5, 0xb9, 0xef, 0xf4, 0x91, 0x11, 0xac, 0xf4,
    0xfd, 0xdb, 0xcc, 0x03, 0x01, 0x48, 0x0e, 0x35, 0x9d, 0xe6,
];

/// Constant-time equality.
pub fn same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |d, (x, y)| d | (x ^ y)) == 0
}

/// A copy with the bytes in the other order (the wire's).
pub fn rev<const N: usize>(b: &[u8]) -> [u8; N] {
    let mut out = [0u8; N];
    for (o, i) in out.iter_mut().zip(b.iter().rev()) {
        *o = *i;
    }
    out
}
