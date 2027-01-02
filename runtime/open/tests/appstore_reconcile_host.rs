//! Host unit tests for Phase 2 Open Runtime app reconciliation & in-place updates
//! (`runtime/open/{appstore.rs, fs.rs}`):
//! 1. `Store::load` reconciles superseded `APPSTORE` entries (single ELF and VBDL1 bundle)
//!    when a built-in image app arrives at `/apps/<name>` via OTA without shadowing or
//!    stripping `/apps/.home`.
//! 2. `Store::remove` un-shadows built-in `/apps/<name>` via `Fs::unshadow` without hiding it.
//! 3. `Store::update_app`, `push_bundle_finish_verified`, and `abort_bundle_upload` enforce
//!    collision, alignment, and full-stream SHA-256 verification invariants.
#![allow(dead_code, unused_imports, unused_macros)]
extern crate alloc;

#[macro_export]
macro_rules! log {
    ($($arg:tt)*) => {{
        let _ = core::format_args!($($arg)*);
    }};
}

mod syscall {
    pub const ENOENT: i32 = -2;
    pub const EEXIST: i32 = -17;
    pub const ENOTDIR: i32 = -20;
    pub const EISDIR: i32 = -21;
    pub const ENOTEMPTY: i32 = -39;
}

mod sys {
    pub fn now_ns() -> u64 {
        0
    }
}

mod memory {
    pub mod pagein {
        pub fn forget(_prefix: &str) {}
    }
}

#[path = "../../../system/sentinel/common.rs"]
mod wire;

mod policy {
    pub use super::wire::{AccessMode, Action, AppId,declared_caps, CAPS, PRIVILEGED, MANIFEST_MAX, envelope, image_manifest, owns_data, shared_by_image, split_manifest, STAGED};
}

#[path = "../../../system/sentinel/engine.rs"]
mod capability_engine;
#[path = "../shield.rs"]
mod shield;
#[path = "../loopback.rs"]
mod loopback;

#[path = "../sort.rs"]
mod sort;
#[path = "../inflate.rs"]
mod inflate;
#[path = "../small.rs"]
mod small;
#[path = "../twin.rs"]
mod twin;
#[path = "../fs.rs"]
mod fs;
#[path = "../bundle.rs"]
mod bundle;
#[path = "../abi.rs"]
mod abi;
#[path = "../appstore.rs"]
mod appstore;

pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h = bundle::Sha256::new();
    h.update(data);
    h.finish()
}

/// New-format CPIO archive containing minimal directories & image files.
fn build_cpio(files: &[(&str, &[u8], u32)]) -> Vec<u8> {
    let mut out = Vec::new();
    let push_entry = |out: &mut Vec<u8>, ino: u32, name: &str, mode: u32, data: &[u8]| {
        let namesize = name.len() + 1;
        let hdr = format!(
            "070701{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}{:08x}",
            ino,
            mode,
            0u32,
            0u32,
            1u32,
            0u32,
            data.len() as u32,
            0u32,
            0u32,
            0u32,
            0u32,
            namesize as u32,
            0u32,
        );
        out.extend_from_slice(hdr.as_bytes());
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        while out.len() % 4 != 0 {
            out.push(0);
        }
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    };
    for (idx, &(path, data, mode)) in files.iter().enumerate() {
        push_entry(&mut out, (idx + 1) as u32, path, mode, data);
    }
    push_entry(&mut out, (files.len() + 1) as u32, "TRAILER!!!", 0, &[]);
    while out.len() % 512 != 0 {
        out.push(0);
    }
    out
}

fn leaked_cpio(files: &[(&str, &[u8], u32)]) -> &'static [u8] {
    Box::leak(build_cpio(files).into_boxed_slice())
}

struct HostMedium {
    sectors: Vec<[u8; 512]>,
    sealed_gen: Option<u32>,
    sealed_digest: [u8; 32],
    sealed_tag: [u8; 32],
    write_budget: Option<usize>,
    refuse_check: bool,
    fail_read: Option<u32>,
    /// The most sectors that were asked for at once.
    largest: u32,
}

impl HostMedium {
    fn new(sector_count: usize) -> Self {
        Self {
            sectors: vec![[0u8; 512]; sector_count],
            sealed_gen: None,
            sealed_digest: [0u8; 32],
            sealed_tag: [0u8; 32],
            write_budget: None,
            refuse_check: false,
            fail_read: None,
            largest: 0,
        }
    }

    fn tag_for(generation: u32, digest: &[u8; 32]) -> [u8; 32] {
        let mut h = bundle::Sha256::new();
        h.update(b"TEST_SEAL_KEY");
        h.update(&generation.to_le_bytes());
        h.update(digest);
        h.finish()
    }
}

impl appstore::Medium for HostMedium {
    fn sectors(&mut self) -> u32 {
        self.sectors.len() as u32
    }
    fn read(&mut self, first: u32, count: u32, out: &mut Vec<u8>) -> bool {
        let Some(end) = first.checked_add(count) else { return false };
        if end as usize > self.sectors.len() || self.fail_read.is_some_and(|at| (first..end).contains(&at)) {
            return false;
        }
        for s in &self.sectors[first as usize..end as usize] {
            out.extend_from_slice(s);
        }
        self.largest = self.largest.max(count);
        true
    }
    fn write(&mut self, first: u32, data: &[u8]) -> bool {
        if let Some(left) = &mut self.write_budget {
            if *left == 0 { return false; }
            *left -= 1;
        }
        for (i, chunk) in data.chunks(512).enumerate() {
            let Some(sec) = self.sectors.get_mut(first as usize + i) else { return false };
            sec.fill(0);
            sec[..chunk.len()].copy_from_slice(chunk);
        }
        true
    }
    fn flush(&mut self) -> bool {
        true
    }
    fn seal(&mut self, generation: u32, digest: &[u8; 32]) -> Option<[u8; 32]> {
        if self.sealed_gen.is_some_and(|g| generation <= g) { return None; }
        Some(Self::tag_for(generation, digest))
    }
    fn check(&mut self, generation: u32, digest: &[u8; 32], tag: Option<&[u8; 32]>) -> Option<(u64, u32, bool)> {
        if self.refuse_check { return None; }
        let verdict = match tag {
            Some(tag) if tag != &Self::tag_for(generation, digest) => appstore::CHECK_BAD,
            _ if self.sealed_gen.is_some_and(|g| generation < g) => appstore::CHECK_STALE,
            Some(tag) => {
                self.sealed_gen = Some(generation);
                self.sealed_digest = *digest;
                self.sealed_tag = *tag;
                appstore::CHECK_OK
            },
            None if self.sealed_gen.is_none() => appstore::CHECK_FIRST,
            None if self.sealed_gen.is_some_and(|g| generation < g) => appstore::CHECK_STALE,
            None => appstore::CHECK_NEWER,
        };
        Some((verdict, self.sealed_gen.unwrap_or(0), self.sealed_gen.is_some()))
    }
}

fn hex_lower(digest: &[u8; 32]) -> String {
    let mut s = String::with_capacity(64);
    for b in digest {
        use core::fmt::Write;
        let _ = write!(&mut s, "{b:02x}");
    }
    s
}

fn wrapped(body: &[u8]) -> Vec<u8> {
    bundle::encode("bin/app", "", &[("bin/app", 0o755, body)]).unwrap()
}

fn mounted(fs: &fs::Fs, medium: &mut HostMedium, name: &str) -> Vec<u8> {
    let file = fs.bundle_file(&format!("/apps/{name}/bin/app")).unwrap();
    appstore::read_bundle_slice(medium, file, 0, file.len as usize).unwrap()
}

#[test]
fn ota_reconciles_superseded_elf_and_preserves_builtin_and_home_titles() {
    let mut medium = HostMedium::new(2048);

    // Boot 1 (trimmed image without notes): user installs `notes` from Store.
    let img_v1 = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/.home", b"store\tStore\n", 0o100644),
        ("apps/.manifests", b"@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs1 = fs::Fs::new(img_v1);
    let mut store1 = appstore::Store::load(&mut fs1, &mut medium);
    let old_notes = wrapped(b"\x7fELF old-store-notes");
    let d1 = sha256(&old_notes);
    *fs1.writable(&format!("/tmp/get-{}", hex_lower(&d1)), true, true, 0).unwrap() = old_notes.clone();
    assert_eq!(store1.add_app(&mut fs1, &mut medium, "notes", "Notes", &hex_lower(&d1), "/tmp", 1), Ok(true));
    assert_eq!(mounted(&fs1, &mut medium, "notes"), b"\x7fELF old-store-notes");

    // Boot 2 (OTA restores built-in `notes`): Store::load must drop APPSTORE's `notes`,
    // avoid shadowing built-in `/apps/notes`, and keep `/apps/.home` clean with `notes\tNotes`.
    let builtin_notes = b"\x7fELF builtin-ota-notes";
    let img_v2 = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/notes", builtin_notes, 0o100755),
        ("apps/.home", b"notes\tNotes\nstore\tStore\n", 0o100644),
        ("apps/.manifests", b"@notes\ncaps:\n@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs2 = fs::Fs::new(img_v2);
    let store2 = appstore::Store::load(&mut fs2, &mut medium);
    assert!(store2.entries.is_empty(), "superseded entry should be reclaimed: {:?}", store2.list());
    assert_eq!(fs2.contents("/apps/notes"), Some(&builtin_notes[..]));
    assert!(!fs2.from_layer("/apps/notes"));
    assert_eq!(fs2.contents("/apps/.home"), Some(&b"notes\tNotes\nstore\tStore\n"[..]));

    // Subsequent boot after reclamation stays sealed and clean.
    let mut fs3 = fs::Fs::new(img_v2);
    let store3 = appstore::Store::load(&mut fs3, &mut medium);
    assert!(store3.entries.is_empty());
    assert_eq!(fs3.contents("/apps/notes"), Some(&builtin_notes[..]));
}

#[test]
fn ota_reconciles_superseded_bundle_without_mounting_or_pending_verification() {
    let mut medium = HostMedium::new(4096);
    let img_v1 = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/.home", b"store\tStore\n", 0o100644),
        ("apps/.manifests", b"@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs1 = fs::Fs::new(img_v1);
    let mut store1 = appstore::Store::load(&mut fs1, &mut medium);
    let raw_bundle = bundle::encode("bin/ladybird", "net\n", &[
        ("bin/ladybird", 0o755, b"\x7fELF store-ladybird"),
        ("lib/libweb.so", 0o644, &[0x5a; 4096]),
    ])
    .unwrap();
    let digest = sha256(&raw_bundle);
    assert_eq!(store1.push_bundle_chunk(&mut fs1, &mut medium, "ladybird", "Browser", 0, &raw_bundle, 1), Ok(false));
    assert_eq!(
        store1.push_bundle_finish_verified(&mut fs1, &mut medium, "ladybird", raw_bundle.len() as u32, digest, 1),
        Ok(())
    );
    assert_eq!(fs1.resolve_app_entry("/apps/ladybird"), Some("/apps/ladybird/bin/ladybird"));

    // OTA introduces built-in `/apps/ladybird`.
    let builtin = b"\x7fELF builtin-ladybird";
    let img_v2 = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/ladybird", builtin, 0o100755),
        ("apps/.home", b"ladybird\tLadybird\nstore\tStore\n", 0o100644),
        ("apps/.manifests", b"@ladybird\ncaps: net\n@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs2 = fs::Fs::new(img_v2);
    let store2 = appstore::Store::load(&mut fs2, &mut medium);
    assert!(store2.entries.is_empty());
    assert!(!store2.verifying());
    assert!(fs2.bundle_file("/apps/ladybird/bin/ladybird").is_none());
    assert_eq!(fs2.contents("/apps/ladybird"), Some(&builtin[..]));
    assert_eq!(fs2.contents("/apps/.home"), Some(&b"ladybird\tLadybird\nstore\tStore\n"[..]));
}

#[test]
fn preview_checks_capacity_before_reading_and_rechecks_after_an_intervening_install() {
    use appstore::InstallError;
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/store", b"builtin", 0o100755)]);
    let payload = bundle::encode("notes", "", &[("notes", 0o755, b"test")]).unwrap();
    let len = payload.len() as u32;
    let mut fs = fs::Fs::new(image);
    // Enough for two payloads but only one hash table.
    let mut medium = HostMedium::new(8 + 2 * payload.len().div_ceil(512) + 1);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    for invalid in [0, 63, bundle::MAX_BUNDLE + 1] {
        assert!(matches!(store.preflight_bundle(&fs, "notes", invalid), Err(InstallError::Invalid(_))));
    }
    assert!(matches!(store.preflight_bundle(&fs, "store", len), Err(InstallError::Invalid(_))));
    assert!(matches!(appstore::Store::default().preflight_bundle(&fs, "notes", len), Err(InstallError::Unavailable(_))));
    assert_eq!(store.preflight_bundle(&fs, "notes", len), Ok(()));
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "notes", "Notes", 0, &payload, 1, None, len + 1), Err("bundle length mismatch"));

    // Another installer wins the race. A second request cannot evict it.
    assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "other", "Other", 0, &payload, 1), Ok(false));
    assert_eq!(store.preflight_bundle(&fs, "notes", len), Err(InstallError::Busy));
    assert_eq!(store.preflight_bundle(&fs, "other", len), Err(InstallError::Busy));
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "notes", "Notes", 0, &payload, 1, None, len), Err("bundle transfer in progress"));
    store.abort_preview_upload();
    store.push_bundle_finish_verified(&mut fs, &mut medium, "other", len, sha256(&payload), 1).unwrap();

    let disk = medium.sectors.clone();
    assert_eq!(store.preflight_bundle(&fs, "other", len),
               Err(InstallError::Space { part: "directory hash table", needed: 1, largest: 0, free: 0 }));
    assert!(store.install_bundle_stream(&mut fs, &mut medium, "other", "Update", 2, len, |_| panic!("read before capacity check")).is_err());
    assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "notes", "Notes", 0, &payload, 2), Err("insufficient app storage"));
    assert_eq!(medium.sectors, disk);
    assert_eq!(fs.resolve_app_entry("/apps/other"), Some("/apps/other/notes"));

    // One more sector exactly fits the new table and the update survives reboot.
    medium.sectors.push([0; 512]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert_eq!(store.preflight_bundle(&fs, "other", len), Ok(()));
    let split = 512;
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "other", "Updated", 0, &payload[..split], 3, None, len), Ok(false));
    store.abort_bundle_upload("other"); // A competing Store abort cannot cancel Preview.
    assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "other", "Other", 0, &payload, 3), Err("bundle transfer in progress"));
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "other", "Updated", split as u32, &payload[split..], 3, None, len), Ok(false));
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "other", "Updated", len, &[], 3, Some(sha256(&payload)), len), Ok(true));
    let mut fs = fs::Fs::new(image);
    let store = appstore::Store::load(&mut fs, &mut medium);
    assert_eq!(store.entries[0].title, "Updated");
}

#[test]
fn preview_refuses_a_github_bound_app_before_upload() {
    let (mut medium, mut fs, mut store) = plain(4096);
    let body = b"VVT1\x01\0\0\0\0\0\0\0\0\0\0\0";
    store.accept_verdicts(&mut medium, body, b"fixture", |bytes, sig| bytes == body && sig == b"fixture").unwrap();
    // Even without a protected app, the next directory must preserve the verdicts.
    let free = store.room().1 as u32;
    assert!(matches!(store.preflight_bundle(&fs, "notes", free),
                     Err(appstore::InstallError::Space { part: "protected release metadata", .. })));

    let payload = bundle::encode("notes", "", &[("notes", 0o755, b"test")]).unwrap();
    let len = payload.len() as u32;
    assert_eq!(store.preflight_bundle(&fs, "notes", len), Ok(()));

    // Store binds the name after BEGIN but before the first Preview chunk.
    store.push_bundle_chunk(&mut fs, &mut medium, "notes", "Notes", 0, &payload, 1).unwrap();
    let digest = sha256(&payload);
    store.finish_github(&mut fs, &mut medium, "notes", len, digest, 12, 34, digest, [0; 32], 1).unwrap();
    let reason = "different install origin, remove first";
    assert_eq!(store.push_preview_bundle(&mut fs, &mut medium, "notes", "Notes", 0, &payload, 2, None, len), Err(reason));
    assert_eq!(store.preflight_bundle(&fs, "notes", len), Err(appstore::InstallError::Invalid(reason)));

    // A local install rewrites the directory. The GitHub binding must survive that commit and a restart.
    put(&mut store, &mut fs, &mut medium, "tide", b"\x7fELF tide").unwrap();
    let mut reboot = fs::Fs::new(leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"store\tStore\n", 0o100644)]));
    let reopened = appstore::Store::load(&mut reboot, &mut medium);
    assert!(reopened.has("tide"));
    assert_eq!(reopened.preflight_bundle(&reboot, "notes", len), Err(appstore::InstallError::Invalid(reason)));
}

#[test]
fn deleting_a_bundle_from_full_store_frees_a_durable_slot() {
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    let mut medium = HostMedium::new(4096);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    let notes = bundle::encode("notes", "", &[("notes", 0o755, b"\x7fELF notes")]).unwrap();
    let digest = sha256(&notes);
    assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "notes", "Notes", 0, &notes, 1), Ok(false));
    assert_eq!(store.push_bundle_finish_verified(&mut fs, &mut medium, "notes", notes.len() as u32, digest, 1), Ok(()));
    let program = wrapped(b"\x7fELF game");
    let hash = hex_lower(&sha256(&program));
    let staged = format!("/tmp/get-{hash}");
    for n in 0..30 {
        *fs.writable(&staged, true, true, 0).unwrap() = program.clone();
        assert_eq!(store.add_app(&mut fs, &mut medium, &format!("game{n}"), "Game", &hash, "/tmp", 1), Ok(true));
    }
    assert_eq!(store.entries.len(), 31);
    assert_eq!(store.preflight_bundle(&fs, "dots", 8192), Err(appstore::InstallError::Slots));
    assert_eq!(store.preflight_bundle(&fs, "notes", 8192), Ok(()));
    *fs.writable(&staged, true, true, 0).unwrap() = program.clone();
    assert_eq!(store.add_app(&mut fs, &mut medium, "dots", "Dots", &hash, "/tmp", 1), Err("too many installed apps"));
    assert_eq!(store.remove(&mut fs, &mut medium, "notes"), Ok(()));
    assert_eq!(store.entries.len(), 30);
    assert!(fs.stat("/apps/notes").is_none());
    assert_eq!(store.add_app(&mut fs, &mut medium, "dots", "Dots", &hash, "/tmp", 2), Ok(true));

    let mut rebooted_fs = fs::Fs::new(image);
    let rebooted_store = appstore::Store::load(&mut rebooted_fs, &mut medium);
    assert_eq!(rebooted_store.entries.len(), 31);
    assert!(!rebooted_store.entries.iter().any(|e| e.name == "notes"));
    assert!(rebooted_fs.stat("/apps/notes").is_none());
    assert_eq!(mounted(&rebooted_fs, &mut medium, "dots"), b"\x7fELF game");
}

#[test]
fn remove_unshadows_image_app_via_unshadow_and_never_hides_it() {
    let mut medium = HostMedium::new(2048);
    let builtin_compass = b"\x7fELF builtin-compass";
    let img_only_store = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/.home", b"store\tStore\n", 0o100644),
        ("apps/.manifests", b"@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs1 = fs::Fs::new(img_only_store);
    let mut store = appstore::Store::load(&mut fs1, &mut medium);
    let store_compass = wrapped(b"\x7fELF store-compass");
    let d = sha256(&store_compass);
    *fs1.writable(&format!("/tmp/get-{}", hex_lower(&d)), true, true, 0).unwrap() = store_compass;
    assert_eq!(store.add_app(&mut fs1, &mut medium, "compass", "Compass", &hex_lower(&d), "/tmp", 1), Ok(true));

    // Attach to image Fs containing built-in `/apps/compass` plus a legacy shadow in `layer`.
    let img_with_compass = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/compass", builtin_compass, 0o100755),
        ("apps/.home", b"compass\tCompass\nstore\tStore\n", 0o100644),
        ("apps/.manifests", b"@compass\ncaps: location\n@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs_shadowed = fs::Fs::new(img_with_compass);
    *fs_shadowed.writable("/apps/compass", true, true, 0o100755).unwrap() = b"\x7fELF shadow".to_vec();
    assert_eq!(store.remove(&mut fs_shadowed, &mut medium, "compass"), Ok(()));
    assert_eq!(fs_shadowed.contents("/apps/compass"), Some(&builtin_compass[..]));
    assert!(!fs_shadowed.from_layer("/apps/compass"));
    assert_eq!(fs_shadowed.contents("/apps/.home"), Some(&b"compass\tCompass\nstore\tStore\n"[..]));

    // Built-in apps cannot be overwritten via add_app, update_app, or chunked bundles.
    let d_new = sha256(b"replacement");
    *fs_shadowed.writable(&format!("/tmp/get-{}", hex_lower(&d_new)), true, true, 0).unwrap() = b"replacement".to_vec();
    assert_eq!(store.add_app(&mut fs_shadowed, &mut medium, "compass", "Compass", &hex_lower(&d_new), "/tmp", 2), Err("name already in use"));
    assert_eq!(store.update_app(&mut fs_shadowed, &mut medium, "compass", "Compass", &hex_lower(&d_new), "/tmp", 2), Err("name already in use"));
}

#[test]
fn update_app_and_verified_chunked_bundle_replace_in_place_and_abort_cleanly() {
    let mut medium = HostMedium::new(4096);
    let img = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/.home", b"store\tStore\n", 0o100644),
        ("apps/.manifests", b"@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs = fs::Fs::new(img);
    let mut store = appstore::Store::load(&mut fs, &mut medium);

    let v1 = wrapped(b"\x7fELF kino-v1");
    let d1 = sha256(&v1);
    *fs.writable(&format!("/tmp/get-{}", hex_lower(&d1)), true, true, 0).unwrap() = v1.clone();
    assert_eq!(store.add_app(&mut fs, &mut medium, "kino", "Kino", &hex_lower(&d1), "/tmp", 1), Ok(true));

    let v2 = wrapped(b"\x7fELF kino-v2");
    let d2 = sha256(&v2);
    *fs.writable(&format!("/tmp/get-{}", hex_lower(&d2)), true, true, 0).unwrap() = v2.clone();
    assert_eq!(store.add_app(&mut fs, &mut medium, "kino", "Kino", &hex_lower(&d2), "/tmp", 2), Err("remove existing version first"));
    assert_eq!(store.update_app(&mut fs, &mut medium, "kino", "Kino 2", &hex_lower(&d2), "/tmp", 2), Ok(true));
    assert_eq!(mounted(&fs, &mut medium, "kino"), b"\x7fELF kino-v2");
    let home = core::str::from_utf8(fs.contents("/apps/.home").unwrap()).unwrap();
    assert_eq!(home.matches("kino\t").count(), 1);
    assert!(home.contains("kino\tKino 2\n"));

    // Non-final chunk not divisible by 512 is refused cleanly.
    let big_bundle = bundle::encode("bin/kino", "net\n", &[
        ("bin/kino", 0o755, b"\x7fELF kino-bundle"),
        ("share/data.bin", 0o644, &[0x33; 2000]),
    ])
    .unwrap();
    assert_eq!(
        store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino 3", 0, &big_bundle[..1000], 3),
        Err("bundle chunk unaligned")
    );
    store.abort_bundle_upload("kino");

    // 512-byte-aligned streaming with wrong digest fails without committing, then succeeds with right digest.
    let split = 512;
    assert_eq!(
        store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino 3", 0, &big_bundle[..split], 4),
        Ok(false)
    );
    assert_eq!(
        store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino 3", split as u32, &big_bundle[split..], 4),
        Ok(false)
    );
    assert_eq!(
        store.push_bundle_finish_verified(&mut fs, &mut medium, "kino", big_bundle.len() as u32, [0xff; 32], 4),
        Err("download changed")
    );
    assert_eq!(mounted(&fs, &mut medium, "kino"), b"\x7fELF kino-v2", "failed verification leaves v2 intact");

    let good_sha = sha256(&big_bundle);
    assert_eq!(
        store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino 3", 0, &big_bundle[..split], 5),
        Ok(false)
    );
    assert_eq!(
        store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino 3", split as u32, &big_bundle[split..], 5),
        Ok(false)
    );
    assert_eq!(
        store.push_bundle_finish_verified(&mut fs, &mut medium, "kino", big_bundle.len() as u32, good_sha, 5),
        Ok(())
    );
    assert_eq!(fs.resolve_app_entry("/apps/kino"), Some("/apps/kino/bin/kino"));
    assert_eq!(store.remove(&mut fs, &mut medium, "kino"), Ok(()));
    assert_eq!(fs.resolve_app_entry("/apps/kino"), None);
}

#[test]
fn protected_release_approval_is_bound_to_the_stage_and_directory_survives_cut() {
    let mut medium = HostMedium::new(4096);
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    fn stage(store: &mut appstore::Store, fs: &mut fs::Fs, medium: &mut HostMedium, version: u32) -> (appstore::Provenance, u32, [u8; 32]) {
        let program = [version as u8; 512];
        let bundle = bundle::encode_with("bin/chat", "caps: net\n", &[("bin/chat", 0o755, &program)], true).unwrap();
        for (i, chunk) in bundle.chunks(65536).enumerate() {
            assert_eq!(store.push_bundle_chunk(fs, medium, "chat", "Chat", (i * 65536) as u32, chunk, 0), Ok(false));
        }
        let provenance = appstore::Provenance { publisher: 456, repository: 123, release: version.into(), version: [0, 0, version], commit: [version as u8; 20],
            artifact: sha256(&bundle), slots: vec!["account".into(), "messages".into()] };
        (provenance, bundle.len() as u32, sha256(&program))
    }
    // A provisioned store needs its first refresh before a protected install.
    let body = b"VVT1\x01\0\0\0\0\0\0\0\0\0\0\0";
    store.accept_verdicts(&mut medium, body, b"fixture", |bytes, sig| bytes == body && sig == b"fixture").unwrap();
    let (p1, len1, d1) = stage(&mut store, &mut fs, &mut medium, 1);
    let initial = store.prepare_release(&fs, &mut medium, "chat", len1, p1, [0; 32]).unwrap();
    assert!(!initial.requires_migration_approval());
    store.commit_release(&mut fs, &mut medium, initial, 1).unwrap();
    assert_eq!(store.previous_credential("chat", &d1, "account"), None);
    assert_eq!(store.preflight_bundle(&fs, "chat", len1), Err(appstore::InstallError::Protected));

    // The VAPPS1 directory has one normal app and one reserved VGZ1 package,
    // and the old reader sees the exact legacy table length.
    let directory = (0..2).map(|copy| &medium.sectors[copy * 4])
        .find(|raw| u32::from_le_bytes(raw[8..12].try_into().unwrap()) == medium.sealed_gen.unwrap()).unwrap();
    assert_eq!(&directory[..8], b"VAPPS1\0\0");
    assert_eq!(u32::from_le_bytes(directory[24..28].try_into().unwrap()), 64);
    assert_eq!(&directory[96..115], b".protected-releases");
    assert!(!store.list().contains(".protected-releases"));
    // What Settings shows as free is what the list says, of the place without its directory.
    let (all, free) = store.room();
    assert!(free < all && store.list().ends_with(&format!(".free\t{free}\t\n")));
    let bundle_sector = u32::from_le_bytes(directory[80..84].try_into().unwrap());
    let records_sector = u32::from_le_bytes(directory[144..148].try_into().unwrap());
    assert_eq!(&medium.sectors[records_sector as usize][..4], b"VGZ1");

    // Failure reading either the directory or the protected metadata must
    // preserve flash, refuse writes, and recover when the I/O works again.
    for sector in [0, 4, records_sector] {
        medium.fail_read = Some(sector);
        let mut recovery_fs = fs::Fs::new(image);
        let mut recovery = appstore::Store::load(&mut recovery_fs, &mut medium);
        assert!(!recovery.writable());
        assert!(matches!(recovery.preflight_bundle(&recovery_fs, "notes", len1), Err(appstore::InstallError::Unavailable(_))));
        assert!(recovery.remove(&mut recovery_fs, &mut medium, "chat").is_err());
        medium.fail_read = None;
    }
    // A transient app-header read must not make its protected extent free.
    medium.fail_read = Some(bundle_sector);
    let mut recovery_fs = fs::Fs::new(image);
    let mut recovery = appstore::Store::load(&mut recovery_fs, &mut medium);
    assert!(recovery.is_protected("chat"));
    assert!(recovery.remove(&mut recovery_fs, &mut medium, "chat").is_err());
    medium.fail_read = None;
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert!(store.writable());
    assert!(store.is_protected("chat"));
    let (p2, len2, d2) = stage(&mut store, &mut fs, &mut medium, 2);
    let prepared = store.prepare_release(&fs, &mut medium, "chat", len2, p2.clone(), [0; 32]).unwrap();
    assert!(prepared.requires_migration_approval());
    let (p3, len3, _) = stage(&mut store, &mut fs, &mut medium, 3);
    assert!(store.commit_release(&mut fs, &mut medium, prepared, 2).is_err());
    assert!(store.prepare_release(&fs, &mut medium, "chat", len3, appstore::Provenance { repository: 456, ..p3.clone() }, [0; 32]).is_err());
    assert!(store.push_bundle_finish_verified(&mut fs, &mut medium, "chat", len3, p3.artifact, 3).is_err());
    let (p2, len2, _) = stage(&mut store, &mut fs, &mut medium, 2);
    let prepared = store.prepare_release(&fs, &mut medium, "chat", len2, p2.clone(), [0; 32]).unwrap();
    medium.write_budget = Some(2); // New metadata and hash table durable, cut before directory.
    assert!(store.commit_release(&mut fs, &mut medium, prepared, 2).is_err());
    medium.write_budget = None;
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert_eq!(store.entries[0].protected.as_ref().unwrap().executable, d1);
    let (p2, len2, _) = stage(&mut store, &mut fs, &mut medium, 2);
    let prepared = store.prepare_release(&fs, &mut medium, "chat", len2, p2.clone(), [0; 32]).unwrap();
    medium.refuse_check = true; // New directory durable, anchor check response lost.
    store.commit_release(&mut fs, &mut medium, prepared, 2).unwrap();
    medium.refuse_check = false;
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert_eq!(store.previous_credential("chat", &d2, "account"), Some(d1));
    assert_eq!(store.previous_credential("chat", &d1, "account"), None);
    assert_eq!(store.previous_credential("other", &d2, "account"), None);
    assert!(!store.acknowledge_credential(&mut medium, "chat", &d1, "account"));
    medium.write_budget = Some(1);
    assert!(!store.acknowledge_credential(&mut medium, "chat", &d2, "account"));
    medium.write_budget = None;
    assert_eq!(store.previous_credential("chat", &d2, "account"), Some(d1));
    assert!(store.acknowledge_credential(&mut medium, "chat", &d2, "account"));
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert_eq!(store.previous_credential("chat", &d2, "account"), None);
    assert_eq!(store.previous_credential("chat", &d2, "messages"), Some(d1));
    let (p3, len3, _) = stage(&mut store, &mut fs, &mut medium, 3);
    assert!(store.prepare_release(&fs, &mut medium, "chat", len3, p3.clone(), [0; 32]).is_err());
    assert!(store.acknowledge_credential(&mut medium, "chat", &d2, "messages"));
    assert!(store.prepare_release(&fs, &mut medium, "chat", len3, p3, [0; 32]).is_ok());
    store.abort_bundle_upload("chat");
    assert!(store.remove(&mut fs, &mut medium, "chat").is_err());
    let overlay = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"chat\tChat\n", 0o100644),
        ("apps/chat", b"image app", 0o100755)]);
    let mut over_fs = fs::Fs::new(overlay);
    let mut over_store = appstore::Store::load(&mut over_fs, &mut medium);
    assert!(over_store.is_protected("chat"));
    assert_eq!(over_fs.contents("/apps/chat"), Some(b"image app".as_slice()));
    assert!(over_store.remove_erased_protected(&mut over_fs, &mut medium, "chat").is_err());
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert!(store.is_protected("chat"));
    assert_eq!(fs.resolve_app_entry("/apps/chat"), Some("/apps/chat/bin/chat"));
    // The test's trusted installer models the namespace having been erased.
    assert!(store.remove_erased_protected(&mut fs, &mut medium, "chat").is_ok());
    assert!(!store.is_protected("chat"));
}

#[test]
fn twin_bundle_streams_verified_vbdl1_and_blocks_packages_and_tampering() {
    let mut medium = HostMedium::new(8192);
    let image = leaked_cpio(&[
        ("apps", &[], 0o040755),
        ("apps/.home", b"store\tStore\n", 0o100644),
        ("apps/.manifests", b"@store\ncaps: net\n", 0o100644),
    ]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);

    // Install a chunked VBDL1 bundle (HDR_CHUNKED) spanning > 64 KiB payload.
    let big_asset = vec![0x7au8; 80_000];
    let raw = bundle::encode_with(
        "bin/game",
        "caps: audio\n",
        &[("bin/game", 0o755, b"\x7fELF sandwake".as_slice()), ("assets/dunes.bin", 0o644, big_asset.as_slice())],
        true,
    )
    .expect("encode_with chunked");
    let raw_hash = sha256(&raw);
    let mut off = 0usize;
    while off < raw.len() {
        let end = (off + 65536).min(raw.len());
        assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "v22sand", "Sandwake v22", off as u32, &raw[off..end], 1), Ok(false));
        off = end;
    }
    assert_eq!(
        store.push_bundle_finish_verified(&mut fs, &mut medium, "v22sand", raw.len() as u32, raw_hash, 1),
        Ok(())
    );

    // 1. twin_bundle finds the mounted bundle and rejects non-bundles/packages/bad names.
    let backing = store.twin_bundle("v22sand", &fs).expect("mounted bundle eligible");
    assert_eq!(backing.len as usize, raw.len());
    assert!(store.twin_bundle("agent", &fs).is_none());
    assert!(store.twin_bundle(".home", &fs).is_none());
    assert!(store.twin_bundle("../data/agent", &fs).is_none());

    // 2. Streaming read_bundle_archive_slice reproduces exact original VBDL1 bytes.
    let mut out = Vec::with_capacity(raw.len());
    let mut pos = 0u64;
    while (pos as usize) < raw.len() {
        let piece = appstore::Store::read_bundle_archive_slice(&mut medium, backing.first_sector, backing.len, pos, 64 * 1024)
            .expect("verified chunk read");
        assert!(!piece.is_empty());
        out.extend_from_slice(&piece);
        pos += piece.len() as u64;
    }
    assert_eq!(out, raw);

    // 3. Corrupting a payload sector on disk causes chunk verification to fail (None).
    let payload_start = bundle::parse_header(&raw).unwrap().payload_start().unwrap();
    let payload_sector = backing.first_sector as usize + (payload_start as usize / 512);
    // Clear kept chunk cache by re-registering? Even simpler: corrupt the second payload chunk
    // after re-mounting (load) so KEPT cache doesn't hide the disk corruption.
    medium.sectors[payload_sector + 128][0] ^= 0xff;
    let mut fs2 = fs::Fs::new(image);
    let store2 = appstore::Store::load(&mut fs2, &mut medium);
    let b2 = store2.twin_bundle("v22sand", &fs2).expect("chunked bundle mounts lazily");
    assert!(
        appstore::Store::read_bundle_archive_slice(&mut medium, b2.first_sector, b2.len, u64::from(payload_start) + 65536, 4096).is_none(),
        "corrupted payload chunk must be rejected"
    );

    // 4. Restoring sector and removing bundle invalidates twin_bundle and sealed extent.
    medium.sectors[payload_sector + 128][0] ^= 0xff;
    let mut store2 = store2;
    assert_eq!(store2.remove(&mut fs2, &mut medium, "v22sand"), Ok(()));
    assert!(store2.twin_bundle("v22sand", &fs2).is_none());
    assert!(appstore::Store::read_bundle_archive_slice(&mut medium, b2.first_sector, b2.len, 0, 64).is_none());
}


#[test]
fn standalone_is_refused_and_a_bundled_script_survives_restart() {
    let body = b"#!/bin/python3\nprint(1)\n";
    let manifest = b"data: count\n";
    let mut raw = body.to_vec();
    raw.extend_from_slice(manifest);
    raw.extend_from_slice(&(manifest.len() as u16).to_le_bytes());
    raw.extend_from_slice(b"VMF1");
    // Exact raw-DEFLATE fixture of the envelope above, matching the agent transfer.
    let wire: &[u8] = &[83, 86, 212, 79, 202, 204, 211, 47, 168, 44, 201, 200, 207, 51, 230, 42, 40, 202, 204, 43, 209, 48, 212, 228, 74, 73, 44, 73, 180, 82, 72, 206, 47, 205, 43, 225, 226, 97, 8, 243, 117, 51, 4, 0];
    let mut stored = b"VZ1\0".to_vec();
    stored.extend_from_slice(&(raw.len() as u32).to_le_bytes());
    stored.extend_from_slice(wire);
    let mut medium = HostMedium::new(2048);
    let image = leaked_cpio(&[("apps", &[], 0o040755)]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    for bytes in [&mut stored, &mut raw] {
        assert_eq!(store.install_bytes(&mut fs, &mut medium, "counter", "Counter", 1, bytes), Err("app bundle required"));
    }
    assert!(store.entries.is_empty());
    let mut archive = bundle::encode_with("bin/app", "data: count\n", &[("bin/app", 0o755, body)], true).unwrap();
    store.install_bytes(&mut fs, &mut medium, "counter", "Counter", 1, &mut archive).unwrap();
    let mut reboot = fs::Fs::new(image);
    let reopened = appstore::Store::load(&mut reboot, &mut medium);
    assert_eq!(mounted(&reboot, &mut medium, "counter"), body);
    assert_eq!(reopened.entries[0].manifest, "data: count\n");
    assert!(reopened.twin_bundle("counter", &reboot).is_some());
}

/// A phone with nothing installed, and a program put on it as the App Store does.
fn plain(sectors: usize) -> (HostMedium, fs::Fs, appstore::Store) {
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"store\tStore\n", 0o100644)]);
    let mut medium = HostMedium::new(sectors);
    let mut fs = fs::Fs::new(image);
    let store = appstore::Store::load(&mut fs, &mut medium);
    (medium, fs, store)
}
fn put(store: &mut appstore::Store, fs: &mut fs::Fs, medium: &mut HostMedium, name: &str, program: &[u8]) -> Result<bool, &'static str> {
    let download = wrapped(program);
    let hash = hex_lower(&sha256(&download));
    *fs.writable(&format!("/tmp/get-{hash}"), true, true, 0).unwrap() = download;
    store.add_app(fs, medium, name, name, &hash, "/tmp", 7)
}
fn titles(fs: &fs::Fs) -> String {
    String::from_utf8_lossy(fs.contents("/apps/.home").unwrap()).into_owned()
}

/// `uninstall NAME undo` and `uninstall undo NAME`: the program and its title are there again as they were, also after a restart,
/// whether it is small or has files of its own; once, and not after `let_go`.
#[test]
fn a_deleted_app_comes_back_as_it_was() {
    let (mut medium, mut fs, mut store) = plain(4096);
    let tide = [b"\x7fELF tide ".to_vec(), vec![0x5a; 3000]].concat();
    put(&mut store, &mut fs, &mut medium, "tide", &tide).unwrap();
    put(&mut store, &mut fs, &mut medium, "rounds", b"\x7fELF rounds").unwrap();
    let raw = bundle::encode("bin/kino", "net\n", &[("bin/kino", 0o755, b"\x7fELF kino"), ("lib/film.so", 0o644, &[7; 4096])]).unwrap();
    store.push_bundle_chunk(&mut fs, &mut medium, "kino", "Kino", 0, &raw, 1).unwrap();
    store.push_bundle_finish_verified(&mut fs, &mut medium, "kino", raw.len() as u32, sha256(&raw), 1).unwrap();
    let before = titles(&fs);

    for name in ["tide", "kino"] {
        assert!(store.keep(name).is_some());
        store.remove(&mut fs, &mut medium, name).unwrap();
        assert!(!store.has(name) && fs.stat(&format!("/apps/{name}")).is_none() && !titles(&fs).contains(name));
        store.bring_back(&mut fs, &mut medium, name).unwrap();
        assert!(store.has(name));
        assert!(store.bring_back(&mut fs, &mut medium, name).is_err(), "once");
    }
    let sorted = |t: &str| { let mut l: Vec<String> = t.lines().map(String::from).collect(); l.sort(); l };
    assert_eq!(sorted(&titles(&fs)), sorted(&before));
    assert_eq!(mounted(&fs, &mut medium, "tide"), tide);
    assert_eq!(fs.resolve_app_entry("/apps/kino"), Some("/apps/kino/bin/kino"));
    assert_eq!(store.entries.iter().find(|e| e.name == "kino").unwrap().manifest, "net\n");
    // and after a restart
    let mut fs2 = fs::Fs::new(leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"store\tStore\n", 0o100644)]));
    let store2 = appstore::Store::load(&mut fs2, &mut medium);
    assert!(store2.has("tide") && store2.has("kino") && store2.has("rounds"));
    assert_eq!(mounted(&fs2, &mut medium, "tide"), tide);

    assert!(store.keep("tide").is_some());
    store.remove(&mut fs, &mut medium, "tide").unwrap();
    store.let_go();
    assert!(store.bring_back(&mut fs, &mut medium, "tide").is_err(), "not after it was let go");
    assert_eq!(store.keep("nothing"), None);
}

/// What comes back is only looked through where it lies, piece by piece. (Read in one piece it needed as much memory as it is large, and a
/// phone in use had none: it could not be taken back.)
#[test]
fn what_comes_back_needs_no_memory_of_its_own() {
    let (mut medium, mut fs, mut store) = plain(8192);
    let film = [b"\x7fELF film ".to_vec(), (0..900_000u32).map(|i| (i * 7 >> 3) as u8).collect()].concat();
    put(&mut store, &mut fs, &mut medium, "film", &film).unwrap();
    assert!(store.keep("film").is_some());
    store.remove(&mut fs, &mut medium, "film").unwrap();
    assert!(fs.stat("/apps/film").is_none());
    // (another one is installed in between)
    put(&mut store, &mut fs, &mut medium, "tide", b"\x7fELF tide").unwrap();
    medium.largest = 0;
    store.bring_back(&mut fs, &mut medium, "film").unwrap();
    assert!((1..=appstore::WINDOW_SECTORS).contains(&medium.largest), "{} sectors at once", medium.largest);
    assert!(mounted(&fs, &mut medium, "film") == film);

    // its place on the disk is not what it was: it does not come back
    assert!(store.keep("film").is_some());
    store.remove(&mut fs, &mut medium, "film").unwrap();
    let at = medium.sectors.iter().position(|s| s.windows(9).any(|w| w == b"\x7fELF film")).unwrap() + 700;
    medium.sectors[at][3] ^= 1;
    assert!(store.bring_back(&mut fs, &mut medium, "film").is_err());
    assert!(!store.has("film") && fs.stat("/apps/film").is_none());
}

/// Its place on the disk goes to another app only when there is no other room; then it does not come back, and what is in its place
/// is the other app's.
#[test]
fn a_deleted_apps_place_is_the_last_that_is_given_away() {
    // (two directories of 4, the hash tables, and room for three programs of 40)
    let (mut medium, mut fs, mut store) = plain(8 + 2 + 3 * 40);
    let program = |k: u8| [b"\x7fELF ".to_vec(), vec![k; 32 * 512 - 5]].concat();
    assert_eq!(wrapped(&program(1)).len().div_ceil(512), 40);
    put(&mut store, &mut fs, &mut medium, "one", &program(1)).unwrap();
    assert!(store.keep("one").is_some());
    store.remove(&mut fs, &mut medium, "one").unwrap();
    // there is other room: it is taken, and the one that was deleted comes back
    put(&mut store, &mut fs, &mut medium, "two", &program(2)).unwrap();
    store.bring_back(&mut fs, &mut medium, "one").unwrap();
    assert_eq!(mounted(&fs, &mut medium, "one"), program(1));
    // there is none: the new one gets the place
    put(&mut store, &mut fs, &mut medium, "three", &program(3)).unwrap();
    assert!(store.keep("one").is_some());
    store.remove(&mut fs, &mut medium, "one").unwrap();
    put(&mut store, &mut fs, &mut medium, "four", &program(4)).unwrap();
    assert!(store.bring_back(&mut fs, &mut medium, "one").is_err());
    assert!(!store.has("one") && fs.stat("/apps/one").is_none());
    for (name, k) in [("two", 2), ("three", 3), ("four", 4)] {
        assert_eq!(mounted(&fs, &mut medium, name), program(k), "{name}");
    }
    // another app of its name is there now: it keeps the name
    let (mut medium, mut fs, mut store) = plain(4096);
    put(&mut store, &mut fs, &mut medium, "one", &program(1)).unwrap();
    assert!(store.keep("one").is_some());
    store.remove(&mut fs, &mut medium, "one").unwrap();
    put(&mut store, &mut fs, &mut medium, "one", &program(9)).unwrap();
    assert!(store.bring_back(&mut fs, &mut medium, "one").is_err());
    assert_eq!(mounted(&fs, &mut medium, "one"), program(9));

    // an active upload that reserved the deleted app's sectors must block undo even when the on-disk bytes still match
    let (mut medium, mut fs, mut store) = plain(160);
    put(&mut store, &mut fs, &mut medium, "one", &program(1)).unwrap();
    put(&mut store, &mut fs, &mut medium, "two", &program(2)).unwrap();
    put(&mut store, &mut fs, &mut medium, "three", &program(3)).unwrap();
    assert!(store.keep("one").is_some());
    store.remove(&mut fs, &mut medium, "one").unwrap();
    let incoming = wrapped(&program(1));
    assert!(!store
        .push_bundle_chunk(&mut fs, &mut medium, "four", "Four", 0, &incoming[..512], 0)
        .unwrap());
    assert!(store.bring_back(&mut fs, &mut medium, "one").is_err());
    assert!(!store.has("one"));
}

/// The power goes while the directory is written: without the app, or with it again. It is there or it is not, and whole.
#[test]
fn a_power_cut_leaves_a_deleted_app_there_or_gone() {
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    for back in [false, true] {
        for budget in 0..=3 {
            let (mut medium, mut fs, mut store) = plain(4096);
            put(&mut store, &mut fs, &mut medium, "tide", b"\x7fELF tide").unwrap();
            let without = store.keep("tide").unwrap();
            if back {
                store.remove(&mut fs, &mut medium, "tide").unwrap();
            }
            medium.write_budget = Some(budget);
            let done = if back { store.bring_back(&mut fs, &mut medium, "tide") } else { store.remove(&mut fs, &mut medium, "tide") }.is_ok();
            medium.write_budget = None;
            let mut fs = fs::Fs::new(image);
            let store = appstore::Store::load(&mut fs, &mut medium);
            assert!(store.writable());
            assert_eq!(store.has("tide"), back == done, "back {back}, {budget} writes");
            assert_eq!(store.went("tide", without), Some(!store.has("tide")), "whose data is left over is known at the next start");
            assert_eq!(fs.resolve_app_entry("/apps/tide").is_some(), store.has("tide"));
        }
    }
}

/// Nobody says that an app went whose directory could not be read: its data stays.
#[test]
fn an_unread_directory_says_nothing_of_a_deleted_app() {
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    let (mut medium, mut fs, mut store) = plain(4096);
    put(&mut store, &mut fs, &mut medium, "tide", b"\x7fELF tide").unwrap();
    let without = store.keep("tide").unwrap();
    store.remove(&mut fs, &mut medium, "tide").unwrap();
    let say = |m: &mut HostMedium| appstore::Store::load(&mut fs::Fs::new(image), m).went("tide", without);
    assert_eq!(say(&mut medium), Some(true), "the only app there was");
    medium.refuse_check = true;
    assert_eq!(say(&mut medium), None);
    medium.refuse_check = false;
    // put back from an older state: refused as a whole
    medium.sealed_gen = medium.sealed_gen.map(|g| g + 1);
    assert_eq!(say(&mut medium), None);
}

#[test]
fn lazy_program_id_uses_only_verified_file_chunks_and_the_length() {
    let mut data = vec![b'a'; 65536];
    data.extend_from_slice(b"xyz");
    // Same two-chunk test vector as test_violet_symbols.py. Move the
    // program after a license and change its path and manifest.
    let first = 331;
    for license in [b"".as_slice(), b"license".as_slice()] {
        let program = if license.is_empty() { "bin/one" } else { "bin/two" };
        let files = [("LICENSE", 0o644, license), (program, 0o755, data.as_slice())];
        let raw = bundle::encode_with(program, program, &files, true).unwrap();
        let meta = bundle::parse_metadata(&raw).unwrap();
        let f = meta.files.iter().find(|f| f.path == program).unwrap();
        bundle::sealed::register("sample", first, &raw);
        let id = bundle::sealed::program_id(first, f.offset, f.len).unwrap();
        let hex: String = id.iter().map(|v| format!("{v:02x}")).collect();
        assert_eq!(hex, "3e6972364aebc1a0090ac1edb3ce4cfd2ff21872d2aef5befd55a6c1a1e3582a");
        assert_ne!(bundle::sealed::program_id(first, f.offset, f.len - 1), Some(id));
        assert!(bundle::sealed::program_id(first, f.offset + 1, f.len).is_none());
        assert!(bundle::sealed::program_id(first, f.offset, u32::MAX).is_none());
        bundle::sealed::forget("sample");
        assert!(bundle::sealed::program_id(first, f.offset, f.len).is_none());
    }
}

#[test]
fn support_versions_are_shared_by_slots_and_rollback_selects_the_old_bytes_offline() {
    let mut medium=HostMedium::new(8192);
    let image=leaked_cpio(&[("apps",&[],0o040755),("apps/.home",b"",0o100644)]);
    let mut fs=fs::Fs::new(image);
    let mut store=appstore::Store::load(&mut fs,&mut medium);
    let mut pins=Vec::new();
    for (name,model) in [("vvo111111111",b"first model".as_slice()),("vvo222222222",b"second model".as_slice())] {
        let raw=bundle::encode_with("run","caps:\n",&[("run",0o755,b"#!/bin/python3\n"),("model",0o644,model)],true).unwrap();
        let end=bundle::parse_header(&raw).unwrap().metadata_end().unwrap() as usize;
        pins.push(sha256(&raw[..end]));
        assert_eq!(store.push_bundle_chunk(&mut fs,&mut medium,name,"Voice",0,&raw,1),Ok(false));
        store.push_bundle_finish_verified(&mut fs,&mut medium,name,raw.len() as u32,sha256(&raw),1).unwrap();
    }
    for (name,pin,wanted) in [("vvo111111111",pins[0],b"first model".as_slice()),("vvo222222222",pins[1],b"second model".as_slice()),("vvo111111111",pins[0],b"first model".as_slice())] {
        let mut fs=fs::Fs::new(image);
        let store=appstore::Store::load(&mut fs,&mut medium);
        store.mount_support(&mut fs,&mut medium,&[("agent-zoey",name,pin,&[])]);
        let file=fs.bundle_file("/apps/agent-zoey/model").unwrap().clone();
        assert_eq!(appstore::read_bundle_slice(&mut medium,&file,0,file.len as usize).unwrap(),wanted);
        assert!(store.bundle_digest("vvo111111111").starts_with("ok "));
        assert!(store.bundle_digest("vvo222222222").starts_with("ok "));
    }
}


#[test]
fn signed_support_aliases_keep_browser_permissions_and_worker_identity() {
    use capability_engine::decide::{self, Cap, Decision, Grants, Origin, Profile};
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    let mut fs = fs::Fs::new(image);
    let mut medium = HostMedium::new(8192);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    let mut pins = Vec::new();
    for (role, package, manifest, entrypoint) in [
        ("violet-auth", "vau111111111", "caps: net\nserve: apps\nmin-api: 3\n", "bin/ladybird"),
        ("native-tools", "vnt222222222", "caps:\nmin-api: 2\n", "bin/native-build"),
    ] {
        let raw = bundle::encode_with(entrypoint, manifest, &[(entrypoint, 0o755, b"#!/bin/python3\n")], true).unwrap();
        let end = bundle::parse_header(&raw).unwrap().metadata_end().unwrap() as usize;
        let pin = sha256(&raw[..end]);
        pins.push((role, package, pin, &[][..]));
        store.push_bundle_chunk(&mut fs, &mut medium, package, role, 0, &raw, 1).unwrap();
        store.push_bundle_finish_verified(&mut fs, &mut medium, package, raw.len() as u32, sha256(&raw), 1).unwrap();
    }
    store.mount_support(&mut fs, &mut medium, &pins);
    for (role, package, _, _) in &pins {
        let selected = store.entry_for_owner_with(role, &pins).expect("canonical alias must find its selected manifest");
        assert_eq!(selected.name, *package);
        let profile = Profile::parse(&selected.manifest, Origin::Installed);
        let program = if *role == "violet-auth" { "bin/ladybird" } else { "bin/native-build" };
        let path = format!("/apps/{role}/{program}");
        assert!(fs.bundle_file(&path).is_some());
        let owner = shield::owner_of(&path, None, [0; 4]);
        assert_eq!(owner, *role, "versioned storage must preserve canonical process/data ownership");
        if *role == "violet-auth" {
            assert_eq!(decide::ask(&profile, &Grants::default(), &owner, Cap::Net), Decision::Ask);
            assert!(profile.has(Cap::Net));
            assert_eq!(loopback::serve_words(&selected.manifest), loopback::SERVE_APPS);
            assert!(selected.manifest.contains("min-api: 3"));
            assert!(loopback::auth_browser(&owner, true));
            assert!(!loopback::auth_browser(package, true));
        } else {
            assert_eq!(profile.caps, 0);
            assert_eq!(decide::ask(&profile, &Grants::default(), &owner, Cap::Net), Decision::Deny);
            assert_eq!(shield::owner_of("/apps/native-tools/bin/rustc", Some(&owner), [0; 4]), owner);
            assert!(decide::path_rule(&owner, &profile, "/data/native-tools/build/main.rs", true).is_ok());
            assert!(decide::path_rule(&owner, &profile, "/data/agent.projects/private", false).is_err());
        }
    }
    assert!(store.entry_for_owner_with("violet-auth", &[]).is_none(), "unpinned alias cannot claim a versioned package's powers");
    assert!(store.entry_for_owner_with("violet-auth-extra", &pins).is_none());
    assert!(store.entry_for_owner_with("native", &pins).is_none());
    let wrong = [("violet-auth", "vau111111111", [0xab; 32], &[][..])];
    assert!(store.entry_for_owner_with("violet-auth", &wrong).is_none(), "wrong sealed digest must not resolve");
    assert!(store.entry_for_owner_with("notes", &pins).is_none());
}

#[test]
fn support_bundles_survive_restart_without_home_tiles() {
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"notes\tNotes\n", 0o100644)]);
    let mut fs = fs::Fs::new(image);
    let mut medium = HostMedium::new(8192);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    let raw = bundle::encode_with("bin/ladybird", "caps: net\n", &[("bin/ladybird", 0o755, b"#!/bin/python3\n")], true).unwrap();
    for name in ["violet-auth", "vau1234abcde", "vvo1234abcde", "vnt1234abcde", "vsk1234abcde", "vault"] {
        store.push_bundle_chunk(&mut fs, &mut medium, name, "Browser", 0, &raw, 1).unwrap();
        store.push_bundle_finish_verified(&mut fs, &mut medium, name, raw.len() as u32, sha256(&raw), 1).unwrap();
    }
    let store = appstore::Store::load(&mut fs, &mut medium);
    let home = titles(&fs);
    assert!(home.contains("notes") && home.contains("vault"));
    for name in ["violet-auth", "vau1234abcde", "vvo1234abcde", "vnt1234abcde", "vsk1234abcde"] {
        assert!(store.has(name) && !home.contains(name));
    }
}

#[test]
fn chunked_bundle_retry_returns_false_for_add_and_update() {
    let mut medium = HostMedium::new(2048);
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("tmp", &[], 0o040777)]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);

    let raw = bundle::encode_with(
        "bin/app",
        "data: count\n",
        &[("bin/app", 0o755, b"#!/bin/python3\nprint(1)\n".as_slice())],
        true,
    )
    .expect("chunked bundle");
    let digest: String = sha256(&raw).iter().map(|b| format!("{b:02x}")).collect();
    let stage = format!("/tmp/get-{digest}");

    *fs.writable(&stage, true, true, 1).unwrap() = raw.clone();
    assert_eq!(store.add_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 1), Ok(true));
    let first_sector = store.twin_bundle("counter", &fs).unwrap().first_sector;
    let first_gen = medium.sealed_gen;

    *fs.writable(&stage, true, true, 2).unwrap() = raw.clone();
    assert_eq!(store.add_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 2), Ok(false));
    assert_eq!(store.update_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 3), Ok(false));
    assert_eq!(store.twin_bundle("counter", &fs).unwrap().first_sector, first_sector);
    assert_eq!(medium.sealed_gen, first_gen);

    let updated = bundle::encode_with(
        "bin/app",
        "data: count\n",
        &[("bin/app", 0o755, b"#!/bin/python3\nprint(2)\n".as_slice())],
        true,
    )
    .expect("updated chunked bundle");
    let updated_digest: String = sha256(&updated).iter().map(|b| format!("{b:02x}")).collect();
    let updated_stage = format!("/tmp/get-{updated_digest}");
    *fs.writable(&updated_stage, true, true, 4).unwrap() = updated;
    assert_eq!(
        store.add_app(&mut fs, &mut medium, "counter", "Counter", &updated_digest, "/tmp", 4),
        Err("remove existing version first")
    );
    assert_eq!(
        store.update_app(&mut fs, &mut medium, "counter", "Counter", &updated_digest, "/tmp", 5),
        Ok(true)
    );
}

#[test]
fn chunked_bundle_update_repairs_corrupted_payload_and_preserves_app_data() {
    let big_asset = vec![0x5cu8; 80_000];
    let raw = bundle::encode_with(
        "bin/app",
        "data: counter\n",
        &[("bin/app", 0o755, b"#!/bin/python3\nprint(1)\n".as_slice()), ("assets/blob.bin", 0o644, big_asset.as_slice())],
        true,
    )
    .expect("chunked bundle");
    let raw_hash = sha256(&raw);
    let digest: String = raw_hash.iter().map(|b| format!("{b:02x}")).collect();
    let stage = format!("/tmp/get-{digest}");
    let payload_start = bundle::parse_header(&raw).unwrap().payload_start().unwrap();

    for streamed in [false, true] {
        let mut medium = HostMedium::new(8192);
        let image = leaked_cpio(&[("apps", &[], 0o040755), ("data", &[], 0o040755), ("tmp", &[], 0o040777)]);
        let mut fs = fs::Fs::new(image);
        let mut store = appstore::Store::load(&mut fs, &mut medium);
        *fs.writable("/data/counter", true, true, 1).unwrap() = b"saved-state".to_vec();

        if streamed {
            for (off, part) in raw.chunks(65536).enumerate() {
                assert_eq!(store.push_bundle_chunk(&mut fs, &mut medium, "counter", "Counter", (off * 65536) as u32, part, 1), Ok(false));
            }
            assert_eq!(store.push_bundle_finish_verified(&mut fs, &mut medium, "counter", raw.len() as u32, raw_hash, 1), Ok(()));
        } else {
            *fs.writable(&stage, true, true, 1).unwrap() = raw.clone();
            assert_eq!(store.add_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 1), Ok(true));
        }

        let gen_before = medium.sealed_gen;
        *fs.writable(&stage, true, true, 2).unwrap() = raw.clone();
        assert_eq!(store.update_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 2), Ok(false));
        assert_eq!(medium.sealed_gen, gen_before);

        let backing = store.twin_bundle("counter", &fs).unwrap();
        let payload_sector = backing.first_sector as usize + (payload_start as usize / 512);
        medium.sectors[payload_sector + 128][0] ^= 0xff;
        assert!(appstore::Store::read_bundle_archive_slice(&mut medium, backing.first_sector, backing.len, u64::from(payload_start) + 65536, 4096).is_none());

        *fs.writable(&stage, true, true, 3).unwrap() = raw.clone();
        assert_eq!(store.update_app(&mut fs, &mut medium, "counter", "Counter", &digest, "/tmp", 3), Ok(true));
        assert_ne!(medium.sealed_gen, gen_before);
        assert_eq!(fs.contents("/data/counter"), Some(b"saved-state".as_slice()));

        let mut fs2 = fs::Fs::new(image);
        let store2 = appstore::Store::load(&mut fs2, &mut medium);
        let b2 = store2.twin_bundle("counter", &fs2).unwrap();
        let mut restored = Vec::with_capacity(raw.len());
        let mut pos = 0u64;
        while (pos as usize) < raw.len() {
            let piece = appstore::Store::read_bundle_archive_slice(&mut medium, b2.first_sector, b2.len, pos, 64 * 1024).unwrap();
            restored.extend_from_slice(&piece);
            pos += piece.len() as u64;
        }
        assert_eq!(restored, raw);
    }
}

#[test]
fn store_checks_requirements_before_replacing_an_app() {
    let (mut medium, mut fs, mut store) = plain(4096);
    let old = b"\x7fELF old";
    put(&mut store, &mut fs, &mut medium, "demo", old).unwrap();
    let previous = store.bundle_digest("demo");
    let github = appstore::Origin::Github { owner: 1, repo: 2 };
    assert!(store.store_fit(&fs, "demo", 8192, github, "replace").is_err());
    assert!(store.store_fit(&fs, "demo", 8192, appstore::Origin::Local, "fresh-install-only").is_err());
    assert_eq!(store.store_query(&fs, "other 8192 1 2 replace".split_whitespace()), "ok\n");
    for text in ["min-api: 999", "requires: camera", "min-api: broken", "requires: future"] {
        let raw = bundle::encode("bin/demo", text, &[("bin/demo", 0o755, b"new")]).unwrap();
        store.push_bundle_chunk(&mut fs, &mut medium, "demo", "Demo", 0, &raw, 1).unwrap();
        assert!(store.push_bundle_finish_verified(&mut fs, &mut medium, "demo", raw.len() as u32, sha256(&raw), 1).is_err());
        assert_eq!(store.bundle_digest("demo"), previous);
        assert_eq!(mounted(&fs, &mut medium, "demo"), old);
    }
    let raw = bundle::encode("bin/demo", "caps: camera\nmin-api: 1", &[("bin/demo", 0o755, b"new")]).unwrap();
    store.push_bundle_chunk(&mut fs, &mut medium, "demo", "Demo", 0, &raw, 1).unwrap();
    assert_eq!(store.push_bundle_finish_verified(&mut fs, &mut medium, "demo", raw.len() as u32, sha256(&raw), 1), Err("install approval pending"));
}

#[test]
fn a_signed_protected_release_keeps_its_developer_key_through_restart_and_migration() {
    let mut medium = HostMedium::new(4096);
    let image = leaked_cpio(&[("apps", &[], 0o040755), ("apps/.home", b"", 0o100644)]);
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    let body = b"VVT1\x01\0\0\0\0\0\0\0\0\0\0\0";
    store.accept_verdicts(&mut medium, body, b"fixture", |bytes, sig| bytes == body && sig == b"fixture").unwrap();
    let stage = |store: &mut appstore::Store, fs: &mut fs::Fs, medium: &mut HostMedium, version: u32| {
        let bundle = bundle::encode_with("bin/chat", "caps: net\n", &[("bin/chat", 0o755, &[version as u8; 512])], true).unwrap();
        assert_eq!(store.push_bundle_chunk(fs, medium, "chat", "Chat", 0, &bundle, 0), Ok(false));
        (appstore::Provenance { publisher: 456, repository: 123, release: version.into(), version: [0, 0, version],
            commit: [version as u8; 20], artifact: sha256(&bundle), slots: vec!["account".into()] }, bundle.len() as u32)
    };
    let (key, other) = ([7u8; 32], [9u8; 32]);
    let (p1, len1) = stage(&mut store, &mut fs, &mut medium, 1);
    let first = store.prepare_release(&fs, &mut medium, "chat", len1, p1, key).unwrap();
    store.commit_release(&mut fs, &mut medium, first, 1).unwrap();
    // The fingerprint sits in VPR3 beside the VCR1 record and survives a restart.
    let mut fs = fs::Fs::new(image);
    let mut store = appstore::Store::load(&mut fs, &mut medium);
    assert!(store.writable());
    assert_eq!(store.entries.iter().find(|e| e.name == "chat").unwrap().developer, key);
    let (p2, len2) = stage(&mut store, &mut fs, &mut medium, 2);
    assert_eq!(store.prepare_release(&fs, &mut medium, "chat", len2, p2.clone(), [0; 32]).err(),
        Some("update is not signed by the app's developer"));
    assert_eq!(store.prepare_release(&fs, &mut medium, "chat", len2, p2.clone(), other).err(),
        Some("different developer key, remove first"));
    let next = store.prepare_release(&fs, &mut medium, "chat", len2, p2, key).unwrap();
    store.commit_release(&mut fs, &mut medium, next, 2).unwrap();
    assert_eq!(store.entries.iter().find(|e| e.name == "chat").unwrap().developer, key);
}
