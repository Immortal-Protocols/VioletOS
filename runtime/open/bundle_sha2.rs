//! `bundle::sha2`: SHA-256 by the ARMv8 SHA-256 instructions (bundle.rs declares it).
use core::arch::aarch64::*;

const K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Hashes `blocks` (a whole number of 64-byte blocks) into `state`.
#[target_feature(enable = "sha2")]
unsafe fn compress(state: &mut [u32; 8], blocks: &[u8]) {
    let mut abcd = vld1q_u32(state.as_ptr());
    let mut efgh = vld1q_u32(state.as_ptr().add(4));
    for block in blocks.chunks_exact(64) {
        let (abcd0, efgh0) = (abcd, efgh);
        let p = block.as_ptr();
        // The message words are big-endian.
        let mut m0 = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(p)));
        let mut m1 = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(p.add(16))));
        let mut m2 = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(p.add(32))));
        let mut m3 = vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(p.add(48))));
        // Sixteen groups of four rounds, written out so the four message
        // registers stay registers (the runtime is built for size, and
        // the Cortex-A53 it runs on is in order): words 16..63 are
        // scheduled four at a time from the four groups before.
        macro_rules! rounds {
            ($k:expr, $w:expr) => {{
                let wk = vaddq_u32($w, vld1q_u32(K.as_ptr().add($k)));
                let prev = abcd;
                abcd = vsha256hq_u32(abcd, efgh, wk);
                efgh = vsha256h2q_u32(efgh, prev, wk);
            }};
        }
        macro_rules! schedule {
            ($a:ident, $b:ident, $c:ident, $d:ident) => {
                $a = vsha256su1q_u32(vsha256su0q_u32($a, $b), $c, $d);
            };
        }
        rounds!(0, m0); schedule!(m0, m1, m2, m3);
        rounds!(4, m1); schedule!(m1, m2, m3, m0);
        rounds!(8, m2); schedule!(m2, m3, m0, m1);
        rounds!(12, m3); schedule!(m3, m0, m1, m2);
        rounds!(16, m0); schedule!(m0, m1, m2, m3);
        rounds!(20, m1); schedule!(m1, m2, m3, m0);
        rounds!(24, m2); schedule!(m2, m3, m0, m1);
        rounds!(28, m3); schedule!(m3, m0, m1, m2);
        rounds!(32, m0); schedule!(m0, m1, m2, m3);
        rounds!(36, m1); schedule!(m1, m2, m3, m0);
        rounds!(40, m2); schedule!(m2, m3, m0, m1);
        rounds!(44, m3); schedule!(m3, m0, m1, m2);
        rounds!(48, m0);
        rounds!(52, m1);
        rounds!(56, m2);
        rounds!(60, m3);
        abcd = vaddq_u32(abcd, abcd0);
        efgh = vaddq_u32(efgh, efgh0);
    }
    vst1q_u32(state.as_mut_ptr(), abcd);
    vst1q_u32(state.as_mut_ptr().add(4), efgh);
}

/// SHA-256 of `data`, any length.
pub fn digest(data: &[u8]) -> [u8; 32] {
    let mut state = [
        0x6a09e667u32, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
    ];
    let whole = data.len() & !63;
    // The tail, the 0x80 marker and the length in bits: one or two blocks.
    let mut tail = [0u8; 128];
    let rest = &data[whole..];
    tail[..rest.len()].copy_from_slice(rest);
    tail[rest.len()] = 0x80;
    let end = if rest.len() < 56 { 64 } else { 128 };
    tail[end - 8..end].copy_from_slice(&((data.len() as u64) * 8).to_be_bytes());
    // SAFETY: built only for CPUs with the SHA-256 instructions.
    unsafe {
        compress(&mut state, &data[..whole]);
        compress(&mut state, &tail[..end]);
    }
    let mut out = [0u8; 32];
    for (o, w) in out.chunks_exact_mut(4).zip(state) {
        o.copy_from_slice(&w.to_be_bytes());
    }
    out
}
