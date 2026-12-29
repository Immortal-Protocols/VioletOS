//! Flat names survive reboot on the Open Runtime. The LRU is reconstructed
//! from small headers, so a failed replacement cannot invalidate the index.
use super::vector::Tile;
use std::{
    fs,
    io::{Read, Write},
    path::PathBuf,
    time::{SystemTime, UNIX_EPOCH},
};
const SLOTS: usize = 48;
const LIMIT: usize = 32 << 20;
const HEADER: usize = 96;
pub const BODY: usize = 2 << 20;

pub fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}
struct Entry {
    slot: usize,
    tile: Tile,
    revision: String,
    expires: u64,
    used: u64,
    size: usize,
}
pub struct Store {
    dir: PathBuf,
    items: Vec<Entry>,
    clock: u64,
    // One decoder owns the store. Only the current read borrows its bytes.
    scratch: Scratch,
}

#[derive(Default)]
struct Scratch {
    packed: Vec<u8>,
    plain: Vec<u8>,
}

impl Scratch {
    // The slot length was validated by header(). Reserve once on the
    // first hit. Growing read_to_end and inflate vectors on every tile
    // would synchronously unmap each former allocation on the runtime.
    fn read(&mut self, mut file: impl Read, size: usize) -> Option<&[u8]> {
        if !(HEADER..=HEADER + BODY).contains(&size) {
            return None;
        }
        if self.packed.is_empty() {
            self.packed.reserve_exact(HEADER + BODY);
        }
        self.packed.resize(size, 0);
        file.read_exact(&mut self.packed).ok()?;
        self.plain.resize(BODY, 0);
        let written = miniz_oxide::inflate::decompress_slice_iter_to_slice(
            &mut self.plain,
            std::iter::once(&self.packed[HEADER..]),
            true,  // zlib header
            false, // verify Adler-32
        )
        .ok()?;
        Some(&self.plain[..written])
    }
}

impl Store {
    fn path(&self, i: usize) -> PathBuf {
        self.dir.join(format!("maps.ofm{i}"))
    }
    pub fn open(dir: PathBuf) -> Self {
        let mut store = Self {
            dir,
            items: vec![],
            clock: now(),
            scratch: Scratch::default(),
        };
        // One directory listing avoids opening dozens of absent slots on
        // first launch. Some runtimes only allow opening known paths.
        let present = fs::read_dir(&store.dir).ok().and_then(|entries| {
            let mut slots = [false; SLOTS];
            for entry in entries {
                let name = entry.ok()?.file_name();
                if let Some(i) = name
                    .to_str()
                    .and_then(|s| s.strip_prefix("maps.ofm"))
                    .and_then(|s| s.parse::<usize>().ok())
                    .filter(|&i| i < SLOTS)
                {
                    slots[i] = true;
                }
            }
            Some(slots)
        });
        for i in 0..SLOTS {
            if present.as_ref().is_some_and(|slots| !slots[i]) {
                continue;
            }
            if let Some(item) = store.header(i) {
                store.clock = store.clock.max(item.used);
                store.items.push(item)
            }
        }
        store
    }
    fn header(&self, slot: usize) -> Option<Entry> {
        let mut f = fs::File::open(self.path(slot)).ok()?;
        let size = usize::try_from(f.metadata().ok()?.len()).ok()?;
        if !(HEADER..=BODY + HEADER).contains(&size) {
            return None;
        }
        let mut buf = [0; HEADER];
        f.read_exact(&mut buf).ok()?;
        let mut it = std::str::from_utf8(&buf).ok()?.split_whitespace();
        let tile = Tile(
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
            it.next()?.parse().ok()?,
        );
        let revision = it.next()?.to_owned();
        let expires = it.next()?.parse().ok()?;
        let used = it.next()?.parse::<u64>().ok()?.min(i64::MAX as u64);
        Some(Entry {
            slot,
            tile,
            revision,
            expires,
            used,
            size,
        })
    }
    // A provider release can change midway through a journey. Choose the
    // most complete still-usable edition, never mosaic two different dates.
    pub fn best(&self, tiles: &[Tile]) -> Option<String> {
        self.better_than(tiles, 0)
    }

    // Some live tiles may exist only in memory (no-store, disk full).
    // Only switch editions when saved coverage actually improves the view.
    pub fn better_than(&self, tiles: &[Tile], visible: usize) -> Option<String> {
        let time = now();
        let mut counts = std::collections::BTreeMap::new();
        for entry in &self.items {
            if time < entry.expires && tiles.contains(&entry.tile) {
                *counts.entry(&entry.revision).or_insert(0usize) += 1;
            }
        }
        counts
            .into_iter()
            .max_by_key(|(_, n)| *n)
            .filter(|(_, n)| *n > visible)
            .map(|(r, _)| r.clone())
    }
    // The scheduler probes individual tiles frequently. A different,
    // newer edition in the same slot index must not hide an exact match.
    pub fn contains(&self, tile: Tile, rev: Option<&str>) -> bool {
        self.index(tile, rev).is_some()
    }
    fn index(&self, tile: Tile, rev: Option<&str>) -> Option<usize> {
        let time = now();
        self.items
            .iter()
            .position(|v| v.tile == tile && rev.is_none_or(|r| r == v.revision) && time < v.expires)
    }
    pub fn read(&mut self, tile: Tile, rev: Option<&str>) -> Option<(&[u8], String)> {
        let i = self.index(tile, rev)?;
        let item = &self.items[i];
        let file = fs::File::open(self.path(item.slot)).ok()?;
        let body = self.scratch.read(file, item.size)?;
        self.clock += 1;
        self.items[i].used = self.clock;
        Some((body, self.items[i].revision.clone()))
    }
    pub fn put(
        &mut self,
        tile: Tile,
        rev: &str,
        expires: u64,
        bytes: &[u8],
    ) -> std::io::Result<()> {
        let data = miniz_oxide::deflate::compress_to_vec_zlib(bytes, 1);
        let size = HEADER + data.len();
        if data.len() > BODY {
            return Err(std::io::Error::other("tile too large"));
        }
        let old = self
            .items
            .iter()
            .find(|e| e.tile == tile && e.revision == rev)
            .map(|e| e.slot);
        while self
            .items
            .iter()
            .filter(|e| Some(e.slot) != old)
            .map(|e| e.size)
            .sum::<usize>()
            + size
            > LIMIT
            || (old.is_none() && self.items.len() >= SLOTS)
        {
            let i = self
                .items
                .iter()
                .enumerate()
                .filter(|(_, e)| Some(e.slot) != old)
                .min_by_key(|(_, e)| e.used)
                .unwrap()
                .0;
            fs::remove_file(self.path(self.items[i].slot))?;
            self.items.swap_remove(i);
        }
        let slot = old.unwrap_or_else(|| {
            (0..SLOTS)
                .find(|i| self.items.iter().all(|e| e.slot != *i))
                .unwrap()
        });
        self.clock = self.clock.max(now()) + 1;
        let line = format!(
            "{} {} {} {} {} {}",
            tile.0, tile.1, tile.2, rev, expires, self.clock
        );
        if line.len() > HEADER {
            return Err(std::io::Error::other("invalid revision"));
        }
        let tmp = self.dir.join("maps.ofm-new");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(format!("{line:HEADER$}").as_bytes())?;
        f.write_all(&data)?;
        drop(f);
        fs::rename(tmp, self.path(slot))?;
        self.items.retain(|e| e.slot != slot);
        self.items.push(Entry {
            slot,
            tile,
            revision: rev.into(),
            expires,
            used: self.clock,
            size,
        });
        Ok(())
    }
    #[cfg(test)]
    pub fn clear(&mut self) -> bool {
        self.items.clear();
        let mut ok = true;
        for path in (0..SLOTS)
            .map(|i| self.path(i))
            .chain([self.dir.join("maps.ofm-new")])
        {
            if let Err(e) = fs::remove_file(path) {
                ok &= e.kind() == std::io::ErrorKind::NotFound
            }
        }
        ok
    }
}
#[test]
fn restart_revision_eviction_corruption_and_clear() {
    let dir = std::env::temp_dir().join(format!("atlas-saved-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut store = Store::open(dir.clone());
    for x in 0..=SLOTS {
        store
            .put(Tile(14, x as i32, 0), "test", now() + 600, b"tile")
            .unwrap()
    }
    let mut store = Store::open(dir.clone());
    assert!(store.read(Tile(14, 0, 0), None).is_none());
    let t = Tile(14, 1, 0);
    assert!(store.read(t, Some("old")).is_none());
    assert_eq!(store.read(t, None).unwrap().0, b"tile");
    fs::write(store.path(1), b"bad").unwrap();
    assert!(store.read(t, None).is_none());
    let pair = [Tile(14, 21, 0), Tile(14, 22, 0)];
    store.put(pair[0], "v2", now() + 600, b"next").unwrap();
    assert_eq!(store.best(&pair).as_deref(), Some("test"));
    store.put(pair[1], "v2", now() + 600, b"next").unwrap();
    assert_eq!(store.best(&pair).as_deref(), Some("v2"));
    assert!(store.clear());
    fs::remove_dir(dir).unwrap();
}

#[test]
fn fallback_requires_better_coverage_from_a_single_unexpired_version() {
    let dir = std::env::temp_dir().join(format!("atlas-versions-{}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let mut store = Store::open(dir.clone());
    let tiles = [Tile(14, 1, 1), Tile(14, 1, 2), Tile(14, 1, 3)];
    let until = now() + 600;
    store.put(tiles[0], "v1", until, b"old").unwrap();
    store.put(tiles[0], "v2", until, b"new").unwrap();
    store.put(tiles[1], "v2", 0, b"expired").unwrap();
    store.put(tiles[2], "v3", until, b"other").unwrap();
    assert!(store.contains(tiles[0], Some("v1")));
    assert!(store.contains(tiles[0], Some("v2")));
    assert!(!store.contains(tiles[1], None));
    assert_eq!(store.better_than(&tiles, 1), None);
    store.put(tiles[1], "v1", until, b"old").unwrap();
    assert_eq!(store.better_than(&tiles, 1).as_deref(), Some("v1"));
    assert_eq!(store.better_than(&tiles, 2), None);
    assert!(store.clear());
    fs::remove_dir(dir).unwrap();
}

#[test]
fn slot_reads_reuse_both_buffers_and_reject_bad_streams() {
    fn slot(bytes: &[u8]) -> Vec<u8> {
        let mut data = vec![0; HEADER];
        data.extend(miniz_oxide::deflate::compress_to_vec_zlib(bytes, 1));
        data
    }
    let mut scratch = Scratch::default();
    let small = slot(b"small");
    assert_eq!(scratch.read(&small[..], small.len()).unwrap(), b"small");
    let buffers = (scratch.packed.as_ptr(), scratch.plain.as_ptr());
    let mut large = slot(&vec![7; BODY]);
    assert_eq!(scratch.read(&large[..], large.len()).unwrap().len(), BODY);
    assert_eq!((scratch.packed.as_ptr(), scratch.plain.as_ptr()), buffers);
    *large.last_mut().unwrap() ^= 1;
    assert!(scratch.read(&large[..], large.len()).is_none());
    let oversized = slot(&vec![7; BODY + 1]);
    assert!(scratch.read(&oversized[..], oversized.len()).is_none());
    assert!(scratch.read(&small[..], small.len() + 1).is_none());
    assert_eq!(scratch.read(&small[..], small.len()).unwrap(), b"small");
}
