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
        };
        // One directory listing avoids opening dozens of absent slots on
        // first launch. Some runtimes only allow opening known paths.
        let present = fs::read_dir(&store.dir).ok().and_then(|entries| {
            let mut slots = [false; SLOTS];
            for entry in entries {
                let name = entry.ok()?.file_name();
                if let Some(i) = name.to_str().and_then(|s| s.strip_prefix("maps.ofm"))
                    .and_then(|s| s.parse::<usize>().ok()).filter(|&i| i < SLOTS)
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
            .map(|(r, _)| r.clone())
    }
    pub fn read(&mut self, tile: Tile, rev: Option<&str>) -> Option<(Vec<u8>, String)> {
        let i = self.items.iter().position(|v| {
            v.tile == tile && rev.is_none_or(|r| r == v.revision) && now() < v.expires
        })?;
        let item = &self.items[i];
        let mut data = Vec::new();
        fs::File::open(self.path(item.slot))
            .ok()?
            .take(item.size as u64)
            .read_to_end(&mut data)
            .ok()?;
        let body = violet::http::inflate_zlib_with_limit(data.get(HEADER..)?, BODY).ok()?;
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
