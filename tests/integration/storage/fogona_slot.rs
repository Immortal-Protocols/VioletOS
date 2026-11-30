//! Exercise the production slot marker at each persistent write boundary.
#[path = "../../../targets/moto-g-play-2024/slot_health.rs"]
mod slot_health;
use crate::journal::{crc32, Sector};
use std::collections::BTreeMap;

#[derive(Clone, Default)]
struct Disk {
    sectors: BTreeMap<u64, Sector>,
    writes: Vec<u64>,
    budget: usize,
}
impl slot_health::Media for Disk {
    fn get(&mut self, sector: u64) -> Result<Sector, ()> {
        self.sectors.get(&sector).copied().ok_or(())
    }
    fn save(&mut self, sector: u64, data: &Sector) -> Result<(), ()> {
        self.budget = self.budget.checked_sub(1).ok_or(())?;
        self.sectors.insert(sector, *data);
        self.writes.push(sector);
        Ok(())
    }
}
fn fixture() -> (Disk, [u8; 40]) {
    let mut disk = Disk {
        budget: 4,
        ..Disk::default()
    };
    let mut entry = [0; 512];
    entry[..16].fill(1);
    entry[32..40].copy_from_slice(&8u64.to_le_bytes());
    entry[40..48].copy_from_slice(&20u64.to_le_bytes());
    entry[54] = 4;
    entry[56..68].copy_from_slice(b"b\0o\0o\0t\0_\0b\0");
    for (at, peer, table) in [(1u64, 63u64, 2u64), (63, 1, 62)] {
        let mut h = [0; 512];
        h[..8].copy_from_slice(b"EFI PART");
        for (off, value) in [
            (8, 0x10000u32),
            (12, 92),
            (80, 4),
            (84, 128),
            (88, crc32(&entry)),
        ] {
            h[off..off + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (off, value) in [(24, at), (32, peer), (40, 3), (48, 61), (72, table)] {
            h[off..off + 8].copy_from_slice(&value.to_le_bytes());
        }
        h[56..72].fill(3);
        let crc = crc32(&h[..92]);
        h[16..20].copy_from_slice(&crc.to_le_bytes());
        disk.sectors.insert(at * 8, h);
        disk.sectors.insert(table * 8, entry);
    }
    let mut android = [0; 512];
    android[..8].copy_from_slice(b"ANDROID!");
    android[40] = 4;
    disk.sectors.insert(64, android);
    let mut image = [0; 512];
    let mut stamp = [7; 40];
    stamp[..8].copy_from_slice(b"FGIMAGE1");
    image[56..60].copy_from_slice(b"ARM\x64");
    image[64..104].copy_from_slice(&stamp);
    disk.sectors.insert(72, image);
    (disk, stamp)
}
#[test]
fn interrupted_mark_repairs_both_copies_and_stops_writing() {
    let (disk, stamp) = fixture();
    let mut complete = disk.clone();
    assert_eq!(slot_health::mark(&mut complete, 64, &stamp), Ok(true));
    assert_eq!(complete.writes, [62 * 8, 63 * 8, 2 * 8, 8]);
    assert_eq!(slot_health::mark(&mut complete, 64, &stamp), Ok(false));
    for cut in 0..4 {
        let mut interrupted = disk.clone();
        interrupted.budget = cut;
        assert_eq!(slot_health::mark(&mut interrupted, 64, &stamp), Err(()));
        interrupted.budget = 4;
        assert_eq!(slot_health::mark(&mut interrupted, 64, &stamp), Ok(true));
        assert_eq!(interrupted.sectors, complete.sectors);
    }
}
#[test]
fn refuse_a_different_image_or_divergent_metadata() {
    let (mut disk, stamp) = fixture();
    let mut other = stamp;
    other[8] ^= 1;
    assert_eq!(slot_health::mark(&mut disk, 64, &other), Err(()));
    disk.sectors.get_mut(&16).unwrap()[0] ^= 1;
    assert_eq!(slot_health::mark(&mut disk, 64, &stamp), Err(()));
    assert!(disk.writes.is_empty());
}
