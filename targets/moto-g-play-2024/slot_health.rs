//! RETUS boot_b lives on UFS LUN 5. Motorola's HAL sets bit 6 of GPT entry
//! byte 54 in both copies. Operate only on matching, CRC-checked metadata.
use crate::journal::{crc32, crc_update, Sector};

pub trait Media {
    fn get(&mut self, sector: u64) -> Result<Sector, ()>;
    fn save(&mut self, sector: u64, bytes: &Sector) -> Result<(), ()>;
}

fn u32le(s: &[u8], i: usize) -> u32 {
    u32::from_le_bytes(s[i..i + 4].try_into().unwrap())
}
fn u64le(s: &[u8], i: usize) -> u64 {
    u64::from_le_bytes(s[i..i + 8].try_into().unwrap())
}

struct Copy {
    header: Sector,
    at: u64,
    entries: u64,
}

impl Copy {
    fn load(d: &mut impl Media, at: u64, peer: u64) -> Result<Self, ()> {
        let mut h = d.get(at * 8)?;
        if &h[..8] != b"EFI PART"
            || u32le(&h, 8) != 0x10000
            || u32le(&h, 12) != 92
            || u64le(&h, 24) != at
            || u64le(&h, 32) != peer
            || u32le(&h, 84) != 128
        {
            return Err(());
        }
        let crc = u32le(&h, 16);
        h[16..20].fill(0);
        if crc32(&h[..92]) != crc {
            return Err(());
        }
        h[16..20].copy_from_slice(&crc.to_le_bytes());
        Ok(Self {
            at: at * 8,
            entries: u64le(&h, 72).checked_mul(8).ok_or(())?,
            header: h,
        })
    }
}

pub fn mark(d: &mut impl Media, capacity: u32, stamp: &[u8; 40]) -> Result<bool, ()> {
    let last = u64::from(capacity.checked_sub(1).ok_or(())?);
    let primary = Copy::load(d, 1, last)?;
    let backup = Copy::load(d, last, 1)?;
    let h = &primary.header;
    let count = u32le(h, 80);
    let first = u64le(h, 40);
    let end = u64le(h, 48);
    let bytes = u64::from(count) * 128;
    if !(1..=128).contains(&count)
        || h[40..72] != backup.header[40..72]
        || h[80..88] != backup.header[80..88]
        || h[56..72] == [0; 16]
        || primary.entries != 16
        || first < 2 + bytes.div_ceil(4096)
        || first > end
        || end >= last
        || backup.entries / 8 <= end
        || (backup.entries / 8)
            .checked_add(bytes.div_ceil(4096))
            .ok_or(())?
            > last
    {
        return Err(());
    }

    let mut crc_before = !0;
    let mut crc_after = !0;
    let mut target = None;
    for i in 0..bytes.div_ceil(512) {
        let mut a = d.get(primary.entries + i)?;
        let mut b = d.get(backup.entries + i)?;
        let n = (bytes - i * 512).min(512) as usize;
        for (j, e) in a[..n].chunks_exact_mut(128).enumerate() {
            let is_boot_a = &e[56..68] == b"b\0o\0o\0t\0_\0a\0";
            let is_boot_b = &e[56..68] == b"b\0o\0o\0t\0_\0b\0";
            if (!is_boot_a && !is_boot_b) || e[68..128].iter().any(|&v| v != 0) {
                continue;
            }
            // Only target the active slot (bit 2 set, bit 7 clear).
            if e[54] & 0x84 != 4 {
                continue;
            }
            let start = u64le(e, 32);
            if target.is_some()
                || e[..16] == [0; 16]
                || start < first
                || start >= u64le(e, 40)
                || u64le(e, 40) > end
            {
                return Err(());
            }
            let off = j * 128 + 54;
            target = Some((i, off, start));
            e[54] &= !0x40;
            b[off] &= !0x40;
        }
        if a != b {
            return Err(());
        }
        crc_before = crc_update(crc_before, &a[..n]);
        if let Some((page, off, _)) = target {
            if page == i {
                a[off] |= 0x40;
            }
        }
        crc_after = crc_update(crc_after, &a[..n]);
    }
    let (i, off, boot) = target.ok_or(())?;
    let old = !crc_before;
    let new = !crc_after;
    let android = d.get(boot * 8)?;
    let image = d.get(boot * 8 + 8)?;
    if &android[..8] != b"ANDROID!"
        || u32le(&android, 40) != 4
        || &image[56..60] != b"ARM\x64"
        || &stamp[..8] != b"FGIMAGE1"
        || stamp[8..] == [0; 32]
        || &image[64..104] != stamp
    {
        return Err(());
    }
    let mut healthy = [false; 2];
    for (j, c) in [&backup, &primary].into_iter().enumerate() {
        let crc = u32le(&c.header, 88);
        if crc != old && crc != new {
            return Err(());
        }
        let set = d.get(c.entries + i)?[off] & 0x40 != 0;
        healthy[j] = crc == if set { new } else { old };
    }
    if !healthy[0] && !healthy[1] {
        return Err(());
    }
    let mut changed = false;
    // Repair an interrupted primary first if the backup is the only valid copy.
    let order = if healthy[1] {
        [backup, primary]
    } else {
        [primary, backup]
    };
    for c in order {
        let mut entry = d.get(c.entries + i)?;
        if entry[off] & 0x40 == 0 {
            entry[off] |= 0x40;
            d.save(c.entries + i, &entry)?;
            changed = true;
        }
        if u32le(&c.header, 88) != new {
            let mut header = c.header;
            header[88..92].copy_from_slice(&new.to_le_bytes());
            header[16..20].fill(0);
            let crc = crc32(&header[..92]);
            header[16..20].copy_from_slice(&crc.to_le_bytes());
            d.save(c.at, &header)?;
            changed = true;
        }
    }
    Ok(changed)
}
