//! The ways between apps (runtime/open/channels.rs): the list against what
//! the image's manifests name, and what the gates without a rule let pass.
use crate::open::channels::{self, Channel};
use crate::open::policy::{path_rule, Origin, Profile};

/// Every name an app of the image reserves in /tmp or shares in /data is
/// one of the two file channels made for it, and the Sentinel gives that
/// app the file.
#[test]
fn every_name_a_manifest_shares_is_on_the_list() {
    let apps = std::path::Path::new(file!()).ancestors().nth(4).unwrap().join("apps/open");
    let (mut tmp, mut data) = (0, 0);
    for dir in std::fs::read_dir(apps).unwrap().filter_map(|e| Some(e.ok()?.path())) {
        let Ok(text) = std::fs::read_to_string(dir.join("manifest.txt")) else { continue };
        let owner = dir.file_name().unwrap().to_str().unwrap();
        let p = Profile::parse(&text, Origin::Image);
        let names = |key: &str| -> Vec<&str> {
            text.lines().filter_map(|l| l.split('#').next()?.split_once(':')).filter(|(k, _)| k.trim() == key).flat_map(|(_, r)| r.split_whitespace()).collect()
        };
        for (key, root, channel, count) in [("tmp", "/tmp", Channel::TmpReserved, &mut tmp), ("data", "/data", Channel::DataShared, &mut data)] {
            for name in names(key) {
                let path = format!("{root}/{name}");
                assert_eq!(channels::of_path(&path), Some(channel), "{owner}: {path}");
                assert!(channels::file(path_rule(owner, &p, &path, true)).is_ok(), "{owner}: {path}");
                *count += 1;
            }
        }
    }
    assert!(tmp > 20 && data > 5, "{tmp} {data}");
}

/// Descriptors between apps, as far as the host can say it. The stand-in
/// dispatch has no socketpair and no SCM_RIGHTS (sockets.rs is not built
/// here), so this pins the two halves the shipped code decides: which
/// app a started program is (manifest.rs `exec_identity`, which the
/// host's `start` by a caller runs as execve does), and that neither the
/// descriptors kept across that start nor one passed afterwards is asked
/// about. A program Home starts is the other app, with what Home left
/// open in it; a program a plain app starts stays that app.
#[test]
fn descriptors_cross_to_another_app_only_as_0_1_and_2() {
    use crate::open::channels::Party;
    use crate::world::*;
    let mut w = World::boot(Image::new().app("notes", "").app("music", ""));
    let home = w.rt.home.unwrap();
    let notes = w.open_app("notes");
    let owner = |w: &World, i: usize| w.rt.apps[i].as_ref().unwrap().owner.clone();
    let pid = |w: &World, i: usize| w.rt.apps[i].as_ref().unwrap().pid;
    // By a core app: the owner changes.
    let started = w.start("/apps/music", Some(home)).unwrap();
    assert_eq!((owner(&w, home).as_str(), owner(&w, started).as_str()), ("home", "music"));
    let (from, to) = (owner(&w, home), owner(&w, started));
    let (from, to) = (Party { owner: &from, pid: pid(&w, home) }, Party { owner: &to, pid: pid(&w, started) });
    assert!(channels::exec_inherit(from, to, 2).is_some() && channels::exec_inherit(from, to, 3).is_none());
    assert!(channels::exec_inherit(from, from, 3).is_some());
    // What either then sends the other over a socketpair it kept.
    let _: channels::Permit = channels::passed_descriptor_unchecked(from);
    let _: channels::Permit = channels::passed_descriptor_unchecked(to);
    // By a plain app: it stays the caller's app, so nothing crosses.
    let kept = w.start("/apps/music", Some(notes)).unwrap();
    assert_eq!(owner(&w, kept), "notes");
}
