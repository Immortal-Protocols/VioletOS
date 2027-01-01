//! The disk the host tests run on, and the power-cut sweep.
//!
//! The disk keeps a log of every write and flush. From the log, `sweep`
//! rebuilds what the medium could hold had power been lost at each point:
//! the device may hold writes in a volatile cache until a flush returns, in
//! any order, so after a cut any subset of the unflushed sector writes may be
//! there, and the sector being written may be torn (its start new, its end
//! old). Each such image is handed to the caller, who mounts it and checks.
//! This is a model: what a real eMMC does on power loss is only established
//! on the handset.
use crate::blockdev::BlockDev;
use std::cell::RefCell;
use std::rc::Rc;

pub enum Op {
    Write { lba: u64, data: Vec<u8> },
    Flush,
}

#[derive(Default)]
pub struct State {
    /// What the running system reads: every write applied.
    pub image: Vec<u8>,
    pub log: Vec<Op>,
    pub recording: bool,
    /// The image when recording began (taken as durable).
    pub base: Vec<u8>,
    /// Writes and flushes so far, and the count at which they start failing.
    pub ops: usize,
    pub fail_at: Option<usize>,
    pub discarded: u64,
    /// Sectors read so far.
    pub reads: u64,
}

#[derive(Clone)]
pub struct TestDisk(pub Rc<RefCell<State>>);

impl TestDisk {
    pub fn new(sectors: usize) -> Self {
        Self::from_image(vec![0xa5; sectors * 512])
    }
    pub fn from_image(image: Vec<u8>) -> Self {
        TestDisk(Rc::new(RefCell::new(State { image, ..State::default() })))
    }
    /// Log from here on. Call when everything written so far is flushed.
    pub fn record(&self) {
        let mut s = self.0.borrow_mut();
        s.base = s.image.clone();
        s.log.clear();
        s.recording = true;
    }
    pub fn log_len(&self) -> usize {
        self.0.borrow().log.len()
    }
    pub fn fail_at(&self, op: Option<usize>) {
        let mut s = self.0.borrow_mut();
        s.ops = 0;
        s.fail_at = op;
    }
    pub fn image(&self) -> Vec<u8> {
        self.0.borrow().image.clone()
    }
    /// Part of the image, without copying the rest (16 MiB, for each image of a sweep).
    pub fn bytes(&self, range: std::ops::Range<usize>) -> Vec<u8> {
        self.0.borrow().image[range].to_vec()
    }
    fn step(s: &mut State) -> Result<(), ()> {
        if s.fail_at.is_some_and(|at| s.ops >= at) {
            return Err(());
        }
        s.ops += 1;
        Ok(())
    }
}

impl BlockDev for TestDisk {
    fn sectors(&self) -> u64 {
        (self.0.borrow().image.len() / 512) as u64
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()> {
        let mut s = self.0.borrow_mut();
        let at = lba as usize * 512;
        if buf.len() % 512 != 0 || at + buf.len() > s.image.len() || s.fail_at.is_some_and(|f| s.ops >= f) {
            return Err(());
        }
        buf.copy_from_slice(&s.image[at..at + buf.len()]);
        s.reads += (buf.len() / 512) as u64;
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), ()> {
        let mut s = self.0.borrow_mut();
        let at = lba as usize * 512;
        if buf.len() % 512 != 0 || at + buf.len() > s.image.len() {
            return Err(());
        }
        Self::step(&mut s)?;
        s.image[at..at + buf.len()].copy_from_slice(buf);
        if s.recording {
            s.log.push(Op::Write { lba, data: buf.to_vec() });
        }
        Ok(())
    }
    fn flush(&mut self) -> Result<(), ()> {
        let mut s = self.0.borrow_mut();
        Self::step(&mut s)?;
        if s.recording {
            s.log.push(Op::Flush);
        }
        Ok(())
    }
    fn discard(&mut self, _lba: u64, sectors: u64) -> Result<(), ()> {
        self.0.borrow_mut().discarded += sectors;
        Ok(())
    }
}

pub struct Rng(pub u64);
impl Rng {
    pub fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    pub fn below(&mut self, n: u64) -> u64 {
        self.next() % n.max(1)
    }
}

/// Seeds per cut point: 2 by default, more with STORAGE_CRASH_SEEDS.
pub fn seeds() -> u64 {
    std::env::var("STORAGE_CRASH_SEEDS").ok().and_then(|v| v.parse().ok()).unwrap_or(2)
}

/// The medium at rest: its bytes, and a mix of each of its sectors, so that
/// what a cut leaves of it is told from the sectors that differ.
#[derive(Clone)]
struct Medium {
    bytes: Vec<u8>,
    mixes: Vec<u128>,
    all: u128,
}
impl Medium {
    fn new(bytes: Vec<u8>) -> Self {
        let mixes: Vec<u128> = bytes.chunks(512).enumerate().map(|(k, s)| mix(k, s)).collect();
        let all = mixes.iter().fold(0, |a, m| a ^ m);
        Medium { bytes, mixes, all }
    }
    fn apply(&mut self, op: &(u64, &[u8])) {
        let at = op.0 as usize;
        self.bytes[at * 512..at * 512 + op.1.len()].copy_from_slice(op.1);
        for (k, sector) in op.1.chunks(512).enumerate() {
            let m = mix(at + k, sector);
            self.all ^= self.mixes[at + k] ^ m;
            self.mixes[at + k] = m;
        }
    }
}
/// 128 bits for sector `k` with these contents.
fn mix(k: usize, sector: &[u8]) -> u128 {
    let (mut a, mut b) = (k as u64 ^ 0x9e37_79b9_7f4a_7c15, !(k as u64));
    for w in sector.chunks(8) {
        let w = u64::from_le_bytes(w.try_into().unwrap());
        a = (a ^ w).wrapping_mul(0xff51_afd7_ed55_8ccd).rotate_left(29);
        b = (b.rotate_left(23) ^ w).wrapping_mul(0xc4ce_b9fe_1a85_ec53);
    }
    let end = |x: u64| {
        let x = (x ^ (x >> 32)).wrapping_mul(0xd6e8_feb8_6659_fd93);
        x ^ (x >> 32)
    };
    (end(a ^ b.rotate_left(32)) as u128) << 64 | end(b) as u128
}

/// What a power cut may leave: the medium at rest, and what reached it since.
/// Most are never looked at, or are the same as one before, so the image is
/// only made when somebody asks for it.
pub struct Cut<'a> {
    durable: &'a Medium,
    /// Where on the medium, and the bytes there now; a later one over an earlier.
    since: Vec<(usize, &'a [u8])>,
}
impl<'a> Cut<'a> {
    fn put(&mut self, lba: u64, sector: &'a [u8]) {
        self.since.push((lba as usize * 512, sector));
    }
    /// A torn sector: the first `split` bytes new, the rest as they were.
    fn tear(&mut self, lba: u64, sector: &'a [u8], split: usize) {
        self.since.push((lba as usize * 512, &sector[..split]));
    }
    pub fn image(&self) -> Vec<u8> {
        let mut image = self.durable.bytes.clone();
        for (at, new) in &self.since {
            image[*at..at + new.len()].copy_from_slice(new);
        }
        image
    }
    /// 128 bits that tell this image from the others of its size.
    pub fn fingerprint(&self) -> u128 {
        let mut now = std::collections::HashMap::new();
        for &(at, new) in &self.since {
            for (k, part) in new.chunks(512).enumerate() {
                let at = at / 512 + k;
                let sector = now.entry(at).or_insert_with(|| <[u8; 512]>::try_from(&self.durable.bytes[at * 512..][..512]).unwrap());
                sector[..part.len()].copy_from_slice(part);
            }
        }
        now.iter().fold(self.durable.all, |all, (&at, sector)| all ^ self.durable.mixes[at] ^ mix(at, sector))
    }
}

fn emit_cut<'a>(
    durable: &'a Medium,
    pending: &[(u64, &'a [u8])],
    log_cut: Option<&'a Op>,
    cut: usize,
    rng: &mut Rng,
    mut check: impl FnMut(usize, Cut),
) -> usize {
    let n_seeds = seeds();
    let mut images = 0;
    let mut emit = |c: Cut| {
        images += 1;
        check(cut, c);
    };
    let at_rest = || Cut { durable, since: Vec::new() };
    let all = || Cut { durable, since: pending.iter().map(|&(lba, data)| (lba as usize * 512, data)).collect() };
    emit(at_rest());
    if !pending.is_empty() {
        emit(all());
    }
    if let Some(Op::Write { lba, data }) = log_cut {
        let n = data.len() / 512;
        for seed in 0..n_seeds {
            let whole = rng.below(n as u64 + 1) as usize;
            let mut c = all();
            for k in 0..whole {
                c.put(lba + k as u64, &data[k * 512..][..512]);
            }
            if whole < n && seed % 2 == 0 {
                c.tear(lba + whole as u64, &data[whole * 512..][..512], rng.below(512) as usize);
            }
            emit(c);
            let torn = rng.below(n as u64) as usize;
            let mut c = all();
            for k in 0..n {
                let sector = &data[k * 512..][..512];
                if k == torn {
                    c.tear(lba + k as u64, sector, rng.below(512) as usize);
                } else if rng.below(2) == 0 {
                    c.put(lba + k as u64, sector);
                }
            }
            emit(c);
        }
    }
    if pending.len() > 1 {
        let sectors: usize = pending.iter().map(|op| op.1.len() / 512).sum();
        for seed in 0..n_seeds {
            let keep = 1 + rng.below(3);
            let torn = rng.below(sectors as u64) as usize;
            let mut c = at_rest();
            let mut at = 0;
            for &(lba, data) in pending {
                for k in 0..data.len() / 512 {
                    let sector = &data[k * 512..][..512];
                    if at == torn && seed % 2 == 0 {
                        c.tear(lba + k as u64, sector, rng.below(512) as usize);
                    } else if rng.below(4) < keep {
                        c.put(lba + k as u64, sector);
                    }
                    at += 1;
                }
            }
            emit(c);
        }
        if matches!(log_cut, Some(Op::Flush)) {
            for skip in 0..pending.len() {
                let mut c = all();
                let only = c.since.remove(skip);
                emit(c);
                emit(Cut { durable, since: vec![only] });
            }
        }
    }
    images
}

/// For every point `cut` in the log (the first `cut` operations were issued
/// and operation `cut` was in flight), build the images a power cut there
/// could leave and pass each to `check(cut, image)`. Returns how many.
///   - nothing since the last flush reached the medium
///   - everything issued did, and the write in flight not at all
///   - everything issued did, and the write in flight partly: some of its
///     sectors, in order or not, one of them torn
///   - a random subset of all unflushed sectors did, one of them torn
///   - when the operation in flight is a flush: all unflushed writes but
///     one, and only one of them, for each of them in turn
pub fn sweep(base: &[u8], log: &[Op], mut check: impl FnMut(usize, Vec<u8>)) -> usize {
    sweep_cuts(base, log, |cut, c| check(cut, c.image()))
}
/// `sweep`, for a check that does not need every image.
pub fn sweep_cuts(base: &[u8], log: &[Op], mut check: impl FnMut(usize, Cut)) -> usize {
    let mut durable = Medium::new(base.to_vec());
    let mut pending: Vec<(u64, &[u8])> = Vec::new();
    let mut rng = Rng(0x9e3779b97f4a7c15);
    let mut images = 0;
    for cut in 0..=log.len() {
        images += emit_cut(&durable, &pending, log.get(cut), cut, &mut rng, &mut check);
        match log.get(cut) {
            Some(Op::Write { lba, data }) => pending.push((*lba, data)),
            Some(Op::Flush) => {
                for op in pending.drain(..) {
                    durable.apply(&op);
                }
            }
            None => {}
        }
    }
    images
}

/// Parallel form of `sweep`, sharding `0..=log.len()` across host threads while
/// emitting the exact same `(cut, image)` set and RNG sequence as `sweep`.
pub fn sweep_par(base: &[u8], log: &[Op], check: impl Fn(usize, Vec<u8>) + Sync) -> usize {
    sweep_cuts_par(base, log, |cut, c| check(cut, c.image()))
}
/// `sweep_par`, for a check that does not need every image.
pub fn sweep_cuts_par(base: &[u8], log: &[Op], check: impl Fn(usize, Cut) + Sync) -> usize {
    let total_cuts = log.len() + 1;
    let workers = std::thread::available_parallelism().map_or(4, |n| n.get()).min(16).min(total_cuts).max(1);
    if workers <= 1 || total_cuts < 8 {
        return sweep_cuts(base, log, check);
    }
    let chunk = (total_cuts + workers - 1) / workers;
    let mut slices: Vec<(usize, usize, Medium, Vec<(u64, &[u8])>, u64)> = Vec::with_capacity(workers);
    let mut durable = Medium::new(base.to_vec());
    let mut pending: Vec<(u64, &[u8])> = Vec::new();
    let mut rng = Rng(0x9e3779b97f4a7c15);
    for cut in 0..=log.len() {
        if cut % chunk == 0 {
            let end = (cut + chunk).min(total_cuts);
            slices.push((cut, end, durable.clone(), pending.clone(), rng.0));
        }
        emit_cut(&durable, &pending, log.get(cut), cut, &mut rng, |_, _| {});
        match log.get(cut) {
            Some(Op::Write { lba, data }) => pending.push((*lba, data)),
            Some(Op::Flush) => {
                for op in pending.drain(..) {
                    durable.apply(&op);
                }
            }
            None => {}
        }
    }
    let check_ref = &check;
    std::thread::scope(|s| {
        let handles: Vec<_> = slices
            .into_iter()
            .map(|(start, end, mut d, mut p, r0)| {
                s.spawn(move || {
                    let mut r = Rng(r0);
                    let mut count = 0;
                    for cut in start..end {
                        count += emit_cut(&d, &p, log.get(cut), cut, &mut r, check_ref);
                        match log.get(cut) {
                            Some(Op::Write { lba, data }) => p.push((*lba, data)),
                            Some(Op::Flush) => {
                                for op in p.drain(..) {
                                    d.apply(&op);
                                }
                            }
                            None => {}
                        }
                    }
                    count
                })
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).sum()
    })
}
