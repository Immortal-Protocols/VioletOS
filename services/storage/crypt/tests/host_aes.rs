//! XTS with this machine's AES instructions, for the power-cut tests.
//!
//! They mount thousands of volumes, and four fifths of their time went to the
//! bitsliced AES. Only the build of services/storage/tests/host.rs asks for this
//! (`--cfg host_aes`, tools/run_unit_tests.py). No image contains it, and
//! crypt/tests/host.rs and tests/integration still run the shipped ciphers.
//! This module stands in for xts.rs, which it wraps unchanged.
use super::{aes, sha};

#[path = "../xts.rs"]
mod shipped;

pub struct Xts {
    shipped: shipped::Xts,
    data: aes::Aes256,
    tweak: aes::Aes256,
}

impl core::ops::Deref for Xts {
    type Target = shipped::Xts;
    fn deref(&self) -> &shipped::Xts {
        &self.shipped
    }
}

impl Xts {
    pub fn new(key: &[u8; 64]) -> Xts {
        let half = |k: &[u8]| aes::Aes256::new(k.try_into().unwrap());
        Xts { shipped: shipped::Xts::new(key), data: half(&key[..32]), tweak: half(&key[32..]) }
    }
    pub fn sector(&self, n: u64, sector: &mut [u8], decrypt: bool) {
        #[cfg(target_arch = "x86_64")]
        if std::arch::is_x86_feature_detected!("aes") {
            // SAFETY: the CPU has the instructions.
            return unsafe { x86(self, n, sector, decrypt) };
        }
        #[cfg(target_arch = "aarch64")]
        if std::arch::is_aarch64_feature_detected!("aes") {
            // SAFETY: the CPU has the instructions.
            return unsafe { self.shipped.sector_instructions(n, sector, decrypt) };
        }
        self.shipped.sector(n, sector, decrypt);
    }
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "aes")]
unsafe fn x86(xts: &Xts, n: u64, sector: &mut [u8], decrypt: bool) {
    use core::arch::x86_64::*;
    let load = |b: &[u8; 16]| _mm_loadu_si128(b.as_ptr().cast());
    let (k, tk) = (xts.data.round_keys(decrypt).each_ref().map(load), xts.tweak.round_keys(false).each_ref().map(load));
    let mut t = [0u8; 16];
    t[..8].copy_from_slice(&n.to_le_bytes());
    let mut s = _mm_xor_si128(load(&t), tk[0]);
    for key in &tk[1..14] {
        s = _mm_aesenc_si128(s, *key);
    }
    _mm_storeu_si128(t.as_mut_ptr().cast(), _mm_aesenclast_si128(s, tk[14]));
    for block in sector.chunks_exact_mut(16) {
        let tv = load(&t);
        let mut s = _mm_xor_si128(_mm_xor_si128(_mm_loadu_si128(block.as_ptr().cast()), tv), k[0]);
        if decrypt {
            for key in &k[1..14] {
                s = _mm_aesdec_si128(s, *key);
            }
            s = _mm_aesdeclast_si128(s, k[14]);
        } else {
            for key in &k[1..14] {
                s = _mm_aesenc_si128(s, *key);
            }
            s = _mm_aesenclast_si128(s, k[14]);
        }
        _mm_storeu_si128(block.as_mut_ptr().cast(), _mm_xor_si128(s, tv));
        let v = u128::from_le_bytes(t);
        t = ((v << 1) ^ ((v >> 127) * 0x87)).to_le_bytes();
    }
}

#[test]
fn the_host_s_aes_gives_the_shipped_cipher_s_answers() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..64 {
        let key: [u8; 64] = core::array::from_fn(|_| next() as u8);
        let xts = Xts::new(&key);
        let (unit, plain): (u64, [u8; 512]) = (next(), core::array::from_fn(|_| next() as u8));
        for decrypt in [false, true] {
            let (mut a, mut b) = (plain, plain);
            xts.sector_bitsliced(unit, &mut a, decrypt);
            xts.sector(unit, &mut b, decrypt);
            assert!(a == b, "sector {unit}, decrypt {decrypt}");
        }
    }
}
