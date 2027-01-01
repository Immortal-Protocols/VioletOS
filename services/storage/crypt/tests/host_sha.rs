//! SHA-256 with this machine's instructions, for the power-cut tests, as
//! host_aes.rs has XTS (`--cfg host_aes`): a mount of an encrypted volume
//! authenticates every metadata block. No image contains it, and
//! crypt/tests/host.rs and tests/integration still run the shipped rounds.

/// sha.rs asks this first, and does the block itself if the answer is false.
pub fn block(h: &mut [u32; 8], block: &[u8; 64]) -> bool {
    #[cfg(target_arch = "x86_64")]
    if std::arch::is_x86_feature_detected!("sha") && std::arch::is_x86_feature_detected!("sse4.1") && std::arch::is_x86_feature_detected!("ssse3") {
        // SAFETY: the CPU has the instructions.
        unsafe { x86(h, block) };
        return true;
    }
    #[cfg(target_arch = "aarch64")]
    if std::arch::is_aarch64_feature_detected!("sha2") {
        // SAFETY: the CPU has the instructions.
        unsafe { arm(h, block) };
        return true;
    }
    let _ = (h, block);
    false
}

/// The shipped file once more, for the comparison: the `fast_sha` it finds here never answers.
#[path = "../sha.rs"]
#[allow(dead_code)]
mod shipped;
fn fast_sha(_: &mut [u32; 8], _: &[u8; 64]) -> bool {
    false
}

#[cfg(target_arch = "x86_64")]
#[target_feature(enable = "sha,sse4.1,ssse3")]
unsafe fn x86(h: &mut [u32; 8], block: &[u8; 64]) {
    use core::arch::x86_64::*;
    let swap = _mm_set_epi64x(0x0c0d0e0f_08090a0b, 0x04050607_00010203);
    let mut w: [__m128i; 4] = core::array::from_fn(|i| _mm_shuffle_epi8(_mm_loadu_si128(block.as_ptr().add(16 * i).cast()), swap));
    // The instructions keep the state as ABEF and CDGH.
    let set = |a: usize, b: usize, c: usize, d: usize| _mm_set_epi32(h[a] as i32, h[b] as i32, h[c] as i32, h[d] as i32);
    let (abef, cdgh) = (set(0, 1, 4, 5), set(2, 3, 6, 7));
    let (mut a, mut c) = (abef, cdgh);
    for i in 0..16 {
        let k = _mm_loadu_si128(shipped::K.as_ptr().add(4 * i).cast());
        let wk = _mm_add_epi32(w[i % 4], k);
        c = _mm_sha256rnds2_epu32(c, a, wk);
        a = _mm_sha256rnds2_epu32(a, c, _mm_shuffle_epi32(wk, 0x0e));
        // The words four groups on, in the place of the ones just used.
        let (w1, w2, w3) = (w[(i + 1) % 4], w[(i + 2) % 4], w[(i + 3) % 4]);
        let part = _mm_add_epi32(_mm_sha256msg1_epu32(w[i % 4], w1), _mm_alignr_epi8(w3, w2, 4));
        w[i % 4] = _mm_sha256msg2_epu32(part, w3);
    }
    let (mut x, mut y) = ([0u32; 4], [0u32; 4]);
    _mm_storeu_si128(x.as_mut_ptr().cast(), _mm_add_epi32(a, abef));
    _mm_storeu_si128(y.as_mut_ptr().cast(), _mm_add_epi32(c, cdgh));
    *h = [x[3], x[2], y[3], y[2], x[1], x[0], y[1], y[0]];
}

#[cfg(target_arch = "aarch64")]
#[target_feature(enable = "sha2")]
unsafe fn arm(h: &mut [u32; 8], block: &[u8; 64]) {
    use core::arch::aarch64::*;
    let mut w: [uint32x4_t; 4] = core::array::from_fn(|i| vreinterpretq_u32_u8(vrev32q_u8(vld1q_u8(block.as_ptr().add(16 * i)))));
    let (first, second) = (vld1q_u32(h.as_ptr()), vld1q_u32(h.as_ptr().add(4)));
    let (mut a, mut e) = (first, second);
    for i in 0..16 {
        let wk = vaddq_u32(w[i % 4], vld1q_u32(shipped::K.as_ptr().add(4 * i)));
        let was = a;
        a = vsha256hq_u32(a, e, wk);
        e = vsha256h2q_u32(e, was, wk);
        let (w1, w2, w3) = (w[(i + 1) % 4], w[(i + 2) % 4], w[(i + 3) % 4]);
        w[i % 4] = vsha256su1q_u32(vsha256su0q_u32(w[i % 4], w1), w2, w3);
    }
    vst1q_u32(h.as_mut_ptr(), vaddq_u32(a, first));
    vst1q_u32(h.as_mut_ptr().add(4), vaddq_u32(e, second));
}

#[test]
fn the_host_s_sha_gives_the_shipped_one_s_answers() {
    let mut x = 0x9e37_79b9_7f4a_7c15u64;
    let mut next = || {
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        x
    };
    for _ in 0..256 {
        let state: [u32; 8] = core::array::from_fn(|_| next() as u32);
        let data: [u8; 64] = core::array::from_fn(|_| next() as u8);
        let (mut a, mut b) = (state, state);
        shipped::compress(&mut a, &data);
        if block(&mut b, &data) {
            assert_eq!(a, b);
        }
    }
    let data: Vec<u8> = (0..300).map(|_| next() as u8).collect();
    for n in 0..data.len() {
        assert_eq!(shipped::hmac(&data[..n % 100], &[&data[..n]]), super::hmac(&data[..n % 100], &[&data[..n]]), "{n} bytes");
    }
}
