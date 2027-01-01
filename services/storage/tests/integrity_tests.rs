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
/// Sector `k` (0 or 1) of the record: one copy.
fn copy_at(k: usize) -> usize {
    (OLD + 10 + k) * 512
}
/// The directory and pointer blocks of the volume in `img` (what the tag
/// covers past the inode table), as a mount of it finds them.
fn meta_blocks(img: &[u8]) -> Vec<u32> {
    let mut c = opens(img).unwrap();
    let fs = c.v.fs();
    let hw = fs.anchor().unwrap().hw;
    let mut seen = Vec::new();
    fs.audit_seen(hw, &mut |b| seen.push(b)).unwrap();
    seen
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
    // The directory and pointer blocks of the newer state, among the data blocks.
    let meta = meta_blocks(&new);
    assert!(meta.iter().any(|&b| b >= data_start), "{meta:?}");
    let (mut refused, mut fixed, mut taken, mut meta_refused) = (0, 0, 0, 0);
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
        } else if meta.contains(&b) {
            // A directory or pointer block: refused (an older block that was
            // file data then fails its checksum before the tag is reached:
            // refused all the same), or put right by the replay.
            match opens(&img) {
                Err(e) => {
                    assert!(e == "DATA INTEGRITY" || e == "DATA MOUNT", "block {b}: {e}");
                    refused += 1;
                    meta_refused += 1;
                }
                Ok(_) => assert!(!refused_or_newest(&img, b), "block {b}"),
            }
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
    assert!(refused >= 1 && taken > 0 && meta_refused >= 1, "{fixed} fixed-region, {refused} refused ({meta_refused} directory or pointer blocks), {taken} data blocks taken");
}

#[test]
fn one_damaged_record_copy_lets_no_older_metadata_in() {
    let (old, new, (state, data_start, blocks)) = two_states();
    // Both copies are the same record: there is no older one to fall back to.
    assert_eq!(new[copy_at(0)..copy_at(0) + 512], new[copy_at(1)..copy_at(1) + 512]);
    let meta = meta_blocks(&new);
    let (mut refused, mut checked) = (0, 0);
    for b in (0..blocks).filter(|&b| b >= state && (b < data_start || meta.contains(&b))) {
        if block(&old, b) == block(&new, b) {
            continue;
        }
        checked += 1;
        for k in 0..2 {
            let mut img = new.clone();
            put_block(&mut img, b, block(&old, b));
            img[copy_at(k)..copy_at(k) + 512].fill(0x5a);
            match opens(&img) {
                Err(e) => {
                    assert!(e == "DATA INTEGRITY" || e == "DATA MOUNT", "block {b}, copy {k}: {e}");
                    refused += 1;
                }
                Ok(_) => assert!(!refused_or_newest(&img, b), "block {b}, copy {k}"),
            }
            // And with the older journal record too.
            put_block(&mut img, 2, block(&old, 2));
            assert!(opens(&img).is_err(), "block {b}, copy {k}, with the older journal record");
        }
    }
    // The others are named by the last journal record: its replay puts them right.
    assert!(checked > 4 && refused >= 2, "{checked} blocks, {refused} refused");
}

#[test]
fn a_commit_cut_in_the_record_rolls_back_and_lets_nothing_else_in() {
    let dev = disk(256);
    let mut c = Client::open(&dev).unwrap();
    c.mkdir("app").unwrap();
    c.put("app/big", &bytes(1, 70_000)).unwrap();
    c.put("grants", b"camera=no").unwrap();
    c.commit().unwrap();
    drop(c);
    let w = dev.image();
    let mut c = Client::open(&dev).unwrap();
    c.put("grants", b"camera=yes").unwrap();
    c.put("app/big", &bytes(2, 30_000)).unwrap();
    c.put("app/new", b"added").unwrap();
    c.commit().unwrap();
    let (state, data_start, blocks) = c.v.fs().layout();
    drop(c);
    let x = dev.image();
    // One commit more (a mount's own: the epoch).
    let mut c = Client::open(&dev).unwrap();
    assert_eq!(c.v.fs().commits, 1);
    drop(c);
    let y = dev.image();
    // Cut while copy 0 of its record was written: its journal record (and
    // slots) are durable, nothing went home, copy 0 does not verify.
    let mut z = x.clone();
    for b in 2..state {
        put_block(&mut z, b, block(&y, b));
    }
    assert_ne!(block(&z, 2), block(&x, 2));
    z[copy_at(0)..copy_at(0) + 512].fill(0x5a);
    let mut c = opens(&z).expect("the cut commit is rolled back");
    assert_eq!(c.read("grants"), Ok(b"camera=yes".to_vec()));
    assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
    c.fsck();
    drop(c);
    // With any metadata block put back from the state before: refused,
    // never taken as what that journal record committed.
    let meta = meta_blocks(&x);
    let mut refused = 0;
    for b in state..blocks {
        if block(&w, b) == block(&x, b) || b >= data_start && !meta.contains(&b) {
            continue;
        }
        let mut t = z.clone();
        put_block(&mut t, b, block(&w, b));
        let e = opens(&t).err().unwrap_or_else(|| panic!("block {b} taken"));
        assert!(e == NEWER || e == "DATA MOUNT", "block {b}: {e}");
        refused += 1;
    }
    assert!(refused > 3, "{refused}");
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
fn an_erased_record_is_refused_once_the_volume_had_one() {
    let (old, new, (state, _, _)) = two_states();
    // The state block put back, with the older journal record (so nothing
    // is replayed over it): refused.
    let mut img = new.clone();
    put_block(&mut img, state, block(&old, state));
    put_block(&mut img, 2, block(&old, 2));
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // And with the record erased too: the state block says the volume had
    // one (its mark, seal.rs), so it is not taken as a first mount.
    img[copy_at(0)..copy_at(0) + 1024].fill(0);
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // Nor the newest metadata as it is.
    let mut img = new.clone();
    img[copy_at(0)..copy_at(0) + 1024].fill(0);
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // One copy blank, the other noise: the same.
    img[copy_at(1)..copy_at(1) + 512].fill(0x5a);
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // A record that is damaged rather than blank is refused.
    let mut img = new.clone();
    img[copy_at(0) + 40] ^= 1;
    img[copy_at(1) + 40] ^= 1;
    assert_eq!(opens(&img).err().as_deref(), Some("DATA INTEGRITY"));
    // One copy damaged or erased: the other is the same record.
    for k in 0..2 {
        for fill in [None, Some(0u8)] {
            let mut img = new.clone();
            match fill {
                None => img[copy_at(k) + 40] ^= 1,
                Some(v) => img[copy_at(k)..copy_at(k) + 512].fill(v),
            }
            let mut c = opens(&img).unwrap_or_else(|e| panic!("copy {k}: {e}"));
            assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
            assert_eq!(c.read("grants"), Ok(b"camera=yes".to_vec()));
        }
    }
    // One copy older, as the first build with integrity left them (it wrote
    // over the older copy only): the newer is the record, in either copy.
    for k in 0..2 {
        let mut img = new.clone();
        img[copy_at(k)..copy_at(k) + 512].copy_from_slice(&old[copy_at(k)..copy_at(k) + 512]);
        let mut c = opens(&img).unwrap_or_else(|e| panic!("older copy {k}: {e}"));
        assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
        assert_eq!(c.read("grants"), Ok(b"camera=yes".to_vec()));
        drop(c);
    }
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

/// The filesystem of the volume on `dev` as a build without integrity has it.
fn plain(dev: &TestDisk) -> Box<Fs<Plain>> {
    let count = extent(dev).count;
    Box::new(Fs::new(Plain(crate::crypt::open(crate::volume::Part::new(extent(dev), 8, count - 8), &KEY))))
}
const NEWER: &str = "DATA NEWER THAN RECORD";
/// Refused with `why`, twice, without a byte of the disk written.
fn refused_untouched(img: &[u8], why: &str) {
    let dev = TestDisk::from_image(img.to_vec());
    for _ in 0..2 {
        assert_eq!(Client::open(&dev).err().as_deref(), Some(why));
        assert!(dev.image() == img, "a refused mount wrote to the disk");
    }
}

#[test]
fn what_a_build_without_integrity_wrote_since_is_refused_and_left_as_it_is() {
    // One commit and several: the journal record is one ahead, and more.
    for more in [0, 2] {
        let dev = disk(256);
        let mut c = Client::open(&dev).unwrap();
        c.put("grants", b"camera=no").unwrap();
        c.commit().unwrap();
        drop(c);
        let mut fs = plain(&dev);
        fs.mount().unwrap();
        let ino = fs.create(crate::violetfs::ROOT, b"from-wave1", 0o100644, 0).unwrap();
        fs.write(ino, 0, b"kept").unwrap();
        fs.commit().unwrap();
        for k in 0..more {
            fs.write(ino, 0, &[b'0' + k; 4]).unwrap();
            fs.commit().unwrap();
        }
        drop(fs);
        refused_untouched(&dev.image(), NEWER);
        // Nobody's files are gone: that build still reads them all.
        let mut fs = plain(&dev);
        fs.mount().unwrap();
        let mut b = [0u8; 9];
        let ino = fs.lookup(crate::violetfs::ROOT, b"from-wave1").unwrap();
        assert_eq!(fs.read(ino, 0, &mut b).unwrap(), 4);
        let ino = fs.lookup(crate::violetfs::ROOT, b"grants").unwrap();
        assert_eq!(fs.read(ino, 0, &mut b).unwrap(), 9);
        assert_eq!(&b, b"camera=no");
    }
}

#[test]
fn an_older_record_under_newer_metadata_is_refused() {
    // The record from a saved image of the disk, everything else as it is
    // now or any one metadata block from then too: never sealed again.
    let (old, new, (state, data_start, _)) = two_states();
    let mut img = new.clone();
    img[copy_at(0)..copy_at(0) + 1024].copy_from_slice(anchor(&old));
    refused_untouched(&img, NEWER);
    for b in (state..data_start).filter(|&b| block(&old, b) != block(&new, b)) {
        let mut t = img.clone();
        put_block(&mut t, b, block(&old, b));
        refused_untouched(&t, NEWER);
    }
    // In one copy, the other damaged.
    for k in 0..2 {
        let mut t = img.clone();
        t[copy_at(k)..copy_at(k) + 512].fill(0x5a);
        refused_untouched(&t, NEWER);
    }
}

#[test]
fn no_power_cut_is_taken_for_a_mismatch_not_even_during_recovery() {
    // The first mount, commits, and the app store's generation (seal_apps).
    let dev = disk(128);
    dev.record();
    let mut c = Client::open(&dev).unwrap();
    assert!(c.v.fs().seal_apps(1).is_ok());
    c.put("grants", b"camera=yes").unwrap();
    c.commit().unwrap();
    drop(c);
    let s = dev.0.borrow();
    // Each different image once: many cuts leave the same one. One that a
    // recovery left as well is still a first cut, whichever thread is ahead.
    type Seen = std::sync::Mutex<std::collections::HashSet<u128>>;
    let (first, second) = <(Seen, Seen)>::default();
    let fresh = |seen: &Seen, c: &Cut| {
        let print = c.fingerprint();
        seen.lock().unwrap().insert(print)
    };
    sweep_cuts_par(&s.base, &s.log, |cut, left| {
        if !fresh(&first, &left) {
            return;
        }
        let d = TestDisk::from_image(left.image());
        d.record();
        let mut c = Client::open(&d).unwrap_or_else(|e| panic!("cut {cut}: {e}"));
        c.put("after", b"the first commit since").unwrap();
        c.commit().unwrap();
        drop(c);
        // Cut again at every step of that recovery and of the commit after
        // it, writes torn and out of order as at the first.
        let again = d.0.borrow();
        sweep_cuts(&again.base, &again.log, |at, left| {
            if fresh(&second, &left) {
                Client::open(&TestDisk::from_image(left.image())).unwrap_or_else(|e| panic!("cut {cut}, then {at}: {e}"));
            }
        });
    });
    let (first, second) = (first.into_inner().unwrap().len(), second.into_inner().unwrap().len());
    eprintln!("{first} images, {second} after a second cut");
    assert!(first > 100 && second > 10 * first, "{first} images, {second} after a second cut");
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
    let seen = [std::sync::atomic::AtomicUsize::new(0), std::sync::atomic::AtomicUsize::new(0)];
    let images = sweep_par(&s.base, &s.log, |cut, image| {
        let d = TestDisk::from_image(image);
        let mut c = Client::open(&d).unwrap_or_else(|e| panic!("cut {cut}: {e}"));
        let t = c.tree();
        let done = t.contains_key("after");
        seen[done as usize].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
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
    let seen = [seen[0].load(std::sync::atomic::Ordering::Relaxed), seen[1].load(std::sync::atomic::Ordering::Relaxed)];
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

#[test]
fn jumping_the_inode_high_water_mark_includes_skipped_inode_blocks() {
    let dev = disk(512);
    drop(Client::open(&dev).unwrap());

    // An earlier build's volume (made by it, so with no record and no mark)
    // whose S_ICURSOR went past block 1 before the inodes were freed: the
    // first record's hw is 1.
    dev.0.borrow_mut().image[copy_at(0)..copy_at(0) + 1024].fill(0);
    let mut fs = plain(&dev);
    fs.format(256, 0).unwrap();
    for half in [0..32, 32..64] {
        for k in half {
            let name = format!("f{k}");
            fs.create(crate::violetfs::ROOT, name.as_bytes(), 0o100644, 0).unwrap();
            fs.unlink(crate::violetfs::ROOT, name.as_bytes()).unwrap();
        }
        fs.commit().unwrap();
    }
    drop(fs);

    let count = extent(&dev).count;
    let mut fs = Box::new(Fs::new(crate::crypt::open(crate::volume::Part::new(extent(&dev), 8, count - 8), &KEY)));
    fs.mount().unwrap();
    assert_eq!(fs.seal.event, SealEvent::First);
    assert_eq!(fs.anchor().unwrap().hw, 1);
    let ino = fs.create(crate::violetfs::ROOT, b"after", 0o100644, 0).unwrap();
    fs.write(ino, 0, b"ok").unwrap();
    fs.commit().unwrap();
    assert!(fs.anchor().unwrap().hw >= 3);
    drop(fs);

    let mut c = Client::open(&dev).unwrap();
    assert_eq!(c.v.fs().seal.event, SealEvent::Checked);
    assert_eq!(c.read("after"), Ok(b"ok".to_vec()));
    c.fsck();
}
