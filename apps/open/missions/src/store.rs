//! Local persistence for started mission issue numbers (`/data/missions/started.json`)
//! and optional last-fetched cache (`/data/missions/cache.json`).
//!
//! The cache is used ONLY for instant initial rendering while refreshing live
//! data in the background; if no cache has ever been written, `load_cache()`
//! returns `None` so an offline device shows a clean Offline + Retry state.

use std::collections::BTreeSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use crate::github::json;
use crate::model::{
    sort_and_rank_contributors, sort_missions, Category, Contributor, Mission, Tier,
};

pub const STARTED_FILE: &str = "/data/missions/started.json";
pub const CACHE_FILE: &str = "/data/missions/cache.json";
pub const LEADERBOARD_CACHE_FILE: &str = "/data/missions/leaderboard.json";

fn host_skip_fs() -> bool {
    cfg!(target_os = "macos") && std::env::var_os("VIOLET_FAKE_DATA").is_none()
}

fn data_file(name: &str, default_path: &str) -> PathBuf {
    if let Ok(dir) = std::env::var("VIOLET_FAKE_DATA") {
        if !dir.is_empty() {
            return Path::new(&dir).join("missions").join(name);
        }
    }
    PathBuf::from(default_path)
}

fn started_path() -> PathBuf {
    data_file("started.json", STARTED_FILE)
}

fn cache_path() -> PathBuf {
    data_file("cache.json", CACHE_FILE)
}

fn leaderboard_cache_path() -> PathBuf {
    data_file("leaderboard.json", LEADERBOARD_CACHE_FILE)
}

// ---------------------------------------------------------------- started.json

pub fn encode_started(started: &BTreeSet<u64>) -> String {
    let mut out = String::from("{\"started\":[");
    for (idx, num) in started.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push_str(&num.to_string());
    }
    out.push_str("]}");
    out
}

pub fn decode_started(raw: &str) -> BTreeSet<u64> {
    let mut out = BTreeSet::new();
    let Ok(val) = json::parse(raw.as_bytes()) else {
        return out;
    };
    let arr = val
        .get("started")
        .and_then(|v| v.as_arr())
        .or_else(|| val.as_arr());
    if let Some(items) = arr {
        for item in items {
            if let Some(num) = item.as_u64() {
                if num > 0 {
                    out.insert(num);
                }
            }
        }
    }
    out
}

pub fn load_started_at(path: &Path) -> BTreeSet<u64> {
    fs::read_to_string(path)
        .map(|s| decode_started(&s))
        .unwrap_or_default()
}

pub fn save_started_at(path: &Path, started: &BTreeSet<u64>) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, encode_started(started))
}

pub fn load_started() -> BTreeSet<u64> {
    if host_skip_fs() {
        return BTreeSet::new();
    }
    load_started_at(&started_path())
}

pub fn save_started(started: &BTreeSet<u64>) -> io::Result<()> {
    if host_skip_fs() {
        return Ok(());
    }
    save_started_at(&started_path(), started)
}

pub fn mark_started(number: u64) -> BTreeSet<u64> {
    let mut set = load_started();
    if number > 0 {
        set.insert(number);
        let _ = save_started(&set);
    }
    set
}

#[allow(dead_code)]
pub fn is_started(number: u64) -> bool {
    load_started().contains(&number)
}

// ---------------------------------------------------------------- cache.json

fn push_string_array(out: &mut String, items: &[String]) {
    out.push('[');
    for (idx, s) in items.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        json::push_escaped(out, s);
    }
    out.push(']');
}

fn read_string_array(val: &json::Val, key: &str) -> Vec<String> {
    val.get(key)
        .and_then(|v| v.as_arr())
        .map(|arr| {
            arr.iter()
                .filter_map(|v| v.as_str().map(String::from))
                .collect()
        })
        .unwrap_or_default()
}

pub fn encode_cache(missions: &[Mission]) -> String {
    let mut out = String::from("[");
    for (idx, m) in missions.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str(&format!("\"number\":{}", m.number));
        out.push_str(",\"title\":");
        json::push_escaped(&mut out, &m.title);
        out.push_str(",\"category\":");
        json::push_escaped(&mut out, m.category.key());
        out.push_str(",\"tier\":");
        json::push_escaped(&mut out, m.tier.key());
        out.push_str(&format!(",\"featured\":{}", m.featured));
        out.push_str(&format!(",\"closed\":{}", m.closed));
        out.push_str(",\"summary\":");
        json::push_escaped(&mut out, &m.summary);
        out.push_str(",\"problem\":");
        json::push_escaped(&mut out, &m.problem);
        out.push_str(",\"goal\":");
        json::push_escaped(&mut out, &m.goal);
        out.push_str(",\"criteria\":");
        push_string_array(&mut out, &m.criteria);
        out.push_str(",\"hints\":");
        push_string_array(&mut out, &m.hints);
        out.push_str(",\"url\":");
        json::push_escaped(&mut out, &m.url);
        out.push_str(",\"updated_at\":");
        json::push_escaped(&mut out, &m.updated_at);
        out.push('}');
    }
    out.push(']');
    out
}

pub fn decode_cache(raw: &str) -> Option<Vec<Mission>> {
    let Ok(json::Val::Arr(items)) = json::parse(raw.as_bytes()) else {
        return None;
    };
    let mut missions = Vec::with_capacity(items.len());
    for item in items {
        let Some(number) = item.get("number").and_then(|v| v.as_u64()) else {
            continue;
        };
        let Some(title) = item.get("title").and_then(|v| v.as_str()) else {
            continue;
        };
        let category = item
            .get("category")
            .and_then(|v| v.as_str())
            .and_then(Category::from_key)
            .unwrap_or(Category::App);
        let tier = item
            .get("tier")
            .and_then(|v| v.as_str())
            .and_then(Tier::from_key)
            .unwrap_or(Tier::Medium);
        let featured = item
            .get("featured")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let closed = item
            .get("closed")
            .and_then(|v| v.as_bool())
            .unwrap_or(false);
        let summary = item
            .get("summary")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let problem = item.get("problem").and_then(|v| v.as_str()).unwrap_or("").to_string();
        let goal = item
            .get("goal")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let criteria = read_string_array(&item, "criteria");
        let hints = read_string_array(&item, "hints");
        let url = item
            .get("url")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        let updated_at = item
            .get("updated_at")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();

        let mut mission = Mission {
            number,
            // Never restore awards from disk, including legacy caches.
            approved: false,
            points: None,
            title: title.to_string(),
            category,
            tier,
            featured,
            closed,
            summary,
            problem,
            goal,
            criteria,
            hints,
            url,
            updated_at,
        };
        crate::model::fill_original_briefing(&mut mission);
        missions.push(mission);
    }
    sort_missions(&mut missions);
    Some(missions)
}

pub fn load_cache_at(path: &Path) -> Option<Vec<Mission>> {
    let raw = fs::read_to_string(path).ok()?;
    decode_cache(&raw)
}

pub fn save_cache_at(path: &Path, missions: &[Mission]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, encode_cache(missions))
}

/// Load last-fetched missions from `/data/missions/cache.json`.
/// Returns `None` if no cache exists yet so an offline first launch shows the
/// Offline + Retry state instead of a misleading empty list.
pub fn load_cache() -> Option<Vec<Mission>> {
    if host_skip_fs() {
        return None;
    }
    load_cache_at(&cache_path())
}

pub fn save_cache(missions: &[Mission]) -> io::Result<()> {
    if host_skip_fs() {
        return Ok(());
    }
    save_cache_at(&cache_path(), missions)
}

// ---------------------------------------------------------------- leaderboard.json cache

pub fn encode_leaderboard_cache(contributors: &[Contributor]) -> String {
    let mut out = String::from("[");
    for (idx, c) in contributors.iter().enumerate() {
        if idx > 0 {
            out.push(',');
        }
        out.push('{');
        out.push_str(&format!("\"rank\":{}", c.rank));
        out.push_str(",\"handle\":");
        json::push_escaped(&mut out, &c.handle);
        out.push_str(",\"display_name\":");
        json::push_escaped(&mut out, &c.display_name);
        out.push_str(&format!(",\"points\":{}", c.points));
        out.push_str(&format!(",\"contributions\":{}", c.contributions));
        out.push_str(&format!(",\"pr_count\":{}", c.pr_count));
        out.push_str(",\"areas\":");
        push_string_array(&mut out, &c.areas);
        out.push_str(",\"made\":");
        push_string_array(&mut out, &c.made);
        out.push_str(",\"stamps\":");
        push_string_array(&mut out, &c.stamps);
        out.push_str(",\"first\":");
        json::push_escaped(&mut out, &c.first);
        out.push('}');
    }
    out.push(']');
    out
}

pub fn decode_leaderboard_cache(raw: &str) -> Option<Vec<Contributor>> {
    let Ok(json::Val::Arr(items)) = json::parse(raw.as_bytes()) else {
        return None;
    };
    let mut out = Vec::with_capacity(items.len());
    for item in items {
        let Some(handle) = item.get("handle").and_then(|v| v.as_str()) else {
            continue;
        };
        let display_name = item
            .get("display_name")
            .and_then(|v| v.as_str())
            .unwrap_or(handle)
            .to_string();
        let points = item.get("points").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let contributions = item
            .get("contributions")
            .and_then(|v| v.as_u64())
            .unwrap_or(0) as u32;
        let pr_count = item.get("pr_count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
        let areas = read_string_array(&item, "areas");
        let made = read_string_array(&item, "made");
        let stamps = read_string_array(&item, "stamps");
        let first = item
            .get("first")
            .and_then(|v| v.as_str())
            .unwrap_or("")
            .to_string();
        out.push(Contributor {
            rank: 0,
            handle: handle.to_string(),
            display_name,
            points,
            contributions,
            pr_count,
            areas,
            made,
            stamps,
            first,
        });
    }
    sort_and_rank_contributors(&mut out);
    Some(out)
}

pub fn load_leaderboard_cache_at(path: &Path) -> Option<Vec<Contributor>> {
    let raw = fs::read_to_string(path).ok()?;
    decode_leaderboard_cache(&raw)
}

pub fn save_leaderboard_cache_at(path: &Path, contributors: &[Contributor]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, encode_leaderboard_cache(contributors))
}

pub fn load_leaderboard_cache() -> Option<Vec<Contributor>> {
    if host_skip_fs() {
        return None;
    }
    load_leaderboard_cache_at(&leaderboard_cache_path())
}

pub fn save_leaderboard_cache(contributors: &[Contributor]) -> io::Result<()> {
    if host_skip_fs() {
        return Ok(());
    }
    save_leaderboard_cache_at(&leaderboard_cache_path(), contributors)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_file(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        std::env::temp_dir()
            .join(format!("violet_missions_test_{}_{}", std::process::id(), nanos))
            .join(name)
    }

    #[test]
    fn started_round_trips_and_persists_to_disk() {
        let path = temp_file("started.json");
        assert!(load_started_at(&path).is_empty());

        let mut set = BTreeSet::new();
        set.insert(178);
        set.insert(182);
        save_started_at(&path, &set).unwrap();

        let loaded = load_started_at(&path);
        assert_eq!(loaded, set);
        assert!(loaded.contains(&178));
        assert!(loaded.contains(&182));
        assert!(!loaded.contains(&179));

        // Cleanup temp dir.
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn decode_started_handles_bare_array_and_invalid_json() {
        let parsed = decode_started("[10, 20, 0, 20]");
        assert_eq!(parsed.into_iter().collect::<Vec<_>>(), vec![10, 20]);
        assert!(decode_started("broken").is_empty());
    }

    #[test]
    fn cache_round_trips_discovery_but_never_awards() {
        let path = temp_file("cache.json");
        assert!(load_cache_at(&path).is_none());

        let mut missions = vec![Mission {
            number: 182,
            approved: true,
            points: Some(480),
            title: "Fuzz Syscall Paths & Sentinel Policy".into(),
            category: Category::Security,
            tier: Tier::Boss,
            featured: false,
            closed: false,
            summary: "Audit path traversal & \"dot\" files".into(),
            problem: "A real problem to solve.".into(),
            goal: "Verify isolation.\n\nNo escapes allowed.".into(),
            criteria: vec![
                "Deny /tmp/.faceplate-send".into(),
                "Cover symlinks & null bytes".into(),
            ],
            hints: vec!["Check runtime/open/policy.rs".into()],
            url: "https://github.com/Immortal-Protocols/VioletOS/issues/182".into(),
            updated_at: "2026-12-06T06:28:00Z".into(),
        }];

        save_cache_at(&path, &missions).unwrap();
        let loaded = load_cache_at(&path).unwrap();
        missions[0].approved = false;
        missions[0].points = None;
        assert_eq!(loaded, missions);
        let legacy = encode_cache(&missions).replace("\"number\":182", "\"number\":182,\"points\":480,\"approved\":true");
        assert_eq!(decode_cache(&legacy).unwrap(), missions);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn corrupt_cache_returns_none() {
        assert!(decode_cache("not-json").is_none());
        assert!(decode_cache("{}").is_none());
        assert!(decode_leaderboard_cache("not-json").is_none());
    }

    #[test]
    fn leaderboard_cache_round_trips_contributors() {
        let path = temp_file("leaderboard.json");
        assert!(load_leaderboard_cache_at(&path).is_none());

        let contributors = vec![Contributor {
            rank: 1,
            handle: "nskpaun".into(),
            display_name: "Nathan Spaun".into(),
            points: 26176,
            contributions: 126,
            pr_count: 124,
            areas: vec!["hardware".into(), "kernel".into()],
            made: vec!["AArch64 bring-up".into()],
            stamps: vec!["First PR".into(), "Red Team".into()],
            first: "nov 2026".into(),
        }];
        save_leaderboard_cache_at(&path, &contributors).unwrap();
        let loaded = load_leaderboard_cache_at(&path).unwrap();
        assert_eq!(loaded, contributors);

        let _ = fs::remove_dir_all(path.parent().unwrap());
    }
}
