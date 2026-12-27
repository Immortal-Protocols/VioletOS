//! What the Store lists (os/apps/extra.js and os/apps/store.js, HANDOFF section 0, round 25):
//! the applications that could be fetched, each with its kind, who made it, a line about it,
//! what of the phone it may use and where it comes from, and the applications on the handset.
//!
//! What is real on the handset is used: which applications are here (`/apps/.home`) and what
//! an application of the image may use (its manifest's `caps:`, `/apps/.manifests`). The
//! rest of an entry is the design's catalogue (extra.js). How often something was fetched, its
//! size and its version are stand-ins in the design and the handset has none of them, so they
//! are not here at all: the page shows the design's own sign for a figure that is missing.
//! Nothing here draws or reads a clock, so all of it can be checked.

use crate::github::{self, RemoteRepo, RepoKind};

/// The kinds under the search field, pinned with it (`KINDS` in extra.js; 8 Dec: Mine, your own
/// applications made with Violet, second).
pub const KINDS: [&str; 6] = ["Top", "Mine", "Games", "Tools", "Media", "All"];
pub const TOP: usize = 0;
/// Your own applications (the kind Mine), opened from the first page's tile Yours in Studio.
pub const MINE: usize = 1;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Kind {
    /// Yours: made with Violet (My Violet's list, ../../myviolet/src/mine.rs).
    Mine,
    Games,
    Tools,
    Media,
}

impl From<RepoKind> for Kind {
    fn from(k: RepoKind) -> Self {
        match k {
            RepoKind::Games => Kind::Games,
            RepoKind::Tools => Kind::Tools,
            RepoKind::Media => Kind::Media,
        }
    }
}

impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Kind::Mine => KINDS[1],
            Kind::Games => KINDS[2],
            Kind::Tools => KINDS[3],
            Kind::Media => KINDS[4],
        }
    }

    /// The kind chosen under the search field, if it is one (Top and All are not).
    pub fn chosen(index: usize) -> Option<Kind> {
        match index {
            1 => Some(Kind::Mine),
            2 => Some(Kind::Games),
            3 => Some(Kind::Tools),
            4 => Some(Kind::Media),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    /// The application's own name on the handset (what opens it), or the catalogue's name for
    /// one that is not here.
    pub id: String,
    /// What the Store knows it by while it is asked for and arrives: the catalogue's name,
    /// which stays the same when the application comes under a name of its own (Browser
    /// arrives as `ladybird`, Camera as `obskura`, Messages as `buzz`).
    /// For a discovered app, the case-folded GitHub owner/repository. A package ID
    /// alone cannot identify a listing, even when there is only one result today.
    pub key: String,
    pub title: String,
    pub picture: String,
    pub installed: bool,
    pub kind: Option<Kind>,
    /// Who made it ("by {maker}").
    pub maker: Option<String>,
    /// A line about it.
    pub line: Option<String>,
    /// None when details are unavailable. An empty list means the manifest
    /// explicitly declared `caps:` with no capabilities.
    pub uses: Option<Vec<String>>,
    /// Where it comes from.
    pub from: Option<String>,
    /// (8 Dec, Studio) How often it was fetched: the design's stand-in figure (extra.js
    /// `fetched`), by which Studio's Top ranks and which its second line prints; 0 for an
    /// application the catalogue does not know.
    pub fetched: u32,
    /// (8 Dec) One of yours: when it was made, and whether its source is open.
    pub made: Option<(&'static str, bool)>,
    /// True when the handset image carries a manifest for this app in `/apps/.manifests`.
    pub built_in: bool,
    /// Preserve the runtime title as well as the size. A curated title can differ.
    pub installation: Option<Installed>,
    /// True for Store/Agent installations that are not built in.
    pub removable: bool,
}

impl Entry {
    /// A game is held by the Arcade, not by Home (round 25).
    pub fn game(&self) -> bool {
        self.kind == Some(Kind::Games)
    }

    /// One of your own (Mine).
    pub fn mine(&self) -> bool {
        self.kind == Some(Kind::Mine)
    }
}

/// One application of the design's catalogue, and the names it may have on the handset.
struct Known {
    title: &'static str,
    picture: &'static str,
    ids: &'static [&'static str],
    kind: Kind,
    maker: &'static str,
    line: &'static str,
    uses: &'static [&'static str],
    from: Option<&'static str>,
    fetched: u32,
}

/// The maker of the phone's own games (extra.js `by`).
const WONDERDAWG: &str = "wonderdawg";
const AGENT: &str = "the agent";

/// The catalogue of extra.js, in its order, without the stand-ins (fetched, size, version).
const KNOWN: &[Known] = &[
    Known { title: "Weather", picture: "weather", ids: &["weather"], kind: Kind::Tools, maker: AGENT, line: "The sky over where you are, for the next hours and days.", uses: &["net", "location"], from: None, fetched: 18420 },
    Known { title: "Browser", picture: "browser", ids: &["ladybird", "browser"], kind: Kind::Tools, maker: "LadybirdBrowser", line: "The web, drawn by Ladybird.", uses: &["net"], from: Some("github.com/LadybirdBrowser/ladybird"), fetched: 15210 },
    Known { title: "Camera", picture: "camera", ids: &["obskura", "camera"], kind: Kind::Media, maker: AGENT, line: "Stills from the lens at the back, kept on the phone.", uses: &["camera"], from: Some("github.com/wonderdawg/violetos-obskura"), fetched: 12980 },
    Known { title: "Messages", picture: "messages", ids: &["buzz", "messages", "bitchat"], kind: Kind::Tools, maker: AGENT, line: "Letters to people near you, from phone to phone, without a network.", uses: &["net"], from: None, fetched: 9640 },
    // round 29: Community is not built yet (its first version was taken off); its tile on Home
    // opens its page here, "not built yet", and the agent's key
    Known { title: "Community", picture: "community", ids: &["community"], kind: Kind::Tools, maker: AGENT, line: "The people who build the system: where they are, who is at work now, and what each has given.", uses: &["net"], from: None, fetched: 6120 },
    Known { title: "Calendar", picture: "calendar", ids: &["calendar"], kind: Kind::Tools, maker: AGENT, line: "Days and what is planned for them.", uses: &[], from: None, fetched: 7310 },
    Known { title: "Moon Lander", picture: "moonlander", ids: &["moonlander"], kind: Kind::Games, maker: WONDERDAWG, line: "Bring the lander down on the pad with the fuel you have.", uses: &[], from: Some("github.com/wonderdawg/violetos-moonlander"), fetched: 21350 },
    Known { title: "Hypernova", picture: "hypernova", ids: &["hypernova"], kind: Kind::Games, maker: WONDERDAWG, line: "Hold out as the star comes apart around you.", uses: &[], from: Some("github.com/wonderdawg/violetos-hypernova"), fetched: 16870 },
    Known { title: "Orbit", picture: "orbit", ids: &["orbit"], kind: Kind::Games, maker: WONDERDAWG, line: "One touch changes your orbit. Miss what crosses it.", uses: &[], from: Some("github.com/wonderdawg/violetos-orbit"), fetched: 11240 },
    Known { title: "Stack", picture: "stack", ids: &["stack"], kind: Kind::Games, maker: WONDERDAWG, line: "Set each block squarely on the one before. What overhangs is lost.", uses: &[], from: Some("github.com/wonderdawg/violetos-stack"), fetched: 14530 },
    Known { title: "Bastion", picture: "bastion", ids: &["bastion"], kind: Kind::Games, maker: WONDERDAWG, line: "One tower, and everything that comes for it.", uses: &[], from: Some("github.com/wonderdawg/violetos-bastion"), fetched: 8120 },
    Known { title: "Skybreak", picture: "skybreak", ids: &["skybreak"], kind: Kind::Games, maker: WONDERDAWG, line: "Fly low and fast under what falls from the sky.", uses: &[], from: Some("github.com/nskpaun/skybreak-arena"), fetched: 6940 },
    Known { title: "Violet City", picture: "violetcity", ids: &["violetcity"], kind: Kind::Games, maker: WONDERDAWG, line: "A city that grows a block at a time.", uses: &[], from: Some("github.com/wonderdawg/violetos-violetcity"), fetched: 5410 },
    Known { title: "Dice", picture: "dice", ids: &["dice"], kind: Kind::Tools, maker: WONDERDAWG, line: "One to six dice, thrown by shaking the phone.", uses: &[], from: None, fetched: 4380 },
    Known { title: "Scorekeeper", picture: "scorekeeper", ids: &["scorekeeper"], kind: Kind::Tools, maker: WONDERDAWG, line: "The score of a game at the table, for up to six.", uses: &[], from: None, fetched: 3020 },
];

/// The image app's own section of `/apps/.manifests`. An app can have a
/// section (for example, for shared data) without declaring capabilities.
pub fn caps_of(manifests: &str, id: &str) -> Option<Vec<String>> {
    let mut lines = manifests.lines();
    lines.find(|line| line.trim_end().strip_prefix('@') == Some(id))?;
    declared_caps(lines.take_while(|line| !line.starts_with('@')))
}

/// Match the manifest grammar in system/sentinel/decide.rs, including
/// multiple caps lines. Keep unfamiliar names visible as declarations.
pub(crate) fn declared_caps<'a>(lines: impl Iterator<Item = &'a str>) -> Option<Vec<String>> {
    let mut caps = None;
    for line in lines {
        let line = line.split('#').next().unwrap_or_default();
        let Some((key, words)) = line.split_once(':') else { continue };
        if key.trim() == "caps" {
            let list = caps.get_or_insert_with(Vec::new);
            let names = words.split(|c: char| c.is_whitespace() || c == ',');
            list.extend(names.filter(|w| !w.is_empty()).map(String::from));
        }
    }
    caps
}

pub fn permission_label(uses: Option<&[String]>) -> &'static str {
    match uses {
        None => "Permission details unavailable",
        Some([]) => "No permissions declared",
        Some(_) => "May request",
    }
}

/// Whether `/apps/.manifests` declares an `@id` section for a built-in image app.
pub fn has_manifest(manifests: &str, id: &str) -> bool {
    manifests.lines().any(|line| line.strip_prefix('@').is_some_and(|name| name.trim() == id))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Installed {
    pub bytes: u64,
    pub title: String,
    pub package: bool,
}

/// Runtime's appstore::list ends with a .free row. sys trims its trailing tab
/// and newline, returns an empty string on I/O failure, and reads at most 4 KiB.
/// A partial inventory can never tell us that a package slot is free.
pub fn parse_installed(reply: &str) -> Option<std::collections::HashMap<&str, Installed>> {
    if reply.len() >= 4096 { return None; }
    let mut apps = std::collections::HashMap::new();
    let mut lines = reply.lines();
    while let Some(line) = lines.next() {
        let mut fields = line.split('\t');
        let id = fields.next()?;
        let size = fields.next()?;
        if !size.bytes().all(|b| b.is_ascii_digit()) { return None; }
        let bytes = size.parse::<u64>().ok()?;
        if id == ".free" {
            return (matches!(fields.next(), None | Some("")) && fields.next().is_none()
                && lines.next().is_none()).then_some(apps);
        }
        if !(1..=23).contains(&id.len()) || !(1..=u32::MAX as u64).contains(&bytes)
            || !id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
        {
            return None;
        }
        let title = fields.next()?;
        let package = match fields.next() {
            None => false,
            Some("package") => true,
            _ => return None,
        };
        if fields.next().is_some() || apps.insert(id, Installed { bytes, title: title.to_owned(), package }).is_some() {
            return None;
        }
    }
    None
}

/// The catalogue from the applications on the handset ("NAME<TAB>TITLE" lines of
/// `/apps/.home`) and the image's manifests: the design's catalogue in its order, each one
/// that is here under its own name, then the rest of what is here by name.
#[cfg(test)]
pub fn build(home: &str, manifests: &str) -> Vec<Entry> {
    build_with_remote(home, manifests, &[])
}

/// Merge installed apps (`/apps/.home` + `/apps/.manifests`), curated `KNOWN` metadata, and
/// live/cached `topic:violetos` GitHub repositories without duplicates.
#[cfg(test)]
pub fn build_with_remote(home: &str, manifests: &str, remote: &[RemoteRepo]) -> Vec<Entry> {
    build_with_state(home, manifests, ".free\t0", remote)
}

/// Build the Store catalogue including `APPSTORE` installed byte sizes (`violet::sys("installed")`)
/// so removable Store/Agent-installed apps are distinguished from built-in image apps.
#[cfg(test)]
pub fn build_with_state(home: &str, manifests: &str, installed: &str, remote: &[RemoteRepo]) -> Vec<Entry> {
    build_with_sources(home, manifests, installed, remote, |_| None)
}

/// Only a Store receipt ties a removable package to its repository. Read it once per
/// installed app so a missing listing or a reordered response can't change the owner.
pub fn build_with_sources(
    home: &str, manifests: &str, installed: &str, remote: &[RemoteRepo],
    receipt: impl Fn(&str) -> Option<(String, u64)>,
) -> Vec<Entry> {
    let mut here: Vec<Entry> = Vec::new();
    for row in home.lines() {
        let Some((id, title)) = row.split_once('\t') else { continue };
        if id.is_empty() || id == "home" || id == "store" || id.starts_with('.') || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_') {
            continue;
        }
        if !here.iter().any(|e| e.id == id) {
            here.push(Entry { id: id.into(), key: id.into(), title: title.into(), picture: id.into(), installed: true, kind: None, maker: None, line: None, uses: None, from: None, fetched: 0, made: None, built_in: false, installation: None, removable: false });
        }
    }
    here.sort_by_key(|e| e.title.to_lowercase());
    let inventory = parse_installed(installed);
    let complete = inventory.is_some();
    let mut apps = inventory.unwrap_or_default();
    apps.retain(|_, app| !app.package);
    for entry in &mut here {
        let app = apps.get(entry.id.as_str());
        if has_manifest(manifests, &entry.id) || (complete && app.is_none()) { continue; }
        // A replacement made outside Store can leave the old receipt behind.
        // Matching sizes catch some changes but cannot prove publisher identity.
        if let Some((repo, _)) = app.and_then(|app| receipt(&entry.id).filter(|(_, size)| *size == app.bytes)) {
            entry.key = repo.to_ascii_lowercase();
            entry.maker = repo.split_once('/').map(|(owner, _)| owner.into());
            entry.from = Some(format!("github.com/{repo}"));
        } else {
            // Agent installs and unreadable receipts must stay local.
            entry.key = format!("local:{}", entry.id);
        }
    }
    // Preserve the GitHub ranking. Break ties by repository so a re-ordered
    // response cannot change the order of identically named results.
    let mut remote: Vec<_> = remote.iter().collect();
    remote.sort_by_cached_key(|r| (std::cmp::Reverse(r.stars), r.full_name.to_ascii_lowercase()));
    let mut seen = std::collections::HashSet::new();
    remote.retain(|r| seen.insert(r.full_name.to_ascii_lowercase()));
    let mut consumed = vec![false; remote.len()];
    let mut out = Vec::new();
    for k in KNOWN {
        // A title or package ID alone never identifies a publisher.
        let repo = k.from.and_then(github::normalize_repo);
        let found = here.iter().position(|e| {
            // Image apps keep their handset key. A Store install needs its exact source.
            (e.key == e.id && k.ids.contains(&e.id.as_str()))
                || repo.as_ref().is_some_and(|r| e.key.eq_ignore_ascii_case(r))
        });
        let r_idx = repo.as_ref().and_then(|name| remote.iter().position(|r| name.eq_ignore_ascii_case(&r.full_name)));
        if let Some(i) = r_idx {
            consumed[i] = true;
        }
        let mut entry = found.map(|i| here.remove(i)).unwrap_or_else(|| Entry {
            id: k.picture.into(),
            key: k.picture.into(),
            title: k.title.into(),
            picture: k.picture.into(),
            installed: false,
            kind: None,
            maker: None,
            line: None,
            uses: None,
            from: None,
            fetched: 0,
            made: None,
            built_in: false,
            installation: None,
            removable: false,
        });
        entry.key = k.picture.into();
        entry.title = k.title.into();
        entry.picture = k.picture.into();
        entry.kind = Some(k.kind);
        let publisher = repo.as_deref().and_then(|s| s.split_once('/')).map(|(owner, _)| owner);
        entry.maker = Some(publisher.unwrap_or(k.maker).into());
        entry.line = Some(k.line.into());
        entry.from = k
            .from
            .map(String::from)
            .or_else(|| r_idx.map(|i| format!("github.com/{}", remote[i].full_name)));
        // Catalogue hints apply only to local suggestions. They cannot
        // describe a publisher's release or establish an empty declaration.
        if !entry.installed && entry.from.is_none() && !k.uses.is_empty() {
            entry.uses = Some(k.uses.iter().map(|u| u.to_string()).collect());
        }
        entry.fetched = k.fetched;
        out.push(entry);
    }
    for (i, r) in remote.iter().enumerate() {
        if consumed[i] {
            continue;
        }
        let key = r.full_name.to_ascii_lowercase();
        let found = here.iter().position(|e| e.key == key);
        let mut entry = found.map(|idx| here.remove(idx)).unwrap_or_else(|| Entry {
            id: r.pkg_id.clone(),
            key,
            title: r.title.clone(),
            picture: r.pkg_id.clone(),
            installed: false,
            kind: None,
            maker: None,
            line: None,
            uses: None,
            from: None,
            fetched: 0,
            made: None,
            built_in: false,
            installation: None,
            removable: false,
        });
        if entry.title.is_empty() || !entry.installed {
            entry.title = r.title.clone();
        }
        entry.picture = r.pkg_id.clone();
        entry.kind = Some(r.kind.into());
        entry.maker = Some(r.owner.clone());
        if !r.description.is_empty() {
            entry.line = Some(r.description.clone());
        }
        entry.from = Some(format!("github.com/{}", r.full_name));
        out.push(entry);
    }
    out.extend(here);
    // what the image's manifest says comes before what the catalogue says
    for entry in out.iter_mut().filter(|e| e.installed) {
        // When Store::list() state is available (at least `.free\t...`), any
        // installed app without an APPSTORE entry is a built-in image app even
        // if it has no `@id` section in `/apps/.manifests` (e.g. `community`).
        let built_in = has_manifest(manifests, &entry.id)
            || (complete && !apps.contains_key(entry.id.as_str()));
        entry.built_in = built_in;
        entry.installation = apps.remove(entry.id.as_str());
        entry.removable = !built_in && entry.installation.is_some();
        entry.uses = caps_of(manifests, &entry.id);
    }
    out
}

/// The entries a search shows: those whose name holds what is typed, the earlier it stands
/// in the name the higher (`draw` in store.js); then those found by their identifier only.
pub fn narrowed<'a>(entries: &'a [Entry], query: &str) -> Vec<&'a Entry> {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return entries.iter().collect();
    }
    let mut found: Vec<(usize, &Entry)> = entries
        .iter()
        .filter_map(|e| e.title.to_lowercase().find(&q).or_else(|| e.id.contains(&q).then_some(usize::MAX)).map(|at| (at, e)))
        .collect();
    found.sort_by_key(|(at, _)| *at);
    found.into_iter().map(|(_, e)| e).collect()
}

/// What the list shows, and whether each bar carries its place: searching looks through
/// everything; otherwise the kind that is chosen. Top is everything with its place. The design
/// orders Top by how often each was fetched; the handset has no such count, so Top keeps the
/// catalogue's own order (HANDOFF round 25, "For the port").
pub fn shown<'a>(entries: &'a [Entry], query: &str, kind: usize) -> (Vec<&'a Entry>, bool) {
    if !query.trim().is_empty() {
        return (narrowed(entries, query), false);
    }
    match Kind::chosen(kind) {
        Some(k) => (entries.iter().filter(|e| e.kind == Some(k)).collect(), false),
        // (Top and All are the Store's: your own are under Mine, and found by a search)
        None => (entries.iter().filter(|e| !e.mine()).collect(), kind == TOP),
    }
}

/// Always name the publisher of a GitHub download, including in Top.
pub fn under_name(entry: &Entry, ranked: bool) -> Option<String> {
    if ranked && entry.from.is_none() {
        return None;
    }
    entry.maker.as_ref().map(|m| format!("by {m}").to_lowercase())
}

/// How often something was fetched, as store.js `count` writes it: "21k", "9.6k", "312".
pub fn count(n: u32) -> String {
    if n >= 1000 {
        let k = n as f64 / 1000.0;
        if n >= 10000 { format!("{}k", k.round()) } else { format!("{:.1}k", k) }
    } else {
        n.to_string()
    }
}

/// (8 Dec) Studio's Top: everything, the most fetched first (store.js `draw`); what the catalogue
/// does not know keeps its order after.
pub fn by_fetched<'a>(mut list: Vec<&'a Entry>) -> Vec<&'a Entry> {
    list.sort_by_key(|e| std::cmp::Reverse(e.fetched));
    list
}

/// A capability of the manifest in the phone's own words, with its picture (`USES` in
/// store.js). One the design does not name is shown by its word, with the picture for
/// "about" (the design's own fallback).
pub fn use_row(cap: &str) -> (&'static str, String) {
    match cap {
        "net" => ("wifi", "The network".into()),
        "location" => ("locate", "Where you are".into()),
        "mic" | "microphone" => ("mic", "The microphone".into()),
        "camera" => ("camera", "The camera".into()),
        "audio-out" => ("volume", "The loudspeaker".into()),
        other => ("info", other.into()),
    }
}

// ---------------------------------------------------------------- pictures

/// The pictures of 16 by 16 dots extra.js draws for the catalogue's applications that have
/// none in the system's art, by its own rules (`pic`): bit 0 is the leftmost column.
pub fn rule_picture(name: &str) -> Option<[u16; 16]> {
    type Rule = fn(f32, f32, f32, f32, f32) -> bool;
    fn between(v: f32, a: f32, b: f32) -> bool {
        v >= a && v <= b
    }
    let rule: Rule = match name {
        "moonlander" => |_, y, dx, _, _| {
            (between(y, 3.0, 7.0) && dx.hypot(y - 7.0) <= 4.6)
                || (between(y, 8.0, 9.0) && dx.abs() <= 4.5)
                || (between(y, 10.0, 12.0) && (dx.abs() - (2.5 + (y - 9.0))).abs() <= 0.6)
                || (y == 13.0 && (dx.abs() - 6.0).abs() <= 1.2)
                || (between(y, 11.0, 12.0) && dx.abs() <= 0.6)
        },
        "hypernova" => |_, _, dx, dy, d| {
            d <= 2.2 || (between(d, 4.0, 7.4) && (dx.abs() <= 0.6 || dy.abs() <= 0.6 || (dx.abs() - dy.abs()).abs() <= 0.6) && (d.round() as i32) % 2 == 0)
        },
        "orbit" => |x, y, dx, dy, d| d <= 2.3 || (dx.hypot(dy * 2.1) - 6.6).abs() <= 0.55 || (x - 13.0).hypot(y - 5.5) <= 1.2,
        "stack" => |x, y, _, _, _| {
            (between(y, 2.0, 4.0) && between(x, 5.0, 10.0)) || (between(y, 6.0, 8.0) && between(x, 3.0, 12.0)) || (between(y, 10.0, 13.0) && between(x, 1.0, 14.0))
        },
        "bastion" => |_, y, dx, _, _| {
            (between(y, 6.0, 13.0) && dx.abs() <= 5.5 && !(between(y, 9.0, 13.0) && dx.abs() <= 1.5))
                || (between(y, 2.0, 5.0) && [1.5f32, 5.5].iter().any(|c| (dx.abs() - c).abs() <= 0.6) && dx.abs() <= 6.0)
        },
        "skybreak" => |_, y, dx, _, _| between(y, 2.0, 12.0) && dx.abs() <= (y - 2.0) * 0.62 + 0.4 && !(y >= 9.0 && dx.abs() <= (y - 9.0) * 0.7),
        "violetcity" => |x, y, _, _, _| (between(x, 1.0, 4.0) && y >= 7.0) || (between(x, 6.0, 9.0) && y >= 2.0) || (between(x, 11.0, 14.0) && y >= 5.0),
        "dice" => |_, _, dx, dy, _| {
            let edge = dx.abs().max(dy.abs());
            edge <= 6.5 && !(edge <= 5.4 && ![(-3.0f32, -3.0f32), (3.0, -3.0), (0.0, 0.0), (-3.0, 3.0), (3.0, 3.0)].iter().any(|(a, b)| (dx - a).hypot(dy - b) <= 1.1))
        },
        "scorekeeper" => |x, y, _, _, _| {
            between(y, 3.0, 12.0)
                && ((between(x, 2.0, 6.0) && (y == 3.0 || y == 12.0 || x == 2.0 || x == 6.0))
                    || (between(x, 9.0, 13.0) && (x == 13.0 || y == 3.0 || y == 7.0 || y == 8.0 || y == 12.0 || (x == 9.0 && y >= 8.0))))
        },
        _ => return None,
    };
    let mut rows = [0u16; 16];
    for (y, row) in rows.iter_mut().enumerate() {
        for x in 0..16 {
            let (fx, fy) = (x as f32, y as f32);
            let (dx, dy) = (fx - 7.5, fy - 7.5);
            if rule(fx, fy, dx, dy, dx.hypot(dy)) {
                *row |= 1 << x;
            }
        }
    }
    Some(rows)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(text: &[&str]) -> [u16; 16] {
        let mut out = [0u16; 16];
        for (y, row) in text.iter().enumerate() {
            for (x, c) in row.chars().enumerate() {
                if c == '#' {
                    out[y] |= 1 << x;
                }
            }
        }
        out
    }

    const HOME: &str = "home\tHome\nstore\tStore\nladybird\tLadybird\nmusic\tMusic\nmoonlander\tMoon Lander\n.free\tx\nbad name\tBad\n";
    const MANIFESTS: &str = "@ladybird\n# a remark\ncaps: net\n@music\ncaps: net audio-out\ntmp: .locomo\n@notes\ncaps:\n";

    #[test]
    fn the_catalogue_is_the_designs_in_its_order_then_what_is_here() {
        let all = build(HOME, MANIFESTS);
        let ids: Vec<_> = all.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(&ids[..8], ["weather", "ladybird", "camera", "messages", "community", "calendar", "moonlander", "hypernova"]);
        assert_eq!(ids.last(), Some(&"music"), "the handset's own applications come after the catalogue");
        assert!(!ids.contains(&"home") && !ids.contains(&"store") && !ids.contains(&".free"));
        let browser = &all[1];
        assert_eq!((browser.title.as_str(), browser.picture.as_str(), browser.installed), ("Browser", "browser", true));
        assert_eq!((browser.id.as_str(), browser.key.as_str()), ("ladybird", "browser"), "it opens by its own name; the Store knows it by the catalogue's");
        assert!(all.iter().all(|e| all.iter().filter(|o| o.key == e.key).count() == 1), "one entry for each key");
        assert_eq!(browser.maker.as_deref(), Some("LadybirdBrowser"));
        assert_eq!(browser.from.as_deref(), Some("github.com/LadybirdBrowser/ladybird"));
        let lander = all.iter().find(|e| e.id == "moonlander").unwrap();
        assert!(lander.installed && lander.game());
        let music = all.iter().find(|e| e.id == "music").unwrap();
        assert_eq!((music.kind, music.maker.as_ref()), (None, None), "nothing is made up for an application the catalogue does not know");
    }

    #[test]
    fn what_it_may_use_is_the_manifests_where_the_image_has_one() {
        assert_eq!(caps_of(MANIFESTS, "music"), Some(vec!["net".to_string(), "audio-out".to_string()]));
        assert_eq!(caps_of(MANIFESTS, "notes"), Some(vec![]));
        assert_eq!(caps_of(MANIFESTS, "weather"), None);
        let all = build(HOME, MANIFESTS);
        assert_eq!(all.iter().find(|e| e.id == "music").unwrap().uses.as_ref().unwrap(), &["net", "audio-out"]);
        assert_eq!(all[0].uses.as_ref().unwrap(), &["net", "location"], "not here: the catalogue's word");
        assert_eq!(use_row("net"), ("wifi", "The network".to_string()));
        assert_eq!(use_row("mic"), ("mic", "The microphone".to_string()));
        assert_eq!(use_row("audio-out"), ("volume", "The loudspeaker".to_string()));
        assert_eq!(use_row("bluetooth"), ("info", "bluetooth".to_string()));
    }

    #[test]
    fn permission_labels_follow_the_current_declaration_only() {
        let home = "weather\tWeather\n";
        let weather = |manifest| build(home, manifest).into_iter().find(|e| e.id == "weather").unwrap().uses;
        let selected = weather("@weather\ncaps: net, location # note\ncaps : audio-out\n");
        assert_eq!(permission_label(selected.as_deref()), "May request");
        assert_eq!(selected.unwrap(), ["net", "location", "audio-out"]);
        let empty = weather("@weather\ncaps: # none\n@other\ncaps: net\n");
        assert_eq!(permission_label(empty.as_deref()), "No permissions declared");
        for manifest in ["", "@weather\ndata: files\n@other\ncaps: net\n", "@weather\n# caps:\n"] {
            assert_eq!(permission_label(weather(manifest).as_deref()), "Permission details unavailable");
        }
        let suggestions = build("", "");
        assert!(suggestions.iter().find(|e| e.id == "calendar").unwrap().uses.is_none());
        assert!(suggestions.iter().find(|e| e.id == "camera").unwrap().uses.is_none());
    }

    #[test]
    fn kinds_filter_top_ranks_and_a_search_looks_through_everything() {
        let all = build("", "");
        let names = |q: &str, k: usize| shown(&all, q, k).0.iter().map(|e| e.title.clone()).collect::<Vec<_>>();
        assert_eq!(names("", 2), ["Moon Lander", "Hypernova", "Orbit", "Stack", "Bastion", "Skybreak", "Violet City"]);
        assert_eq!(names("", 4), ["Camera"]);
        assert_eq!(names("", 3).len(), 7, "Tools: and Community, not built yet (round 29)");
        assert_eq!(names("", TOP), names("", 5), "no counts on the handset: Top keeps the catalogue's order");
        assert!(shown(&all, "", TOP).1 && !shown(&all, "", 5).1 && !shown(&all, "", 2).1);
        // a search ignores the kind, and its bars carry no place
        assert_eq!(names("ca", 1), ["Camera", "Calendar"]);
        assert!(!shown(&all, "ca", TOP).1);
        assert!(names("tides", TOP).is_empty());
    }

    #[test]
    fn under_a_name_stands_who_made_it_and_never_a_made_up_count() {
        let all = build("", "");
        assert_eq!(under_name(&all[0], false).as_deref(), Some("by the agent"));
        assert_eq!(under_name(&all[1], false).as_deref(), Some("by ladybirdbrowser"));
        assert_eq!(under_name(&all[0], true), None);
    }

    #[test]
    fn typing_narrows_the_list_the_earlier_match_first() {
        let all = build("", "");
        let five = &all[..6];
        let names = |q: &str| narrowed(five, q).iter().map(|e| e.title.as_str()).collect::<Vec<_>>();
        assert_eq!(names(""), ["Weather", "Browser", "Camera", "Messages", "Community", "Calendar"]);
        assert_eq!(names("ca"), ["Camera", "Calendar"]);
        assert_eq!(names("e"), ["Weather", "Messages", "Camera", "Calendar", "Browser"]);
        assert!(names("tides").is_empty());
    }

    #[test]
    fn the_pictures_follow_the_rules_of_extra_js() {
        // handoff/screens/store-page.json: the dots of Moon Lander
        let lander = rows(&[
            "................",
            "................",
            "................",
            "......####......",
            ".....######.....",
            "....########....",
            "....########....",
            "...##########...",
            "...##########...",
            "...##########...",
            "....#......#....",
            "...#...##...#...",
            "..#....##....#..",
            ".##..........##.",
            "................",
            "................",
        ]);
        assert_eq!(rule_picture("moonlander"), Some(lander));
        for name in ["hypernova", "orbit", "stack", "bastion", "skybreak", "violetcity", "dice", "scorekeeper"] {
            let rows = rule_picture(name).unwrap();
            assert!(rows.iter().map(|r| r.count_ones()).sum::<u32>() > 12, "{name} draws something");
        }
        assert_eq!(rule_picture("weather"), None, "the system's own pictures are the system's");
    }

    #[test]
    fn merges_remote_topic_repos_and_dedupes_known_and_installed() {
        let remote = vec![
            RemoteRepo {
                full_name: "wonderdawg/violetos-hypernova".into(),
                name: "violetos-hypernova".into(),
                owner: "wonderdawg".into(),
                description: "Star game".into(),
                stars: 20,
                topics: vec!["violetos".into()],
                default_branch: "main".into(),
                pkg_id: "hypernova".into(),
                title: "Hypernova".into(),
                kind: RepoKind::Games,
            },
            RemoteRepo {
                full_name: "wonderdawg/violetos-kino".into(),
                name: "violetos-kino".into(),
                owner: "wonderdawg".into(),
                description: "Movies on the phone".into(),
                stars: 18,
                topics: vec!["violetos".into()],
                default_branch: "main".into(),
                pkg_id: "kino".into(),
                title: "Kino".into(),
                kind: RepoKind::Media,
            },
            RemoteRepo {
                full_name: "nskpaun/wifispeed".into(),
                name: "wifispeed".into(),
                owner: "nskpaun".into(),
                description: "Measure Wi-Fi throughput".into(),
                stars: 5,
                topics: vec!["violetos".into()],
                default_branch: "main".into(),
                pkg_id: "wifispeed".into(),
                title: "WifiSpeed".into(),
                kind: RepoKind::Tools,
            },
        ];
        let all = build_with_sources("kino\tKino\n", "", "kino\t100\tKino\n.free\t0", &remote,
            |_| Some(("wonderdawg/violetos-kino".into(), 100)));
        assert_eq!(all.iter().filter(|e| e.key == "hypernova").count(), 1, "KNOWN entry is not duplicated");
        let hypernova = all.iter().find(|e| e.key == "hypernova").unwrap();
        assert_eq!(hypernova.from.as_deref(), Some("github.com/wonderdawg/violetos-hypernova"));
        let kino = all.iter().find(|e| e.key == "wonderdawg/violetos-kino").unwrap();
        assert!(kino.installed);
        assert_eq!(kino.kind, Some(Kind::Media));
        assert_eq!(kino.from.as_deref(), Some("github.com/wonderdawg/violetos-kino"));
        let wifi = all.iter().find(|e| e.key == "nskpaun/wifispeed").unwrap();
        assert!(!wifi.installed);
        assert_eq!(wifi.kind, Some(Kind::Tools));
        for entry in [hypernova, kino, wifi] {
            assert_eq!(permission_label(entry.uses.as_deref()), "Permission details unavailable");
        }
    }

    #[test]
    fn installed_state_distinguishes_built_in_vs_removable_and_merges_bitchat() {
        let home = "ladybird\tLadybird\nmoonlander\tMoon Lander\nbitchat\tbitchat\ncommunity\tCommunity\n";
        let manifests = "@ladybird\ncaps: net\n@bitchat\ncaps: hci\n";
        let installed = "python\t15406558\tPython\tpackage\nmoonlander\t262144\tLander on disk\nladybird\t2999800\tLadybird\n.free\t1048576\t\n";
        let all = build_with_sources(home, manifests, installed, &[], |_| Some(("wonderdawg/violetos-moonlander".into(), 262144)));

        let apps = parse_installed(installed).unwrap();
        assert_eq!(apps["moonlander"].bytes, 262144);
        assert!(apps["python"].package);
        assert!(!apps.contains_key(".free"));

        let browser = all.iter().find(|e| e.key == "browser").unwrap();
        assert!(browser.installed && browser.built_in);
        assert!(!browser.removable, "built-in image manifest overrides APPSTORE removability");

        let community = all.iter().find(|e| e.key == "community").unwrap();
        assert!(community.installed && community.built_in && !community.removable, "manifestless initfs apps with no APPSTORE entry stay built-in");

        let lander = all.iter().find(|e| e.key == "moonlander").unwrap();
        assert!(lander.installed && !lander.built_in && lander.removable);
        assert_ne!(lander.title, apps["moonlander"].title);
        assert_eq!(lander.installation.as_ref(), Some(&apps["moonlander"]));

        assert_eq!(all.iter().filter(|e| e.id == "bitchat").count(), 1);
        let messages = all.iter().find(|e| e.key == "messages").unwrap();
        assert_eq!(messages.id, "bitchat");
        assert!(messages.installed && messages.built_in && !messages.removable);
        assert_eq!(messages.uses.as_ref().unwrap(), &["hci"]);
    }

    #[test]
    fn missing_inventory_or_an_outdated_receipt_cannot_claim_an_installed_app() {
        for reply in ["", "ladybird\t100\tLocal\n", "ladybird\t101\tLocal\n.free\t0"] {
            let all = build_with_sources("ladybird\tLocal\n", "", reply, &[],
                |_| Some(("LadybirdBrowser/ladybird".into(), 100)));
            let local = all.iter().find(|e| e.installed).unwrap();
            assert_eq!(local.title, "Local");
            assert!(local.from.is_none() && !local.built_in);
            assert_eq!(local.removable, reply.ends_with(".free\t0"));
            assert!(!all.iter().find(|e| e.key == "browser").unwrap().installed);
        }
    }

    #[test]
    fn a_shared_package_id_never_transfers_installed_state_between_listings() {
        let repos = github::parse_search_json(br#"{"items":[
            {"full_name":"Ada/abcdefghijkl-one"}, {"full_name":"Bob/abcdefghijkl-two"},
            {"full_name":"ADA/abcdefghijkl-one"}
        ]}"#).unwrap();
        let build = |source: Option<&str>, rows: &[RemoteRepo]| build_with_sources(
            "abcdefghijkl\tMy Journal\n", "", "abcdefghijkl\t4096\tMy Journal\n.free\t0", rows,
            |_| source.map(|repo| (repo.into(), 4096)),
        );
        let mut cached = github::decode_cache(&github::encode_cache(&repos));
        cached.reverse();
        for rows in [&repos, &cached] {
            let all = build(Some("BOB/abcdefghijkl-two"), rows);
            let hits: Vec<_> = all.iter().filter(|e| e.id == "abcdefghijkl").collect();
            assert_eq!(hits.len(), 2, "only a duplicate repository is collapsed");
            assert_eq!(hits[0].key, "ada/abcdefghijkl-one");
            assert!(!hits[0].installed && !hits[0].removable);
            assert!(hits[0].installation.is_none());
            assert_eq!(hits[1].key, "bob/abcdefghijkl-two");
            assert!(hits[1].installed && hits[1].removable);
            assert_eq!(hits[1].installation.as_ref().unwrap().bytes, 4096);
            assert_eq!(hits[1].title, "My Journal");
            assert_eq!(under_name(hits[1], true).as_deref(), Some("by bob"));
        }
        let missing = build(Some("Bob/abcdefghijkl-two"), &repos[..1]);
        assert!(missing.iter().any(|e| e.installed && e.key == "bob/abcdefghijkl-two"));
        let unclaimed = build(None, &repos);
        assert!(unclaimed.iter().any(|e| e.installed && e.from.is_none() && e.removable));
        assert_eq!(unclaimed.iter().filter(|e| e.id == "abcdefghijkl" && !e.installed).count(), 2);
    }

    #[test]
    fn a_matching_slug_cannot_supply_a_curated_tiles_repository() {
        let repos = github::parse_search_json(br#"{"items":[
            {"full_name":"Ada/weather"}, {"full_name":"Ada/violetos-hypernova"}
        ]}"#).unwrap();
        let all = build_with_remote("", "", &repos);
        let entry = |key| all.iter().find(|e| e.key == key).unwrap();
        assert!(entry("weather").from.is_none());
        assert_eq!(entry("hypernova").from.as_deref(), Some("github.com/wonderdawg/violetos-hypernova"));
        assert_eq!(entry("ada/weather").maker.as_deref(), Some("Ada"));
        assert_eq!(entry("ada/violetos-hypernova").maker.as_deref(), Some("Ada"));
    }
}
