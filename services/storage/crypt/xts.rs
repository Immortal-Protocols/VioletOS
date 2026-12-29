//! XTS-AES-256 (IEEE 1619-2007, NIST SP 800-38E) over whole 512-byte
//! sectors: 32 AES blocks, so there is no ciphertext stealing. The tweak is
//! the sector number, little-endian, encrypted under the second key and
//! multiplied by x in GF(2^128) from one block to the next, with a mask
//! instead of a branch on the bit that falls off.
//!
//! What XTS gives and does not: the same plaintext in two sectors, or in two
//! blocks of one sector, encrypts differently, and nothing about a sector is
//! readable without the key. It does not authenticate. Changing ciphertext
//! turns the 16-byte block it is in to noise when decrypted (no chosen
//! change), an old ciphertext of the same sector can be put back, and
//! someone who sees a sector twice learns which of its 16-byte blocks
//! changed in between.
use super::aes::Aes256;
use super::sha::wipe;

#[cfg(all(test, host_aes))]
#[path = "tests/host_aes.rs"]
mod host_aes;

pub struct Xts {
    data: Aes256,
    tweak: Aes256,
}

fn times_x(t: &mut [u8; 16]) {
    let lo = u64::from_le_bytes(t[..8].try_into().unwrap());
    let hi = u64::from_le_bytes(t[8..].try_into().unwrap());
    let carry = 0u64.wrapping_sub(hi >> 63) & 0x87;
    t[..8].copy_from_slice(&((lo << 1) ^ carry).to_le_bytes());
    t[8..].copy_from_slice(&((hi << 1) | (lo >> 63)).to_le_bytes());
}

impl Xts {
    /// `key`: the data key, then the tweak key.
    pub fn new(key: &[u8; 64]) -> Xts {
        Xts { data: Aes256::new(key[..32].try_into().unwrap()), tweak: Aes256::new(key[32..].try_into().unwrap()) }
    }

    /// Encrypt or decrypt sector number `n` in place. `sector` is a whole
    /// number of 32-byte pairs (512 bytes in use).
    pub fn sector(&self, n: u64, sector: &mut [u8], decrypt: bool) {
        debug_assert!(sector.len() % 32 == 0);
        #[cfg(all(test, host_aes))]
        if host_aes::sector(self, n, sector, decrypt) {
            return;
        }
        #[cfg(target_arch = "aarch64")]
        if super::aes::instructions() {
            // SAFETY: only once the CPU has been seen to have them.
            unsafe { self.sector_instructions(n, sector, decrypt) };
            return;
        }
        self.sector_bitsliced(n, sector, decrypt);
    }

    /// The same with the ARMv8 AES instructions: one block at a time, the
    /// round keys held in registers. The caller makes sure the CPU has them.
    #[cfg(target_arch = "aarch64")]
    #[target_feature(enable = "aes")]
    pub unsafe fn sector_instructions(&self, n: u64, sector: &mut [u8], decrypt: bool) {
        use core::arch::aarch64::*;
        let rounds = |s: uint8x16_t, k: &[uint8x16_t; 15], decrypt: bool| -> uint8x16_t {
            let mut s = s;
            if decrypt {
                for key in &k[..13] {
                    s = vaesimcq_u8(vaesdq_u8(s, *key));
                }
                veorq_u8(vaesdq_u8(s, k[13]), k[14])
            } else {
                for key in &k[..13] {
                    s = vaesmcq_u8(vaeseq_u8(s, *key));
                }
                veorq_u8(vaeseq_u8(s, k[13]), k[14])
            }
        };
        let load = |keys: &[[u8; 16]; 15]| -> [uint8x16_t; 15] {
            let mut k = [vdupq_n_u8(0); 15];
            for (v, b) in k.iter_mut().zip(keys) {
                *v = vld1q_u8(b.as_ptr());
            }
            k
        };
        let mut t = [0u8; 16];
        t[..8].copy_from_slice(&n.to_le_bytes());
        let tk = load(self.tweak.round_keys(false));
        vst1q_u8(t.as_mut_ptr(), rounds(vld1q_u8(t.as_ptr()), &tk, false));
        let k = load(self.data.round_keys(decrypt));
        for block in sector.chunks_exact_mut(16) {
            let tv = vld1q_u8(t.as_ptr());
            let s = rounds(veorq_u8(vld1q_u8(block.as_ptr()), tv), &k, decrypt);
            vst1q_u8(block.as_mut_ptr(), veorq_u8(s, tv));
            times_x(&mut t);
        }
        wipe(&mut t);
    }

    /// The bitsliced path (aes.rs), two blocks at a time.
    pub fn sector_bitsliced(&self, n: u64, sector: &mut [u8], decrypt: bool) {
        let mut first = [0u8; 32];
        first[..8].copy_from_slice(&n.to_le_bytes());
        self.tweak.pair(&mut first, false);
        let mut t = [0u8; 32];
        t[..16].copy_from_slice(&first[..16]);
        wipe(&mut first);
        for pair in sector.chunks_exact_mut(32) {
            let mut next: [u8; 16] = t[..16].try_into().unwrap();
            times_x(&mut next);
            t[16..].copy_from_slice(&next);
            for (b, t) in pair.iter_mut().zip(&t) {
                *b ^= t;
            }
            self.data.pair(pair, decrypt);
            for (b, t) in pair.iter_mut().zip(&t) {
                *b ^= t;
            }
            times_x(&mut next);
            t[..16].copy_from_slice(&next);
            wipe(&mut next);
        }
        wipe(&mut t);
    }
}
