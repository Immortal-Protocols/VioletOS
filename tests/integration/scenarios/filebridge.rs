//! The file bridge (component 29): /data out of the Open Runtime. The
//! shipped server and the runtime's shipped side of it (vfs.rs, datalink.rs)
//! over the shipped Storage: an app's calls reach only its own view, files
//! go through and come back after a restart, a fault fails only the call in
//! flight and restarts the bridge alone, and the Open Runtime holds no
//! Storage capability.
use crate::filebridge::{self as fb, bridge::proto, App};

fn notes() -> Option<App> {
    // An app pushed or written since boot: the minimal profile.
    Some(App { owner: "notes".into(), origin: 2, manifest: String::new() })
}
fn settings() -> Option<App> {
    Some(App { owner: "settings".into(), origin: 0, manifest: "caps: net wifi-admin system\ndata: networks relay certificates\n".into() })
}
fn weather() -> Option<App> {
    // An Agent-built app: a manifest of its own, whose data: lines count for nothing.
    Some(App { owner: "weather".into(), origin: 1, manifest: "caps: net\ndata: networks\n".into() })
}
const ENOENT: i32 = -2;
const EACCES: i32 = -13;

#[test]
fn factory_code_is_visible_only_to_the_image_agent_after_a_restart() {
    for path in ["/data/.publish-code", "/data/.publish-key"] {
        let image_agent = Some(App { owner: "agent".into(), origin: 0, manifest: "caps: system".into() });
        let replacement = Some(App { owner: "agent".into(), origin: 1, manifest: "caps: system".into() });
        let (mut rt, bridge) = fb::phone(vec![image_agent, replacement, notes()]);
        assert!(rt.fs.replace(path, b"test credential", 1));
        assert!(fb::data::sync(&mut rt.fs));
        fb::restart(&bridge, &mut rt);
        // Access checks exercise the actual Files service independently of Runtime.
        let who = rt.who(0, path);
        assert_eq!(rt.fs.read_at_as(&who, path, 0, 32).as_deref(), Some(&b"test credential"[..]));
        assert!(!rt.fs.create_as(&who, path, true, true, 2));
        for i in [1, 2] {
            let who = rt.who(i, path);
            assert!(rt.fs.read_at_as(&who, path, 0, 32).is_none());
        }
    }
}

#[test]
fn an_apps_calls_reach_only_its_own_view() {
    let (mut rt, _b) = fb::phone(vec![notes(), settings(), weather()]);
    // The runtime's own saves name no app: its dot files, another app's, a shared one.
    for (p, d) in [("/data/.settings", &b"city=Lisbon\n"[..]), ("/data/weather.cache", b"sunny"), ("/data/networks", b"home\n")] {
        assert!(rt.fs.replace(p, d, 1), "{p}");
    }
    let me = rt.who(0, "/data/notes");
    assert!(rt.fs.create_as(&me, "/data/notes", true, true, 2));
    assert_eq!(rt.fs.write_as(&me, "/data/notes", 0, false, b"hello", 2), Ok(5));
    assert_eq!(rt.fs.write_as(&me, "/data/notes", 0, true, b", world", 2), Ok(12));
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes", 0, 64).as_deref(), Some(&b"hello, world"[..]));
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes", 7, 3).as_deref(), Some(&b"wor"[..]));
    assert!(rt.fs.mkdir_as(&me, "/data/notes.d").is_ok());
    // Everything else under /data is not there for it, whatever the
    // runtime's own check (which these calls skip) would have said.
    for p in ["/data/.settings", "/data/weather.cache", "/data/networks", "/data/notesx", "/data/.grants"] {
        let w = rt.who(0, p);
        assert!(rt.fs.stat_as(&w, p).is_none(), "{p}");
        assert_eq!(rt.fs.read_at_as(&w, p, 0, 64), None, "{p}");
        assert!(!rt.fs.create_as(&w, p, true, true, 3), "{p}");
        assert_eq!(rt.fs.write_as(&w, p, 0, false, b"x", 3), Err(ENOENT), "{p}");
        assert_eq!(rt.fs.resize_as(&w, p, 0, 3), Err(ENOENT), "{p}");
        assert_eq!(rt.fs.unlink_as(&w, p, false), Err(ENOENT), "{p}");
        assert_eq!(rt.fs.rename_as(&w, p, "/data/notes.stolen"), Err(ENOENT), "{p}");
    }
    // Nor can it move its own file onto another's name, or make /data's names.
    assert_eq!(rt.fs.rename_as(&me, "/data/notes", "/data/weather.cache"), Err(ENOENT));
    assert_eq!(rt.fs.mkdir_as(&me, "/data"), Err(EACCES));
    // Its listing of /data has its own names only; /data itself is there.
    let names: Vec<String> = rt.fs.list_as(&me, "/data").into_iter().map(|(n, _)| n).collect();
    assert_eq!(names, ["notes", "notes.d"]);
    assert!(rt.fs.stat_as(&me, "/data").is_some());
    // Settings' image manifest shares networks; an installed app's naming it does not.
    let s = rt.who(1, "/data/networks");
    assert_eq!(rt.fs.read_at_as(&s, "/data/networks", 0, 64).as_deref(), Some(&b"home\n"[..]));
    let w = rt.who(2, "/data/networks");
    assert_eq!(rt.fs.read_at_as(&w, "/data/networks", 0, 64), None);
    assert_eq!(rt.fs.read_at_as(&w, "/data/weather.cache", 0, 64).as_deref(), Some(&b"sunny"[..]));
    // The runtime's own requests reach all of /data.
    assert_eq!(rt.fs.with("/data/notes", |d| d.to_vec()).as_deref(), Some(&b"hello, world"[..]));
    assert_eq!(rt.fs.list("/data").len(), 5);
    // A raw request for an app is held to the rule too, and nothing but a
    // resolved path under /data is served, even for the runtime.
    let ask = |owner: &str, path: &str| fb::ask(proto::STAT, 0, &[], &proto::Paths { owner, origin: 2, manifest: "", path, path2: "" }, &[]).op as i32;
    assert_eq!(ask("notes", "/data/.settings"), ENOENT);
    assert_eq!(ask("notes", "/data/notes"), 0);
    for p in ["/apps/home", "/tmp/x", "/data/../apps/home", "/data//notes", "/data/./notes", "data/notes", "/datax"] {
        assert_eq!(ask("", p), ENOENT, "{p}");
    }
    // A request with an owner that can own nothing reaches no file.
    assert_eq!(ask("/", "/data/notes"), ENOENT);
}

#[test]
fn files_go_through_the_bridge_and_come_back_after_a_restart() {
    let (mut rt, b) = fb::phone(vec![notes()]);
    let me = rt.who(0, "/data/notes");
    // A file larger than one request (the test volume is small: an app may
    // hold a quarter of it), a folder with a file in it, a rename,
    // a move in from /tmp (the runtime's) and one out to /tmp.
    let big: Vec<u8> = (0..70_000u32).map(|i| (i * 7 % 251) as u8).collect();
    assert!(rt.fs.create_as(&me, "/data/notes.big", true, true, 5));
    assert_eq!(rt.fs.write_as(&me, "/data/notes.big", 0, false, &big, 5), Ok(big.len() as u64));
    assert_eq!(rt.fs.stat_as(&me, "/data/notes.big").map(|s| s.size), Some(big.len() as u64));
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes.big", 0, 1 << 20).as_deref(), Some(&big[..]));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes.big", "/data/notes.bigger"), Ok(()));
    assert!(rt.fs.stat_as(&me, "/data/notes.big").is_none());
    assert_eq!(rt.fs.mkdir_as(&me, "/data/notes"), Ok(()));
    assert!(rt.fs.create_as(&me, "/data/notes/a.txt", true, false, 6));
    assert_eq!(rt.fs.write_as(&me, "/data/notes/a.txt", 3, false, b"abc", 6), Ok(6));
    assert_eq!(rt.fs.resize_as(&me, "/data/notes/a.txt", 5, 6), Ok(()));
    assert!(rt.fs.local_mut().replace("/tmp/x", b"from tmp", 7));
    assert_eq!(rt.fs.rename_as(&me, "/tmp/x", "/data/notes.moved"), Ok(()));
    assert!(rt.fs.local().contents("/tmp/x").is_none());
    assert!(rt.fs.create_as(&me, "/data/notes.out", true, true, 7) && rt.fs.write_as(&me, "/data/notes.out", 0, false, b"out", 7).is_ok());
    assert_eq!(rt.fs.rename_as(&me, "/data/notes.out", "/tmp/out"), Ok(()));
    assert_eq!(rt.fs.local().contents("/tmp/out"), Some(&b"out"[..]));
    // The 16 MiB bound on a file is the bridge's too (vma.rs resize_file).
    assert_eq!(rt.fs.write_as(&me, "/data/notes/a.txt", 17 << 20, false, b"x", 8), Err(-27));
    // An fsync of a file waits for the write-back's passes (Wait::Sync on
    // the phone), then says it is stored.
    let sync = fb::data::fsync(&mut rt.fs, &me, Some("/data/notes.bigger"), 0, 1);
    let mut answer = match sync {
        fb::data::Sync::Now(r) => Some(r),
        fb::data::Sync::Later(id) => {
            let mut a = None;
            for _ in 0..1000 {
                fb::data::flush(&mut rt.fs);
                a = fb::data::answer(id, 0);
                if a.is_some() {
                    break;
                }
            }
            a
        }
    };
    assert_eq!(answer.take(), Some(0));
    // An fsync of a file or folder outside /data has nothing to store and
    // answers 0 at once, as on 32-bit (data.rs), without asking the bridge.
    for p in ["/tmp/out", "/tmp", "/apps/home", "/", "/datax"] {
        assert!(matches!(fb::data::fsync(&mut rt.fs, &me, Some(p), 0, 1), fb::data::Sync::Now(0)), "{p}");
    }
    // The runtime's own small files: whether the volume holds them as they are.
    assert!(rt.fs.replace("/data/.shield-mode", b"sealed", 9) && !rt.fs.saved("/data/.shield-mode", b"sealed"));
    assert!(fb::data::sync(&mut rt.fs) && rt.fs.saved("/data/.shield-mode", b"sealed"));
    // After a clean restart the bridge has them all from Storage.
    fb::restart(&b, &mut rt);
    let me = rt.who(0, "/data/notes");
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes.bigger", 0, 1 << 20).as_deref(), Some(&big[..]));
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes/a.txt", 0, 64).as_deref(), Some(&b"\0\0\0ab"[..]));
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes.moved", 0, 64).as_deref(), Some(&b"from tmp"[..]));
    let mut names: Vec<String> = rt.fs.list_as(&me, "/data").into_iter().map(|(n, _)| n).collect();
    names.sort();
    assert_eq!(names, ["notes", "notes.bigger", "notes.moved"]);
    assert_eq!(rt.fs.with("/data/.shield-mode", |d| d.to_vec()).as_deref(), Some(&b"sealed"[..]));
}

#[test]
fn a_fault_in_the_bridge_fails_the_call_in_flight_and_restarts_it_alone() {
    let (mut rt, b) = fb::phone(vec![notes()]);
    let me = rt.who(0, "/data/notes");
    assert!(rt.fs.create_as(&me, "/data/notes", true, true, 1) && rt.fs.write_as(&me, "/data/notes", 0, false, b"kept", 1).is_ok());
    assert!(fb::data::sync(&mut rt.fs), "on the volume");
    assert!(rt.fs.local_mut().replace("/tmp/scratch", b"the runtime's", 1));
    // A write not yet written back, and an fsync waiting for it.
    assert!(rt.fs.create_as(&me, "/data/notes.more", true, true, 2) && rt.fs.write_as(&me, "/data/notes.more", 0, false, b"lost", 2).is_ok());
    let fb::data::Sync::Later(id) = fb::data::fsync(&mut rt.fs, &me, Some("/data/notes.more"), 0, 2) else { panic!("the fsync waits for the passes") };
    // The bridge faults on the next request: that call fails with EIO, the
    // runtime sees the new start and reads /data into the new bridge.
    b.borrow_mut().fault_next = true;
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes", 0, 64), None, "the call in flight fails");
    assert_eq!(fb::data::restarts(), 1);
    assert_eq!(b.borrow().server.starts, 2);
    assert!(fb::data::kept(), "/data was read whole into the new bridge");
    // What fsync said was stored is there; the write that was not is gone,
    // and the fsync that waited for it is answered EIO, not left waiting.
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes", 0, 64).as_deref(), Some(&b"kept"[..]));
    assert!(rt.fs.stat_as(&me, "/data/notes.more").is_none());
    assert_eq!(fb::data::answer(id, 0), Some(-5));
    // The runtime's own files were never the bridge's; new calls go on.
    assert_eq!(rt.fs.local().contents("/tmp/scratch"), Some(&b"the runtime's"[..]));
    assert!(rt.fs.create_as(&me, "/data/notes.after", true, true, 3));
    assert!(fb::data::sync(&mut rt.fs));
    assert_eq!(fb::data::restarts(), 1);
    // An emulator image's probe request (proto.rs PROBE_FAULT) is refused by
    // a build without the probe: it does not fault the bridge.
    assert_eq!(fb::data::probe_fault(), proto::EINVAL);
}

#[test]
fn the_bridge_relays_only_what_the_runtime_still_asks_of_storage() {
    // phone(): the volume key request at boot went through RELAY.
    let (_rt, b) = fb::phone(vec![notes()]);
    assert!(b.borrow().seen.contains(&proto::RELAY));
    use fb::data::writeback::{proto as vfs, Port};
    let mut port = fb::data::Storage(0);
    // The eMMC facts (zeros off the handset), relayed.
    assert_eq!(port.call(&vfs::Req { op: vfs::DISK_INFO, ..Default::default() }, b"", &[]).status, 0);
    // A request for /data's files, or one with a path or an app named, is
    // not relayed: those are reached through the bridge's own requests only.
    for (op, path) in [(vfs::LIST, &b""[..]), (vfs::READ, b"notes"), (vfs::PUT, b"notes"), (vfs::REMOVE, b".grants"), (vfs::SETPIN, b""), (vfs::DISK_INFO, b"x")] {
        assert_eq!(port.call(&vfs::Req { op, ..Default::default() }, path, &[]).status, proto::EINVAL, "op {op}");
    }
    // Sectors: never with the filesystem's bit, never another op.
    assert_eq!(fb::data::app_call(crate::protocol::EXECUTE, vfs::VFS | 1, 1).op, crate::protocol::OFFLINE);
    assert_eq!(fb::data::app_call(7, 0, 0).op, crate::protocol::OFFLINE);
    let refused = b.borrow().server.refused;
    assert!(refused >= 8, "{refused}");
}

/// A page-in's read of the app extent that neither side waits for
/// (SECTORS_SEND, SECTORS_TAKE: runtime/open/pagein.rs): the sectors a
/// waited-for read gets (this small test disk has no app extent: Storage
/// answers OFFLINE, and the read taken later failed), one request at a
/// time, never the slot.
#[test]
fn a_read_of_the_app_extent_is_sent_and_taken_later() {
    let (_rt, _b) = fb::phone(vec![notes()]);
    assert_eq!(fb::data::app_call(crate::protocol::GET, 8, 4).op, crate::protocol::OFFLINE);
    assert!(fb::data::app_send(8, 4));
    assert!(!fb::data::app_send(9, 1), "a second read before the first was taken");
    let mut got = Vec::new();
    assert_eq!(fb::data::app_take(&mut got), Some(false), "a failed read taken as read");
    assert_eq!(fb::data::app_take(&mut got), Some(false), "nothing asked");
    assert!(fb::data::app_send(9, 1), "the next read, once the last was taken");
    assert_eq!(fb::data::app_take(&mut got), Some(false));
    assert!(!fb::data::app_send(proto::SLOT | 8, 1), "the boot slot");
    assert!(!fb::data::app_send(8, 129), "more than a window");
}

#[test]
fn the_open_runtime_holds_no_storage_capability() {
    // On AArch64 /data is the bridge's: data is datalink.rs, which (with
    // volume.rs and update.rs, which it serves) names neither Runtime's
    // endpoint nor Storage's window; the supervisor maps that window into
    // the bridge instead of the Open Runtime whenever the bridge runs, gives
    // the bridge alone a Runtime endpoint for Storage's lane, and Runtime
    // refuses that lane to the Open Runtime while the bridge runs
    // (runtime/process.rs `the_file_bridge_asks_for_storage_only`).
    let runtime = include_str!("../../../runtime/open/mod.rs");
    assert!(runtime.contains("#[cfg_attr(target_arch = \"aarch64\", path = \"datalink.rs\")]\npub mod data;"));
    for (name, src) in [
        ("datalink.rs", include_str!("../../../runtime/open/datalink.rs")),
        ("volume.rs", include_str!("../../../runtime/open/volume.rs")),
        ("update.rs", include_str!("../../../runtime/open/update.rs")),
        ("vfs.rs", include_str!("../../../runtime/open/vfs.rs")),
    ] {
        assert!(!src.contains("SLOT_RUNTIME") && !src.contains("STORAGE_WINDOW") && !src.contains("0x0913"), "{name} reaches Storage itself");
    }
    let supervisor = include_str!("../../../system/supervisor/supervisor.c");
    assert!(supervisor.contains(
        "      if (files_run())\n        map_shared(frame, &procs[FILES].task, FILES_STORAGE_WINDOW + i * PAGE, seL4_AllRights);\n      else\n        map_shared(frame, t, 0x09130000 + i * PAGE, seL4_AllRights);"
    ));
    assert!(supervisor.contains("grant(&procs[FILES].task, FILES_SLOT_RUNTIME, procs[RUNTIME].ep, FILES_RUNTIME_BADGE, false);"));
    assert!(supervisor.contains("if (VM_AARCH64 && found[OPEN_RT] && !found[FILES])"));
    let broker = include_str!("../../../runtime/router.rs");
    assert!(broker.contains("if who == FILES_BRIDGE || (who == OPEN_APPS && self.inventory & (1 << FILES_COMPONENT) == 0) =>"));
    // Every path under /data is the bridge's (vfs.rs `bridged`), and the
    // AArch64 runtime's own file layer refuses to lend one out.
    let mut fs = fb::Files::new(&[]);
    assert!(fs.contents("/data/notes").is_none() && fs.writable("/data/notes", true, true, 0).is_none());
    assert!(fs.local_mut().replace("/tmp/t", b"t", 0) && fs.contents("/tmp/t").is_some());
}

#[test]
fn the_bridge_writes_an_update_itself() {
    // update.rs on AArch64: the inactive boot slot is reached only through
    // the bridge's UPDATE, which writes the staged piece it holds; the
    // runtime's SECTORS never names the slot.
    let (mut rt, _b) = fb::phone(vec![notes()]);
    for bit in [proto::SLOT, proto::HASH] {
        assert_eq!(fb::data::app_call(crate::protocol::GET, bit, 0).op, crate::protocol::OFFLINE);
    }
    let piece = "/data/agent.ota-staging";
    // Only an updater's staging file, and only one that is there.
    assert!(rt.fs.replace("/data/notes", b"x", 1));
    assert_eq!(fb::data::update(proto::UPDATE_WRITE, "/data/notes", &[0, 0]).err(), Some(proto::EINVAL));
    assert_eq!(fb::data::update(proto::UPDATE_WRITE, piece, &[0, 0]).err(), Some(proto::ENOENT));
    assert_eq!(fb::data::update(proto::UPDATE_WRITE, piece, &[proto::HASH, 0]).err(), Some(proto::EINVAL));
    // A piece of the wrong exact size stays staged; a good one is read,
    // removed and written by the bridge (2 sectors; the host disk has no slot).
    assert!(rt.fs.replace(piece, &[7u8; 700], 1));
    assert_eq!(fb::data::update(proto::UPDATE_WRITE, piece, &[0, 512]).err(), Some(proto::EINVAL));
    assert!(rt.fs.stat(piece).is_some());
    let (_, n) = fb::data::update(proto::UPDATE_WRITE, piece, &[0, 0]).expect("written");
    assert_eq!(n, 2);
    assert!(rt.fs.absent(piece));
    // The slot's facts and hash are asked of the bridge too.
    assert!(fb::data::update(proto::UPDATE_INFO, "", &[]).is_ok());
    assert!(fb::data::update(proto::UPDATE_HASH, "", &[0, 1]).is_ok());
    assert_eq!(fb::data::update(7, "", &[]).err(), Some(proto::EINVAL));
}

#[test]
fn large_files_are_evicted_after_commit_and_streamed_from_storage() {
    let (mut rt, b) = fb::phone(vec![notes()]);
    let me = rt.who(0, "/data/notes");
    let path = "/data/notes.big";
    let payload: Vec<u8> = (0..80_000usize).map(|i| ((i * 31 + 7) & 0xff) as u8).collect();
    assert!(rt.fs.create_as(&me, path, true, true, 1));
    let mut off = 0u64;
    for chunk in payload.chunks(32 * 1024) {
        let end = rt.fs.write_as(&me, path, off, false, chunk, 1).expect("write");
        off = end;
    }
    assert_eq!(off, payload.len() as u64);
    assert!(fb::data::sync(&mut rt.fs));
    // After commit, the >64 KiB file is evicted from the bridge's RAM heap.
    assert_eq!(b.borrow().server.fs.remote_size(path), Some(payload.len() as u64));
    assert_eq!(b.borrow().server.fs.stat(path).map(|s| s.size), Some(payload.len() as u64));
    // Streaming read_at returns all 150 KiB byte-for-byte directly from Storage.
    let mut back = Vec::new();
    while back.len() < payload.len() {
        let part = rt.fs.read_at_as(&me, path, back.len() as u64, 40_000).expect("stream read");
        assert!(!part.is_empty());
        back.extend_from_slice(&part);
    }
    assert_eq!(back, payload);
    // Still non-resident in RAM after streaming read.
    assert_eq!(b.borrow().server.fs.remote_size(path), Some(payload.len() as u64));
    // After a bridge restart (metadata-only boot), it stays non-resident and readable!
    fb::restart(&b, &mut rt);
    let me = rt.who(0, "/data/notes");
    assert_eq!(b.borrow().server.fs.remote_size(path), Some(payload.len() as u64));
    assert_eq!(rt.fs.read_at_as(&me, path, 70_000, 32).as_deref(), Some(&payload[70_000..70_032]));
    // In-place overwrite materializes cleanly, writes, and evicts again after sync.
    assert_eq!(rt.fs.write_as(&me, path, 70_000, false, b"VIOLETOS", 2), Ok(70_008));
    assert!(fb::data::sync(&mut rt.fs));
    assert_eq!(b.borrow().server.fs.remote_size(path), Some(payload.len() as u64));
    assert_eq!(rt.fs.read_at_as(&me, path, 70_000, 8).as_deref(), Some(&b"VIOLETOS"[..]));
}

/// Ladybird's profile database on the Moto G Play: SQLite opens its file
/// O_RDWR (no O_TRUNC) at every start. The file, over 64 KiB, had been
/// evicted from the bridge's memory after a commit. That open used to mark
/// the file changed with its empty in-memory buffer, so the write-back
/// replaced it on the volume with nothing, while the bridge still gave its
/// old size: reads past 0 came back short (SQLite's 522).
#[test]
fn opening_a_large_stored_file_keeps_its_bytes() {
    let (mut rt, b) = fb::phone(vec![notes()]);
    let me = rt.who(0, "/data/notes");
    let path = "/data/notes.db";
    let payload: Vec<u8> = (0..80_000usize).map(|i| ((i * 13 + 5) & 0xff) as u8).collect();
    assert!(rt.fs.create_as(&me, path, true, true, 1));
    let mut off = 0u64;
    for chunk in payload.chunks(32 * 1024) {
        off = rt.fs.write_as(&me, path, off, false, chunk, 1).expect("write");
    }
    assert!(fb::data::sync(&mut rt.fs));
    assert_eq!(b.borrow().server.fs.remote_size(path), Some(payload.len() as u64));
    for round in 0..2 {
        // open(O_RDWR | O_CREAT), then the write-back's passes and a sync.
        assert!(rt.fs.create_as(&me, path, true, false, 2));
        for _ in 0..8 {
            fb::data::flush(&mut rt.fs);
        }
        assert!(fb::data::sync(&mut rt.fs));
        let mut back = Vec::new();
        while back.len() < payload.len() {
            let part = rt.fs.read_at_as(&me, path, back.len() as u64, 40_000).expect("read");
            assert!(!part.is_empty(), "round {round}: short read at {}", back.len());
            back.extend_from_slice(&part);
        }
        assert_eq!(back, payload, "round {round}");
        // SQLite's recovery renames a database it cannot read.
        let broken = "/data/notes.db.broken";
        assert_eq!(rt.fs.rename_as(&me, path, broken), Ok(()), "round {round}");
        assert_eq!(rt.fs.rename_as(&me, broken, path), Ok(()), "round {round}");
        assert!(fb::data::sync(&mut rt.fs));
        fb::restart(&b, &mut rt);
    }
}

#[test]
fn open_files_follow_a_rename_of_their_file_or_its_directory() {
    use crate::open::fs::Fs;
    assert_eq!(Fs::renamed_path("/data/a.tmp", "/data/a.tmp", "/data/a").as_deref(), Some("/data/a"));
    assert_eq!(Fs::renamed_path("/data/d/x/y", "/data/d", "/data/e").as_deref(), Some("/data/e/x/y"));
    assert_eq!(Fs::renamed_path("/data/dd/x", "/data/d", "/data/e"), None, "a sibling with a longer name");
    assert_eq!(Fs::renamed_path("/data/b", "/data/a", "/data/b"), None, "the old file at the new name is not this one");
}

#[test]
fn twin_storage_boundary_tracks_home_layout_and_settings() {
    let (mut rt, _b) = fb::phone(vec![Some(fb::App {
        owner: String::from("home"),
        origin: 1,
        manifest: String::from("read /data\nwrite /data\n"),
    })]);
    let home = rt.who(0, "/data/home.layout");
    let _ = rt.fs.take_twin_dirty();
    let _ = rt.fs.take_settings_dirty();

    // Staging write to /data/home.layout.tmp must NOT mark twin dirty.
    assert!(rt.fs.create_as(&home, "/data/home.layout.tmp", true, true, 1));
    assert!(rt.fs.write_as(&home, "/data/home.layout.tmp", 0, false, b"{\"order\":[\"store\"]}", 1).is_ok());
    assert!(!rt.fs.take_twin_dirty(), "temp staging write must not bump generation");

    // Atomic rename to /data/home.layout (how Home saves tile edits/removals) MUST mark twin dirty.
    assert_eq!(rt.fs.rename_as(&home, "/data/home.layout.tmp", "/data/home.layout"), Ok(()));
    assert!(rt.fs.take_twin_dirty(), "rename onto /data/home.layout must mark twin dirty");
    assert!(!rt.fs.take_twin_dirty(), "take_twin_dirty must clear the flag");

    // Deleting /data/home.layout MUST also mark twin dirty.
    assert_eq!(rt.fs.unlink_as(&home, "/data/home.layout", false), Ok(()));
    assert!(rt.fs.take_twin_dirty(), "unlink of /data/home.layout must mark twin dirty");

    // Replacing /data/.settings marks settings_dirty (not twin_dirty directly).
    assert!(rt.fs.replace("/data/.settings", b"fp.theme=dark\n", 2));
    assert!(!rt.fs.take_twin_dirty());
    assert!(rt.fs.take_settings_dirty());

    // Writing /data/.twin-gen itself must NEVER mark dirty (prevents recursion).
    assert!(rt.fs.replace("/data/.twin-gen", b"42\n", 3));
    assert!(!rt.fs.take_twin_dirty());
    assert!(!rt.fs.take_settings_dirty());
}

/// chmod, umask and touch: a file's mode and time, and a folder's mode, are
/// on the volume, whatever was done to their names meanwhile.
#[test]
fn modes_and_times_are_kept() {
    let (mut rt, b) = fb::phone(vec![notes()]);
    let me = rt.who(0, "/data/notes");
    let seen = |rt: &fb::Runtime, p: &str| rt.fs.stat_as(&me, p).map(|s| (s.mode, s.mtime));
    assert_eq!(rt.fs.mkdir_mode_as(&me, "/data/notes", Some(0o750)), Ok(()));
    let big = vec![7u8; 66_000];
    for (p, mode, data) in [("run", 0o755, &b"#!/bin/sh"[..]), ("key", 0o600, b"secret"), ("big", 0o644, &big), ("gone", 0o640, b"old")] {
        let p = format!("/data/notes/{p}");
        assert!(rt.fs.create_mode_as(&me, &p, true, true, 5, Some(mode)));
        for (k, part) in data.chunks(32 * 1024).enumerate() {
            assert!(rt.fs.write_as(&me, &p, k as u64 * 32 * 1024, false, part, 5).is_ok());
        }
    }
    // A file that is there keeps its mode when it is opened to be made.
    assert!(rt.fs.create_mode_as(&me, "/data/notes/key", true, true, 5, Some(0o666)) && rt.fs.write_as(&me, "/data/notes/key", 0, false, b"secret", 5).is_ok());
    assert!(fb::data::sync(&mut rt.fs));
    // Now they change alone, one after a rename that is not sent yet, one before it, and one whose bytes are on the volume only.
    assert_eq!(b.borrow().server.fs.remote_size("/data/notes/big"), Some(big.len() as u64));
    let was = b.borrow().seen.len();
    assert_eq!(rt.fs.set_attr_as(&me, "/data/notes/big", Some(0o444), Some(9)), Ok(()));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/run", "/data/notes/ran"), Ok(()));
    assert_eq!(rt.fs.set_attr_as(&me, "/data/notes/ran", Some(0o711), None), Ok(()));
    assert_eq!(rt.fs.set_attr_as(&me, "/data/notes/key", Some(0o400), Some(3)), Ok(()));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/key", "/data/notes/key2"), Ok(()));
    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/gone", false), Ok(()));
    assert!(rt.fs.create_mode_as(&me, "/data/notes/gone", true, true, 6, Some(0o666)) && rt.fs.write_as(&me, "/data/notes/gone", 0, false, b"old", 6).is_ok());
    assert_eq!(rt.fs.mkdir_mode_as(&me, "/data/notes/dir", Some(0o777)), Ok(()));
    assert_eq!(rt.fs.set_attr_as(&me, "/data/notes", Some(0o700), None), Ok(()));
    for p in ["/data/notes/none", "/data/weather"] {
        assert_eq!(rt.fs.set_attr_as(&me, p, Some(0o700), None), Err(ENOENT), "{p}");
    }
    assert!(b.borrow().seen.len() > was);
    let now = |rt: &fb::Runtime| ["", "/ran", "/key2", "/big", "/gone", "/dir"].map(|p| seen(rt, &format!("/data/notes{p}")));
    let want = [Some((0o040700, 0)), Some((0o100711, 5)), Some((0o100400, 3)), Some((0o100444, 9)), Some((0o100666, 6)), Some((0o040777, 0))];
    assert_eq!(now(&rt), want);
    assert!(fb::data::sync(&mut rt.fs));
    fb::restart(&b, &mut rt);
    assert_eq!(now(&rt), want);
    assert_eq!(rt.fs.read_at_as(&me, "/data/notes/big", 65_990, 64).as_deref(), Some(&big[..10]));
    // Between /data and /tmp a file keeps its mode, as mv has it.
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/ran", "/tmp/ran"), Ok(()));
    assert_eq!(rt.fs.stat("/tmp/ran").map(|s| s.mode), Some(0o100711));
    assert_eq!(rt.fs.rename_as(&me, "/tmp/ran", "/data/notes/back"), Ok(()));
    assert_eq!(seen(&rt, "/data/notes/back").map(|s| s.0), Some(0o100711));
    // A volume of before says 0644 of every file: not to be read by others, and to be run as it always could.
    b.borrow_mut().server.fs.loaded_mode("/data/notes/back", 0o644);
    assert_eq!(seen(&rt, "/data/notes/back").map(|s| s.0), Some(0o100700));
}

/// Programs put a folder together under a passing name and then move it into
/// place (a session of fx, a checkout of git), and `mv` moves folders.
#[test]
fn a_folder_moves_with_all_that_is_in_it() {
    let (mut rt, b) = fb::phone_with(65_536, vec![notes()]);
    let me = rt.who(0, "/data/notes");
    // Over 64 KiB: once saved, its bytes are on the volume only.
    let big: Vec<u8> = (0..66_000usize).map(|i| (i * 7 & 0xff) as u8).collect();
    let put = |rt: &mut fb::Runtime, path: &str, bytes: &[u8]| {
        let me = rt.who(0, path);
        assert!(rt.fs.create_as(&me, path, true, true, 1), "{path}");
        for (k, part) in bytes.chunks(32 * 1024).enumerate() {
            assert!(rt.fs.write_as(&me, path, k as u64 * 32 * 1024, false, part, 1).is_ok(), "{path}");
        }
    };
    let all = |rt: &mut fb::Runtime, path: &str| {
        let me = rt.who(0, path);
        let mut out = Vec::new();
        while let Some(part) = rt.fs.read_at_as(&me, path, out.len() as u64, 40_000).filter(|p| !p.is_empty()) {
            out.extend_from_slice(&part);
        }
        out
    };
    for d in ["/data/notes", "/data/notes/tmp", "/data/notes/tmp/id", "/data/notes/tmp/id/blobs"] {
        assert_eq!(rt.fs.mkdir_as(&me, d), Ok(()), "{d}");
    }
    put(&mut rt, "/data/notes/tmp/id/log", b"line\n");
    put(&mut rt, "/data/notes/tmp/id/blobs/big", &big);
    assert!(fb::data::sync(&mut rt.fs));
    assert_eq!(b.borrow().server.fs.remote_size("/data/notes/tmp/id/blobs/big"), Some(big.len() as u64));

    // What Linux refuses.
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/tmp/none", "/data/notes/x"), Err(ENOENT));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/tmp/id", "/data/notes/none/id"), Err(ENOENT));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/tmp/id", "/data/notes/tmp/id/id"), Err(-22), "into itself");
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/tmp/id", "/data/notes/tmp"), Err(-39), "onto a folder with something in it");
    assert_eq!(rt.fs.mkdir_as(&me, "/data/notes/empty"), Ok(()));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/empty", "/data/notes/tmp/id/log"), Err(-20), "onto a file");
    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/empty", true), Ok(()));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/tmp/id", "/data/weather"), Err(ENOENT), "into another app's");

    // To a free name, then onto an empty folder; each time as it is now and after a restart.
    for (from, to) in [("/data/notes/tmp/id", "/data/notes/final"), ("/data/notes/final", "/data/notes/empty")] {
        if to.ends_with("empty") {
            assert_eq!(rt.fs.mkdir_as(&me, to), Ok(()));
        }
        assert_eq!(rt.fs.rename_as(&me, from, to), Ok(()), "{from}");
        for restarted in [false, true] {
            if restarted {
                assert!(fb::data::sync(&mut rt.fs));
                fb::restart(&b, &mut rt);
            }
            assert!(rt.fs.stat_as(&me, from).is_none(), "{from} is gone");
            assert!(rt.fs.list_as(&me, from).is_empty());
            assert_eq!(rt.fs.list_as(&me, to), [("blobs".to_string(), true), ("log".to_string(), false)]);
            assert_eq!(all(&mut rt, &format!("{to}/log")), b"line\n");
            assert_eq!(all(&mut rt, &format!("{to}/blobs/big")), big);
        }
        // The old name can be used again.
        assert_eq!(rt.fs.mkdir_as(&me, from), Ok(()));
        assert_eq!(rt.fs.unlink_as(&me, from, true), Ok(()));
    }
}

fn put(rt: &mut fb::Runtime, i: usize, path: &str, bytes: &[u8]) {
    let me = rt.who(i, path);
    assert!(rt.fs.create_as(&me, path, true, true, 1), "{path}");
    for (k, part) in bytes.chunks(32 * 1024).enumerate() {
        assert!(rt.fs.write_as(&me, path, k as u64 * 32 * 1024, false, part, 1).is_ok(), "{path}");
    }
}
/// A short file's text, or a folder's names; nothing where neither is.
fn at(rt: &mut fb::Runtime, i: usize, path: &str) -> String {
    let me = rt.who(i, path);
    match rt.fs.stat_as(&me, path) {
        None => String::new(),
        Some(st) if st.mode & 0o170000 == 0o040000 => rt.fs.list_as(&me, path).iter().map(|(n, _)| format!("{n} ")).collect(),
        Some(_) => String::from_utf8(rt.fs.read_at_as(&me, path, 0, 40).unwrap()).unwrap(),
    }
}

/// `mv d e; echo new > d`, and the swap of two versions in which a folder of
/// the one is a file in the other: the file needs the place on the volume
/// that the old folder's names still hold there.
#[test]
fn a_file_takes_the_name_of_a_folder_that_was_moved() {
    let (mut rt, b) = fb::phone_with(65_536, vec![notes(), weather()]);
    let me = rt.who(0, "/data/notes");
    for d in ["", "/d", "/cur", "/cur/x", "/cur/x/y", "/new"] {
        assert_eq!(rt.fs.mkdir_as(&me, &format!("/data/notes{d}")), Ok(()), "{d}");
    }
    put(&mut rt, 0, "/data/notes/d/a", b"old");
    put(&mut rt, 0, "/data/notes/cur/x/y/z", b"one");
    put(&mut rt, 0, "/data/notes/new/x", b"two");
    put(&mut rt, 1, "/data/weather.tmp", b"cloudy");
    assert!(fb::data::sync(&mut rt.fs));
    let (d, e) = ("/data/notes/d", "/data/notes/e");
    assert_eq!(rt.fs.rename_as(&me, d, e), Ok(()));
    put(&mut rt, 0, d, b"new");
    // The program's own fsync hears that it is stored.
    let answer = match fb::data::fsync(&mut rt.fs, &me, Some(d), 0, 10_000_000_000) {
        fb::data::Sync::Now(r) => Some(r),
        fb::data::Sync::Later(id) => (0..200).find_map(|_| {
            fb::data::flush(&mut rt.fs);
            fb::data::answer(id, 0)
        }),
    };
    assert_eq!(answer, Some(0));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/cur", "/data/notes/old"), Ok(()));
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/new", "/data/notes/cur"), Ok(()));
    // Another app's rename is not held up by any of it.
    let other = rt.who(1, "/data/weather.tmp");
    assert_eq!(rt.fs.rename_as(&other, "/data/weather.tmp", "/data/weather.now"), Ok(()));
    fb::restart(&b, &mut rt);
    for (path, now) in [("", "cur d e old "), ("/d", "new"), ("/e/a", "old"), ("/cur", "x "), ("/cur/x", "two"), ("/old/x/y/z", "one")] {
        assert_eq!(at(&mut rt, 0, &format!("/data/notes{path}")), now, "{path}");
    }
    assert_eq!((at(&mut rt, 1, "/data/weather.tmp"), at(&mut rt, 1, "/data/weather.now")), (String::new(), "cloudy".to_string()));
}

#[test]
fn a_file_does_not_replace_a_folder() {
    let (mut rt, b) = fb::phone_with(65_536, vec![notes()]);
    let me = rt.who(0, "/data/notes");
    for d in ["", "/bin", "/full"] {
        assert_eq!(rt.fs.mkdir_as(&me, &format!("/data/notes{d}")), Ok(()), "{d}");
    }
    put(&mut rt, 0, "/data/notes/f", b"precious");
    put(&mut rt, 0, "/data/notes/full/x", b"inside");
    assert!(fb::data::sync(&mut rt.fs));
    for to in ["/data/notes/bin", "/data/notes/full", "/data/notes"] {
        assert_eq!(rt.fs.rename_as(&me, "/data/notes/f", to), Err(-21), "{to}");
    }
    fb::restart(&b, &mut rt);
    assert_eq!((at(&mut rt, 0, "/data/notes/f"), at(&mut rt, 0, "/data/notes/full/x")), ("precious".to_string(), "inside".to_string()));
    // The same outside /data.
    assert_eq!(rt.fs.mkdir_as(&me, "/tmp/dir"), Ok(()));
    assert!(rt.fs.local_mut().replace("/tmp/x", b"x", 1));
    assert_eq!(rt.fs.rename_as(&me, "/tmp/x", "/tmp/dir"), Err(-21));
}

/// A rename moves no bytes: a large file, or a folder of them, is not brought
/// into the bridge's memory, and is read and written under its new name
/// whether or not the volume has that yet.
#[test]
fn a_rename_brings_no_bytes_into_memory() {
    let (mut rt, b) = fb::phone_with(2_097_152, vec![notes()]);
    let me = rt.who(0, "/data/notes");
    for d in ["", "/d", "/full"] {
        assert_eq!(rt.fs.mkdir_as(&me, &format!("/data/notes{d}")), Ok(()), "{d}");
    }
    let mut files = ["/data/notes/d/a".to_string(), "/data/notes/d/b".to_string(), "/data/notes/f".to_string()];
    for (k, f) in files.iter().enumerate() {
        put(&mut rt, 0, f, &[b'0' + k as u8; 300_000]);
    }
    put(&mut rt, 0, "/data/notes/full/x", b"inside");
    assert!(fb::data::sync(&mut rt.fs));
    let on_volume = |path: &str| b.borrow().server.fs.remote_size(path) == Some(300_000);
    assert!(files.iter().all(|f| on_volume(f)));
    let long = format!("/data/notes/{}", "n".repeat(256));
    for (from, to, why) in [
        ("d", "/data/notes/none/x", ENOENT),
        ("d", "/data/notes/full", -39),
        ("d", "/data/notes/d/x", -22),
        ("d", long.as_str(), -36),
        ("f", "/data/notes/none/x", ENOENT),
        ("f", "/data/notes/full", -21),
    ] {
        assert_eq!(rt.fs.rename_as(&me, &format!("/data/notes/{from}"), to), Err(why), "{from} {to}");
    }
    // Names that swap, with nothing sent yet, and one more time each.
    for (from, to) in [("f", "g"), ("d", "f"), ("g", "d"), ("d", "f/c"), ("f", "e")] {
        let (from, to) = (format!("/data/notes/{from}"), format!("/data/notes/{to}"));
        assert_eq!(rt.fs.rename_as(&me, &from, &to), Ok(()), "{from}");
        for f in &mut files {
            if let Some(new) = crate::open::fs::Fs::renamed_path(f, &from, &to) {
                *f = new;
            }
        }
        for (k, f) in files.iter().enumerate() {
            assert!(on_volume(f), "{f}");
            assert_eq!(rt.fs.read_at_as(&me, f, 299_990, 64).as_deref(), Some(&[b'0' + k as u8; 10][..]), "{f}");
        }
    }
    // Written to in part before the volume heard of it: the rest is found.
    assert!(rt.fs.write_as(&me, &files[1], 100_000, false, b"here", 2).is_ok());
    assert!(fb::data::sync(&mut rt.fs));
    for restarted in [false, true] {
        if restarted {
            fb::restart(&b, &mut rt);
        }
        for (k, f) in files.iter().enumerate() {
            assert!(on_volume(f), "{f}");
            let part = rt.fs.read_at_as(&me, f, 99_998, 8).unwrap();
            assert_eq!(part, if k == 1 { b"11here11".to_vec() } else { vec![b'0' + k as u8; 8] }, "{f}");
        }
        assert_eq!(at(&mut rt, 0, "/data/notes"), "e full ");
    }
}

/// But the volume has nothing under an updater's staging name (writeback.rs
/// `key`): a file that gets one is in memory, whole, however far its save was.
#[test]
fn a_large_file_is_whole_under_a_name_the_volume_does_not_keep() {
    let (big, staging, back) = ("/data/notes/big", "/data/notes/x.ota-staging", "/data/notes/back");
    // Two pieces of `big`, then those of another file, then the commit.
    let mut committed = 0;
    for passes in 0..12 {
        let (mut rt, b) = fb::phone_with(65_536, vec![notes()]);
        let me = rt.who(0, big);
        assert_eq!(rt.fs.mkdir_as(&me, "/data/notes"), Ok(()));
        put(&mut rt, 0, big, &[b'b'; 100_000]);
        put(&mut rt, 0, "/data/notes/other", &[b'o'; 300_000]);
        for _ in 0..passes {
            fb::data::flush(&mut rt.fs);
        }
        let stored = b.borrow().server.fs.remote_size(big);
        committed += stored.is_some() as u32;
        assert_eq!(rt.fs.rename_as(&me, big, "/data/notes/none/x.ota-staging"), Err(ENOENT));
        assert_eq!(b.borrow().server.fs.remote_size(big), stored, "a refused rename reads nothing");
        for (from, to) in [(big, staging), (staging, back)] {
            assert_eq!(rt.fs.rename_as(&me, from, to), Ok(()));
            assert!(fb::data::sync(&mut rt.fs));
            for at in [0, 99_990] {
                assert_eq!(rt.fs.read_at_as(&me, to, at, 10).as_deref(), Some(&[b'b'; 10][..]), "{to} at {at}, {passes}");
            }
        }
        fb::restart(&b, &mut rt);
        assert_eq!(rt.fs.stat_as(&me, back).map(|s| s.size), Some(100_000));
        assert_eq!(rt.fs.read_at_as(&me, back, 99_990, 64).as_deref(), Some(&[b'b'; 10][..]));
        // The next phone's bridge, in this thread.
        fb::bridge::data::after_fault();
    }
    assert!((1..11).contains(&committed), "{committed} of 12");
}

/// A rename takes no room, so it is done whatever is in the folder and
/// however full the app's share is, and what is written next is stored too.
#[test]
fn a_folder_of_any_size_is_renamed_within_the_quota() {
    let (d, e) = ("/data/notes/d", "/data/notes/e");
    // The app may have 116 blocks of the first disk, and 69 files and folders.
    for (sectors, files, size, next) in [(32_768, 66, 1, 1), (32_768, 7, 60_000, 1), (32_768, 3, 50_000, 180_000), (2_097_152, 90, 60_000, 0)] {
        for removed in [false, true] {
            let what = format!("{files} files of {size}, then {next}, {removed}");
            let (mut rt, b) = fb::phone_with(sectors, vec![notes(), weather()]);
            let me = rt.who(0, d);
            for dir in ["/data/notes", d] {
                assert_eq!(rt.fs.mkdir_as(&me, dir), Ok(()));
            }
            // rm -r e && mv d e: not both fit, and the removed one goes first.
            if removed && files < 60 {
                assert_eq!(rt.fs.rename_as(&me, d, e), Ok(()));
                put(&mut rt, 0, "/data/notes/e/old", &vec![b'-'; 200_000]);
                assert!(fb::data::sync(&mut rt.fs), "{what}");
                assert_eq!(rt.fs.unlink_as(&me, "/data/notes/e/old", false), Ok(()));
                assert_eq!(rt.fs.unlink_as(&me, e, true), Ok(()));
                assert_eq!(rt.fs.mkdir_as(&me, d), Ok(()));
            }
            for k in 0..files {
                put(&mut rt, 0, &format!("{d}/{k}"), &vec![b'0' + (k % 10) as u8; size]);
            }
            put(&mut rt, 1, "/data/weather.tmp", b"cloudy");
            if !removed {
                assert!((0..100).any(|_| fb::data::sync(&mut rt.fs)), "{what}");
            }
            let names = at(&mut rt, 0, d);
            assert_eq!(rt.fs.rename_as(&me, d, e), Ok(()), "{what}");
            put(&mut rt, 0, "/data/notes/z", &vec![1; next]);
            let other = rt.who(1, "/data/weather.tmp");
            assert_eq!(rt.fs.rename_as(&other, "/data/weather.tmp", "/data/weather.now"), Ok(()));
            assert!((0..100).any(|_| fb::data::sync(&mut rt.fs)), "{what}");
            fb::restart(&b, &mut rt);
            assert_eq!((at(&mut rt, 0, e), rt.fs.stat_as(&me, d).is_none()), (names, true), "{what}");
            for k in 0..files {
                assert_eq!(rt.fs.stat_as(&me, &format!("{e}/{k}")).map(|s| s.size), Some(size as u64), "{what}");
                assert!(at(&mut rt, 0, &format!("{e}/{k}")).starts_with((b'0' + (k % 10) as u8) as char), "{what}");
            }
            assert_eq!(rt.fs.stat_as(&me, "/data/notes/z").map(|s| s.size), Some(next as u64), "{what}");
            assert_eq!((at(&mut rt, 1, "/data/weather.tmp"), at(&mut rt, 1, "/data/weather.now")), (String::new(), "cloudy".to_string()));
            // The next phone's bridge, in this thread.
            fb::bridge::data::after_fault();
        }
    }
}

/// What app `i`'s fsync of `path` says, or its sync (None).
fn synced(rt: &mut fb::Runtime, i: usize, path: Option<&str>) -> Option<i32> {
    let who = rt.who(i, path.unwrap_or("/data"));
    match fb::data::fsync(&mut rt.fs, &who, path, i, 10_000_000_000) {
        fb::data::Sync::Now(r) => Some(r),
        fb::data::Sync::Later(id) => (0..1000).find_map(|_| {
            fb::data::flush(&mut rt.fs);
            fb::data::answer(id, i)
        }),
    }
}

/// An app over its share, whose own saves fail: another app's renames, and
/// the files it writes under the old names, are stored as ever.
#[test]
fn an_app_over_its_quota_holds_back_no_other_app() {
    let (mut rt, b) = fb::phone_with(32_768, vec![notes(), weather()]);
    let me = rt.who(0, "/data/notes");
    for d in ["", "/d"] {
        assert_eq!(rt.fs.mkdir_as(&me, &format!("/data/notes{d}")), Ok(()));
    }
    put(&mut rt, 0, "/data/notes/d/a", b"old");
    put(&mut rt, 1, "/data/weather.old", b"cloudy");
    assert!(fb::data::sync(&mut rt.fs));
    put(&mut rt, 1, "/data/weather.old", &vec![b'1'; 600_000]);
    let other = rt.who(1, "/data/weather.old");
    assert_eq!(rt.fs.rename_as(&other, "/data/weather.old", "/data/weather.big"), Ok(()));
    for _ in 0..200 {
        fb::data::flush(&mut rt.fs);
    }
    assert_eq!(rt.fs.rename_as(&me, "/data/notes/d", "/data/notes/e"), Ok(()));
    put(&mut rt, 0, "/data/notes/d", b"new");
    assert_eq!(synced(&mut rt, 0, Some("/data/notes/d")), Some(0));
    assert_eq!(synced(&mut rt, 1, Some("/data/weather.big")), Some(-122));
    // The bridge starts anew, with nothing more stored first.
    fb::bridge::data::after_fault();
    b.borrow_mut().server = fb::bridge::server::Server::new(2);
    assert!(fb::data::load(&mut rt.fs));
    assert_eq!((at(&mut rt, 0, "/data/notes/d"), at(&mut rt, 0, "/data/notes/e/a")), ("new".to_string(), "old".to_string()));
    assert_eq!((at(&mut rt, 1, "/data/weather.old"), at(&mut rt, 1, "/data/weather.big")), ("cloudy".to_string(), String::new()));
}

/// An app with more names over its share than one sync sends requests: a sync
/// says so, the app's and the runtime's own (which power off waits for), and
/// another app's fsync is answered as ever.
#[test]
fn a_sync_ends_with_any_number_of_names_over_the_quota() {
    let (mut rt, b) = fb::phone_with(32_768, vec![notes(), weather()]);
    let me = rt.who(0, "/data/notes");
    assert_eq!(rt.fs.mkdir_as(&me, "/data/notes"), Ok(()));
    // The app may have 69 files and folders.
    let names: Vec<String> = (0..250).map(|k| format!("/data/notes/{k:03}")).collect();
    for name in &names {
        put(&mut rt, 0, name, b"x");
    }
    put(&mut rt, 1, "/data/weather.now", b"cloudy");
    assert_eq!(synced(&mut rt, 0, None), Some(-122));
    assert!(!fb::data::sync(&mut rt.fs));
    assert_eq!(synced(&mut rt, 1, Some("/data/weather.now")), Some(0));
    for name in &names[60..] {
        assert_eq!(rt.fs.unlink_as(&me, name, false), Ok(()));
    }
    assert!(fb::data::sync(&mut rt.fs), "there is room for the rest");
    fb::restart(&b, &mut rt);
    assert_eq!((rt.fs.list_as(&me, "/data/notes").len(), at(&mut rt, 1, "/data/weather.now")), (60, "cloudy".to_string()));
}

/// A file moved and removed, or a folder in its place, and then the same bytes
/// under that name again: fsync and sync say 0 only when they are stored.
#[test]
fn the_same_bytes_under_a_name_again_are_stored() {
    for what in ["mv f g; rm g", "mv d e; rm -r e; mkdir e", "rm f; mkdir f; sync; rmdir f"] {
        for fsync in [false, true] {
            let (mut rt, b) = fb::phone(vec![notes()]);
            let me = rt.who(0, "/data/notes");
            for d in ["/data/notes", "/data/notes/d"] {
                assert_eq!(rt.fs.mkdir_as(&me, d), Ok(()));
            }
            put(&mut rt, 0, "/data/notes/f", b"same");
            put(&mut rt, 0, "/data/notes/d/f", b"same");
            assert!(fb::data::sync(&mut rt.fs));
            let last = match &what[..4] {
                "mv f" => {
                    assert_eq!(rt.fs.rename_as(&me, "/data/notes/f", "/data/notes/g"), Ok(()));
                    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/g", false), Ok(()));
                    "/data/notes/g"
                }
                "mv d" => {
                    assert_eq!(rt.fs.rename_as(&me, "/data/notes/d", "/data/notes/e"), Ok(()));
                    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/e/f", false), Ok(()));
                    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/e", true), Ok(()));
                    assert_eq!(rt.fs.mkdir_as(&me, "/data/notes/e"), Ok(()));
                    "/data/notes/e/f"
                }
                _ => {
                    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/f", false), Ok(()));
                    assert_eq!(rt.fs.mkdir_as(&me, "/data/notes/f"), Ok(()));
                    assert!(fb::data::sync(&mut rt.fs));
                    assert_eq!(rt.fs.unlink_as(&me, "/data/notes/f", true), Ok(()));
                    "/data/notes/f"
                }
            };
            put(&mut rt, 0, last, b"same");
            if fsync {
                assert_eq!(synced(&mut rt, 0, Some(last)), Some(0), "{what}");
            } else {
                assert!(fb::data::sync(&mut rt.fs), "{what}");
            }
            // The bridge starts anew, with nothing more stored first.
            fb::bridge::data::after_fault();
            b.borrow_mut().server = fb::bridge::server::Server::new(2);
            assert!(fb::data::load(&mut rt.fs));
            assert_eq!(at(&mut rt, 0, last), "same", "{what}, fsync {fsync}");
            fb::bridge::data::after_fault();
        }
    }
}
