//! The passcode's key derivation, computed a slice at a time so that the
//! trusted UI's loop keeps running while a guess is checked. Display builds
//! this file (system/compositor/trusted.rs includes it with sha.rs and
//! argon2.rs, and runtime/open/sysui.rs includes that); Storage never sees
//! the passcode, only the 32 bytes this returns (the key block's passcode
//! secret), and the cost (`Cost`) that the key block keeps beside its salt.
//!
//! Two derivations:
//!
//! - **Argon2id** (RFC 9106, argon2.rs) for every passcode set or moved
//!   since December 2026: memory-hard, so a guess costs whoever makes it
//!   `ARGON2_MIB` of memory filled `passes` times, not only processor time.
//!   The memory is a fixed region the supervisor maps into Display alone
//!   (`ARGON2_MIB`, the same on both phones' AArch64 builds; the 32-bit
//!   builds have none and set PBKDF2); the passes are
//!   timed on the device when a passcode is set (`passes_for`), about a
//!   second's worth, never fewer than MIN_PASSES.
//! - **PBKDF2-HMAC-SHA-256** (RFC 8018), one 32-byte block: what earlier
//!   builds set. Still computed to check such a passcode, and moved to
//!   Argon2id by the first unlock with it (trusted.rs `Upgrade`, keys.rs
//!   `upgrade_pin`). Speed is the point there too: the HMAC key's two padded
//!   blocks are hashed once and their states reused, so an iteration is two
//!   compressions of SHA-256, as in a good attacker's implementation.
//!
//! Constant time: PBKDF2 has no branch or index on the passcode. Argon2id's
//! second half reads memory at places the data picks (argon2.rs says what
//! that means). Everything that held key material is wiped when dropped.
use super::argon2::{self, Argon2, Block};
use super::sha::{compress, hmac, sha256, wipe, wipe_words, H0};

/// What a passcode's secret was derived with, as the key block keeps it in
/// one word (keys.rs bytes 24..28, `Params::pin_iterations`; vfsproto's
/// `KeyInfo::iterations` carries the same word): a PBKDF2 iteration count
/// (below 2^24), or ARGON2 with the memory in MiB in bits 8..31 and the
/// passes in bits 0..7. A key block holding an Argon2id cost is version 2,
/// which earlier builds refuse as damaged instead of running PBKDF2 on it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cost {
    Pbkdf2 { iterations: u32 },
    Argon2id { mib: u32, passes: u32 },
}
pub const ARGON2: u32 = 1 << 31;
impl Cost {
    pub fn code(self) -> u32 {
        match self {
            Cost::Pbkdf2 { iterations } => iterations,
            Cost::Argon2id { mib, passes } => ARGON2 | (mib & 0x7f_ffff) << 8 | (passes & 0xff),
        }
    }
    pub fn decode(code: u32) -> Cost {
        if code & ARGON2 != 0 {
            Cost::Argon2id { mib: code >> 8 & 0x7f_ffff, passes: code & 0xff }
        } else {
            Cost::Pbkdf2 { iterations: code }
        }
    }
    /// What the key block accepts for a passcode (keys.rs `set_pin`): PBKDF2
    /// as earlier builds set it, Argon2id within the bounds below.
    pub fn valid(self) -> bool {
        match self {
            Cost::Pbkdf2 { iterations } => (1000..=MAX_ITERATIONS).contains(&iterations),
            Cost::Argon2id { mib, passes } => (1..=MAX_MIB).contains(&mib) && (1..=MAX_PASSES).contains(&passes),
        }
    }
    pub fn is_argon2(self) -> bool {
        matches!(self, Cost::Argon2id { .. })
    }
    /// Argon2id's parameters (one lane).
    fn argon2(mib: u32, passes: u32) -> argon2::Params {
        argon2::Params { kib: mib * 1024, passes, lanes: 1 }
    }
}

/// The memory every passcode set on the phone gets, in MiB: the region the
/// supervisor maps into Display (supervisor.c DISPLAY_KDF_BYTES) on both
/// phones' AArch64 builds and QEMU's. The 32-bit builds (the test and legacy
/// system) map none: their kernels' RAM has no 16 MiB to spare, so they set
/// PBKDF2 as before, and cannot check an Argon2id passcode (`Job::start`
/// says so; the lock screen says so and the 64-bit system opens it).
pub const ARGON2_MIB: u32 = 16;
/// This build's memory for Argon2id.
#[cfg(not(target_pointer_width = "32"))]
pub const BUILD_MIB: u32 = ARGON2_MIB;
#[cfg(target_pointer_width = "32")]
pub const BUILD_MIB: u32 = 0;
/// The fewest passes over that memory a new passcode gets, however fast
/// the clock says the device is (RFC 9106's second recommended option has
/// three, over 64 MiB).
pub const MIN_PASSES: u32 = 3;
/// The most a new passcode gets, and the most the key block accepts.
pub const MAX_PASSES: u32 = 64;
/// The most memory the key block accepts.
pub const MAX_MIB: u32 = 1024;
/// Blocks filled to calibrate (`passes_for`): 2 MiB, more than the
/// handsets' L2 caches hold, so the timing is memory's as the real one is.
pub const PROBE_BLOCKS: u32 = 2048;

/// The passes for a new passcode over `mib` MiB, from a timing of
/// PROBE_BLOCKS blocks that took `ns`: TARGET_MS worth, within MIN..MAX.
pub fn passes_for(ns: u64, mib: u32) -> u32 {
    let blocks = mib as u64 * 1024;
    let per_pass = ns.max(1).saturating_mul(blocks) / PROBE_BLOCKS as u64;
    let passes = (TARGET_MS * 1_000_000) / per_pass.max(1);
    passes.clamp(MIN_PASSES as u64, MAX_PASSES as u64) as u32
}

/// Whether a passcode kept with `stored` should be moved, at its next
/// unlock, to `to` (what this build sets): from PBKDF2 to Argon2id, or from
/// Argon2id over less memory to more (should a build ever set less).
/// The passes are not compared: they are a device's second, timed when the
/// passcode was set.
pub fn should_upgrade(stored: Cost, to: Cost) -> bool {
    match (stored, to) {
        (Cost::Pbkdf2 { .. }, Cost::Argon2id { .. }) => true,
        (Cost::Argon2id { mib, .. }, Cost::Argon2id { mib: more, .. }) => more > mib,
        _ => false,
    }
}

/// PBKDF2-HMAC-SHA-256 iterations to the work of one Argon2 block, roughly
/// (both measured on the build Mac, crypt/tests/host.rs): `Job::step`'s
/// unit is an iteration.
pub const ITERATIONS_PER_BLOCK: u32 = 1;

/// A running derivation of either kind.
pub enum Job {
    Pbkdf2(Pbkdf2),
    Argon2(Argon2),
}

/// Why a derivation cannot start.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Refused {
    /// Argon2id over more memory than this build lends (`memory`).
    Memory,
    /// Parameters no key block holds.
    Invalid,
}

impl Job {
    /// Start deriving `password`'s secret with `salt` at `cost`; `memory` is
    /// the blocks it will be given (Argon2id needs `mib` x 1024 of them).
    pub fn start(password: &[u8], salt: &[u8; 16], cost: Cost, memory: usize) -> Result<Job, Refused> {
        // (A PBKDF2 count is run as given: Storage judges what it keeps.)
        if cost.is_argon2() && !cost.valid() {
            return Err(Refused::Invalid);
        }
        match cost {
            Cost::Pbkdf2 { iterations } => Ok(Job::Pbkdf2(Pbkdf2::start(password, salt, iterations))),
            Cost::Argon2id { mib, passes } => {
                let p = Cost::argon2(mib, passes);
                if memory < p.blocks() {
                    return Err(Refused::Memory);
                }
                Argon2::start(password, salt, &[], &[], p).map(Job::Argon2).ok_or(Refused::Invalid)
            }
        }
    }

    /// About `n` PBKDF2 iterations' worth more (Argon2id: n /
    /// ITERATIONS_PER_BLOCK blocks, at least one); the secret once done.
    /// Argon2id zeroes its memory before it returns the secret.
    pub fn step(&mut self, memory: &mut [Block], n: u32) -> Option<[u8; 32]> {
        match self {
            Job::Pbkdf2(k) => k.step(n),
            Job::Argon2(a) => a.step(memory, (n / ITERATIONS_PER_BLOCK).max(1)),
        }
    }
}

/// The whole Argon2id derivation of a passcode at once (host tests,
/// tools/root_key.py's vectors).
pub fn argon2id(password: &[u8], salt: &[u8; 16], mib: u32, passes: u32, memory: &mut [Block]) -> Option<[u8; 32]> {
    argon2::argon2id(password, salt, &[], &[], Cost::argon2(mib, passes), memory)
}

/// The fewest iterations any new passcode gets, however fast the clock
/// says the device is: the fixed count the trusted UI used before.
pub const MIN_ITERATIONS: u32 = 100_000;
/// The most the key block accepts (keys.rs `set_pin`).
pub const MAX_ITERATIONS: u32 = 10_000_000;
/// What one guess should cost on the device.
pub const TARGET_MS: u64 = 1000;
/// Iterations timed to calibrate (`iterations_for`): about 10 ms on the handset.
pub const PROBE: u32 = 8192;

/// The count for a new passcode from a timing of `PROBE` iterations that
/// took `ns` nanoseconds: TARGET_MS worth, within MIN..MAX.
pub fn iterations_for(ns: u64) -> u32 {
    let per_target = (PROBE as u64).saturating_mul(TARGET_MS * 1_000_000) / ns.max(1);
    per_target.clamp(MIN_ITERATIONS as u64, MAX_ITERATIONS as u64) as u32
}

pub struct Pbkdf2 {
    /// SHA-256 states after the key's inner and outer padded blocks.
    inner: [u32; 8],
    outer: [u32; 8],
    u: [u8; 32],
    t: [u8; 32],
    left: u32,
}

impl Pbkdf2 {
    /// Start for `password` (any length) with `salt` and `iterations` (at least 1).
    pub fn start(password: &[u8], salt: &[u8], iterations: u32) -> Pbkdf2 {
        let mut key = [0u8; 64];
        if password.len() > 64 {
            let mut h = sha256(&[password]);
            key[..32].copy_from_slice(&h);
            wipe(&mut h);
        } else {
            key[..password.len()].copy_from_slice(password);
        }
        let mut pad = [0u8; 64];
        let mut inner = H0;
        let mut outer = H0;
        for (p, k) in pad.iter_mut().zip(&key) {
            *p = k ^ 0x36;
        }
        compress(&mut inner, &pad);
        for (p, k) in pad.iter_mut().zip(&key) {
            *p = k ^ 0x5c;
        }
        compress(&mut outer, &pad);
        wipe(&mut pad);
        wipe(&mut key);
        // U1 = HMAC(P, S || INT(1)): the salt may be any length.
        let u = hmac(password, &[salt, &1u32.to_be_bytes()]);
        Pbkdf2 { inner, outer, u, t: u, left: iterations.max(1) - 1 }
    }

    /// HMAC of a 32-byte message from the two midstates: one block each.
    fn mac32(&self, msg: &[u8; 32]) -> [u8; 32] {
        // 64 bytes of key block before, 32 of message: 768 bits.
        let mut block = [0u8; 64];
        block[32] = 0x80;
        block[62] = 0x03;
        block[..32].copy_from_slice(msg);
        let mut h = self.inner;
        compress(&mut h, &block);
        for (i, w) in h.iter().enumerate() {
            block[4 * i..4 * i + 4].copy_from_slice(&w.to_be_bytes());
        }
        let mut o = self.outer;
        compress(&mut o, &block);
        let mut out = [0u8; 32];
        for (i, w) in o.iter().enumerate() {
            out[4 * i..4 * i + 4].copy_from_slice(&w.to_be_bytes());
        }
        wipe(&mut block);
        wipe_words(&mut h);
        wipe_words(&mut o);
        out
    }

    /// Up to `n` more iterations; the derived key once all are done (and
    /// on every later call).
    pub fn step(&mut self, n: u32) -> Option<[u8; 32]> {
        for _ in 0..n.min(self.left) {
            let next = self.mac32(&self.u);
            self.u = next;
            for (t, u) in self.t.iter_mut().zip(&self.u) {
                *t ^= u;
            }
            self.left -= 1;
        }
        (self.left == 0).then_some(self.t)
    }
}

impl Drop for Pbkdf2 {
    fn drop(&mut self) {
        wipe_words(&mut self.inner);
        wipe_words(&mut self.outer);
        wipe(&mut self.u);
        wipe(&mut self.t);
    }
}

/// The whole derivation at once (host tests, calibration).
pub fn pbkdf2(password: &[u8], salt: &[u8], iterations: u32) -> [u8; 32] {
    let mut k = Pbkdf2::start(password, salt, iterations);
    loop {
        if let Some(out) = k.step(u32::MAX) {
            return out;
        }
    }
}
