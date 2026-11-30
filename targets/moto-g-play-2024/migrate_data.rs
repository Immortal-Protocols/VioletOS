//! Offline conversion of a Fogona violetdata backup. The input is read-only.
//! Uses a fresh, on-disk device root, the same storage model as the G Pure.
#![allow(dead_code)]
extern crate alloc;
#[path = "../../services/storage/blockdev.rs"]
mod blockdev;
#[path = "../../services/storage/crypt/mod.rs"]
mod crypt;
#[path = "../../services/storage/violetfs/mod.rs"]
mod violetfs;
#[path = "../../services/storage/volume.rs"]
mod volume;
use blockdev::BlockDev;
use crypt::RootKey;
use violetfs::crc32;
#[path = "../../services/storage/records.rs"]
mod records;
use std::{
    cell::RefCell,
    fs::{self, File, OpenOptions},
    io::{Read, Write},
    os::unix::fs::OpenOptionsExt,
    path::Path,
    rc::Rc,
};
use violetfs::{Error, Fs, BLOCK, ROOT};

#[path = "../../services/storage/extent.rs"]
mod extent;
#[path = "../../services/storage/journal.rs"]
mod journal;
mod storage_layout;
const SIZE: usize = storage_layout::SECTORS as usize * 512;
const APPS: usize = storage_layout::APP_FIRST * 512;
const DATA: usize = storage_layout::DATA_FIRST * 512;

// Private memory allows journal replay while leaving the original image read-only.
#[derive(Clone)]
struct Memory(Rc<RefCell<Vec<u8>>>);
impl BlockDev for Memory {
    fn sectors(&self) -> u64 {
        (self.0.borrow().len() / 512) as u64
    }
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()> {
        let start = usize::try_from(lba)
            .ok()
            .and_then(|n| n.checked_mul(512))
            .ok_or(())?;
        buf.copy_from_slice(
            self.0
                .borrow()
                .get(start..start.checked_add(buf.len()).ok_or(())?)
                .ok_or(())?,
        );
        Ok(())
    }
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), ()> {
        let start = usize::try_from(lba)
            .ok()
            .and_then(|n| n.checked_mul(512))
            .ok_or(())?;
        self.0
            .borrow_mut()
            .get_mut(start..start.checked_add(buf.len()).ok_or(())?)
            .ok_or(())?
            .copy_from_slice(buf);
        Ok(())
    }
    fn flush(&mut self) -> Result<(), ()> {
        Ok(())
    }
}
fn checked<T>(result: Result<T, Error>) -> Result<T, String> {
    result.map_err(|e| format!("VioletFS: {e:?}"))
}
fn why(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}
fn word(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(bytes[at..at + 4].try_into().unwrap())
}

// Require the completed place record from the previous image. A stale flat slot
// can contain an older password and must never override the mounted filesystem.
fn validate(image: &[u8]) -> Result<(), String> {
    if image.len() != SIZE {
        return Err("expected a 500 MiB raw violetdata image".into());
    }
    let place = extent::Place {
        first: storage_layout::DATA_FIRST as u32,
        count: ((SIZE - DATA) / 512) as u32,
        raw: false,
    };
    for copy in 0..2 {
        let r = &image[records::RECORD * 512 + copy * 512..][..512];
        if records::parse(r.try_into().unwrap()) != Some((place, true)) {
            return Err("unexpected, incomplete or damaged data place record".into());
        }
        let h = &image[DATA + copy * 512..][..512];
        if &h[..24] != b"VioletOS data volume v1\n"
            || word(h, 508) != violetfs::crc32(&h[..508])
            || word(h, 24) != 1
            || u64::from_le_bytes(h[28..36].try_into().unwrap()) != ((SIZE - DATA) / 512 - 8) as u64
        {
            return Err("expected matching plaintext volume headers".into());
        }
    }
    Ok(())
}
fn part(disk: &Memory, first: usize, end: usize) -> volume::Part<Memory> {
    volume::Part::new(
        disk.clone(),
        (first / 512) as u64,
        ((end - first) / 512) as u64,
    )
}

fn migrate(
    input: Vec<u8>,
    root: &crypt::RootKey,
    entropy: &mut [u8; 48],
) -> Result<Vec<u8>, String> {
    validate(&input)?;
    let source = Memory(Rc::new(RefCell::new(input)));
    let output = Memory(Rc::new(RefCell::new(vec![0; SIZE])));
    let mut old = Fs::new(part(&source, DATA + 4096, SIZE));
    checked(old.mount())?;
    match old.lookup(ROOT, b".lock") {
        Err(Error::NotFound) => (),
        Ok(_) => return Err("remove the legacy passcode on the old image before migration".into()),
        Err(e) => return Err(format!("legacy passcode check: {e:?}")),
    }
    let raw = || part(&output, DATA, SIZE);
    let mut keyed = volume::keyed(raw());
    let key = crypt::format(&mut keyed, root, entropy).map_err(|e| format!("key block: {e:?}"))?;
    let mut encrypted = crypt::open(volume::keyed(raw()), key.expose());
    old.copy_to_shorter_device(&mut encrypted)
        .map_err(|e| format!("filesystem migration: {e:?}"))?;
    let unwrapped = crypt::unlock(&mut keyed, root, None, &mut crypt::Throttle::new(), 0)
        .map_err(|e| format!("key readback: {e:?}"))?;
    let mut mounted = Fs::new(volume::Slot(None));
    volume::open(&mut mounted, raw(), unwrapped.expose(), false).map_err(why)?;
    checked(mounted.commit())?;
    // Reopen with the integrity record and require an independently consistent filesystem.
    volume::open(&mut mounted, raw(), unwrapped.expose(), false).map_err(why)?;
    let stat = checked(mounted.statfs())?;
    let total_blocks = mounted.layout().2 as usize;
    let report = checked(mounted.check(
        &mut vec![0; total_blocks.div_ceil(8)],
        &mut vec![0; stat.inodes as usize + 1],
    ))?;
    match old.lookup(ROOT, b"networks") {
        Ok(ino) => {
            if checked(mounted.lookup(ROOT, b"networks"))? != ino {
                return Err("saved network inode changed".into());
            }
            let bytes = checked(old.stat(ino))?.size;
            if checked(mounted.stat(ino))?.size != bytes {
                return Err("network list size changed".into());
            }
            let mut a = [0; BLOCK];
            let mut b = [0; BLOCK];
            for off in (0..bytes).step_by(BLOCK) {
                let n = checked(old.read(ino, off, &mut a))?;
                if n != (bytes - off).min(BLOCK as u64) as usize
                    || checked(mounted.read(ino, off, &mut b))? != n
                    || a[..n] != b[..n]
                {
                    return Err("saved network file differs after reopening".into());
                }
            }
            eprintln!("Saved Wi-Fi verified after reopening ({bytes} bytes)");
        }
        Err(Error::NotFound) => eprintln!("No saved network file on the source"),
        Err(e) => return Err(format!("saved network lookup: {e:?}")),
    }
    eprintln!(
        "Filesystem verified: {} files, {} directories",
        report.files, report.dirs
    );
    output.0.borrow_mut()[..APPS].copy_from_slice(&source.0.borrow()[..APPS]);
    // Only the old Open Runtime's obsolete flat slots (legacy.rs); other
    // services' private files and the data place record stay byte-for-byte.
    output.0.borrow_mut()[536 * 512..1112 * 512].fill(0);
    let record = records::root_sector(root.expose());
    for sector in records::ROOT_SECTOR..records::ROOT_SECTOR + 2 {
        let at = sector * 512;
        let mut dest = output.0.borrow_mut();
        if !dest[at..at + 512].iter().all(|b| *b == dest[at]) {
            return Err("root key reservation already in use".into());
        }
        dest[at..at + 512].copy_from_slice(&record);
    }
    let mut installed =
        crypt::open_extent(part(&output, APPS, DATA), unwrapped.expose(), crypt::APPS).unwrap();
    let source_bytes = source.0.borrow();
    let mut readback = [0u8; BLOCK];
    for (i, chunk) in source_bytes[APPS..DATA].chunks_exact(BLOCK).enumerate() {
        let sector = (i * 8) as u64;
        installed.write(sector, chunk).map_err(|_| "apps write")?;
        installed
            .read(sector, &mut readback)
            .map_err(|_| "apps read")?;
        if readback != chunk {
            return Err("apps verification failed".into());
        }
    }
    drop((mounted, keyed, encrypted, installed));
    Ok(Rc::try_unwrap(output.0)
        .map_err(|_| "output still borrowed")?
        .into_inner())
}

fn run() -> Result<(), String> {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    if args.len() != 2 {
        return Err("usage: migrate-data INPUT.raw NEW-OUTPUT.raw".into());
    }
    let io = |e: std::io::Error| e.to_string();
    if Path::new(&args[1]).exists() {
        return Err("output already exists".into());
    }
    if fs::metadata(&args[0]).map_err(io)?.len() != SIZE as u64 {
        return Err("unexpected backup length".into());
    }
    let mut entropy = [0; 48];
    let mut random = File::open("/dev/urandom").map_err(io)?;
    random.read_exact(&mut entropy).map_err(io)?;
    let mut key_bytes = [0; 32];
    random.read_exact(&mut key_bytes).map_err(io)?;
    let root = RootKey::take(&mut key_bytes);
    let bytes = migrate(fs::read(&args[0]).map_err(io)?, &root, &mut entropy)?;
    // Only publish the completed, synced image. A failed write never replaces an input or output.
    let temporary =
        Path::new(&args[1]).with_added_extension(format!("partial.{}", std::process::id()));
    let mut f = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)
        .map_err(io)?;
    let published = f
        .write_all(&bytes)
        .and_then(|_| f.sync_all())
        .and_then(|_| fs::hard_link(&temporary, &args[1]));
    drop(f);
    fs::remove_file(temporary).map_err(io)?;
    published.map_err(io)
}
fn main() {
    if let Err(e) = run() {
        eprintln!("{e}");
        std::process::exit(1);
    }
}
