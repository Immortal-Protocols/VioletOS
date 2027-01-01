//! The Moto G Play's move from the root key every phone shared to its own
//! (mount.rs `settle`): the volume, its passcode, and what the Sentinel and
//! the Bluetooth service sealed, with the power cut anywhere. The sealed
//! texts are made and read by those services' own code
//! (system/sentinel/seal.rs), not by reseal.rs.
use super::*;
use crate::crypt::{params, RootKey};
use crate::mount::{Caller, Root, BLUETOOTH_SEAL, ROOT_SECTOR};
use crate::vfsproto::OPEN;

#[path = "../../../system/sentinel/seal.rs"]
mod seal;
use seal::{master, Sealer};

/// Small, so a whole boot can be cut at every write.
const DISK: usize = 2048 + 2560;
const SECRET: [u8; 32] = [0x51; 32];
const ANSWERS: &[u8] = b"g 41\nnotes camera allow\nmaps location deny\n";
const MODE: &[u8] = b"strict";

fn shared() -> RootKey {
    test_root()
}
fn play() -> Root {
    Root::OnDiskOrLegacy(shared())
}
/// Longer than one piece of reseal.rs, and not a whole number of them.
fn bonds() -> Vec<u8> {
    let mut v = b"g 7\n".to_vec();
    v.extend((0..1741u32).map(|i| (i * 7 >> 2) as u8));
    v
}
fn text(b: &mut Boot, path: &str) -> String {
    String::from_utf8(b.read(path).unwrap()).unwrap()
}
fn setpin(b: &mut Boot, new: [u8; 32]) {
    let mut data = vec![7u8; ENTROPY];
    data.extend_from_slice(&(KEY_NEW | KEY_ALNUM).to_le_bytes());
    data.extend_from_slice(&1000u32.to_le_bytes());
    data.extend_from_slice(&[3; 16]);
    data.extend_from_slice(&[0; 32]);
    data.extend_from_slice(&new);
    let n = encode(&mut b.win, &Req { op: SETPIN, ..Req::default() }, b"", b"", b"", &data).unwrap();
    assert!(b.m.serve(&mut b.d, &mut b.win, n, 0, Caller::Display));
}
/// Display's UNLOCK: the passcode's value and no random bytes.
fn display_unlock(b: &mut Boot, secret: &[u8; 32]) -> KeyInfo {
    let mut data = vec![0u8; ENTROPY];
    data.extend_from_slice(secret);
    let n = encode(&mut b.win, &Req { op: UNLOCK, ..Req::default() }, b"", b"", b"", &data).unwrap();
    assert!(b.m.serve(&mut b.d, &mut b.win, n, 0, Caller::Display));
    let a = answer(&b.win);
    let k = KeyInfo::decode(a.value, &b.win[REPLY..REPLY + a.len]);
    b.epoch = b.call(HELLO, 0, "", b"").map_or(0, |_| b.epoch_seen());
    k
}
/// A phone as an earlier image left it. `own`: its volume is already under
/// its own key (a phone set up with a newer image) and only the Sentinel's
/// files are under the shared one.
fn earlier_phone(pin: bool, own: bool) -> TestDisk {
    let dev = TestDisk::from_image(vec![0; DISK * 512]);
    let (mut b, why) = Boot::start(&dev, None, if own { Root::OnDisk } else { Root::Given(shared()) });
    assert_eq!(why, "");
    b.put("networks", b"home, with its password");
    let grants = Sealer::new(master(shared().expose()));
    b.put(".grants", grants.seal("grants", ANSWERS).as_bytes());
    // With the line end an editor leaves, which seal.rs takes.
    b.put(".shield-mode", (grants.seal("shield-mode", MODE) + "\n").as_bytes());
    let key = b.m.derived(BLUETOOTH_SEAL).unwrap();
    b.put(".bluetooth-sealed", Sealer::new(key).seal("bluetooth bonds", &bonds()).as_bytes());
    if pin {
        setpin(&mut b, SECRET);
    }
    drop(b);
    dev
}
fn boot(dev: &TestDisk, pin: bool, what: &str) -> Boot {
    let (mut b, why) = Boot::start(dev, None, play());
    assert_eq!(why, "", "{what}");
    if pin {
        assert_eq!(b.m.root_state(), 0, "{what}: locked");
        assert_eq!(b.m.sentinel_root(), None, "{what}: no key before the passcode");
        let k = display_unlock(&mut b, &SECRET);
        assert_eq!((k.state, k.alnum, k.iterations, k.salt, k.failures), (OPEN, true, 1000, [3; 16], 0), "{what}");
    }
    b
}
/// Everything the phone kept is there, for the services with the keys they
/// are given this boot.
fn all_there(b: &mut Boot, what: &str) {
    assert_eq!(b.read("networks"), Ok(b"home, with its password".to_vec()), "{what}");
    let sentinel = Sealer::new(master(&b.m.sentinel_root().unwrap()));
    assert_eq!(sentinel.open("grants", &text(b, ".grants")).as_deref(), Some(ANSWERS), "{what}");
    assert_eq!(sentinel.open("shield-mode", &text(b, ".shield-mode")).as_deref(), Some(MODE), "{what}");
    let key = b.m.derived(BLUETOOTH_SEAL).unwrap();
    assert_eq!(Sealer::new(key).open("bluetooth bonds", &text(b, ".bluetooth-sealed")), Some(bonds()), "{what}");
}
/// Whether the shared key opens either copy of the key block.
fn shared_opens(dev: &TestDisk) -> bool {
    let first = record(dev).unwrap().0.first as usize + 8;
    (0..2).any(|copy| {
        // Each copy alone, the other blanked.
        let mut block = vec![0u8; 16 * 512];
        block[copy * 512..][..512].copy_from_slice(&dev.bytes((first + copy) * 512..(first + copy + 1) * 512));
        params(&mut TestDisk::from_image(block), &shared()).is_ok()
    })
}
/// The root key an image from before the move would use, or None if it
/// refuses (a torn sector: the G Play writes both copies in one 4 KiB block).
fn earlier_image_root(dev: &TestDisk) -> Option<Root> {
    let s: [[u8; 512]; 2] = core::array::from_fn(|k| dev.bytes((ROOT_SECTOR + k) * 512..(ROOT_SECTOR + k + 1) * 512).try_into().unwrap());
    match s.iter().find_map(crate::mount::parse_root_for_tests) {
        Some(k) => Some(Root::Given(k)),
        None => s.iter().all(|c| c.iter().all(|b| *b == c[0])).then(|| Root::Given(shared())),
    }
}

#[test]
fn a_phone_under_the_shared_key_moves_to_its_own_in_one_boot() {
    for (pin, own) in [(false, false), (true, false), (false, true), (true, true)] {
        let what = format!("pin {pin}, own {own}");
        let dev = earlier_phone(pin, own);
        let mut b = boot(&dev, pin, &what);
        assert_eq!(b.m.root_state(), 3, "{what}");
        all_there(&mut b, &what);
        assert_ne!(b.m.sentinel_root().unwrap(), *shared().expose(), "{what}");
        drop(b);
        assert!(!shared_opens(&dev), "{what}: no copy of the key block is left under the shared key");
        // Settled: the next boot moves nothing, and an image with no shared
        // key at all opens the phone.
        let before = dev.bytes(ROOT_SECTOR * 512..(ROOT_SECTOR + 2) * 512);
        all_there(&mut boot(&dev, pin, &what), &what);
        assert_eq!(dev.bytes(ROOT_SECTOR * 512..(ROOT_SECTOR + 2) * 512), before, "{what}");
        let (mut c, why) = Boot::start(&dev, None, Root::OnDisk);
        assert_eq!(why, "", "{what}");
        if pin {
            assert_eq!(display_unlock(&mut c, &SECRET).state, OPEN, "{what}");
        }
        all_there(&mut c, &what);
    }
}

#[test]
fn two_phones_get_different_keys() {
    let key = |seed: u8| {
        ENTROPY_SEED.with(|s| s.set(seed));
        let b = boot(&earlier_phone(false, false), false, "");
        b.m.sentinel_root().unwrap()
    };
    // The same phone and image, other random bytes.
    assert_ne!(key(3), key(9));
}

/// Every cut, with three of the images it could leave (another three at the
/// next cut); VIOLET_FULL_SWEEP=1 takes all of them, some minutes of
/// processor time.
#[test]
fn a_cut_anywhere_in_the_move_loses_nothing() {
    let full = std::env::var_os("VIOLET_FULL_SWEEP").is_some();
    for (pin, own) in [(true, false), (false, false), (false, true)] {
        let what = format!("pin {pin}, own {own}");
        let dev = earlier_phone(pin, own);
        dev.record();
        assert_eq!(boot(&dev, pin, &what).m.root_state(), 3);
        let log = std::mem::take(&mut dev.0.borrow_mut().log);
        let base = dev.0.borrow().base.clone();
        let nth: Vec<_> = (0..=log.len()).map(|_| std::sync::atomic::AtomicUsize::new(0)).collect();
        let checked = std::sync::atomic::AtomicUsize::new(0);
        sweep_cuts_par(&base, &log, |cut, left| {
            let n = nth[cut].fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            // Without a passcode the same steps run: fewer cuts will do.
            if !full && ((n + cut) % 3 != 0 || !pin && cut % 5 != 0) {
                return;
            }
            checked.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
            let at = format!("{what}: cut at {cut} of {}, image {n}", log.len());
            let image = left.image();
            // Back to an image from before the move: /data opens.
            let d = TestDisk::from_image(image.clone());
            if let Some(root) = earlier_image_root(&d) {
                let (mut b, why) = Boot::start(&d, None, root);
                assert_eq!(why, "", "{at}, the earlier image");
                if pin {
                    assert_eq!(display_unlock(&mut b, &SECRET).state, OPEN, "{at}, the earlier image");
                }
                assert_eq!(b.read("networks"), Ok(b"home, with its password".to_vec()), "{at}, the earlier image");
            }
            // This image again, with other random bytes as every boot has.
            ENTROPY_SEED.with(|s| s.set(11));
            let d = TestDisk::from_image(image);
            let mut b = boot(&d, pin, &at);
            all_there(&mut b, &at);
            assert_eq!(b.m.root_state(), 3, "{at}");
            drop(b);
            assert!(!shared_opens(&d), "{at}");
        });
        let checked = checked.into_inner();
        eprintln!("{what}: {} operations, {checked} images", log.len());
        assert!(checked > log.len() / 4, "{what}: {checked}");
    }
}

#[test]
fn a_disk_that_fails_in_the_move_leaves_the_phone_as_it_was_or_moved() {
    let base = earlier_phone(false, false).image();
    let clean = TestDisk::from_image(base.clone());
    clean.record();
    drop(boot(&clean, false, ""));
    let ops = clean.log_len();
    eprintln!("operations: {ops}");
    let next = std::sync::atomic::AtomicUsize::new(0);
    std::thread::scope(|s| {
        for _ in 0..std::thread::available_parallelism().map_or(4, |n| n.get()) {
            s.spawn(|| loop {
                let op = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if op >= ops {
                    return;
                }
                let d = TestDisk::from_image(base.clone());
                d.fail_at(Some(op));
                drop(Boot::start(&d, None, play()));
                d.fail_at(None);
                let mut b = boot(&d, false, &format!("failed at {op}"));
                all_there(&mut b, &format!("failed at {op}"));
                assert_eq!(b.m.root_state(), 3);
            });
        }
    });
}

#[test]
fn a_wrong_passcode_moves_nothing_and_is_counted() {
    let dev = earlier_phone(true, false);
    let (mut b, _) = Boot::start(&dev, None, play());
    let w = display_unlock(&mut b, &[9; 32]);
    assert_eq!((w.state, w.failures), (WRONG, 1));
    assert!(shared_opens(&dev));
    assert!(dev.bytes(ROOT_SECTOR * 512..(ROOT_SECTOR + 2) * 512).iter().all(|b| *b == 0), "no key was made");
    // The count is the disk's, not the boot's.
    let (mut b, _) = Boot::start(&dev, None, play());
    assert_eq!(display_unlock(&mut b, &[9; 32]).failures, 2);
    assert_eq!(display_unlock(&mut b, &SECRET).state, OPEN);
    assert_eq!(b.m.root_state(), 3);
    all_there(&mut b, "");
}

#[test]
fn no_random_bytes_leaves_the_volume_under_the_shared_key() {
    let dev = earlier_phone(true, false);
    let mut d = Disk::new(dev.clone());
    let mut m = Box::new(Mount::new());
    m.set_root(play());
    assert!(m.open(&mut d).is_empty());
    let mut b = Boot { m, d, win: vec![0; WINDOW], epoch: 0 };
    // Display alone, before the runtime ever sent any.
    assert_eq!(display_unlock(&mut b, &SECRET).state, OPEN);
    assert_eq!(b.m.root_state(), 1);
    assert_eq!(b.m.sentinel_root(), Some(*shared().expose()));
    all_there(&mut b, "");
    drop(b);
    let mut b = boot(&dev, true, "the next boot");
    assert_eq!(b.m.root_state(), 3);
    all_there(&mut b, "the next boot");
}

#[test]
fn a_text_the_shared_key_sealed_is_not_taken_once_the_phone_has_moved() {
    // The Open Runtime can write these files and the shared key is in every
    // image. After the move its own text stays unreadable to the Sentinel.
    let dev = earlier_phone(false, false);
    let mut b = boot(&dev, false, "");
    let forged = Sealer::new(master(shared().expose())).seal("grants", b"g 99\nbad camera allow\n");
    b.put(".grants", forged.as_bytes());
    drop(b);
    let mut b = boot(&dev, false, "");
    assert_eq!(text(&mut b, ".grants"), forged, "left as it is");
    assert_eq!(Sealer::new(master(&b.m.sentinel_root().unwrap())).open("grants", &forged), None);
    // The same on a new phone, which never had one.
    let dev = TestDisk::from_image(vec![0; DISK * 512]);
    let (mut b, why) = Boot::start(&dev, None, play());
    assert_eq!((why.as_str(), b.m.root_state()), ("", 3));
    b.put(".grants", forged.as_bytes());
    drop(b);
    let mut b = boot(&dev, false, "");
    assert_eq!(text(&mut b, ".grants"), forged);
    // Text that is not a sealed one at all does not stop the move.
    let dev = earlier_phone(false, false);
    let (mut b, _) = Boot::start(&dev, None, Root::Given(shared()));
    b.put(".grants", b"vss1.zz");
    b.put(".shield-mode", b"");
    drop(b);
    assert_eq!(boot(&dev, false, "").m.root_state(), 3);
}

#[test]
fn a_full_volume_keeps_the_services_on_the_key_that_opens_their_files() {
    let base = earlier_phone(false, false).image();
    let mut seen = [0; 4];
    // Full but for `room` small files, from none, where the earlier image
    // cannot open the volume either.
    for room in 0..40 {
        let what = format!("room {room}");
        let d = TestDisk::from_image(base.clone());
        let (mut b, _) = Boot::start(&d, None, Root::Given(shared()));
        for k in 0..room {
            b.put(&format!(".room{k}"), &[1; 512]);
        }
        // System files, so no owner's quota ends it before the volume does.
        let mut n = 0;
        for size in [32768usize, 4096, 512] {
            while b.call(PUT, FIRST | LAST, &format!(".fill{n}"), &vec![n as u8; size]).is_ok() && b.call(COMMIT, 0, "", b"").is_ok() {
                n += 1;
            }
        }
        for k in 0..room {
            let _ = b.call(REMOVE, 0, &format!(".room{k}"), b"");
        }
        let _ = b.call(COMMIT, 0, "", b"");
        drop(b);
        if !Boot::start(&TestDisk::from_image(d.image()), None, Root::Given(shared())).1.is_empty() {
            continue;
        }
        let mut b = boot(&d, false, &what);
        all_there(&mut b, &what);
        seen[b.m.root_state() as usize] += 1;
        for k in 0..n {
            b.call(REMOVE, 0, &format!(".fill{k}"), b"").unwrap();
        }
        b.call(COMMIT, 0, "", b"").unwrap();
        drop(b);
        let mut b = boot(&d, false, &what);
        assert_eq!(b.m.root_state(), 3, "{what}, then emptied");
        all_there(&mut b, &what);
    }
    eprintln!("{seen:?}");
    assert!(seen[2] > 0 && seen[3] > 0, "{seen:?}: both ends were met");
}
