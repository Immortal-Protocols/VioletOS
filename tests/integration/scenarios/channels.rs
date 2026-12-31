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
