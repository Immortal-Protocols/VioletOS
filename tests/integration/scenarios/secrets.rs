//! The saved Wi-Fi networks, the Agent's identity and the WireGuard profile in
//! Storage's vault (runtime/open/secrets.rs), over the shipped file bridge and
//! Storage: a phone from before the vault keeps its networks and pairing
//! wherever the power goes during the move, and going back finds the old files.
use crate::filebridge::{self as fb, entropy::Drbg, secrets::{self, Secret, AGENT, ALL, NETWORKS, WIREGUARD}, Files};
use crate::testdisk;

const WIFI: &[u8] = b"686f6d65 00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff\n6361666535 open\n";
const SEED: &[u8] = b"5151515151515151515151515151515151515151515151515151515151515151";
const REST: &str = "name Violet\npeer 2222\npeer_name Studio Mac\npairing 3333\n";
const VPN: &[u8] = b"[Interface]\nPrivateKey = c2VjcmV0\n[Peer]\nPresharedKey = bW9yZQ==\n";

fn rng() -> Drbg {
    let mut r = Drbg::new(crate::open::sha256);
    r.reseed(&[7; 32]);
    r
}
fn agent_file() -> Vec<u8> {
    [b"seed ", SEED, b"\n", REST.as_bytes()].concat()
}

/// /data as a system from before the vault leaves it, committed.
type Phone = (fb::Runtime, std::rc::Rc<std::cell::RefCell<fb::Bridge>>);
fn old_phone() -> Phone {
    let (mut rt, b) = fb::phone(vec![]);
    for (path, bytes) in [(NETWORKS.plain, WIFI), (AGENT.plain, &agent_file()), (WIREGUARD.plain, VPN)] {
        assert!(rt.fs.replace(path, bytes, 1));
    }
    assert!(fb::data::sync(&mut rt.fs));
    (rt, b)
}
fn text(fs: &Files, path: &str) -> Option<Vec<u8>> {
    fs.with(path, |d| d.to_vec())
}
fn secret(s: &Secret) -> &'static [u8] {
    match s.owner {
        "settings" => WIFI,
        "agent" => SEED,
        _ => VPN,
    }
}
fn all_there(fs: &Files) {
    for s in ALL {
        assert_eq!(secrets::load(fs, s).as_deref(), Ok(secret(s)), "{}", s.owner);
    }
    assert!(text(fs, "/data/agent").unwrap().ends_with(REST.as_bytes()), "the pairing stays where the runtime reads it");
}
/// No file but the sealed ones, and none of them in the clear.
fn only_sealed(fs: &Files) {
    assert!(fs.absent(NETWORKS.plain) && fs.absent(WIREGUARD.plain));
    assert_eq!(text(fs, "/data/agent").unwrap(), REST.as_bytes());
    for s in ALL {
        let sealed = text(fs, s.sealed).unwrap();
        assert!(sealed.starts_with(b"violet-secret 1\nvss1."));
        assert!(!sealed.windows(16).any(|w| secret(s).windows(16).any(|p| p == w)), "{} in the clear", s.owner);
    }
}

#[test]
fn an_older_phones_secrets_move_into_the_vault_and_open_after_a_restart() {
    let (mut rt, b) = old_phone();
    let mut r = rng();
    let second = 1_000_000_000;
    let mut tick = |rt: &mut fb::Runtime, trying, s: u64| secrets::tick(&mut rt.fs, &mut r, || trying, s * second, 5);
    // Not in the first seconds; not on a system that is only being tried, or that cannot say.
    tick(&mut rt, Some(false), 5);
    tick(&mut rt, Some(true), 30);
    tick(&mut rt, None, 100);
    assert_eq!(text(&rt.fs, NETWORKS.plain).as_deref(), Some(WIFI));
    assert!(ALL.iter().all(|s| rt.fs.absent(s.sealed)));
    tick(&mut rt, Some(false), 200);
    only_sealed(&rt.fs);
    all_there(&rt.fs);
    // Nobody unlocked anything here (Display never spoke): this is Wi-Fi after a restart.
    fb::power_cut(&b, &mut rt);
    only_sealed(&rt.fs);
    all_there(&rt.fs);
    assert!(secrets::any(&rt.fs, &NETWORKS));
}

/// Every place the power can go while the three move, while they are put back,
/// and while a changed list is saved: afterwards each secret opens (a save:
/// to the old list or the new), and the interrupted step then finishes.
#[test]
fn power_lost_at_any_write_loses_no_secret() {
    const NEW: &[u8] = b"6e6577 open\n";
    #[derive(Clone, Copy, PartialEq, Debug)]
    enum Step { Move, Back, Save }
    for step in [Step::Move, Step::Back, Step::Save] {
        let run = |fs: &mut Files| {
            let mut r = rng();
            match step {
                Step::Move => ALL.iter().try_for_each(|s| secrets::migrate(fs, s, &mut r, 2).map(|_| ())),
                Step::Back => ALL.iter().try_for_each(|s| secrets::restore(fs, s, 2).map(|_| ())),
                Step::Save => secrets::save(fs, &NETWORKS, NEW, false, &mut r, 2),
            }
        };
        let (mut rt, _b) = old_phone();
        if step != Step::Move {
            ALL.iter().for_each(|s| assert_eq!(secrets::migrate(&mut rt.fs, s, &mut rng(), 2), Ok(true)));
        }
        let disk = crate::storage::disk().unwrap();
        disk.record();
        assert_eq!(run(&mut rt.fs), Ok(()));
        let (base, log) = { let mut s = disk.0.borrow_mut(); (std::mem::take(&mut s.base), std::mem::take(&mut s.log)) };
        assert!(log.len() > 10, "{step:?}: {} writes", log.len());
        // All 20,000 images take a minute of eight cores: SECRETS_SWEEP=1. Otherwise
        // the cuts at each flush and either side of it, where what is durable changes.
        let flush = |n: usize| matches!(log.get(n), Some(testdisk::Op::Flush));
        let every = std::env::var_os("SECRETS_SWEEP").is_some();
        let finished = std::sync::Mutex::new(std::collections::BTreeSet::new());
        let images = testdisk::sweep_par(&base, &log, |cut, image| {
            if !every && !(flush(cut) || flush(cut + 1) || cut > 0 && flush(cut - 1)) {
                return;
            }
            std::thread_local!(static PHONE: std::cell::RefCell<Option<Phone>> = const { std::cell::RefCell::new(None) });
            PHONE.with(|p| {
            let mut p = p.borrow_mut();
            let (rt, b) = p.get_or_insert_with(|| fb::phone(vec![]));
            fb::power_cut_to(image, b, rt);
            let check = |fs: &Files| {
                if step == Step::Save {
                    let now = secrets::load(fs, &NETWORKS).unwrap_or_else(|e| panic!("{step:?} cut {cut}: {e}"));
                    assert!(now == WIFI || now == NEW, "{step:?} cut {cut}");
                } else {
                    all_there(fs);
                }
            };
            check(&rt.fs);
            // (Every image opens; one for each cut goes on to the end.)
            if !finished.lock().unwrap().insert(cut) {
                return;
            }
            assert_eq!(run(&mut rt.fs), Ok(()), "{step:?} cut {cut}: finished after the restart");
            fb::power_cut(b, rt);
            check(&rt.fs);
            match step {
                Step::Move => only_sealed(&rt.fs),
                Step::Back => assert!(text(&rt.fs, NETWORKS.plain).as_deref() == Some(WIFI)
                    && text(&rt.fs, AGENT.plain) == Some(agent_file()) && ALL.iter().all(|s| rt.fs.absent(s.sealed))),
                Step::Save => assert_eq!(secrets::load(&rt.fs, &NETWORKS).as_deref(), Ok(NEW)),
            }
            })
        });
        eprintln!("{step:?}: {} writes, {images} images", log.len());
        assert!(images > 40, "{step:?}: {images}");
    }
}

/// Going back: the older system finds its files as it left them, what it
/// changes or deletes there is what counts, and coming forward moves them again.
#[test]
fn going_back_and_coming_forward_again_keeps_what_the_older_system_did() {
    let (mut rt, b) = old_phone();
    let mut r = rng();
    ALL.iter().for_each(|s| assert_eq!(secrets::migrate(&mut rt.fs, s, &mut r, 2), Ok(true)));
    assert!(secrets::put_back(&mut rt.fs, 3));
    assert_eq!(text(&rt.fs, NETWORKS.plain).as_deref(), Some(WIFI));
    assert_eq!(text(&rt.fs, AGENT.plain), Some(agent_file()));
    assert_eq!(text(&rt.fs, WIREGUARD.plain).as_deref(), Some(VPN));
    // Until the restart nothing moves them, and a save goes to the plain file.
    assert!(secrets::hold(Some(false)));
    secrets::tick(&mut rt.fs, &mut r, || Some(false), u64::MAX - 1, 3);
    assert!(ALL.iter().all(|s| rt.fs.absent(s.sealed) && secrets::is_plain(&rt.fs, s, true)));
    let two = [WIFI, b"6e6577 open\n"].concat();
    assert_eq!(secrets::save(&mut rt.fs, &NETWORKS, &two, secrets::hold(Some(false)), &mut r, 4), Ok(()));
    assert_eq!(text(&rt.fs, NETWORKS.plain), Some(two));
    // The older system joins another network, and its person removes the VPN.
    fb::power_cut(&b, &mut rt);
    assert!(!secrets::hold(Some(false)));
    assert!(rt.fs.replace(NETWORKS.plain, b"6f6c64 open\n", 5));
    assert_eq!(rt.fs.unlink(WIREGUARD.plain, false), Ok(()));
    assert!(fb::data::sync(&mut rt.fs));
    fb::power_cut(&b, &mut rt);
    secrets::tick(&mut rt.fs, &mut r, || Some(false), 60_000_000_000, 6);
    assert_eq!(secrets::load(&rt.fs, &NETWORKS).as_deref(), Ok(&b"6f6c64 open\n"[..]));
    assert_eq!(secrets::load(&rt.fs, &AGENT).as_deref(), Ok(SEED));
    assert_eq!(secrets::load(&rt.fs, &WIREGUARD), Err(-2), "a removed profile does not come back");
    assert!(rt.fs.absent(NETWORKS.plain));
}

#[test]
fn a_secret_that_cannot_be_opened_is_an_error_and_never_an_empty_one() {
    let (mut rt, b) = old_phone();
    let mut r = rng();
    ALL.iter().for_each(|s| assert_eq!(secrets::migrate(&mut rt.fs, s, &mut r, 2), Ok(true)));
    // Another secret's file, a changed one, a fault in the bridge.
    let vpn = text(&rt.fs, WIREGUARD.sealed).unwrap();
    let good = text(&rt.fs, NETWORKS.sealed).unwrap();
    let mut changed = good.clone();
    let n = changed.len() - 80;
    changed[n] = if changed[n] == b'a' { b'b' } else { b'a' };
    for bad in [&vpn[..], &changed, &good[..good.len() / 2], b""] {
        assert!(rt.fs.replace(NETWORKS.sealed, bad, 3));
        assert_eq!(secrets::load(&rt.fs, &NETWORKS), Err(-5));
        assert!(!secrets::put_back(&mut rt.fs, 3), "not said to be put back");
        assert!(rt.fs.absent(NETWORKS.plain));
        ALL.iter().for_each(|s| drop(secrets::migrate(&mut rt.fs, s, &mut r, 3)));
    }
    assert!(rt.fs.replace(NETWORKS.sealed, &good, 3) && fb::data::sync(&mut rt.fs));
    assert_eq!(secrets::load(&rt.fs, &NETWORKS).as_deref(), Ok(WIFI));
    // A full disk or a failing one: the plain copy stays.
    assert!(rt.fs.replace(NETWORKS.plain, b"6e6577 open\n", 4) && fb::data::sync(&mut rt.fs));
    // (A fault while the plain one is read: not taken for its absence, which would answer the older, sealed one.)
    b.borrow_mut().fault_next = true;
    assert_eq!(secrets::load(&rt.fs, &NETWORKS), Err(-5));
    assert_eq!(secrets::load(&rt.fs, &NETWORKS).as_deref(), Ok(&b"6e6577 open\n"[..]));
    let disk = crate::storage::disk().unwrap();
    disk.fail_at(Some(0));
    assert!(secrets::migrate(&mut rt.fs, &NETWORKS, &mut r, 5).is_err());
    disk.fail_at(None);
    fb::power_cut(&b, &mut rt);
    assert_eq!(secrets::load(&rt.fs, &NETWORKS).as_deref(), Ok(&b"6e6577 open\n"[..]));
}

/// A new phone: nothing plain is ever written, unless the system is on trial.
#[test]
fn a_new_secret_goes_straight_into_the_vault_but_not_on_a_trial() {
    let (mut rt, b) = fb::phone(vec![]);
    let mut r = rng();
    assert_eq!(secrets::probe(&mut rt.fs, &mut r), Some(true));
    assert_eq!(secrets::load(&rt.fs, &NETWORKS), Err(-2));
    assert!(!secrets::any(&rt.fs, &NETWORKS) && !secrets::is_plain(&rt.fs, &AGENT, false));
    assert_eq!(secrets::save(&mut rt.fs, &NETWORKS, WIFI, false, &mut r, 1), Ok(()));
    assert_eq!(secrets::save(&mut rt.fs, &AGENT, SEED, false, &mut r, 1), Ok(()));
    assert!(rt.fs.absent(NETWORKS.plain) && rt.fs.absent(AGENT.plain));
    // On a trial: what is sealed stays sealed (the system before could open it), a new secret is plain.
    assert_eq!(secrets::save(&mut rt.fs, &NETWORKS, b"41 open\n", true, &mut r, 2), Ok(()));
    assert!(rt.fs.absent(NETWORKS.plain));
    assert_eq!(secrets::save(&mut rt.fs, &WIREGUARD, VPN, true, &mut r, 2), Ok(()));
    assert_eq!(text(&rt.fs, WIREGUARD.plain).as_deref(), Some(VPN));
    assert!(rt.fs.absent(WIREGUARD.sealed));
    // The last network forgotten, the profile removed: neither file is left.
    for s in [&NETWORKS, &WIREGUARD] {
        assert_eq!(secrets::save(&mut rt.fs, s, b"", false, &mut r, 3), Ok(()));
        assert!(rt.fs.absent(s.plain) && rt.fs.absent(s.sealed) && !secrets::any(&rt.fs, s));
    }
    // An identity is one line, and never none.
    for bad in [&b""[..], b"a\npeer b"] {
        assert_eq!(secrets::save(&mut rt.fs, &AGENT, bad, false, &mut r, 3), Err(-22));
    }
    fb::power_cut(&b, &mut rt);
    assert_eq!(secrets::load(&rt.fs, &AGENT).as_deref(), Ok(SEED));
}
