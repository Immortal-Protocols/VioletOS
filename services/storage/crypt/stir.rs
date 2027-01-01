//! Storage's own part in the random bytes its keys are made from. Storage has
//! no generator: the bytes come with each key request from the Open Runtime or
//! Display (vfsproto.rs ENTROPY). With a seed from the phone's hardware source
//! (services/hwseed.rs) they are mixed with it here first, so a key needs both
//! to be guessed, and what the runtime sent does not say what the volume key is.
use super::sha::{hmac, wipe};

pub struct Stir(Option<[u8; 32]>);
impl Stir {
    /// No hardware source: `mix` changes nothing.
    pub const fn none() -> Stir {
        Stir(None)
    }
    pub fn new(seed: [u8; 32]) -> Stir {
        Stir(Some(seed))
    }
    /// Mix the seed into a request's random bytes, and move the seed on.
    /// Bytes that are all the same are what a caller without random bytes
    /// sends (an unseeded runtime, or Display asking about the volume): they
    /// stay as they are, and nothing is made with them.
    pub fn mix(&mut self, random: &mut [u8]) {
        let Some(seed) = &mut self.0 else { return };
        if random.iter().all(|b| *b == random[0]) {
            return;
        }
        let mut given = hmac(seed, &[b"violet stir v1 given", random]);
        for (i, part) in random.chunks_mut(32).enumerate() {
            let mut out = hmac(&given, &[b"out", &[i as u8]]);
            part.copy_from_slice(&out[..part.len()]);
            wipe(&mut out);
        }
        let mut next = hmac(&given, &[b"next"]);
        *seed = next;
        wipe(&mut next);
        wipe(&mut given);
    }
}
impl Drop for Stir {
    fn drop(&mut self) {
        if let Some(seed) = &mut self.0 {
            wipe(seed);
        }
    }
}
