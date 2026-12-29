//! What an app looks like, for the phones on its page: how each of its versions looked. As it looked last on this phone, first of all: the
//! runtime has the last frame of an app that still runs (`picture NAME`, runtime/open/device.rs `picture_of`), and what was seen so is kept
//! here, one picture for every version of it. So the version that was here before has its own, if anybody saw it. Else, for the one that is
//! here, its picture in the App Store, which is one of the store's own (tools/app_looks.py). Else there is none, and its sign stands on the phone's grey, as in the App Store.
//!
//! They are read and unpacked beside what is drawn as soon as a finger comes down on the app's row, and are mostly there when its page opens.
//! That is laid out by which of them there are (`has`), not by which are there already: one that comes late fades in where it belongs (`come`).
//! (A page shows the version that is here alone. Those of the others are kept all the same: how each looked nobody can find out later.)
//! When somebody comes back from the app its page is seen anew before that has landed (`seen`).
//!
//! A version goes by a word (`facts::Version::key`): its number in the store, or since when it is here. In the folder a picture is
//! `NAME@WORD.png`; one from before versions were told apart is `NAME.png` (`Hub::adopts`).
use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::mpsc::{channel, Receiver},
    time::{Duration, SystemTime},
};
use violet::shop::{page::ONE, pics::{self, Picture}};

macro_rules! looks {
    ($($id:literal $file:literal)*) => { &[$(($id, include_bytes!(concat!("../../store/looks/", $file, ".png")) as &[u8])),*] };
}
/// By an app's name on the phone, as in store/src/looks.rs (`OWN`), without those that are part of the phone: nobody can have made one of
/// these.
const LOOKS: &[(&str, &[u8])] = looks![
    "arrakis" "arrakis"
    "bastion" "bastion"
    "dead-air" "dead-air"
    "dead-west" "dead-west"
    "dead-west-vi" "dead-west"
    "focus-timer" "focus-timer"
    "locomo" "locomo"
    "marble-run" "marble-run"
    "mulholland-d" "mulholland"
    "night-shift" "night-shift"
    "orbit" "orbit"
    "pdfreader" "pdfreader"
    "pebbles" "pebbles"
    "pixelstudio" "pixelstudio"
    "pluck" "pluck"
    "sandwake" "sandwake"
    "share-clock" "share-clock"
    "stack" "stack"
    "sunslip" "sunslip"
    "typewriter" "typewriter"
    "violetcity" "violetcity"
    "wifispeed" "wifispeed"
];
/// A page waits this long for pictures that are nearly there; each takes a third of that.
const WAITS: Duration = Duration::from_millis(90);
/// So many versions of one app keep their picture, and so many pictures there are, those seen last; about a hundred kilobytes each.
const OF_ONE: usize = 4;
const KEPT: usize = 36;

/// An app's versions, by their words, each with its picture if it has one.
type Seen = Vec<(String, Option<Picture>)>;

pub struct Look {
    id: String,
    /// The version that is here.
    here: String,
    /// What has been read, by the word of the version; and those that were looked for and have none.
    pics: HashMap<String, Picture>,
    none: HashSet<String>,
    /// Of any other app there are none.
    others: HashMap<String, Picture>,
    hear: Option<Receiver<Seen>>,
    /// What is kept already of the one that is here, so that the same is not written twice.
    wrote: u64,
    /// The app as it looks now, if it runs; and where it is kept.
    pub live: fn(&str) -> Option<Vec<u32>>,
    pub folder: PathBuf,
}

impl Default for Look {
    fn default() -> Look {
        Look { id: String::new(), here: String::new(), pics: HashMap::new(), none: HashSet::new(), others: HashMap::new(), hear: None, wrote: 0, live, folder: "/data/myviolet/looks".into() }
    }
}

/// The last frame of the app `id` (360 x 800), as the runtime has it. The file is taken away: nobody else has it, and nothing is left of it.
fn live(id: &str) -> Option<Vec<u32>> {
    const FILE: &str = "/tmp/.app-picture";
    if violet::sys(&format!("picture {id}")).trim() != "ok 360 800" {
        return None;
    }
    let bytes = std::fs::read(FILE).ok();
    let _ = std::fs::remove_file(FILE);
    bytes.filter(|b| b.len() == 4 * pics::W * pics::H).map(|b| b.chunks_exact(4).map(|p| u32::from_le_bytes([p[0], p[1], p[2], 0xFF])).collect())
}

/// As large as the pages show it.
fn ready(px: Vec<u32>) -> Picture {
    Picture::ready_at(px, &[ONE])
}

impl Look {
    /// This app is going to be seen, these versions of it: the one that is here, then others.
    pub fn want(&mut self, id: &str, versions: &[String]) {
        // (what is there of it already is not read again; another version may be here since)
        if self.id == id && self.hear.is_some() {
            return;
        }
        if self.id != id {
            (self.id, self.wrote) = (id.into(), 0);
            (self.pics.clear(), self.none.clear());
        }
        let new: Vec<String> = versions.iter().filter(|v| !self.pics.contains_key(*v) && !self.none.contains(*v)).cloned().collect();
        self.pics.retain(|v, _| versions.contains(v));
        self.hear = None;
        if new.is_empty() {
            return;
        }
        self.here.clone_from(&versions[0]);
        let (tell, hear) = channel();
        let (id, live, folder, here) = (self.id.clone(), self.live, self.folder.clone(), versions[0].clone());
        std::thread::spawn(move || {
            let now = if new.contains(&here) { live(&id) } else { None };
            let of = |v: &String| {
                let last = kept(&folder, &id, v);
                if *v == here { now.clone().or(last).or_else(|| LOOKS.iter().find(|l| l.0 == id).and_then(|l| pics::png(l.1))) } else { last }
            };
            let all = new.iter().map(|v| (v.clone(), of(v).map(ready))).collect();
            // (whoever waits for it has it before it is kept)
            let _ = tell.send(all);
            if let Some(now) = now {
                keep(&folder, &id, &here, &now);
            }
        });
        self.hear = Some(hear);
    }
    /// Its page opens now.
    pub fn take(&mut self, id: &str, versions: &[String]) {
        self.want(id, versions);
        if let Some(new) = self.hear.as_ref().and_then(|hear| hear.recv_timeout(WAITS).ok()) {
            self.heard(new);
        }
    }
    fn heard(&mut self, new: Seen) {
        for (version, pic) in new {
            match pic {
                Some(pic) => drop(self.pics.insert(version, pic)),
                None => drop(self.none.insert(version)),
            }
        }
        self.hear = None;
    }
    /// Pictures that were not there in time have come: each fades in. True as long as one does.
    pub fn come(&mut self) -> bool {
        if let Some(new) = self.hear.as_ref().and_then(|hear| hear.try_recv().ok()) {
            new.iter().filter_map(|p| p.1.as_ref()).for_each(Picture::comes);
            self.heard(new);
        }
        self.fades()
    }
    /// One that came late is on its way into the page.
    pub fn fades(&self) -> bool {
        self.pics.values().any(|p| p.there() < 1.0)
    }
    /// They are still on their way.
    pub fn waits(&self) -> bool {
        self.hear.is_some()
    }
    /// There is a picture of this version of the app, whether it has been read or not; the one that is here has one in the store too.
    pub fn has(&self, id: &str, version: &str) -> bool {
        self.of(id, version).is_some() || !(self.id == id && self.none.contains(version)) && (file_of(&self.folder, id, version).exists() || LOOKS.iter().any(|l| l.0 == id))
    }
    /// Somebody comes back from the app whose page is open: this version of it looks as they left it. True: another picture is there than was.
    pub fn seen(&mut self, id: &str, version: &str) -> bool {
        let Some(px) = (self.live)(id) else { return false };
        let is = px.iter().fold(0xCBF2_9CE4_8422_2325u64, |h, p| (h ^ u64::from(*p)).wrapping_mul(0x100_0000_01B3));
        if self.wrote == is && self.of(id, version).is_some() {
            return false;
        }
        if self.id != id {
            self.id = id.into();
            self.pics.clear();
        }
        self.none.clear();
        (self.wrote, self.here) = (is, version.into());
        let (folder, id, version, keeps) = (self.folder.clone(), self.id.clone(), version.to_string(), px.clone());
        self.pics.insert(version.clone(), ready(px));
        std::thread::spawn(move || keep(&folder, &id, &version, &keeps));
        true
    }
    pub fn of(&self, id: &str, version: &str) -> Option<&Picture> {
        self.pics.get(version).filter(|_| self.id == id)
    }
    /// Those of the app `id`, by the words of its versions.
    pub fn all(&self, id: &str) -> &HashMap<String, Picture> {
        if self.id == id { &self.pics } else { &self.others }
    }
    /// An app that is gone takes what is kept of it along.
    pub fn only(&self, installed: &HashSet<String>) {
        for file in files(&self.folder) {
            if !installed.contains(&file.id) {
                let _ = std::fs::remove_file(file.path);
            }
        }
    }
    /// Of which versions there is a picture, by app.
    pub fn list(&self) -> HashMap<String, Vec<String>> {
        let mut all: HashMap<String, Vec<String>> = HashMap::new();
        for file in files(&self.folder) {
            all.entry(file.id).or_default().extend(file.version);
        }
        all
    }
    /// Pictures from before versions were told apart: `of` says which version of an app one is of that was taken then (seconds since 1970).
    pub fn adopt(&self, of: impl Fn(&str, i64) -> Option<String>) {
        for file in files(&self.folder).into_iter().filter(|f| f.version.is_none()) {
            let at = file.at.duration_since(SystemTime::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
            let _ = match of(&file.id, at) {
                Some(version) => std::fs::rename(&file.path, file_of(&self.folder, &file.id, &version)),
                None => std::fs::remove_file(&file.path),
            };
        }
    }
}

struct File {
    path: PathBuf,
    id: String,
    version: Option<String>,
    at: SystemTime,
}
/// What is kept, the newest first.
fn files(folder: &Path) -> Vec<File> {
    let all = std::fs::read_dir(folder).into_iter().flatten().flatten().filter_map(|f| {
        let path = f.path();
        let name = path.file_name()?.to_str()?.strip_suffix(".png")?.to_string();
        let (id, version) = name.split_once('@').map_or((name.as_str(), None), |(id, v)| (id, Some(v.to_string())));
        Some(File { id: id.into(), version, at: f.metadata().and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH), path })
    });
    let mut all: Vec<_> = all.collect();
    all.sort_by(|a, b| b.at.cmp(&a.at));
    all
}
fn file_of(folder: &Path, id: &str, version: &str) -> PathBuf {
    folder.join(format!("{id}@{version}.png"))
}
fn kept(folder: &Path, id: &str, version: &str) -> Option<Vec<u32>> {
    pics::png(&std::fs::read(file_of(folder, id, version)).ok()?)
}
fn keep(folder: &Path, id: &str, version: &str, px: &[u32]) {
    let (file, part) = (file_of(folder, id, version), folder.join(".new"));
    // (all of it or nothing: a phone may lose its power at any time)
    let done = std::fs::create_dir_all(folder).and_then(|()| std::fs::write(&part, png(px))).and_then(|()| std::fs::rename(&part, &file));
    if let Err(e) = done {
        println!("myviolet: what {id} looks like is not kept: {e}");
    }
    let all = files(folder);
    let mine = all.iter().filter(|f| f.id == id).skip(OF_ONE);
    for old in mine.chain(all.iter().skip(KEPT)) {
        let _ = std::fs::remove_file(&old.path);
    }
}

/// A PNG of 360 x 800 pixels, each row as what it differs from the one above it.
fn png(px: &[u32]) -> Vec<u8> {
    let mut raw = Vec::with_capacity((1 + 3 * pics::W) * pics::H);
    let mut above = [0u32; pics::W];
    for row in px.chunks_exact(pics::W) {
        raw.push(2);
        for (p, up) in row.iter().zip(&above) {
            raw.extend([16, 8, 0].map(|k| ((p >> k) as u8).wrapping_sub((up >> k) as u8)));
        }
        above.copy_from_slice(row);
    }
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut chunk = |kind: &[u8; 4], data: &[u8]| {
        out.extend((data.len() as u32).to_be_bytes());
        let from = out.len();
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        let crc = out[from..].iter().fold(!0u32, |c, b| (0..8).fold(c ^ u32::from(*b), |c, _| if c & 1 != 0 { c >> 1 ^ 0xEDB8_8320 } else { c >> 1 }));
        out.extend((!crc).to_be_bytes());
    };
    let size = [(pics::W as u32).to_be_bytes(), (pics::H as u32).to_be_bytes()].concat();
    chunk(b"IHDR", &[&size[..], &[8, 2, 0, 0, 0]].concat());
    chunk(b"IDAT", &miniz_oxide::deflate::compress_to_vec_zlib(&raw, 4));
    chunk(b"IEND", &[]);
    out
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A folder of its own for each test that keeps something.
    pub fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("myviolet-looks-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder
    }
    /// A picture of a version, all of it one colour.
    pub fn put(folder: &Path, id: &str, version: &str, colour: u32) {
        pic(folder, id, version, &vec![colour; pics::W * pics::H]);
    }
    pub fn pic(folder: &Path, id: &str, version: &str, px: &[u32]) {
        keep(folder, id, version, px);
    }
    /// An app that runs, and has no look but its name.
    fn runs(id: &str) -> Option<Vec<u32>> {
        id.starts_with("runs").then(|| (0..pics::W * pics::H).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8 ^ id.len() as u32).collect())
    }
    /// Written beside what is drawn: it is there in a moment.
    fn waits(mut what: impl FnMut() -> bool) -> bool {
        (0..400).any(|_| what() || { std::thread::sleep(Duration::from_millis(5)); false })
    }
    fn words(all: &[&str]) -> Vec<String> {
        all.iter().map(|v| v.to_string()).collect()
    }
    const ONE: &str = "t5";
    /// Its page opens, and all that comes late has come.
    fn take(look: &mut Look, id: &str, versions: &[&str]) {
        look.take(id, &words(versions));
        assert!(waits(|| { look.come(); !look.waits() }));
    }

    #[test]
    fn apps_look_as_in_the_store() {
        for (id, png) in LOOKS {
            assert_eq!(pics::png(png).map(|px| px.len()), Some(pics::W * pics::H), "{id}");
        }
        let mut look = Look { live: |_| None, folder: folder("store"), ..Look::default() };
        look.want("sunslip", &words(&[ONE]));
        assert!(look.of("sunslip", ONE).is_none() && look.waits() && look.has("sunslip", ONE), "it is on its way");
        // (this machine may take longer for it than a page waits: then it comes, and fades in)
        assert!(waits(|| look.come() || look.of("sunslip", ONE).is_some()) && !look.waits());
        assert!(look.of("sunslip", ONE).is_some() && look.of("pebbles", ONE).is_none());
        // another one takes its place, and one that has none has none
        take(&mut look, "tide", &[ONE]);
        assert!(look.of("tide", ONE).is_none() && look.of("sunslip", ONE).is_none() && !look.has("tide", ONE));
    }

    /// First as it looks now, then as it looked last, then as in the store.
    #[test]
    fn an_app_looks_as_it_looked_last() {
        let folder = folder("last");
        let mut look = Look { live: runs, folder: folder.clone(), ..Look::default() };
        take(&mut look, "runs", &[ONE]);
        assert!(look.of("runs", ONE).is_some() && waits(|| kept(&folder, "runs", ONE).is_some()));
        assert!(kept(&folder, "runs", ONE) == runs("runs"), "dot for dot");
        // it runs no more: the phone has what it kept
        let mut look = Look { live: |_| None, folder: folder.clone(), ..Look::default() };
        take(&mut look, "runs", &[ONE]);
        assert!(look.of("runs", ONE).is_some());
        take(&mut look, "sunslip", &[ONE]);
        assert!(look.of("sunslip", ONE).is_some());
        // somebody comes back from an app that had no picture; from one that looks as before nothing is another
        let mut look = Look { live: |_| None, folder: folder.clone(), ..Look::default() };
        take(&mut look, "runs too", &[ONE]);
        assert!(look.of("runs too", ONE).is_none() && !look.seen("runs too", ONE));
        look.live = runs;
        assert!(look.seen("runs too", ONE) && look.of("runs too", ONE).is_some() && !look.seen("runs too", ONE));
        assert!(waits(|| kept(&folder, "runs too", ONE).is_some()));
        // what is gone from the phone is gone here
        look.only(&HashSet::from(["runs".to_string()]));
        assert!(kept(&folder, "runs", ONE).is_some() && kept(&folder, "runs too", ONE).is_none());
        let _ = std::fs::remove_dir_all(folder);
    }

    /// A new version has a picture of its own, and the one before it keeps the one it had. The store's picture is of the one that is here alone.
    #[test]
    fn every_version_has_its_own() {
        let folder = folder("versions");
        let mut look = Look { live: runs, folder: folder.clone(), ..Look::default() };
        take(&mut look, "runs", &["t5"]);
        assert!(waits(|| kept(&folder, "runs", "t5").is_some()));
        take(&mut look, "runs", &["t9", "t5"]);
        assert!(look.of("runs", "t9").is_some() && look.of("runs", "t5").is_some());
        assert!(waits(|| look.list().get("runs").is_some_and(|v| v.len() == 2)), "{:?}", look.list());
        look.live = |_| None;
        take(&mut look, "sunslip", &["2.0", "1.0"]);
        assert!(look.of("sunslip", "2.0").is_some() && look.of("sunslip", "1.0").is_none());
        // one from before versions were told apart
        std::fs::rename(file_of(&folder, "runs", "t5"), folder.join("runs.png")).unwrap();
        std::fs::write(folder.join("gone.png"), b"x").unwrap();
        assert_eq!(look.list()["runs"], ["t9"]);
        look.adopt(|id, at| (id == "runs" && at > 1_700_000_000).then(|| "t3".into()));
        let mut all = look.list();
        all.values_mut().for_each(|v| v.sort());
        assert_eq!(all, HashMap::from([("runs".to_string(), words(&["t3", "t9"]))]));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn so_many_are_kept() {
        let (folder, px) = (folder("many"), runs("runs").unwrap());
        // (a page of an app is small, noise is not)
        let page: Vec<u32> = (0..pics::W * pics::H).map(|i| if i / pics::W % 60 < 40 && i % pics::W > 20 { 0xFFF0_F0F0 } else { 0xFFFF_FFFF }).collect();
        assert!(png(&page).len() < 20_000, "{}", png(&page).len());
        for n in 0..6 {
            keep(&folder, "one", &format!("t{n}"), &px);
            std::thread::sleep(Duration::from_millis(12));
        }
        assert!((0..6).all(|n| kept(&folder, "one", &format!("t{n}")).is_some() == (n >= 2)), "the last four of one app");
        for n in 0..KEPT {
            keep(&folder, &format!("app{n}"), "t1", &page);
            std::thread::sleep(Duration::from_millis(12));
        }
        assert_eq!((files(&folder).len(), kept(&folder, "one", "t5").is_none()), (KEPT, true), "those seen last");
        let _ = std::fs::remove_dir_all(folder);
    }
}
