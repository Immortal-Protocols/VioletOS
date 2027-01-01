//! Argon2id (RFC 9106, version 0x13) and the BLAKE2b it is built on (RFC
//! 7693), with no heap: the caller lends the memory (`Block`s), and the
//! derivation runs a few blocks at a time (`Argon2::step`) so that Display's
//! loop keeps running while a passcode is checked. kdf.rs chooses the
//! parameters; Display (system/compositor/trusted.rs) is the only process
//! that runs this, over memory the supervisor maps into it alone.
//!
//! Any number of lanes is computed, one after another (the RFC's test
//! vector has four); VioletOS's passcodes use one, since Display has one
//! thread. Secret key and associated data are supported for the RFC's
//! vector; the passcode uses neither, so its value is the standard
//! Argon2id of (passcode, salt) that any implementation gives
//! (crypt/tests/host.rs checks libargon2's values).
//!
//! Timing: the first half of the first pass picks the blocks it reads
//! independently of the passcode (Argon2i); the rest reads blocks chosen by
//! the data (Argon2d), which is what makes it costly to compute with less
//! memory. That access pattern depends on the passcode. Someone who can
//! watch this core's cache while it runs learns something about it; nothing
//! else runs on the core while Display computes, and it is the trade-off
//! RFC 9106 recommends Argon2id for.

/// One Argon2 block: 1 KiB.
pub const BLOCK_WORDS: usize = 128;
pub type Block = [u64; BLOCK_WORDS];
pub const BLOCK_BYTES: usize = 1024;

const VERSION: u32 = 0x13;
/// Argon2id's type number.
const TYPE_ID: u32 = 2;
const SYNC_POINTS: u32 = 4;

// ---- BLAKE2b ----

const IV: [u64; 8] = [
    0x6a09e667f3bcc908,
    0xbb67ae8584caa73b,
    0x3c6ef372fe94f82b,
    0xa54ff53a5f1d36f1,
    0x510e527fade682d1,
    0x9b05688c2b3e6c1f,
    0x1f83d9abfb41bd6b,
    0x5be0cd19137e2179,
];
const SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

/// BLAKE2b with no key and an output of 1 to 64 bytes.
pub struct Blake2b {
    h: [u64; 8],
    t: u128,
    buf: [u8; 128],
    len: usize,
    out: usize,
}

impl Blake2b {
    pub fn new(out: usize) -> Blake2b {
        let mut h = IV;
        h[0] ^= 0x0101_0000 ^ out as u64;
        Blake2b { h, t: 0, buf: [0; 128], len: 0, out }
    }

    fn compress(&mut self, last: bool) {
        let mut m = [0u64; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u64::from_le_bytes(self.buf[8 * i..8 * i + 8].try_into().unwrap());
        }
        let mut v = [0u64; 16];
        v[..8].copy_from_slice(&self.h);
        v[8..].copy_from_slice(&IV);
        v[12] ^= self.t as u64;
        v[13] ^= (self.t >> 64) as u64;
        if last {
            v[14] = !v[14];
        }
        fn g(v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64) {
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
            v[d] = (v[d] ^ v[a]).rotate_right(32);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(24);
            v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
            v[d] = (v[d] ^ v[a]).rotate_right(16);
            v[c] = v[c].wrapping_add(v[d]);
            v[b] = (v[b] ^ v[c]).rotate_right(63);
        }
        for s in &SIGMA {
            g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
            g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
            g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
            g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
            g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
            g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
            g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
            g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
        }
        for i in 0..8 {
            self.h[i] ^= v[i] ^ v[i + 8];
        }
        wipe_words(&mut m);
        wipe_words(&mut v);
    }

    pub fn update(&mut self, mut data: &[u8]) {
        while !data.is_empty() {
            if self.len == 128 {
                // Only a block with more after it is compressed here: the
                // last one is flagged in `finish`.
                self.t += 128;
                self.compress(false);
                self.len = 0;
            }
            let n = (128 - self.len).min(data.len());
            self.buf[self.len..self.len + n].copy_from_slice(&data[..n]);
            self.len += n;
            data = &data[n..];
        }
    }

    /// The hash into `out[..self.out]`.
    pub fn finish(mut self, out: &mut [u8]) {
        self.t += self.len as u128;
        self.buf[self.len..].fill(0);
        self.compress(true);
        let mut bytes = [0u8; 64];
        for (i, w) in self.h.iter().enumerate() {
            bytes[8 * i..8 * i + 8].copy_from_slice(&w.to_le_bytes());
        }
        out[..self.out].copy_from_slice(&bytes[..self.out]);
        wipe(&mut bytes);
    }
}

impl Drop for Blake2b {
    fn drop(&mut self) {
        wipe_words(&mut self.h);
        wipe(&mut self.buf);
    }
}

/// BLAKE2b of the pieces, `out.len()` (1 to 64) bytes.
pub fn blake2b(out: &mut [u8], pieces: &[&[u8]]) {
    let mut b = Blake2b::new(out.len());
    for p in pieces {
        b.update(p);
    }
    b.finish(out);
}

/// Argon2's variable-length hash H' (RFC 9106 3.3) of the pieces into `out`.
fn hash_long(out: &mut [u8], pieces: &[&[u8]]) {
    let len = (out.len() as u32).to_le_bytes();
    if out.len() <= 64 {
        let mut b = Blake2b::new(out.len());
        b.update(&len);
        for p in pieces {
            b.update(p);
        }
        b.finish(out);
        return;
    }
    let mut v = [0u8; 64];
    let mut b = Blake2b::new(64);
    b.update(&len);
    for p in pieces {
        b.update(p);
    }
    b.finish(&mut v);
    let mut at = 0;
    while out.len() - at > 64 {
        out[at..at + 32].copy_from_slice(&v[..32]);
        at += 32;
        let prev = v;
        let n = (out.len() - at).min(64);
        let mut next = [0u8; 64];
        blake2b(&mut next[..n], &[&prev]);
        v = next;
        if n < 64 {
            break;
        }
    }
    let n = out.len() - at;
    out[at..].copy_from_slice(&v[..n]);
    wipe(&mut v);
}

// ---- the compression G and the block fill ----

#[inline(always)]
fn bla_mka(x: u64, y: u64) -> u64 {
    x.wrapping_add(y).wrapping_add(2u64.wrapping_mul((x as u32 as u64) * (y as u32 as u64)))
}

#[inline(always)]
fn gb(v: &mut Block, a: usize, b: usize, c: usize, d: usize) {
    v[a] = bla_mka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(32);
    v[c] = bla_mka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(24);
    v[a] = bla_mka(v[a], v[b]);
    v[d] = (v[d] ^ v[a]).rotate_right(16);
    v[c] = bla_mka(v[c], v[d]);
    v[b] = (v[b] ^ v[c]).rotate_right(63);
}

/// The permutation P over sixteen words of the block, at these indexes.
#[inline(always)]
fn round(v: &mut Block, i: [usize; 16]) {
    gb(v, i[0], i[4], i[8], i[12]);
    gb(v, i[1], i[5], i[9], i[13]);
    gb(v, i[2], i[6], i[10], i[14]);
    gb(v, i[3], i[7], i[11], i[15]);
    gb(v, i[0], i[5], i[10], i[15]);
    gb(v, i[1], i[6], i[11], i[12]);
    gb(v, i[2], i[7], i[8], i[13]);
    gb(v, i[3], i[4], i[9], i[14]);
}

/// b = P(b) XOR b, in place (the compression of a block with zero, or
/// the second half of `fill`). One block of the caller's stack.
fn permute_xor(b: &mut Block) {
    let r = *b;
    permute(b);
    for (x, y) in b.iter_mut().zip(&r) {
        *x ^= y;
    }
    let mut r = r;
    wipe_words(&mut r);
}

fn permute(z: &mut Block) {
    for row in 0..8 {
        let b = 16 * row;
        round(z, core::array::from_fn(|k| b + k));
    }
    for col in 0..8 {
        let b = 2 * col;
        round(z, core::array::from_fn(|k| b + (k / 2) * 16 + (k % 2)));
    }
}

/// memory[cur] = G(memory[prev], memory[reference]), XORed over what it
/// held when `xor` (every pass after the first, version 0x13). `cur` is
/// neither of the others. Two blocks of the caller's stack.
fn fill(memory: &mut [Block], prev: usize, reference: usize, cur: usize, xor: bool) {
    let mut r = [0u64; BLOCK_WORDS];
    for (i, w) in r.iter_mut().enumerate() {
        *w = memory[prev][i] ^ memory[reference][i];
    }
    let mut z = r;
    permute(&mut z);
    let next = &mut memory[cur];
    if xor {
        for i in 0..BLOCK_WORDS {
            next[i] ^= z[i] ^ r[i];
        }
    } else {
        for i in 0..BLOCK_WORDS {
            next[i] = z[i] ^ r[i];
        }
    }
    wipe_words(&mut r);
    wipe_words(&mut z);
}

// ---- Argon2id ----

/// The cost: memory in KiB (blocks), passes and lanes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Params {
    pub kib: u32,
    pub passes: u32,
    pub lanes: u32,
}

impl Params {
    /// The blocks used: `kib` rounded down to a multiple of 4 x lanes.
    pub fn blocks(&self) -> usize {
        let q = 4 * self.lanes.max(1);
        (self.kib.max(2 * q) / q * q) as usize
    }
    fn valid(&self) -> bool {
        (1..=0xff_ffff).contains(&self.lanes) && self.passes >= 1 && self.kib >= 8 * self.lanes
    }
}

/// A derivation in progress. Its memory is the caller's (`blocks()` of it,
/// the same slice on every call); `step` fills a few blocks at a time and
/// gives the 32-byte value at the end, having zeroed that memory.
pub struct Argon2 {
    p: Params,
    h0: [u8; 64],
    lane_len: u32,
    seg_len: u32,
    // The position of the next block: pass, slice, lane, index in segment.
    pass: u32,
    slice: u32,
    lane: u32,
    index: u32,
    /// The initial blocks are not made yet (the first `step`).
    started: bool,
    done: Option<[u8; 32]>,
}

impl Argon2 {
    /// Start Argon2id of `password` with `salt` (and `secret`, `ad`, for the RFC's
    /// vector; empty otherwise). None if the parameters cannot be.
    pub fn start(password: &[u8], salt: &[u8], secret: &[u8], ad: &[u8], p: Params) -> Option<Argon2> {
        if !p.valid() || salt.len() < 8 {
            return None;
        }
        let blocks = p.blocks() as u32;
        let le = |x: usize| (x as u32).to_le_bytes();
        let mut h0 = [0u8; 64];
        blake2b(
            &mut h0,
            &[
                &p.lanes.to_le_bytes(),
                &32u32.to_le_bytes(),
                &p.kib.to_le_bytes(),
                &p.passes.to_le_bytes(),
                &VERSION.to_le_bytes(),
                &TYPE_ID.to_le_bytes(),
                &le(password.len()),
                password,
                &le(salt.len()),
                salt,
                &le(secret.len()),
                secret,
                &le(ad.len()),
                ad,
            ],
        );
        let lane_len = blocks / p.lanes;
        Some(Argon2 {
            p,
            h0,
            lane_len,
            seg_len: lane_len / SYNC_POINTS,
            pass: 0,
            slice: 0,
            lane: 0,
            index: 2,
            started: false,
            done: None,
        })
    }

    pub fn params(&self) -> Params {
        self.p
    }

    /// The blocks still to fill (a measure of the time left).
    pub fn left(&self) -> u64 {
        if self.done.is_some() {
            return 0;
        }
        let total = self.p.blocks() as u64 * self.p.passes as u64;
        let seg = self.seg_len as u64;
        let at = ((self.pass as u64 * SYNC_POINTS as u64 + self.slice as u64) * self.p.lanes as u64 + self.lane as u64) * seg + self.index as u64;
        total - at.min(total)
    }

    fn data_independent(&self) -> bool {
        self.pass == 0 && self.slice < SYNC_POINTS / 2
    }

    /// Argon2i's addresses for the data-independent half of the first pass:
    /// block `generation` (1, 2, ...) of the current segment's, each covering
    /// 128 of its blocks. Made again where needed (on the caller's stack, not
    /// in this struct: Display keeps its state small), so a step can start
    /// anywhere in a segment.
    fn addresses(&self, generation: u64, out: &mut Block) {
        *out = [0; BLOCK_WORDS];
        out[0] = self.pass as u64;
        out[1] = self.lane as u64;
        out[2] = self.slice as u64;
        out[3] = self.p.blocks() as u64;
        out[4] = self.p.passes as u64;
        out[5] = TYPE_ID as u64;
        out[6] = generation;
        // G(0, G(0, input)): with a zero block, G of X is P(X) XOR X.
        permute_xor(out);
        permute_xor(out);
    }

    fn reference(&self, rand: u64, same_lane: bool) -> u32 {
        let (seg, lane_len) = (self.seg_len, self.lane_len);
        let first = (self.index == 0) as u32;
        let area = if self.pass == 0 {
            if self.slice == 0 {
                self.index - 1
            } else if same_lane {
                self.slice * seg + self.index - 1
            } else {
                self.slice * seg - first
            }
        } else if same_lane {
            lane_len - seg + self.index - 1
        } else {
            lane_len - seg - first
        } as u64;
        let x = (rand & 0xffff_ffff) * (rand & 0xffff_ffff) >> 32;
        let relative = area - 1 - (area * x >> 32);
        let start = if self.pass == 0 || self.slice == SYNC_POINTS - 1 { 0 } else { (self.slice + 1) * seg };
        ((start as u64 + relative) % lane_len as u64) as u32
    }

    /// Fill up to `n` more blocks of `memory` (at least `params().blocks()`
    /// of it; nothing is done with less). The value once all are filled,
    /// and on every later call.
    pub fn step(&mut self, memory: &mut [Block], n: u32) -> Option<[u8; 32]> {
        if self.done.is_some() {
            return self.done;
        }
        let blocks = self.p.blocks();
        if memory.len() < blocks {
            return None;
        }
        let memory = &mut memory[..blocks];
        let lane_len = self.lane_len as usize;
        if !self.started {
            self.started = true;
            let mut bytes = [0u8; BLOCK_BYTES];
            for lane in 0..self.p.lanes {
                for j in 0..2u32 {
                    hash_long(&mut bytes, &[&self.h0, &j.to_le_bytes(), &lane.to_le_bytes()]);
                    let b = &mut memory[lane as usize * lane_len + j as usize];
                    for (w, c) in b.iter_mut().zip(bytes.chunks_exact(8)) {
                        *w = u64::from_le_bytes(c.try_into().unwrap());
                    }
                }
            }
            wipe(&mut bytes);
        }
        // The addresses of the generation `made` (0: none yet).
        let mut addresses = [0u64; BLOCK_WORDS];
        let mut made = 0u64;
        let mut budget = n.max(1);
        while budget > 0 {
            if self.index == self.seg_len {
                // The segment is full (pass 0's first starts at block 2,
                // and with the least memory has no more): the next one.
                self.index = 0;
                self.lane += 1;
                if self.lane == self.p.lanes {
                    self.lane = 0;
                    self.slice += 1;
                    if self.slice == SYNC_POINTS {
                        self.slice = 0;
                        self.pass += 1;
                        if self.pass == self.p.passes {
                            return self.finish(memory);
                        }
                    }
                }
                if self.pass == 0 && self.slice == 0 {
                    self.index = 2;
                }
                made = 0;
                continue;
            }
            // Fill the block at (pass, slice, lane, index).
            let i = self.index;
            let lane = self.lane as usize;
            let cur = lane * lane_len + (self.slice * self.seg_len + i) as usize;
            let prev = if cur % lane_len == 0 { cur + lane_len - 1 } else { cur - 1 };
            let rand = if self.data_independent() {
                let generation = (i / BLOCK_WORDS as u32) as u64 + 1;
                if made != generation {
                    self.addresses(generation, &mut addresses);
                    made = generation;
                }
                addresses[i as usize % BLOCK_WORDS]
            } else {
                memory[prev][0]
            };
            let ref_lane = if self.pass == 0 && self.slice == 0 { self.lane } else { ((rand >> 32) % self.p.lanes as u64) as u32 };
            let ref_index = self.reference(rand, ref_lane == self.lane);
            let refi = ref_lane as usize * lane_len + ref_index as usize;
            fill(memory, prev, refi, cur, self.pass > 0);
            budget -= 1;
            self.index += 1;
        }
        wipe_words(&mut addresses);
        None
    }

    fn finish(&mut self, memory: &mut [Block]) -> Option<[u8; 32]> {
        let lane_len = self.lane_len as usize;
        let mut c = memory[lane_len - 1];
        for lane in 1..self.p.lanes as usize {
            for (x, y) in c.iter_mut().zip(&memory[lane * lane_len + lane_len - 1]) {
                *x ^= y;
            }
        }
        let mut bytes = [0u8; BLOCK_BYTES];
        for (w, out) in c.iter().zip(bytes.chunks_exact_mut(8)) {
            out.copy_from_slice(&w.to_le_bytes());
        }
        let mut tag = [0u8; 32];
        hash_long(&mut tag, &[&bytes]);
        wipe(&mut bytes);
        wipe_words(&mut c);
        for b in memory.iter_mut() {
            wipe_words(b);
        }
        self.done = Some(tag);
        self.done
    }
}

impl Drop for Argon2 {
    fn drop(&mut self) {
        wipe(&mut self.h0);
        if let Some(d) = self.done.as_mut() {
            wipe(d);
        }
    }
}

/// The whole derivation at once (host tests, calibration).
pub fn argon2id(password: &[u8], salt: &[u8], secret: &[u8], ad: &[u8], p: Params, memory: &mut [Block]) -> Option<[u8; 32]> {
    let mut a = Argon2::start(password, salt, secret, ad, p)?;
    if memory.len() < p.blocks() {
        return None;
    }
    loop {
        if let Some(out) = a.step(memory, u32::MAX) {
            return Some(out);
        }
    }
}

fn wipe(b: &mut [u8]) {
    for x in b.iter_mut() {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}

fn wipe_words(b: &mut [u64]) {
    for x in b.iter_mut() {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
    core::sync::atomic::compiler_fence(core::sync::atomic::Ordering::SeqCst);
}
