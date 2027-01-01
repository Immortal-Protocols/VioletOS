//! The capability policy from inside an app: what targets/qemu/test_policy.py
//! and its probe and victim apps checked in QEMU, against the shipped
//! policy.rs, manifest.rs, fs.rs, shield.rs and sysui.rs.
use crate::open::policy::Cap;
use crate::world::*;

const AF_INET: u32 = 2;
const SOCK_STREAM: u32 = 1;
const SOCK_DGRAM: u32 = 2;
/// A refused write to another app's name looks missing, unless Violet
/// Shield refuses first (EACCES).
const HIDDEN: [i32; 2] = [ENOENT, EACCES];
const READ_ONLY: [i32; 2] = [EROFS, EACCES];

fn phone() -> (World, usize) {
    let mut w = World::boot(Image::new().app("victim", "").app("probe", ""));
    // The victim keeps private files under its own name and goes Home.
    let victim = w.open_app("victim");
    assert_eq!(w.app(victim).write_file("/data/victim", b"secret\n"), Ok(()));
    assert_eq!(w.app(victim).write_file("/data/victim.keys", b"api-key\n"), Ok(()));
    assert_eq!(w.app(victim).sys("home"), "ok");
    // What the runtime and Settings keep in /data.
    assert_eq!(w.app(victim).sys("set city lisbon"), "error not allowed", "an app behind Home sets nothing");
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).write_file("/data/networks", b"home-wifi psk\n"), Ok(()));
    assert_eq!(w.app(settings).sys("set city lisbon"), "ok");
    w.front(None);
    let probe = w.open_app("probe");
    (w, probe)
}

#[test]
fn home_and_notes_exchange_only_titles_and_the_selected_slot() {
    let manifest = include_str!("../../../apps/open/notes/manifest.txt");
    let mut w = World::boot(Image::new().app("notes", manifest));
    let notes = w.open_app("notes");
    let index = "/data/violet-note-titles";
    let request = "/tmp/.notes-open";
    let snapshot = "/data/notes.faceplate.1";
    let staging = "/data/violet-note-titles.new";
    let mut n = w.app(notes);
    n.write_file(snapshot, b"private body").unwrap();
    n.write_file(staging, br#"[1,[[0,"Radio"]]]"#).unwrap();
    n.rename(staging, index).unwrap();
    n.sys("home");

    let home = w.rt.home.unwrap();
    let mut h = w.app(home);
    assert_eq!(h.read_file(snapshot), Err(ENOENT));
    assert!(HIDDEN.contains(&h.write_file(staging, b"x").unwrap_err()));
    assert_eq!(h.read_file(index).unwrap(), br#"[1,[[0,"Radio"]]]"#);
    h.write_file("/tmp/.notes-open.new", b"[1,0]").unwrap();
    h.rename("/tmp/.notes-open.new", request).unwrap();
    assert_eq!(h.sys("open /apps/notes"), "ok");
    assert_eq!(w.app(notes).read_file(request).unwrap(), b"[1,0]");

    // Even copying the image manifest gives an installed app no share.
    w.install("copy", manifest);
    for app in ["settings", "copy"] {
        let i = w.open_app(app);
        let mut other = w.app(i);
        for path in [snapshot, index, request, "/tmp/.notes-open.new"] {
            assert_eq!(other.read_file(path), Err(ENOENT), "{app} reads {path}");
            assert!(HIDDEN.contains(&other.write_file(path, b"change").unwrap_err()), "{app} writes {path}");
        }
    }
    w.app(notes).unlink(request).unwrap();
    assert_eq!(w.app(home).read_file(request), Err(ENOENT));
}

#[test]
fn an_app_reaches_only_its_own_data() {
    let (mut w, probe) = phone();
    let mut p = w.app(probe);
    assert_eq!(p.write_file("/data/probe", b"x"), Ok(()));
    assert_eq!(p.write_file("/data/probe.state", b"x"), Ok(()));
    assert_eq!(p.read_file("/data/probe"), Ok(b"x".to_vec()));
    // Another app's files, Settings' and the runtime's own do not exist to it.
    for path in ["/data/victim", "/data/victim.keys", "/data/networks", "/data/agent", "/data/.settings", "/data/.grants", "/data/.shield-mode", "/data/.lock", "/data/.vault-networks", "/data/.vault-agent"] {
        assert_eq!(p.read_file(path), Err(ENOENT), "read {path}");
        assert_eq!(p.stat(path), Err(ENOENT), "stat {path}");
    }
    assert!(HIDDEN.contains(&p.write_file("/data/victim", b"x").unwrap_err()));
    assert!(HIDDEN.contains(&p.write_file("/data/probex", b"x").unwrap_err()), "a file under another name");
    assert!(HIDDEN.contains(&p.unlink("/data/victim").unwrap_err()));
    assert!(HIDDEN.contains(&p.rename("/data/probe", "/data/victim").unwrap_err()));
    assert_eq!(p.read_file("/data/probe.d/../victim"), Err(ENOENT), "climbing out of its own folder");
    // The victim's files are as it left them.
    assert_eq!(w.rt.fs.contents("/data/victim"), Some(&b"secret\n"[..]));
    assert_eq!(w.rt.fs.contents("/data/victim.keys"), Some(&b"api-key\n"[..]));
}

#[test]
fn installed_apps_keep_separate_documents_across_restart_and_uninstall() {
    let mut w = World::boot(Image::new());
    w.install("notes", "");
    w.install("planner", "");

    // Both apps save a document with the same filename under their own directory.
    for (dir, text) in [("notes", "minutes"), ("planner", "schedule")] {
        let app = w.open_app(dir);
        let mut a = w.app(app);
        let folder = format!("/data/{dir}");
        let draft = format!("{folder}/draft");
        a.mkdir(&folder).unwrap();
        a.write_file(&draft, text.as_bytes()).unwrap();
        a.rename(&draft, &format!("{folder}/today")).unwrap();
        assert_eq!(a.listdir(&folder).unwrap(), ["today"]);
    }

    let mut w = w.reboot();
    let notes = w.open_app("notes");
    let planner = w.open_app("planner");
    for (app, own, other, text) in [
        (notes, "notes", "planner", "minutes"),
        (planner, "planner", "notes", "schedule"),
    ] {
        let mut a = w.app(app);
        assert_eq!(a.listdir("/data").unwrap(), [own]);
        assert_eq!(a.read_file(&format!("/data/{own}/today")), Ok(text.as_bytes().to_vec()));
        let hidden = format!("/data/{other}/today");
        assert_eq!(a.stat(&hidden), Err(ENOENT), "{own}: stat {hidden}");
        assert_eq!(a.read_file(&hidden), Err(ENOENT), "{own}: read {hidden}");

        // A directory descriptor for /data gives the same view as an absolute path.
        let dir = a.open("/data", O_RDONLY).unwrap();
        for name in [own, other] {
            let path = a.string(0, &format!("{name}/today"));
            let fd = a.syscall(322, [dir as u32, path, O_RDONLY, 0, 0, 0]); // openat
            if name == own {
                assert!(fd >= 0, "{own}: openat returned {fd}");
                assert_eq!(a.read(fd, 32).unwrap(), text.as_bytes());
                a.close(fd).unwrap();
            } else {
                assert_eq!(fd, ENOENT, "{own}: openat {hidden}");
            }
        }
        a.close(dir).unwrap();
        let saved = format!("/data/{own}/today");
        assert!(HIDDEN.contains(&a.rename(&saved, &hidden).unwrap_err()));
        assert_eq!(a.read_file(&saved).unwrap(), text.as_bytes());
    }

    w.rt.end(notes, 0);
    w.uninstall("notes");
    assert_eq!(w.app(planner).read_file("/data/planner/today"), Ok(b"schedule".to_vec()));
    w.install("notes", "");
    let fresh = w.open_app("notes");
    assert_eq!(w.app(fresh).read_file("/data/notes/today"), Err(ENOENT));
}

#[test]
fn installed_apps_share_scratch_files_but_not_reserved_tmp_files() {
    let mut w = World::boot(Image::new());
    w.install("notes", "");
    w.install("planner", "");
    let settings = w.open_app("settings");
    let reserved = "/tmp/.ota-chunk";
    w.app(settings).write_file(reserved, b"update").unwrap();
    let notes = w.open_app("notes");
    w.app(notes).write_file("/tmp/agenda", b"meeting").unwrap();
    let planner = w.open_app("planner");
    assert_eq!(w.app(planner).read_file("/tmp/agenda").unwrap(), b"meeting");
    for i in [notes, planner] {
        let mut a = w.app(i);
        assert_eq!(a.stat(reserved), Err(ENOENT));
        assert_eq!(a.read_file(reserved), Err(ENOENT));
        assert_eq!(a.write_file(reserved, b"draft"), Err(ENOENT));
    }
    assert_eq!(w.app(settings).read_file(reserved).unwrap(), b"update");
}

#[test]
fn an_o_creat_open_does_not_tell_whether_a_hidden_file_exists() {
    let (mut w, probe) = phone();
    let mut p = w.app(probe);
    for (there, missing) in [("/data/victim", "/data/victimq"), ("/data/.settings", "/data/.nothing")] {
        let (a, b) = (p.open(there, O_CREAT | O_RDONLY), p.open(missing, O_CREAT | O_RDONLY));
        assert!(a.is_err(), "{there} opened");
        assert_eq!(a, b, "the answer tells {there} from {missing}");
    }
}

/// manifest.rs `see` and `change`: a checked path (paths.rs) is given for
/// exactly what the path rule allows, with the rule's own error otherwise.
#[test]
fn a_checked_path_is_given_only_where_the_rule_allows() {
    let (w, probe) = phone();
    for path in ["/data/probe", "/data/probe.state", "/tmp/scratch"] {
        assert_eq!(w.rt.see(probe, path).map(|s| s.as_str()), Ok(path));
        assert_eq!(w.rt.change(probe, path).map(|s| s.as_str()), Ok(path));
    }
    for path in ["/data/victim", "/data/victim.keys", "/data/networks", "/tmp/.ota-chunk"] {
        assert_eq!(w.rt.see(probe, path).map(|s| s.as_str()), Err(ENOENT), "{path}");
        assert!(HIDDEN.contains(&w.rt.change(probe, path).map(|s| s.as_str()).unwrap_err()), "{path}");
    }
    // The image is there to read and not to change.
    assert_eq!(w.rt.see(probe, "/apps/probe").map(|s| s.as_str()), Ok("/apps/probe"));
    assert!(READ_ONLY.contains(&w.rt.change(probe, "/apps/probe").map(|s| s.as_str()).unwrap_err()));
}

#[test]
fn listing_data_shows_only_the_apps_own_names() {
    let (mut w, probe) = phone();
    let mut p = w.app(probe);
    p.write_file("/data/probe", b"x").unwrap();
    p.write_file("/data/probe.state", b"x").unwrap();
    let listed = p.listdir("/data").unwrap();
    assert_eq!(listed, ["probe", "probe.state"]);
}

#[test]
fn tmp_is_shared_but_its_dot_names_are_not() {
    let (mut w, probe) = phone();
    let mut p = w.app(probe);
    assert_eq!(p.write_file("/tmp/probe-scratch", b"x"), Ok(()));
    for path in ["/tmp/.ota-chunk", "/tmp/.locomo.make"] {
        assert_eq!(p.write_file(path, b"x"), Err(ENOENT), "write {path}");
        assert_eq!(p.read_file(path), Err(ENOENT), "read {path}");
    }
    // The image apps whose manifests name them do reach them.
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).write_file("/tmp/.ota-chunk", b"piece"), Ok(()));
}

/// /tmp is memory of the Open Runtime's own, which serves every app.
#[test]
fn one_app_cannot_fill_tmp() {
    const EDQUOT: i32 = -122;
    let (mut w, hog) = phone();
    let settings = w.open_app("settings");
    // Sixteen files of 1 MiB fit, and what is left of its share. (The room a file holds is counted by its buffer.)
    fn mib(p: &mut crate::world::AppHandle<'_>, path: &str) -> Result<(), i32> {
        let fd = p.open(path, O_RDWR | O_CREAT)?;
        let grown = p.ftruncate(fd, 1 << 20, false).map(|_| ());
        p.close(fd).unwrap();
        grown
    }
    let mut p = w.app(hog);
    let mut kept = 0;
    let refused = loop {
        match mib(&mut p, &format!("/tmp/hog-{kept}")) {
            Ok(()) => kept += 1,
            Err(e) => break e,
        }
        assert!(kept < 40, "no limit");
    };
    assert_eq!(refused, EDQUOT);
    assert!((16..=18).contains(&kept), "{kept} MiB");
    // Every way to more room is the same limit: a longer file, a new one, a folder, a file moved in from /data.
    let fd = p.open("/tmp/hog-0", O_RDWR).unwrap();
    assert_eq!(p.ftruncate(fd, 9 << 20, false), Err(EDQUOT));
    assert_eq!(p.truncate("/tmp/hog-0", 9 << 20), Err(EDQUOT));
    assert_eq!(mib(&mut p, "/data/probe"), Ok(()));
    assert_eq!(p.rename("/data/probe", "/tmp/hog-more"), Err(EDQUOT));
    assert_eq!((p.stat("/data/probe"), p.stat("/tmp/hog-more")), (Ok(0), Err(ENOENT)), "still where it was");
    // Within what it has it goes on writing, and a new name costs nothing.
    assert_eq!(p.write(fd, b"again"), Ok(5));
    assert_eq!(p.rename("/tmp/hog-1", "/tmp/hog-one"), Ok(0));
    // Nobody else is short of room.
    assert_eq!(mib(&mut w.app(settings), "/tmp/.ota-chunk"), Ok(()));
    // Emptied or deleted, the room is there again; the new name is still the hog's to pay for.
    let mut p = w.app(hog);
    assert_eq!(p.unlink("/tmp/hog-one"), Ok(0));
    assert_eq!(mib(&mut p, "/tmp/hog-new"), Ok(()));
    assert_eq!(mib(&mut p, "/tmp/hog-last"), Err(EDQUOT));
    assert_eq!(p.truncate("/tmp/hog-2", 0), Ok(0));
    assert_eq!(mib(&mut p, "/tmp/hog-last"), Ok(()));
}

/// A file moved into /tmp is the mover's to pay for, like one written there.
#[test]
fn a_file_moved_into_tmp_is_charged_to_the_app_that_moved_it() {
    const EDQUOT: i32 = -122;
    let (mut w, hog) = phone();
    let mut p = w.app(hog);
    // 8 MiB in /data, moved into /tmp, twice: 16 MiB of its 18.
    let moved = |p: &mut crate::world::AppHandle<'_>, to: &str| {
        let fd = p.open("/data/probe", O_RDWR | O_CREAT).unwrap();
        p.ftruncate(fd, 8 << 20, false).unwrap();
        p.close(fd).unwrap();
        p.rename("/data/probe", to)
    };
    assert_eq!(moved(&mut p, "/tmp/in-0"), Ok(0));
    assert_eq!(moved(&mut p, "/tmp/in-1"), Ok(0));
    // The third does not fit, and stays where it was.
    assert_eq!(moved(&mut p, "/tmp/in-2"), Err(EDQUOT));
    assert_eq!((p.stat("/data/probe"), p.stat("/tmp/in-2")), (Ok(0), Err(ENOENT)));
    // Nor does writing 8 MiB there. (Before, the two moved files were charged to nobody.)
    let fd = p.open("/tmp/more", O_RDWR | O_CREAT).unwrap();
    assert_eq!(p.ftruncate(fd, 8 << 20, false), Err(EDQUOT));
    assert_eq!(p.ftruncate(fd, 1 << 20, false), Ok(0));
    // Moved over one of its own files, the file replaces it: nothing is counted twice.
    assert_eq!(p.unlink("/data/probe"), Ok(0));
    assert_eq!(p.write_file("/data/probe", b"small"), Ok(()));
    assert_eq!(p.rename("/data/probe", "/tmp/in-0"), Ok(0));
    assert_eq!(p.ftruncate(fd, 8 << 20, false), Ok(0));
    // A new name within /tmp is still its to pay for.
    assert_eq!(p.rename("/tmp/in-1", "/tmp/in-one"), Ok(0));
    assert_eq!(moved(&mut p, "/tmp/in-3"), Err(EDQUOT));
    // Empty files count as entries: 256, whichever way they come.
    let (mut w, hog) = phone();
    let mut p = w.app(hog);
    for k in 0..256 {
        assert_eq!(p.write_file("/data/probe", b""), Ok(()));
        assert_eq!(p.rename("/data/probe", &format!("/tmp/e{k}")), Ok(0), "{k}");
    }
    assert_eq!(p.write_file("/data/probe", b""), Ok(()));
    assert_eq!(p.rename("/data/probe", "/tmp/e256"), Err(EDQUOT));
    assert_eq!(p.write_file("/tmp/e257", b""), Err(EDQUOT));
}

/// A file moved out of /tmp is not in /tmp: its room there is free again.
#[test]
fn a_file_moved_out_of_tmp_is_charged_to_nobody() {
    const EDQUOT: i32 = -122;
    let (mut w, hog) = phone();
    let mut p = w.app(hog);
    let sized = |p: &mut crate::world::AppHandle<'_>, path: &str, len: u32| {
        let fd = p.open(path, O_RDWR | O_CREAT)?;
        let grown = p.ftruncate(fd, len, false).map(|_| ());
        p.close(fd).unwrap();
        grown
    };
    assert_eq!(sized(&mut p, "/tmp/x", 16 << 20), Ok(()));
    assert_eq!(sized(&mut p, "/tmp/y", 2 << 20), Ok(()));
    assert_eq!(sized(&mut p, "/tmp/z", 1), Err(EDQUOT));
    assert_eq!(p.unlink("/tmp/z"), Ok(0));
    // The host's /data is the same store as /tmp, as on the 32-bit system, so the file is still there.
    assert_eq!(p.rename("/tmp/x", "/data/probe"), Ok(0));
    assert_eq!(w.rt.fs.stat("/data/probe").map(|s| s.size), Some(16 << 20));
    let mut p = w.app(hog);
    assert_eq!(sized(&mut p, "/tmp/z", 15 << 20), Ok(()));
    // Moved back in, it is counted again.
    assert_eq!(p.rename("/data/probe", "/tmp/x"), Err(EDQUOT));
}

/// A large file's buffer grows a step of 1 MiB at a time, and the step is what is counted.
#[test]
fn the_tmp_limit_counts_the_step_a_large_file_grows_by() {
    const EDQUOT: i32 = -122;
    let (mut w, hog) = phone();
    let mut p = w.app(hog);
    let fd = p.open("/tmp/big", O_RDWR | O_CREAT).unwrap();
    assert_eq!(p.ftruncate(fd, 16 << 20, false), Ok(0));
    let fd = p.open("/tmp/beside", O_RDWR | O_CREAT).unwrap();
    assert_eq!(p.ftruncate(fd, (2 << 20) - (256 << 10), false), Ok(0));
    // 256 KiB are left. A small file is counted as its length.
    let fd = p.open("/tmp/x", O_RDWR | O_CREAT).unwrap();
    assert_eq!(p.ftruncate(fd, 65536, false), Ok(0));
    // One byte past 64 KiB would reserve 1 MiB more (vma.rs `grown`): refused, where it was granted before.
    assert_eq!(p.ftruncate(fd, 65537, false), Err(EDQUOT));
    assert_eq!(w.rt.fs.stat("/tmp/x").map(|s| s.size), Some(65536));
    let held = |w: &World| ["/tmp/big", "/tmp/beside", "/tmp/x"].iter().map(|f| w.rt.fs.held(f)).sum::<usize>();
    assert!(held(&w) <= crate::open::tmpquota::BYTES, "{}", held(&w));
    // With the step's room it is granted, and what is held is still within the limit.
    let mut p = w.app(hog);
    assert_eq!(p.truncate("/tmp/beside", 0), Ok(0));
    assert_eq!(p.ftruncate(fd, 65537, false), Ok(0));
    assert_eq!(w.rt.fs.held("/tmp/x"), 65536 + (1 << 20));
    assert!(held(&w) <= crate::open::tmpquota::BYTES);
}

#[test]
fn tmp_holds_only_so_many_names_of_one_app() {
    let (mut w, hog) = phone();
    let settings = w.open_app("settings");
    let limit = crate::open::tmpquota::ENTRIES;
    let mut p = w.app(hog);
    assert_eq!(p.mkdir("/tmp/many"), Ok(0));
    for k in 1..limit {
        assert_eq!(p.write_file(&format!("/tmp/many/{k}"), b""), Ok(()), "{k}");
    }
    assert_eq!(p.write_file("/tmp/one-more", b""), Err(-122));
    assert_eq!(p.mkdir("/tmp/more"), Err(-122));
    assert_eq!(p.write_file("/tmp/many/7", b"it has this one"), Ok(()));
    assert_eq!(w.app(settings).write_file("/tmp/.ota-chunk", b"piece"), Ok(()));
    // Names come and go without end: a deleted one is not remembered.
    let mut p = w.app(hog);
    for k in 0..2000 {
        assert_eq!(p.unlink("/tmp/many/1"), Ok(0), "{k}");
        assert_eq!(p.stat("/tmp/many/1").err(), Some(ENOENT));
        assert_eq!(p.write_file("/tmp/many/1", b""), Ok(()), "{k}");
    }
}

#[test]
fn the_images_trees_are_read_only() {
    let (mut w, probe) = phone();
    let mut p = w.app(probe);
    assert!(READ_ONLY.contains(&p.write_file("/apps/home", b"x").unwrap_err()), "overwrite Home");
    assert!(READ_ONLY.contains(&p.rename("/apps/probe", "/apps/settings").unwrap_err()), "rename itself to Settings");
    assert!(READ_ONLY.contains(&p.write_file("/apps/.agent-install", b"x").unwrap_err()), "stage an install");
    assert!(READ_ONLY.contains(&p.unlink("/apps/.manifests").unwrap_err()), "remove the manifests");
    assert!(READ_ONLY.contains(&p.mkdir("/bin/x").unwrap_err()));
    assert!(READ_ONLY.contains(&p.write_file("/x", b"x").unwrap_err()));
    assert!(p.read_file("/apps/home").is_ok(), "programs can be read");
    assert!(w.rt.fs.contents("/apps/home").is_some_and(|d| d.starts_with(b"\x7fELF")), "Home is as shipped");
}

#[test]
fn devices_and_sockets_need_a_capability_and_refusals_are_logged() {
    let (mut w, probe) = phone();
    let pid = w.app(probe).pid();
    let mut p = w.app(probe);
    for node in ["mic", "camera", "hci", "audio"] {
        assert_eq!(p.open(&format!("/dev/violet/{node}"), O_RDWR), Err(EACCES), "{node}");
    }
    assert_eq!(p.open("/dev/violet/nothing", O_RDWR), Err(ENOENT));
    assert_eq!(p.socket(AF_INET, SOCK_STREAM), Err(EACCES));
    assert_eq!(p.socket(AF_INET, SOCK_DGRAM), Err(EACCES));
    assert!(p.open("/dev/violet/screen", O_RDWR).is_ok() && p.open("/dev/violet/events", O_RDONLY).is_ok());
    // manifest.rs logs each refused capability once per app.
    for cap in ["net", "mic", "camera", "hci", "audio-out"] {
        assert_eq!(w.logged(&format!("policy: probe (pid {pid}) may not use {cap}")), 1, "{cap}\n{}", w.log());
    }
    assert_eq!(w.logged("trusted ui: prompt"), 0, "no prompt for an app policy decides alone");
}

#[test]
fn the_systems_sys_commands_are_not_an_apps() {
    let (mut w, probe) = phone();
    let pid = w.app(probe).pid();
    let mut p = w.app(probe);
    for line in ["open /apps/victim", "launch /apps/victim", "install probe Probe", "uninstall victim", "wifi join 0 00",
                 "mic record", "sound chime", "shield-mode monitor", "shield-agent pull", "update info"] {
        let answer = p.sys(line);
        assert!(answer.starts_with("error not allowed (needs "), "'{line}' answered {answer:?}");
    }
    // What every app may do, and asking ahead for a power it does not declare.
    for (line, want) in [("set probecolor violet", "ok"), ("get probecolor", "violet"), ("get city", "lisbon"), ("consent net", "deny"), ("consent hci", "deny")] {
        assert_eq!(p.sys(line), want, "{line}");
    }
    for cap in ["system", "wifi-admin", "mic"] {
        assert!(w.logged(&format!("policy: probe (pid {pid}) may not use {cap}")) >= 1, "{cap}");
    }
    assert_eq!(w.logged("trusted ui: prompt"), 0);
    // The shared settings live where no app reaches them.
    assert!(w.rt.fs.contents("/data/.settings").is_some_and(|d| d.windows(17).any(|l| l == b"probecolor=violet")));
}

/// The names and addresses of the networks in reach say where the phone is.
#[test]
fn listing_wifi_networks_needs_the_location() {
    let mut w = World::boot(Image::new());
    w.install("clock", "caps: net\n");
    w.install("walks", "caps: location\n");
    let clock = w.open_app("clock");
    for line in ["wifi scan", "wifi list"] {
        assert_eq!(w.app(clock).sys(line), "error not allowed (needs location)", "{line}");
    }
    assert!(!w.app(clock).sys("wifi").starts_with("error"), "whether there is Wi-Fi is any app's to know");
    // One that declares it waits for the person's yes, once for both.
    let walks = w.open_app("walks");
    assert_eq!(w.app(walks).sys("consent location"), "pending");
    assert!(w.app(walks).sys("wifi list").starts_with("error"));
    w.answer_prompt(true);
    assert_eq!(w.app(walks).sys("wifi scan"), "ok");
    assert_eq!(w.app(walks).sys("wifi list"), "ok");
    // In front only, like the location itself; and no longer than the yes stands.
    let settings = w.open_app("settings");
    assert!(w.app(walks).sys("wifi scan").starts_with("error"));
    // Settings joins networks and has no `location`.
    assert!(!w.app(settings).holds(Cap::Location));
    for line in ["wifi scan", "wifi list"] {
        assert_eq!(w.app(settings).sys(line), "ok", "{line}");
    }
    w.rt.record_consent("walks", Cap::Location, false);
    let walks = w.open_app("walks");
    assert!(w.app(walks).sys("wifi list").starts_with("error not allowed"));
}

/// A permit from sysui.rs `may` says this caller may run this command: what the Sentinel's check and the arms asked around it,
/// `may` asks too, from what trusted_ui.rs `caller` and `ui_may` say of the app. Asked alone, it refuses what they refused, in
/// their words, so what an app reads back is what it read before. (The dispatch here is the stand-in, which answers "ok" for an
/// arm it does not carry: an answer other than that is the rules'.)
#[test]
fn a_permit_is_for_who_may_run_the_command() {
    use crate::open::sysui::Command;
    let mut w = World::boot(Image::new().app("probe", ""));
    w.install("skin", "caps:\n");
    let alone = |w: &World, i: usize, line: &str, sys: bool| w.rt.ui_may(i, &Command::parse(line).unwrap(), sys).map(|_| ());

    // An app somebody installed, in front of an unlocked phone.
    let skin = w.open_app("skin");
    for line in ["open /apps/settings", "launch /apps/settings", "shield-link"] {
        assert_eq!(w.app(skin).sys(line), "error not allowed (needs system)", "{line}");
        // The Sentinel's check refuses it, and so does `may` with nothing before it.
        assert!(w.rt.sys_refused(skin, &Command::parse(line).unwrap()).is_err(), "{line}");
        assert_eq!(alone(&w, skin, line, false), Err("error not allowed (needs system)\n"), "{line}");
    }
    for line in ["power off", "power reboot"] {
        assert_eq!(w.app(skin).sys(line), "error not allowed", "{line}");
    }
    assert_eq!(w.app(skin).sys("install-app .undo notes"), "error not allowed (needs install-apps)");
    for line in ["install-app .undo notes", "install-app .remove notes", "install-app .clear notes", "install-app .bundle-abort notes"] {
        assert_eq!(alone(&w, skin, line, false), Err("error not allowed\n"), "{line}");
    }
    let c = w.rt.caller(skin);
    assert!(c.front && c.own == 0 && !c.power && !c.bare && !c.vpn && !c.sys && !c.data);

    // A plain app of the image: the IMAGE rows name it, and it is none of the apps their arms are for.
    let probe = w.open_app("probe");
    for (line, answer) in [
        ("power off", "error not allowed"),
        ("power reboot", "error not allowed"),
        ("vpn status", "error not allowed (needs system)"),
        ("storage", "error not allowed (needs phone-data)"),
        ("storage skin", "error not allowed (needs phone-data)"),
        ("storage skin more", "error unknown command"),
        ("store-status", "error unknown command"),
        ("store-target", "error unknown command"),
        ("store-fit x", "error unknown command"),
        ("store-artifacts", "error unknown command"),
        ("store-verdicts x", "error unknown command"),
        ("shield-link", "error not allowed (needs system)"),
        ("open /apps/settings", "error not allowed (needs system)"),
    ] {
        assert_eq!(w.app(probe).sys(line), answer, "{line}");
    }
    assert_eq!(alone(&w, probe, "vpn status", false), Err("error not allowed (needs system)\n"));
    let c = w.rt.caller(probe);
    assert!(c.own == 1 && c.bare && !c.power && !c.vpn);

    // Settings holds `system`: the Sentinel says so once, and `may` goes by it.
    let settings = w.open_app("settings");
    for line in ["vpn status", "shield-link", "open /apps/probe"] {
        let cmd = Command::parse(line).unwrap();
        assert_eq!(w.rt.sys_refused(settings, &cmd), Ok(true), "{line}");
        assert_eq!(w.rt.ui_may(settings, &cmd, true).map(|_| ()), Ok(()), "{line}");
    }
    assert_eq!(w.rt.sys_refused(settings, &Command::parse("storage").unwrap()), Ok(false), "no capability is asked for it there");
    assert_eq!(alone(&w, settings, "storage", false), Ok(()), "who holds `system` is asked for `storage` by `ui_may`");
    assert_eq!(alone(&w, settings, "storage skin more", false), Err("error unknown command\n"));
    assert_eq!(alone(&w, settings, "power off", false), Ok(()));
    assert_eq!(alone(&w, settings, "install-app .undo notes", false), Ok(()));
    assert_eq!(alone(&w, settings, "store-target", false), Ok(()));
    assert_eq!(alone(&w, settings, "store-status", false), Err("error unknown command\n"), "the App Store's alone");
    assert!(w.rt.caller(settings).power);
    // Behind the others it turns nothing off, and a locked phone is said first, as it was.
    w.front(None);
    assert_eq!(alone(&w, settings, "power off", false), Err("error not allowed\n"));
}

/// The whole way of a command (Sentinel, trusted UI, handler), for an installed app that is in front.
#[test]
fn an_installed_app_steers_neither_the_agent_nor_the_look() {
    let mut w = World::boot(Image::new());
    w.install("skin", "caps:\n");
    let app = w.open_app("skin");
    let settings_before = w.rt.fs.contents("/data/.settings").map(|d| d.to_vec());
    for line in ["set agent.cmd skin1:talk", "set agent.mode text", "set fp.theme navy", "set fp.agentAutoApps on", "set fp.lang de", "set ui.settings wifi"] {
        assert_eq!(w.app(app).sys(line), "error not allowed", "{line}");
    }
    assert_eq!(w.rt.fs.contents("/data/.settings").map(|d| d.to_vec()), settings_before);
    // What it reads, and its own settings, are as they were.
    assert_eq!(w.app(app).sys("set skin.level 3"), "ok");
    assert_eq!(w.app(app).sys("get skin.level"), "3");
    assert!(!w.app(app).sys("get fp.theme").starts_with("error"));
    // The system's state, and a word no table knows, need `system`; what only the image's apps read says no more than that.
    for line in ["shield", "relay", "cellular", "bluetooth", "ui-tree", "camera flip", "no-such-command"] {
        assert_eq!(w.app(app).sys(line), "error not allowed (needs system)", "{line}");
    }
    for line in ["power", "installed", "storage", "audio", "frames"] {
        assert_eq!(w.app(app).sys(line), "error not allowed", "{line}");
    }
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("set fp.theme navy"), "ok");
    assert_eq!(w.app(settings).sys("set agent.mode text"), "error not allowed", "the agent's own to say");
}

#[test]
fn image_apps_get_what_their_manifests_declare() {
    let (mut w, _) = phone();
    let settings = w.open_app("settings");
    let mut s = w.app(settings);
    assert!(s.holds(Cap::System) && s.holds(Cap::WifiAdmin) && s.holds(Cap::Net) && !s.holds(Cap::Mic) && !s.holds(Cap::Hci));
    assert_eq!(s.read_file("/data/networks"), Ok(b"home-wifi psk\n".to_vec()));
    assert_eq!(s.read_file("/data/victim"), Err(ENOENT), "Settings has no more of another app's /data than anyone");
    assert!(s.open("/dev/violet/audio", O_RDWR).is_ok());
    assert_eq!(s.open("/dev/violet/mic", O_RDONLY), Err(EACCES), "not in its manifest");
    assert_eq!(s.open("/dev/violet/hci", O_RDWR), Err(EACCES));
    assert!(s.socket(AF_INET, SOCK_STREAM).is_ok(), "it downloads system updates");
    assert_eq!(s.sys("wifi join 0 00"), "ok");
    // Home opens apps for the user and has no Wi-Fi powers.
    let home = w.rt.home.unwrap();
    assert!(w.app(home).holds(Cap::System) && !w.app(home).holds(Cap::WifiAdmin) && !w.app(home).holds(Cap::Mic));
}

#[test]
fn settings_can_revoke_automatic_internet_for_maps() {
    let mut w = World::boot(Image::new().app("maps", include_str!("../../../apps/open/maps/manifest.txt")));
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet on"), "ok");
    let maps = w.open_app("maps");
    let choice = "/data/maps.openfreemap";
    assert_eq!(w.app(maps).sys("consent net"), "allow");
    assert_eq!(w.app(maps).read_file(choice), Err(ENOENT));
    w.app(maps).write_file(choice, b"online").unwrap();
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet"), "on");
    // Use the runtime handlers directly. The host command shim omits consents and consent-set.
    let all = w.rt.consents(None);
    let row = all.lines().find(|line| line.starts_with("maps ")).unwrap();
    assert!(row.split_whitespace().any(|s| s == "net=ask"));
    assert_eq!(w.rt.consent_set("maps", Cap::Net, "deny"), "ok\n");
    w.front(Some(maps));
    assert_eq!(w.app(maps).sys("consent net"), "deny");
    assert_eq!(w.app(maps).socket(AF_INET, SOCK_STREAM), Err(EACCES));
    assert_eq!(w.app(maps).read_file(choice).unwrap(), b"online");
    w.front(Some(settings));
    assert_eq!(w.rt.consent_set("maps", Cap::Net, "ask"), "ok\n");
    w.front(Some(maps));
    assert_eq!(w.app(maps).sys("consent net"), "allow");
}

#[test]
fn maps_respects_network_consent_and_compass_stays_offline() {
    // A fresh device asks even though Maps is built in.
    let mut w = World::boot(Image::new()
        .app("maps", include_str!("../../../apps/open/maps/manifest.txt"))
        .app("compass", include_str!("../../../apps/open/compass/manifest.txt")));
    let maps = w.open_app("maps");
    let choice = "/data/maps.openfreemap";
    assert_eq!(w.app(maps).sys("consent net"), "pending");
    assert_eq!(w.app(maps).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(false);
    assert_eq!(w.app(maps).socket(AF_INET, SOCK_STREAM), Err(EACCES));
    assert_eq!(w.rt.consent_set("maps", Cap::Net, "ask"), "ok\n");
    assert_eq!(w.app(maps).sys("consent net"), "pending");
    w.answer_prompt(true);
    assert_eq!(w.app(maps).sys("consent net"), "allow");
    assert_eq!(w.app(maps).read_file(choice), Err(ENOENT));
    w.app(maps).write_file(choice, b"online").unwrap();
    assert_eq!(w.app(maps).read_file(choice).unwrap(), b"online");
    let mut app = w.app(maps);
    let fd = app.socket(AF_INET, SOCK_STREAM).unwrap();
    app.close(fd).unwrap();
    assert_eq!(w.rt.consent_set("maps", Cap::Net, "deny"), "ok\n");
    assert_eq!(w.app(maps).sys("consent net"), "deny");
    assert_eq!(w.app(maps).socket(AF_INET, SOCK_STREAM), Err(EACCES));
    w.front(None);
    let compass = w.open_app("compass");
    assert_eq!(w.app(compass).read_file(choice), Err(ENOENT));
    assert!(HIDDEN.contains(&w.app(compass).write_file(choice, b"online").unwrap_err()));
    assert_eq!(w.app(compass).socket(AF_INET, SOCK_STREAM), Err(EACCES));
}

#[test]
fn another_apps_program_started_by_an_app_is_not_that_app() {
    // policy.rs `exec_crosses`: Settings' program started by the probe runs
    // as the probe, with the minimal profile.
    let (mut w, probe) = phone();
    let i = w.start("/apps/settings", Some(probe)).unwrap();
    assert!(!w.app(i).holds(Cap::System) && !w.app(i).holds(Cap::WifiAdmin));
    assert_eq!(w.app(i).read_file("/data/networks"), Err(ENOENT));
    assert!(w.app(i).sys("wifi join 0 00").starts_with("error not allowed"));
}

#[test]
fn an_installed_apps_declared_power_is_the_users_to_grant() {
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net system wifi-admin\ndata: networks\n");
    let notes = w.open_app("notes");
    let pid = w.app(notes).pid();
    // Privileged powers and shared files count only from the image.
    assert!(!w.app(notes).holds(Cap::System) && !w.app(notes).holds(Cap::WifiAdmin));
    assert_eq!(w.app(notes).read_file("/data/networks"), Err(ENOENT));
    // Its declared net is asked of the user: the call waits (EAGAIN) while the prompt is up.
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    assert_eq!(w.logged(&format!("policy: notes (pid {pid}) may not use net (asking)")), 1);
    w.answer_prompt(true);
    assert_eq!(w.mode(), crate::open::sysui::Mode::App);
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok());
    // The answer is the runtime's file, kept across a restart...
    assert!(w.rt.fs.contents("/data/.grants").is_some_and(|d| !d.is_empty()));
    assert_eq!(w.app(notes).read_file("/data/.grants"), Err(ENOENT));
    let mut w = w.reboot();
    let notes = w.open_app("notes");
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok(), "the kept answer");
    assert_eq!(w.logged("trusted ui: prompt"), 0);
    // ...and gone when another program is installed under the name.
    w.install("notes", "caps: net\n");
    let again = w.open_app("notes");
    assert_eq!(w.app(again).socket(AF_INET, SOCK_STREAM), Err(EAGAIN), "a new program starts with no answers");
    w.answer_prompt(false);
    assert_eq!(w.app(again).socket(AF_INET, SOCK_STREAM), Err(EACCES));
}

/// The user's no is the grants book's to keep (manifest.rs `record_consent`), and the book is asked before sysui.rs `Consent`
/// (`app_decision`). `Consent` holds 32 answers and can give a denial up when it holds 32 of them. A denial it no longer
/// holds is still refused, and no prompt comes back for it.
#[test]
fn a_denial_consent_no_longer_holds_is_still_the_grants_books() {
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net\n");
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(false);
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EACCES));
    let prompts = w.logged("trusted ui: prompt");
    assert_eq!(crate::open::trusted_ui::user_answer("notes", Cap::Net), Some(false));
    // `Consent` loses the answer, as it does when 32 later denials push it out. The book is not told.
    crate::open::trusted_ui::forget_consent("notes");
    assert_eq!(crate::open::trusted_ui::user_answer("notes", Cap::Net), None);
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EACCES), "the book's no");
    assert_eq!(w.mode(), crate::open::sysui::Mode::App);
    assert_eq!(w.logged("trusted ui: prompt"), prompts, "no prompt came back");
}

/// A VBDL1 bundle is one app: its entrypoint runs as itself (/proc/self/exe,
/// musl's $ORIGIN), and the helpers it starts from its own /apps/NAME/libexec
/// hold the powers the user granted the bundle. Nothing outside the sealed
/// bundle does: another app starting the same helper, a copy of it, or a
/// file written over a bundle path.
#[test]
fn a_bundles_helpers_run_under_its_manifest_and_nothing_else_does() {
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net\n");
    let files = [("bin/browser", program("browser")), ("libexec/net", program("browser-net"))];
    w.install_bundle("browser", "caps: net\n", "bin/browser", &files);
    let browser = w.open_app("browser");
    let main = w.rt.apps[browser].as_ref().unwrap().path.clone();
    assert_eq!(main, "/apps/browser/bin/browser", "runs as its entrypoint");
    assert_eq!(w.rt.apps[browser].as_ref().unwrap().owner, "browser");
    // Taps, "open" and Home's running list still know it as /apps/browser.
    assert!(w.rt.fs.started_from(&main, "/apps/browser") && !w.rt.fs.started_from(&main, "/apps/notes"));
    assert_eq!(w.rt.fs.started_as(&main), "/apps/browser");
    assert_eq!(w.rt.fs.started_as("/apps/browser/libexec/net"), "/apps/browser/libexec/net");
    assert_eq!(w.rt.fs.started_as("/apps/notes"), "/apps/notes");
    // Its declared net is the user's to grant, as for any installed app.
    assert_eq!(w.app(browser).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(true);
    assert!(w.app(browser).socket(AF_INET, SOCK_STREAM).is_ok());
    // Its own helper (an execve from inside the bundle) holds the same grant.
    let helper = w.start("/apps/browser/libexec/net", Some(browser)).unwrap();
    assert_eq!(w.rt.apps[helper].as_ref().unwrap().owner, "browser");
    assert!(w.app(helper).holds(Cap::Net), "the bundle's helper lost its manifest");
    assert!(w.app(helper).socket(AF_INET, SOCK_STREAM).is_ok());
    assert!(!w.app(helper).holds(Cap::System));
    // Another app starting the bundle's helper is still that app, minimal.
    let notes = w.open_app("notes");
    let borrowed = w.start("/apps/browser/libexec/net", Some(notes)).unwrap();
    assert_eq!(w.rt.apps[borrowed].as_ref().unwrap().owner, "notes");
    assert_eq!(w.app(borrowed).socket(AF_INET, SOCK_STREAM), Err(EACCES));
    // A copy outside the bundle (one it wrote to /tmp), started by the bundle, is minimal.
    let copy = program("browser-net");
    w.rt.fs.writable("/tmp/net", true, true, 0).unwrap().extend_from_slice(&copy);
    let outside = w.start("/tmp/net", Some(browser)).unwrap();
    assert_eq!(w.rt.apps[outside].as_ref().unwrap().owner, "browser");
    assert!(!w.app(outside).holds(Cap::Net), "a program outside the bundle ran under its manifest");
    // A file written over a bundle path is not the sealed bundle's.
    w.rt.fs.writable("/apps/browser/libexec/net", true, true, 0).unwrap().extend_from_slice(&copy);
    let shadow = w.start("/apps/browser/libexec/net", Some(browser)).unwrap();
    assert!(!w.app(shadow).holds(Cap::Net), "a file over a bundle path ran under its manifest");
}

#[test]
fn twin_apps_mirrors_verified_bounded_vbdl1_bundles_only_for_agent() {
    let mut w = World::boot(Image::new());
    w.rt.fs.writable("/apps/.home", true, true, 0).unwrap().extend_from_slice(b"v22sand\tSandwake v22\nnotes\tNotes\n");
    w.install("notes", "caps: net\n");
    let asset = vec![0x5au8; 80_000]; // spans > 64 KiB chunk boundary
    let files = [("bin/game", program("sandwake")), ("assets/dunes.bin", asset)];
    let expected_vbdl = crate::open::bundle::encode(
        "bin/game",
        "caps: audio\n",
        &[("bin/game", 0o755, files[0].1.as_slice()), ("assets/dunes.bin", 0o644, files[1].1.as_slice())],
    )
    .expect("encode vbdl1");
    w.install_bundle("v22sand", "caps: audio\n", "bin/game", &files);

    let agent = w.start("/apps/agent", None).unwrap();
    let notes = w.open_app("notes");

    // 1. Only built-in /apps/agent can list, stat, or read twin bundles.
    assert!(w.app(notes).sys("twin-apps").starts_with("error"));
    assert!(w.app(notes).sys("twin-apps stat v22sand").starts_with("error"));
    let denied_read = w.app(notes).sys("twin-apps read v22sand 0 64");
    assert_eq!(denied_read, "ERR");

    // 2. twin-apps includes the mounted VBDL1 bundle alongside regular apps and metadata.
    let list = w.app(agent).sys("twin-apps");
    let lines: Vec<&str> = list.lines().collect();
    assert!(lines.contains(&"/apps/v22sand"), "bundle missing from twin-apps: {list}");
    assert!(lines.contains(&"/apps/notes"), "regular app missing from twin-apps: {list}");
    assert!(lines.contains(&"/apps/.home"), ".home missing from twin-apps: {list}");
    assert!(lines.contains(&"/apps/.manifests"), ".manifests missing from twin-apps: {list}");

    // 3. twin-apps stat reports exact original VBDL1 size and rejects non-bundles/traversal.
    let stat = w.app(agent).sys("twin-apps stat v22sand");
    let parts: Vec<&str> = stat.split_whitespace().collect();
    assert_eq!(parts.first().copied(), Some("ok"));
    let total: usize = parts[1].parse().unwrap();
    assert_eq!(total, expected_vbdl.len());
    assert!(w.app(agent).sys("twin-apps stat notes").starts_with("error"));
    assert!(w.app(agent).sys("twin-apps stat ../data/agent").starts_with("error"));
    assert!(w.app(agent).sys("twin-apps stat .home").starts_with("error"));

    // 4. twin-apps read streams exact byte-for-byte original VBDL1 archive in <= 64 KiB chunks.
    let mut streamed = Vec::with_capacity(total);
    let mut offset = 0usize;
    while offset < total {
        let want = (total - offset).min(64 * 1024);
        let fd = w.app(agent).open("/dev/violet/sys", 2).unwrap();
        let cmd = format!("twin-apps read v22sand {offset} {want}\n");
        assert!(w.app(agent).write(fd, cmd.as_bytes()).unwrap() > 0);
        let mut frame = Vec::new();
        loop {
            let chunk = w.app(agent).read(fd, 4096).unwrap();
            if chunk.is_empty() {
                break;
            }
            frame.extend_from_slice(&chunk);
        }
        w.app(agent).close(fd).unwrap();
        assert_eq!(&frame[..4], b"OK\0\0");
        let n = u32::from_le_bytes(frame[4..8].try_into().unwrap()) as usize;
        assert_eq!(n, want);
        assert_eq!(frame.len(), 8 + n);
        streamed.extend_from_slice(&frame[8..]);
        offset += n;
    }
    assert_eq!(streamed, expected_vbdl);
    assert!(streamed.starts_with(b"VBDL1\0\0\0"));

    // 5. Rejects > 64 KiB single read and out-of-bounds offset.
    assert_eq!(w.app(agent).sys("twin-apps read v22sand 0 65537"), "ERR");
    assert_eq!(w.app(agent).sys(&format!("twin-apps read v22sand {} 16", total + 1)), "ERR");

    // 6. Uninstalling removes the bundle from twin-apps and blocks further stat/read.
    w.uninstall("v22sand");
    assert!(!w.app(agent).sys("twin-apps").lines().any(|l| l == "/apps/v22sand"));
    assert!(w.app(agent).sys("twin-apps stat v22sand").starts_with("error"));
    assert_eq!(w.app(agent).sys("twin-apps read v22sand 0 64"), "ERR");
}

#[test]
fn uninstalling_an_app_removes_its_data_and_answers() {
    let mut w = World::boot(Image::new());
    w.install("notes", "caps: mic\n");
    let notes = w.open_app("notes");
    w.app(notes).write_file("/data/notes", b"diary").unwrap();
    w.app(notes).write_file("/data/notes.cache", b"c").unwrap();
    assert_eq!(w.app(notes).sys("consent mic"), "pending");
    w.answer_prompt(true);
    assert_eq!(w.app(notes).sys("consent mic"), "allow");
    w.rt.end(notes, 0);
    w.uninstall("notes");
    assert!(w.rt.fs.contents("/data/notes").is_none() && w.rt.fs.contents("/data/notes.cache").is_none());
    w.install("notes", "caps: mic\n");
    let fresh = w.open_app("notes");
    assert_eq!(w.app(fresh).read_file("/data/notes"), Err(ENOENT));
    assert_eq!(w.app(fresh).sys("consent mic"), "pending", "asked again");
}

// ---- an app that is deleted and may come back (manifest.rs `note_removed`) ----

/// A phone with an app that has kept something and was allowed the microphone.
fn with_notes() -> World {
    let mut w = World::boot(Image::new().app("other", ""));
    w.install("notes", "caps: mic\n");
    let notes = w.open_app("notes");
    w.app(notes).write_file("/data/notes", b"mine").unwrap();
    w.app(notes).write_file("/data/notes.cache", b"c").unwrap();
    assert_eq!(w.app(notes).sys("consent mic"), "pending");
    w.answer_prompt(true);
    w.rt.end(notes, 0);
    w.front(None);
    w
}
fn kept(w: &World) -> bool {
    let all = ["/data/notes", "/data/notes.cache"].map(|p| w.rt.fs.contents(p).is_some());
    assert_eq!(all[0], all[1]);
    all[0]
}

#[test]
fn a_deleted_app_comes_back_with_its_data_once_and_within_two_minutes() {
    let mut w = with_notes();
    assert!(w.uninstall_for_now("notes", false));
    assert!(kept(&w));
    w.advance_secs(100);
    assert!(w.take_back("notes", false));
    assert!(!w.take_back("notes", false), "it is there already");
    w.advance_secs(200);
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).read_file("/data/notes"), Ok(b"mine".to_vec()));
    assert_eq!(w.app(notes).sys("consent mic"), "pending", "what it may do is asked again");
    w.rt.end(notes, 0);
    // two minutes, and it is gone with all it kept
    assert!(w.uninstall_for_now("notes", false));
    w.advance_secs(119);
    assert!(kept(&w));
    w.advance_secs(3);
    assert!(!kept(&w) && w.rt.fs.stat("/data/.removed").is_none());
    assert!(!w.take_back("notes", false));
}

#[test]
fn what_a_deleted_app_kept_is_nobody_elses() {
    // another app is deleted: the first does not come back
    let mut w = with_notes();
    w.install("tide", "");
    assert!(w.uninstall_for_now("notes", false));
    assert!(w.uninstall_for_now("tide", false));
    assert!(!kept(&w) && !w.take_back("notes", false));
    // another app of its name is installed: it starts with nothing
    let mut w = with_notes();
    assert!(w.uninstall_for_now("notes", false));
    w.install("notes", "caps: mic\n");
    assert!(!kept(&w) && !w.take_back("notes", false));
    assert!(w.rt.store.entries.iter().any(|e| e.name == "notes"));
    // it cannot be noted (the disk): it goes for good at once
    let mut w = with_notes();
    crate::open::data::fail_next_sync();
    assert!(!w.uninstall_for_now("notes", false));
    assert!(!kept(&w) && w.rt.fs.stat("/data/.removed").is_none());
}

#[test]
fn a_start_knows_whose_data_is_left_over() {
    let after = |w: World| {
        let mut w = w.reboot();
        w.advance_secs(2);
        assert!(w.rt.fs.stat("/data/.removed").is_none());
        (w.rt.store.entries.iter().any(|e| e.name == "notes"), kept(&w), w.take_back("notes", false))
    };
    // deleted: a restart ends the time in which it could come back
    let mut w = with_notes();
    w.uninstall_for_now("notes", false);
    assert_eq!(after(w), (false, false, false));
    // the power went when it was noted and still installed: nothing happened to it
    let mut w = with_notes();
    w.uninstall_for_now("notes", true);
    assert_eq!(after(w), (true, true, false));
    // the power went when it was installed again and still noted
    let mut w = with_notes();
    w.uninstall_for_now("notes", false);
    assert!(w.take_back("notes", true));
    assert_eq!(after(w), (true, true, false));
}

#[test]
fn what_an_app_keeps_is_counted_and_cleared_and_the_app_stays() {
    let mut w = with_notes();
    w.install("tide", "");
    let tide = w.open_app("tide");
    w.app(tide).write_file("/data/tide", b"another").unwrap();
    w.rt.end(tide, 0);
    let notes = w.open_app("notes");
    w.app(notes).mkdir("/data/notes.d").unwrap();
    w.app(notes).mkdir("/data/notes.d/deep").unwrap();
    w.app(notes).write_file("/data/notes.d/deep/page", b"0123456789").unwrap();
    w.rt.end(notes, 0);
    w.front(None);
    // ("mine", "c" and the page; not what the other one keeps)
    assert_eq!((w.rt.keeps("notes"), w.rt.keeps("tide"), w.rt.keeps("nobody")), (Some(15), Some(7), Some(0)));
    assert!(w.rt.clear_data("notes"));
    assert_eq!((w.rt.keeps("notes"), w.rt.keeps("tide"), kept(&w), w.rt.fs.is_dir("/data/notes.d")), (Some(0), Some(7), false, false));
    // it is there, begins anew, and may what it might before
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).read_file("/data/notes"), Err(ENOENT));
    assert_eq!(w.app(notes).sys("consent mic"), "allow");
    // so many files that everything would wait for them: nobody says how much that is
    w.app(notes).mkdir("/data/notes.d").unwrap();
    for n in 0..620 {
        w.app(notes).write_file(&format!("/data/notes.d/{n}"), b"x").unwrap();
    }
    assert_eq!(w.rt.keeps("notes"), None);
}

// ---- what the phone was used for (diary.rs) ----

#[test]
fn the_diary_is_one_apps_to_read_and_never_one_with_the_network() {
    let image = Image::new().app("myviolet", "caps: phone-data install-apps\n").app("leaky", "caps: phone-data net\n").app("plain", "").app("notes", "").app("settings", "caps: net system\n");
    let mut w = World::boot(image);
    crate::open::trusted_ui::with(|s| (s.wall, s.charge, s.paired) = (Some(1_798_200_000), Some(64), Some(false)));
    w.install("made", "caps: phone-data\n");
    let notes = w.open_app("notes");
    w.advance_secs(61);
    w.rt.end(notes, 0);
    for name in ["leaky", "plain", "made", "settings"] {
        let i = w.open_app(name);
        assert_eq!(w.app(i).sys("diary"), "error not allowed (needs phone-data)", "{name}");
        assert_eq!(w.app(i).read_file("/data/.diary"), Err(ENOENT));
        w.rt.end(i, 0);
    }
    let mine = w.open_app("myviolet");
    let said = w.app(mine).sys("diary");
    assert!(said.starts_with("today 20812 "), "{said}");
    assert!(said.contains(" notes:6") && said.contains("a made c c 1 ") && !said.contains("home"), "{said}");
    // the screen goes off: it is on the disk, and there after a restart
    crate::open::trusted_ui::with(|s| s.asleep = true);
    w.advance_secs(2);
    let mut w = w.reboot();
    let mine = w.open_app("myviolet");
    assert!(w.app(mine).sys("diary").contains(" notes:6"), "{}", w.app(mine).sys("diary"));
}

// ---- the Sentinel (system/sentinel): the process that decides ----

use crate::open::policy::port::{set_fault, Fault};

#[test]
fn with_no_valid_answer_from_the_sentinel_everything_is_refused() {
    for fault in [Fault::Unreachable, Fault::CorruptRequest, Fault::ZeroReply, Fault::OnesReply, Fault::StaleReply] {
        let (mut w, probe) = phone();
        assert_eq!(w.app(probe).write_file("/data/probe", b"before"), Ok(()));
        set_fault(fault);
        let mut p = w.app(probe);
        // Its own file, a new one, /tmp, a device, a socket, a sys command: nothing is allowed.
        assert!(p.read_file("/data/probe").is_err(), "{fault:?}: read its own file");
        assert!(p.write_file("/data/probe.new", b"x").is_err(), "{fault:?}: made a file");
        assert!(p.write_file("/tmp/anything", b"x").is_err(), "{fault:?}: wrote /tmp");
        assert!(p.unlink("/data/probe").is_err(), "{fault:?}: removed a file");
        assert!(p.socket(AF_INET, SOCK_STREAM).is_err(), "{fault:?}: a socket");
        assert!(p.open("/dev/violet/mic", O_RDONLY).is_err(), "{fault:?}: the microphone");
        assert_eq!(p.listdir("/data").unwrap_or_default(), Vec::<String>::new(), "{fault:?}: /data listed");
        assert_eq!(p.open("/dev/violet/sys", O_RDWR), Err(EACCES), "{fault:?}: sys commands");
        set_fault(Fault::None);
        // Nothing was made or removed while it could not be asked.
        assert_eq!(w.rt.fs.contents("/data/probe"), Some(&b"before"[..]), "{fault:?}");
        assert!(w.rt.fs.contents("/data/probe.new").is_none() && w.rt.fs.contents("/tmp/anything").is_none(), "{fault:?}");
        assert_eq!(w.app(probe).read_file("/data/probe"), Ok(b"before".to_vec()), "{fault:?}: answers again");
    }
}

#[test]
fn consent_answers_are_kept_sealed_and_an_edited_store_is_asked_again() {
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net\n");
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(true);
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok());
    // What /data holds is sealed text: not the app's name, not the answer.
    let stored = w.rt.fs.contents("/data/.grants").expect("the store is saved").to_vec();
    assert!(stored.starts_with(b"vss1."), "{:?}", String::from_utf8_lossy(&stored));
    assert!(!stored.windows(5).any(|x| x == b"notes"));
    // A restart (a new Sentinel) opens it.
    let (image, kept) = w.shutdown();
    let mut w = World::boot_with(image.clone(), kept.clone(), 2);
    let notes = w.open_app("notes");
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok(), "the kept answer");
    drop(w);
    // One character changed, or wave 2's plain text put in its place: no answers, the user is asked.
    let mut edited = stored.clone();
    let last = edited.len() - 2;
    edited[last] = if edited[last] == b'0' { b'1' } else { b'0' };
    for forged in [edited, b"notes\t1\t0\n".to_vec()] {
        let mut kept = kept.clone();
        for f in &mut kept.data {
            if f.0 == "/data/.grants" {
                f.1 = forged.clone();
            }
        }
        let mut w = World::boot_with(image.clone(), kept, 3);
        let notes = w.open_app("notes");
        assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN), "a store not sealed by the Sentinel was obeyed");
        assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    }
}

/// The Sentinel with no sealing key (no root key blob): consent still works
/// for the boot it was given in, the stored answers are never overwritten
/// with nothing, and nothing it could not seal is obeyed after a restart.
#[test]
fn a_sentinel_with_no_key_asks_every_boot_and_never_empties_the_store() {
    // A keyed boot leaves a sealed answer in /data.
    let mut w = World::boot(Image::new());
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net\n");
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(true);
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok());
    let sealed = w.rt.fs.contents("/data/.grants").expect("the store is saved").to_vec();
    assert!(sealed.starts_with(b"vss1."));
    let (image, kept) = w.shutdown();
    // Unkeyed: the store does not open, so the user is asked; the answer
    // holds for this boot; the sealed file is kept byte for byte.
    let mut w = World::boot_unkeyed(image.clone(), kept.clone(), 2);
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN), "an unopened store was obeyed");
    assert_eq!(w.mode(), crate::open::sysui::Mode::Prompt);
    w.answer_prompt(true);
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok(), "the answer holds for this boot");
    assert_eq!(w.rt.fs.contents("/data/.grants"), Some(&sealed[..]), "the store was rewritten unkeyed");
    let (image, kept2) = w.shutdown();
    // Keyed again: the original sealed answer comes back.
    let mut w = World::boot_with(image.clone(), kept2, 3);
    let notes = w.open_app("notes");
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok(), "the sealed answer was lost");
    drop(w);
    // An unkeyed first boot (empty /data): asked, allowed for the boot, and a
    // restart asks again; .grants is never a sealed store it could not make.
    let mut w = World::boot_unkeyed(image.clone(), Persisted::default(), 4);
    let prefs = w.open_app("settings");
    assert_eq!(w.app(prefs).sys("auto-internet off"), "ok");
    w.install("notes", "caps: net\n");
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN));
    w.answer_prompt(true);
    assert!(w.app(notes).socket(AF_INET, SOCK_STREAM).is_ok());
    assert!(!w.rt.fs.contents("/data/.grants").unwrap_or_default().starts_with(b"vss1."));
    let (image, kept) = w.shutdown();
    let mut w = World::boot_unkeyed(image, kept, 5);
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).socket(AF_INET, SOCK_STREAM), Err(EAGAIN), "an unsealed answer was kept");
}

#[test]
fn the_agents_model_needs_llm_and_the_users_yes() {
    // /dev/violet/agent (Sentinel decide.rs: capability `llm`): refused to an
    // app that does not declare it; an installed app that does asks the user.
    let mut w = World::boot(Image::new());
    w.install("notes", "caps: net\n");
    w.install("meals", "caps: llm\n");
    let notes = w.open_app("notes");
    assert_eq!(w.app(notes).open("/dev/violet/agent", O_RDWR), Err(EACCES), "not in its manifest");
    assert_eq!(w.app(notes).sys("consent llm"), "deny");
    let meals = w.open_app("meals");
    assert_eq!(w.app(meals).sys("consent llm"), "pending");
    assert!(w.logged("trusted ui: prompt") >= 1, "the user is asked\n{}", w.log());
    w.answer_prompt(true);
    assert_eq!(w.app(meals).sys("consent llm"), "allow");
    assert!(w.app(meals).open("/dev/violet/agent", O_RDWR).is_ok());
    // A no is kept: the app cannot reach the model.
    w.install("snaps", "caps: llm camera\n");
    let snaps = w.open_app("snaps");
    assert_eq!(w.app(snaps).sys("consent llm"), "pending");
    w.answer_prompt(false);
    assert_eq!(w.app(snaps).sys("consent llm"), "deny");
    assert_eq!(w.app(snaps).open("/dev/violet/agent", O_RDWR), Err(EACCES));
}

#[test]
fn revoking_mic_consent_immediately_stops_capture_and_drops_background_reason() {
    use crate::open::lifecycle::State;

    let mut w = World::boot(Image::new());
    w.install("voiceapp", "caps: mic\n");
    let app = w.open_app("voiceapp");
    assert_eq!(w.app(app).sys("consent mic"), "pending");
    w.settle();
    w.answer_prompt(true);
    let fd = w.app(app).open("/dev/violet/mic", O_RDONLY).expect("mic opened after consent");
    let buf = w.rt.apps[app].as_ref().unwrap().scratch;
    assert_eq!(w.app(app).syscall(3, [fd as u32, buf, 64, 0, 0, 0]), 0, "read succeeds while authorized");

    // Background execution stays Visible while mic is open and authorized.
    w.front(None);
    w.advance_secs(30);
    assert_eq!(w.state(app), State::Visible);

    // Revoking mic consent via shipped manifest::record_consent immediately fails
    // reads on the already-open fd with EACCES and drops the background reason.
    w.rt.record_consent("voiceapp", Cap::Mic, false);
    assert_eq!(w.app(app).syscall(3, [fd as u32, buf, 64, 0, 0, 0]), EACCES, "open mic fd fails immediately on revocation");
    assert_eq!(w.app(app).open("/dev/violet/mic", O_RDONLY), Err(EACCES));
    w.advance_secs(20);
    assert_eq!(w.state(app), State::Frozen, "revoked mic no longer holds background app alive");
}

#[test]
fn automatic_internet_only_answers_undecided_declared_network_access() {
    let mut w = World::boot(Image::new());
    let settings = w.open_app("settings");
    // Nothing chosen: an app that declares the Internet waits for a yes.
    assert_eq!(w.app(settings).sys("auto-internet"), "off");
    w.install("forecast", "caps: net\n");
    let app = w.open_app("forecast");
    assert_eq!(w.app(app).sys("consent net"), "pending");
    assert!(w.app(app).socket(AF_INET, SOCK_STREAM).is_err(), "no socket while the question stands");
    // Turned on in Settings, before this version or now: kept across a restart.
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet on"), "ok");
    let mut w = w.reboot();
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet"), "on");
    let app = w.open_app("forecast");
    assert_eq!(w.app(app).sys("auto-internet off"), "error not allowed (needs system)");
    assert_eq!(w.app(app).sys("consent net"), "allow");
    assert!(w.app(app).socket(AF_INET, SOCK_STREAM).is_ok());
    assert_eq!(w.app(app).sys("consent mic"), "deny");
    assert_eq!(w.app(settings).sys("auto-internet off"), "ok");
    assert_eq!(w.app(app).sys("consent net"), "pending");
    w.answer_prompt(false);
    let mut w = w.reboot();
    let settings = w.open_app("settings");
    assert_eq!(w.app(settings).sys("auto-internet"), "off");
    assert_eq!(w.app(settings).sys("auto-internet on"), "ok");
    let app = w.open_app("forecast");
    assert_eq!(w.app(app).sys("consent net"), "deny");
    assert_eq!(w.app(app).socket(AF_INET, SOCK_STREAM), Err(EACCES));
}

/// runtime/open/confine.rs: what Ladybird's video decoder does before it reads a website's bytes.
#[test]
fn a_confined_process_has_only_its_memory() {
    use crate::open::confine::{keeps, permits, Held};
    let mut w = World::boot(Image::new().app("probe", "caps: net"));
    let i = w.open_app("probe");
    let mut p = w.app(i);
    p.write_file("/data/probe", b"mine").unwrap();
    // A file where a pipe belongs: it may not (nothing changed).
    let low = p.open("/data/probe", O_RDWR).unwrap();
    assert_eq!(low, 0);
    assert_eq!(p.sys("confine"), "error holds more than pipes");
    assert_eq!(p.read(low, 9).unwrap(), b"mine");
    // Descriptors past 2 are closed, whatever they are.
    for _ in 0..3 {
        p.open("/dev/violet/sys", O_RDWR).unwrap();
    }
    let kept = p.open("/data/probe", O_RDWR).unwrap();
    let net = p.socket(AF_INET, SOCK_STREAM).unwrap();
    assert!(kept > 2 && net > 2);
    for fd in 0..3 {
        p.close(fd).unwrap();
    }
    let sys = p.open("/dev/violet/sys", O_RDWR).unwrap();
    p.write(sys, b"confine\n").unwrap();
    assert_eq!(p.read(sys, 64).unwrap(), b"ok\n");
    assert_eq!(p.read(kept, 9), Err(EBADF));
    assert_eq!(p.write(net, b"x"), Err(EBADF));

    // Its own files, the network its manifest names, other processes: all refused.
    assert_eq!(p.open("/data/probe", 0), Err(EPERM));
    assert_eq!(p.open("/dev/violet/sys", O_RDWR), Err(EPERM));
    assert_eq!(p.socket(AF_INET, SOCK_STREAM), Err(EPERM));
    assert_eq!(p.stat("/data/probe"), Err(EPERM));
    assert_eq!(p.unlink("/data/probe"), Err(EPERM));
    let me = p.pid();
    assert_eq!(p.kill(1, 9), Err(EPERM));
    assert_eq!(p.kill(me as i32, 9), Err(EPERM));
    // The descriptor it asked through says nothing more.
    p.write(sys, b"get city\n").unwrap();
    assert_eq!(p.read(sys, 64).unwrap(), b"error confined\n");
    // Memory of its own, never code and never a file's.
    let m = p.mmap(0, 4096, 3, 0x22, -1).unwrap();
    assert_eq!(p.mprotect(m, 4096, 1), Ok(0));
    assert_eq!(p.mprotect(m, 4096, 5), Err(EPERM));
    assert_eq!(p.mmap(0, 4096, 5, 0x22, -1), Err(EPERM));
    assert_eq!(p.mmap(0, 4096, 1, 2, 0), Err(EPERM));

    // Through the 64-bit table: openat, socket, execve, ioctl, sendmsg, a process, io_uring, ptrace.
    for n in [56, 198, 221, 29, 211, 425, 117] {
        let r = p.syscall64(n, [0; 6]);
        assert!(r == i64::from(EPERM) || r == -38, "AArch64 call {n}: {r}");
    }
    // Of every number there is, only what is listed; a thread, never a process.
    let listed = (0..1024).filter(|n| permits(*n, &[0; 6], 7)).count();
    assert_eq!(listed, 35, "what a confined process may call changed: is it meant to?");
    for refused in [2, 5, 11, 37, 54, 63, 114, 190, 221, 270, 281, 283, 290, 296, 297, 298, 322, 356, 358, 385, 387, 435] {
        assert!(!permits(refused, &[7; 6], 7), "{refused}");
    }
    assert!(permits(120, &[0x7d0f00, 0, 0, 0, 0, 0], 7), "pthread_create");
    assert!(!permits(120, &[0x4111, 0, 0, 0, 0, 0], 7), "posix_spawn");
    assert!(permits(268, &[7, 8, 6, 0, 0, 0], 7) && !permits(268, &[9, 9, 6, 0, 0, 0], 7));
    assert_eq!(keeps([(0, Held::Plain), (1, Held::Plain), (2, Held::Plain), (3, Held::Plain), (4, Held::Other), (5, Held::Sys)].into_iter()), Some(vec![0, 1, 2, 5]));
    assert_eq!(keeps([(1, Held::Other)].into_iter()), None);
}
