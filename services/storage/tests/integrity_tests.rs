//! /data's metadata integrity (violetfs/seal.rs): the running tag over every
//! metadata block and the integrity record beside the volume, on the
//! encrypted volume (crypt::open, the only device with a `mac`) over the
//! disk that can lose power, through Storage's own server (vfs.rs).
use crate::blockdev::BlockDev;
use crate::files_tests::bytes;
use crate::testdisk::*;
use crate::vfs_tests::{disk, extent, Client, Extent, KEY, OLD};
use crate::violetfs::{Fs, SealEvent};

/// Byte offset on the test disk of filesystem block `b`: the data extent
/// starts at OLD, then the volume header (8 sectors), the key block (8).
fn at(b: u32) -> usize {
    (OLD + 16 + b as usize * 8) * 512
}
fn block(img: &[u8], b: u32) -> &[u8] {
    &img[at(b)..at(b) + 4096]
}
fn put_block(img: &mut [u8], b: u32, data: &[u8]) {
    img[at(b)..at(b) + 4096].copy_from_slice(data);
}
/// The integrity record's two sectors (crypt ANCHOR_SECTOR in the key block's 4 KiB).
fn anchor(img: &[u8]) -> &[u8] {
    &img[(OLD + 8 + 2) * 512..(OLD + 8 + 4) * 512]
}
fn opens(img: &[u8]) -> Result<Client, String> {
    Client::open(&TestDisk::from_image(img.to_vec()))
}

/// Two states of one volume: a folder, a file large enough for a pointer
/// block, a small file; then all of them changed, one removed, one added.
fn two_states() -> (Vec<u8>, Vec<u8>, (u32, u32, u32)) {
    let dev = disk(256);
    let mut c = Client::open(&dev).unwrap();
    c.mkdir("app").unwrap();
    c.put("app/big", &bytes(1, 70_000)).unwrap();
    c.put("grants", b"camera=no").unwrap();
    c.put("old", b"gone later").unwrap();
    c.commit().unwrap();
    let layout = c.v.fs().layout();
    drop(c);
    let old = dev.image();
    let mut c = Client::open(&dev).unwrap();
    assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
    c.put("app/big", &bytes(2, 60_000)).unwrap();
    c.put("grants", b"camera=yes").unwrap();
    c.remove("old").unwrap();
    c.put("app/new", b"added").unwrap();
    c.commit().unwrap();
    // One more, small: the journal record then names only its few blocks,
    // and a mount's replay of it rewrites only those.
    c.put("app/new", b"added again").unwrap();
    c.commit().unwrap();
    drop(c);
    (old, dev.image(), layout)
}

/// Opened in the newest state (a block the last journal record names is
/// put back by the replay), or refused; never in an older one.
fn refused_or_newest(img: &[u8], b: u32) -> bool {
    match opens(img) {
        Err(e) => {
            assert_eq!(e, "DATA INTEGRITY", "block {b}");
            // And it stays refused.
            assert_eq!(opens(img).err().as_deref(), Some("DATA INTEGRITY"), "block {b}");
            true
        }
        Ok(mut c) => {
            assert_eq!(c.read("grants"), Ok(b"camera=yes".to_vec()), "block {b}");
            assert_eq!(c.read("app/new"), Ok(b"added again".to_vec()), "block {b}");
            assert_eq!(c.read("old"), Err(crate::vfsproto::ENOENT), "block {b}");
            c.fsck();
            false
        }
    }
}

#[test]
fn every_metadata_block_put_back_from_an_older_state_is_refused() {
    let (old, new, (state, data_start, blocks)) = two_states();
    assert_eq!(opens(&new).unwrap().read("grants"), Ok(b"camera=yes".to_vec()));
    let (mut refused, mut fixed, mut taken) = (0, 0, 0);
    for b in 0..blocks {
        if block(&old, b) == block(&new, b) {
            continue;
        }
        let mut img = new.clone();
        put_block(&mut img, b, block(&old, b));
        if b >= state && b < data_start {
            // With the older journal record put back too, which names slots
            // that hold other blocks now, nothing is replayed over it.
            let mut bare = img.clone();
            put_block(&mut bare, 2, block(&old, 2));
            assert_eq!(opens(&bare).err().as_deref(), Some("DATA INTEGRITY"), "block {b} without the replay");
        }
        if b <= 2 || b >= state && b < data_start {
            // The journal record (an older one names slots that hold other
            // blocks now: not replayed), the state block, the bitmap, the
            // inode table.
            if refused_or_newest(&img, b) {
                fixed += 1;
                refused += 1;
            }
        } else if b < state {
            // A journal slot: not replayed unless the record names it as it is.
            assert!(!refused_or_newest(&img, b), "slot {b}");
        } else {
            match opens(&img) {
                // A directory or pointer block (an older block that was
                // file data then fails its checksum before the tag is
                // reached: refused all the same).
                Err(e) => {
                    assert!(e == "DATA INTEGRITY" || e == "DATA MOUNT", "block {b}: {e}");
                    refused += 1;
                }
                // File data is not covered (seal.rs says so); the metadata
                // still is what the last commit left.
                Ok(mut c) => {
                    c.fsck();
                    taken += 1;
                }
            }
        }
    }
    assert!(refused >= 1 && taken > 0, "{fixed} fixed-region, {refused} refused, {taken} data blocks taken");
}

#[test]
fn a_rolled_back_volume_is_refused_unless_its_record_goes_back_with_it() {
    let (old, new, _) = two_states();
    // The whole volume from before, the record as it is now: refused.
    let mut img = old.clone();
    let rec = anchor(&new).to_vec();
    img[(OLD + 10) * 512..(OLD + 12) * 512].copy_from_slice(&rec);
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // With its record too, the older volume opens: what a counter the disk
    // cannot roll back (RPMB) would stop, and this phone has none to use
    // (docs/hardware-root-of-trust.md).
    let mut c = opens(&old).unwrap();
    assert_eq!(c.read("grants"), Ok(b"camera=no".to_vec()));
    assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
}

#[test]
fn an_erased_record_takes_the_metadata_as_it_is() {
    // The other limit seal.rs states: no record is a first mount.
    let (old, new, (state, data_start, _)) = two_states();
    // The state block put back, with the older journal record (so nothing
    // is replayed over it): refused.
    let mut img = new.clone();
    put_block(&mut img, state, block(&old, state));
    put_block(&mut img, 2, block(&old, 2));
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    let _ = data_start;
    img[(OLD + 10) * 512..(OLD + 12) * 512].fill(0);
    let mut c = opens(&img).unwrap();
    assert_eq!(c.v.fs().seal.event, SealEvent::First);
    // A record that is damaged rather than blank is refused.
    let mut img = new.clone();
    img[(OLD + 10) * 512 + 40] ^= 1;
    img[(OLD + 11) * 512 + 40] ^= 1;
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // One copy damaged: the other is the record.
    let mut img = new.clone();
    img[(OLD + 10) * 512 + 40] ^= 1;
    assert!(opens(&img).is_ok());
}

/// The volume as a build without integrity sees it: the same cipher, no `mac`.
struct Plain(crate::crypt::Dev<crate::volume::Part<Extent>>);
impl BlockDev for Plain {
    fn sectors(&self) -> u64 {
        self.0.sectors()
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()> {
        self.0.read(lba, buf)
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), ()> {
        self.0.write(lba, buf)
    }
    fn flush(&mut self) -> Result<(), ()> {
        self.0.flush()
    }
}

#[test]
fn what_a_build_without_integrity_wrote_since_is_taken_and_sealed_again() {
    let dev = disk(256);
    let mut c = Client::open(&dev).unwrap();
    c.put("grants", b"camera=no").unwrap();
    c.commit().unwrap();
    drop(c);
    // An earlier build (gaps-wave1's Storage) mounts the same volume and
    // commits twice; it knows nothing of the record.
    let count = extent(&dev).count;
    let raw = crate::volume::Part::new(extent(&dev), 8, count - 8);
    let mut fs = Box::new(Fs::new(Plain(crate::crypt::open(raw, &KEY))));
    fs.mount().unwrap();
    let ino = fs.create(crate::violetfs::ROOT, b"from-wave1", 0o100644, 0).unwrap();
    fs.write(ino, 0, b"kept").unwrap();
    fs.commit().unwrap();
    fs.write(ino, 0, b"KEPT").unwrap();
    fs.commit().unwrap();
    drop(fs);
    let before = dev.image();
    let mut c = Client::open(&dev).unwrap();
    assert_eq!(c.v.fs().seal.event, SealEvent::Reanchored);
    assert_eq!(c.read("from-wave1"), Ok(b"KEPT".to_vec()));
    c.fsck();
    drop(c);
    // From then on it is checked as before: a block put back from the
    // state the earlier build left is refused.
    let (state, data_start, _) = Client::open(&dev).unwrap().v.fs().layout();
    let sealed = dev.image();
    let mut c = Client::open(&dev).unwrap();
    c.put("grants", b"camera=yes").unwrap();
    c.commit().unwrap();
    c.put("small", b"last").unwrap();
    c.commit().unwrap();
    drop(c);
    let newer = dev.image();
    let mut refused = 0;
    for b in state..data_start {
        if block(&sealed, b) != block(&newer, b) {
            let mut t = newer.clone();
            put_block(&mut t, b, block(&sealed, b));
            match opens(&t) {
                Err(e) => {
                    assert_eq!(e, "DATA INTEGRITY", "block {b}");
                    refused += 1;
                }
                // Named by the last journal record: the replay put it right.
                Ok(mut c) => assert_eq!(c.read("grants"), Ok(b"camera=yes".to_vec()), "block {b}"),
            }
        }
    }
    assert!(refused > 0);
    // And so is the whole of what the earlier build left, under the newer record.
    let mut t = before.clone();
    t[(OLD + 10) * 512..(OLD + 12) * 512].copy_from_slice(anchor(&newer));
    assert_eq!(opens(&t).err().as_deref(), Some("DATA INTEGRITY"));
}

#[test]
fn pointer_and_directory_blocks_join_and_leave_the_tag() {
    // 8 MiB: a file reaches the double indirect pointers.
    let dev = disk(2048);
    let steps: Vec<Box<dyn Fn(&mut Client)>> = vec![
        Box::new(|c| c.put(".big", &bytes(3, 4_400_000)).unwrap()),
        Box::new(|c| {
            c.mkdir(".many").unwrap();
            for k in 0..300 {
                c.put(&format!(".many/a-rather-long-name-for-file-{k:04}"), b"x").unwrap();
            }
        }),
        Box::new(|c| c.put(".big", &bytes(4, 30_000)).unwrap()),
        Box::new(|c| {
            for k in 0..300 {
                c.remove(&format!(".many/a-rather-long-name-for-file-{k:04}")).unwrap();
            }
        }),
        Box::new(|c| c.remove(".many").unwrap()),
        Box::new(|c| c.remove(".big").unwrap()),
        Box::new(|c| c.put(".big", &bytes(5, 2_000_000)).unwrap()),
    ];
    for (k, step) in steps.iter().enumerate() {
        let mut c = Client::open(&dev).unwrap_or_else(|e| panic!("before step {k}: {e}"));
        step(&mut c);
        c.commit().unwrap();
        drop(c);
        let mut c = Client::open(&dev).unwrap_or_else(|e| panic!("after step {k}: {e}"));
        assert_eq!(c.v.fs().seal.event, SealEvent::Checked, "step {k}");
        c.fsck();
    }
}

#[test]
fn every_power_cut_leaves_a_volume_whose_record_and_tag_agree() {
    let dev = disk(256);
    let mut c = Client::open(&dev).unwrap();
    c.mkdir(".dir").unwrap();
    for k in 0..12 {
        c.put(&format!(".dir/name-{k:03}-with-some-length"), b"v1").unwrap();
    }
    c.put(".big", &bytes(6, 70_000)).unwrap();
    c.commit().unwrap();
    dev.record();
    c.put(".big", &bytes(7, 20_000)).unwrap();
    for k in 0..12 {
        c.remove(&format!(".dir/name-{k:03}-with-some-length")).unwrap();
    }
    c.put("after", b"v2").unwrap();
    c.commit().unwrap();
    drop(c);
    let s = dev.0.borrow();
    let mut seen = [0usize; 2];
    let images = sweep(&s.base, &s.log, |cut, image| {
        let d = TestDisk::from_image(image);
        let mut c = Client::open(&d).unwrap_or_else(|e| panic!("cut {cut}: {e}"));
        let t = c.tree();
        let done = t.contains_key("after");
        seen[done as usize] += 1;
        // The work spans transactions (the journal fills): a prefix of it.
        let big = t[".big"].as_ref().map(|b| b.len());
        assert!(big == Some(20_000) || !done && big == Some(70_000), "cut {cut}: {big:?}");
        c.fsck();
        // Takes new work, and the next mount checks it.
        c.put("x", b"y").unwrap();
        c.commit().unwrap();
        drop(c);
        let mut c = Client::open(&d).unwrap_or_else(|e| panic!("cut {cut}, mounted again: {e}"));
        assert_eq!(c.read("x"), Ok(b"y".to_vec()));
    });
    assert!(images > 100 && seen[0] > 0 && seen[1] > 0, "{images} images, {seen:?}");
}

#[test]
fn a_mount_reads_the_inode_table_only_as_far_as_it_was_used() {
    // 32 MiB: 4096 inodes, 133 inode table blocks (a 1 GiB volume has 265).
    let dev = disk(8192);
    let mut c = Client::open(&dev).unwrap();
    for k in 0..20 {
        c.put(&format!(".f{k}"), b"x").unwrap();
    }
    c.commit().unwrap();
    let (state, data_start, _) = c.v.fs().layout();
    drop(c);
    dev.0.borrow_mut().reads = 0;
    let mut c = Client::open(&dev).unwrap();
    assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
    let read = dev.0.borrow().reads / 8;
    drop(c);
    // The metadata region alone is more than this; the mount read a few of
    // its inode table blocks, the bitmap and the directories.
    assert!(read < (data_start - state) as u64 / 2, "{read} blocks read, the inode table and bitmap are {}", data_start - state);
}
