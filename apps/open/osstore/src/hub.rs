//! The store without a server: what people put on GitHub under the topic `violetos-change`, read by the phone itself.
//! One question lists the repositories; what is new in one is its newest commit (git's own list of refs) and its
//! `violet.json` there. Which of them somebody else has built, started and read stands in VioletOS's own repository
//! (docs/os-store.json, tools/os_store.py take). Stars and forks are GitHub's; how often a change was installed is how
//! often its release was fetched, which each phone does once.
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use violet::agent::{quote, Json};

const SEARCH: &str = "https://api.github.com/search/repositories?q=topic:violetos-change&sort=updated&order=desc&per_page=100";
const CHECKED: &str = "https://raw.githubusercontent.com/Immortal-Protocols/VioletOS/main/docs/os-store.json";
const RAW: &str = "https://raw.githubusercontent.com";
const MOST: usize = 1 << 20;
/// What the store's own words may be long (tools/os_store.py `LIMITS`).
const LIMITS: [(&str, usize); 4] = [("name", 24), ("line", 28), ("text", 400), ("news", 200)];

fn get(url: &str) -> Result<String, String> {
    let r = violet::http::request_with_limit("GET", url, &[("User-Agent", "VioletOS"), ("Accept", "*/*")], b"", MOST).map_err(|e| e.to_string())?;
    if r.status == 200 { String::from_utf8(r.body).map_err(|_| "not text".into()) } else { Err(format!("GitHub answered {}.", r.status)) }
}

/// "OWNER/NAME" as GitHub allows it, and nothing else: it goes into addresses.
fn sound(repo: &str) -> bool {
    let part = |p: &str| !p.is_empty() && p.len() <= 100 && !p.starts_with('.') && p.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'));
    repo.split_once('/').is_some_and(|(o, n)| part(o) && part(n))
}
fn commit(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

/// The newest commit in git's list of refs ("001e# service=…", then "LENGTH" "COMMIT HEAD\0…").
fn head(refs: &str) -> Option<String> {
    let at = refs.find(" HEAD")?;
    refs.get(at.checked_sub(40)?..at).filter(|c| commit(c)).map(String::from)
}

/// Seconds since 1970 of a time as GitHub writes it, "2026-12-23T10:00:00Z".
fn seconds(time: &str) -> i64 {
    let part = |a: usize, b: usize| time.get(a..b).and_then(|s| s.parse::<i64>().ok()).unwrap_or(0);
    let (y, m, d) = (part(0, 4), part(5, 7), part(8, 10));
    if y < 1970 {
        return 0;
    }
    let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
    let days = y * 365 + y / 4 - y / 100 + y / 400 + (m * 153 + 2) / 5 + d - 719_469;
    days * 86_400 + part(11, 13) * 3600 + part(14, 16) * 60 + part(17, 19)
}

/// One repository of GitHub's answer.
#[derive(Clone)]
struct Found {
    repo: String,
    pushed: String,
    stars: u64,
}

fn found(raw: &str) -> Option<Vec<Found>> {
    let j = Json::parse(raw)?;
    let all = j.get("items")?.as_array()?.iter().filter_map(|r| {
        let text = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
        let f = Found { repo: text("full_name"), pushed: text("pushed_at"), stars: r.get("stargazers_count").and_then(|v| v.as_f64()).unwrap_or(0.0) as u64 };
        sound(&f.repo).then_some(f)
    });
    Some(all.collect())
}

/// What is checked: a repository and the commit of it that was.
fn checked(raw: &str) -> HashMap<String, String> {
    let list = Json::parse(raw).and_then(|j| j.get("checked").and_then(|v| v.as_array().map(<[Json]>::to_vec))).unwrap_or_default();
    let text = |j: &Json, k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or("").to_string();
    list.iter().map(|c| (text(c, "repo").to_lowercase(), text(c, "commit"))).filter(|(r, c)| sound(r) && commit(c)).collect()
}

/// An entry of the list from a repository's own `violet.json`; None when it is not one this store reads.
fn entry(f: &Found, at: &str, about: &str, was_checked: bool) -> Option<String> {
    let j = Json::parse(about)?;
    let text = |k: &str| j.get(k).and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
    if j.get("violet").and_then(|v| v.as_f64()) != Some(1.0) || LIMITS.iter().any(|(k, most)| text(k).chars().count() > *most || text(k).chars().any(char::is_control)) || text("name").is_empty() || text("line").is_empty() {
        return None;
    }
    let with: Vec<String> = j
        .get("with")
        .and_then(|v| v.as_array())
        .unwrap_or(&[])
        .iter()
        .filter_map(|r| {
            let t = |k: &str| r.get(k).and_then(|v| v.as_str()).unwrap_or("");
            (sound(t("repo")) && commit(t("commit"))).then(|| format!("{{\"repo\":{},\"commit\":{}}}", quote(t("repo")), quote(t("commit"))))
        })
        .collect();
    // (how its picture is taken: of Home as it is, unless its steps lead somewhere else; tools/os_store.py `steps`)
    let at_home = j.get("show").and_then(|v| v.as_array()).unwrap_or(&[]).iter().all(|s| s.as_str().is_some_and(|s| matches!(s.split(' ').next(), Some("wait" | "home" | "volume"))));
    let words: Vec<String> = ["kind", "name", "line", "text", "news", "category", "part", "sign", "from"].iter().map(|k| format!("\"{k}\":{}", quote(&text(k)))).collect();
    Some(format!(
        "{{\"repo\":{},\"commit\":{},\"by\":{},{},\"with\":[{}],\"stars\":{},\"date\":{},\"pushed\":{},\"checked\":{was_checked},\"at_home\":{at_home},\"pictures\":{},\"picture\":{}}}",
        quote(&f.repo),
        quote(at),
        quote(f.repo.split('/').next().unwrap_or("")),
        words.join(","),
        with.join(","),
        f.stars,
        seconds(&f.pushed),
        quote(&f.pushed),
        j.get("pictures").and_then(|v| v.as_f64()).map_or(1, |n| n as u8).clamp(1, 3),
        quote(&format!("{RAW}/{}/{at}/phone.png", f.repo))
    ))
}

/// The list every phone makes for itself. `kept` is the one from before: what did not change is not asked for again.
/// `me`: the owner's own changes are shown at their newest, checked or not.
pub fn list(kept: Option<&str>, me: &str) -> Result<String, String> {
    read(&get, kept, me)
}

fn read(get: &(dyn Fn(&str) -> Result<String, String> + Sync), kept: Option<&str>, me: &str) -> Result<String, String> {
    let all = found(&get(SEARCH).map_err(|_| "No connection to GitHub.".to_string())?).ok_or("GitHub’s answer cannot be read.")?;
    let good = checked(&get(CHECKED).unwrap_or_default());
    let old: HashMap<String, String> = kept.map(before).unwrap_or_default();
    let out: Arc<Mutex<Vec<(usize, String)>>> = Arc::default();
    let work = Arc::new(Mutex::new(all.iter().cloned().enumerate().collect::<Vec<_>>()));
    std::thread::scope(|s| {
        for _ in 0..4 {
            s.spawn(|| {
                while let Some((n, f)) = { work.lock().unwrap().pop() } {
                    let id = f.repo.to_lowercase();
                    let mine = id.split('/').next().is_some_and(|o| o.eq_ignore_ascii_case(me));
                    let fixed = good.get(&id).filter(|_| !mine);
                    if let Some(e) = old.get(&id).filter(|e| e.contains(&format!("\"pushed\":{}", quote(&f.pushed))) && fixed.is_none_or(|c| e.contains(c.as_str()))) {
                        out.lock().unwrap().push((n, stamped(e, good.get(&id), f.stars)));
                        continue;
                    }
                    let Some(at) = fixed.cloned().or_else(|| get(&format!("https://github.com/{}/info/refs?service=git-upload-pack", f.repo)).ok().and_then(|r| head(&r))) else { continue };
                    let is_good = good.get(&id) == Some(&at);
                    if let Some(e) = get(&format!("{RAW}/{}/{at}/violet.json", f.repo)).ok().and_then(|about| entry(&f, &at, &about, is_good)) {
                        out.lock().unwrap().push((n, e));
                    }
                }
            });
        }
    });
    let mut out = std::mem::take(&mut *out.lock().unwrap());
    out.sort_by_key(|e| e.0);
    Ok(format!("{{\"violet\":1,\"github\":true,\"changes\":[{}]}}", out.into_iter().map(|e| e.1).collect::<Vec<_>>().join(",")))
}

/// The entries of a list this phone made, each as it was written, by repository.
fn before(kept: &str) -> HashMap<String, String> {
    if !kept.starts_with("{\"violet\":1,\"github\":true,") {
        return HashMap::new();
    }
    kept.split("{\"repo\":")
        .skip(1)
        .filter_map(|e| e.contains("\"pushed\":").then(|| format!("{{\"repo\":{}", e.trim_end_matches(['}', ']', ',']))))
        .fold((HashMap::new(), ()), |(mut m, ()), e| {
            let whole = format!("{e}}}");
            if let Some(repo) = Json::parse(&whole).and_then(|j| j.get("repo").and_then(|v| v.as_str()).map(str::to_lowercase)) {
                m.insert(repo, whole);
            }
            (m, ())
        })
        .0
}

/// An entry from before with today's stars and whether its commit is checked now.
fn stamped(e: &str, good: Option<&String>, stars: u64) -> String {
    let put = |e: String, key: &str, value: String| match e.find(key) {
        Some(i) => {
            let from = i + key.len();
            let to = from + e[from..].find([',', '}']).unwrap_or(0);
            format!("{}{value}{}", &e[..from], &e[to..])
        }
        None => e,
    };
    let is_good = good.is_some_and(|c| e.contains(c.as_str()));
    put(put(e.to_string(), "\"stars\":", stars.to_string()), "\"checked\":", is_good.to_string())
}

/// What a change's releases say: how often it was fetched, its version and what is new in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct About {
    pub installs: u64,
    pub version: String,
}

pub fn about(repo: &str) -> Option<About> {
    sound(repo).then(|| get(&format!("https://api.github.com/repos/{repo}/releases?per_page=30")).ok()).flatten().and_then(|raw| releases(&raw))
}

fn releases(raw: &str) -> Option<About> {
    let j = Json::parse(raw)?;
    let all = j.as_array()?;
    let count = |r: &Json| r.get("assets").and_then(|a| a.as_array()).map_or(0.0, |a| a.iter().filter_map(|x| x.get("download_count").and_then(|n| n.as_f64())).sum::<f64>());
    Some(About {
        installs: all.iter().map(count).sum::<f64>() as u64,
        version: all.first().and_then(|r| r.get("tag_name").and_then(|t| t.as_str())).unwrap_or("").trim_start_matches('v').chars().take(12).collect(),
    })
}

/// This phone runs it now: its release is fetched once, and GitHub counts that.
pub fn installed(repo: &str) {
    if sound(repo) {
        let _ = violet::http::get_stream_follow(&format!("https://github.com/{repo}/releases/latest/download/violet.json"), &[("User-Agent", "VioletOS")], &[("User-Agent", "VioletOS")], 5).map(|(_, _, mut r)| std::io::copy(&mut r, &mut std::io::sink()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::data::Index;

    const ABOUT: &str = r#"{"violet":1,"name":"Snowfall","line":"It snows on Home","text":"Slowly, \"behind\" the tiles, {always}.","category":"Fun","part":"home","sign":"flake","from":"","with":[]}"#;

    #[test]
    fn a_repository_becomes_an_entry_of_the_list() {
        let raw = r#"{"items":[{"full_name":"Leanderlorenzo/violet-snowfall","pushed_at":"2026-12-24T08:00:03Z","stargazers_count":3},{"full_name":"bad name/x","pushed_at":""}]}"#;
        let all = found(raw).unwrap();
        assert_eq!((all.len(), seconds("1970-01-02T00:00:01Z"), seconds("2026-12-24T08:00:03Z")), (1, 86_401, 1_798_099_203));
        let at = "a".repeat(40);
        let e = entry(&all[0], &at, ABOUT, true).unwrap();
        let list = format!("{{\"violet\":1,\"github\":true,\"changes\":[{e},{}]}}", e.replace("snowfall", "storm"));
        let index = Index::parse(&list).unwrap();
        let i = &index.items[0];
        assert_eq!((i.name.as_str(), i.by.as_str(), i.text.as_str(), i.stars, i.checked), ("Snowfall", "Leanderlorenzo", "Slowly, \"behind\" the tiles, {always}.", 3.0, true));
        assert_eq!(i.picture, format!("{RAW}/Leanderlorenzo/violet-snowfall/{at}/phone.png"));
        // whether that is Home with it: a change says how its picture is taken
        for (show, home) in [("[]", true), (r#"["volume up","wait 1"]"#, true), (r#"["open music"]"#, false), (r#"["lock"]"#, false), (r#"["tap 180 400"]"#, false)] {
            let about = ABOUT.replacen("\"with\":[]", &format!("\"with\":[],\"show\":{show}"), 1);
            let list = format!("{{\"violet\":1,\"changes\":[{}]}}", entry(&all[0], &at, &about, true).unwrap());
            assert_eq!(Index::parse(&list).unwrap().items[0].at_home, Some(home), "{show}");
        }
        assert!(index.github);
        // the list from before gives its entries back as they were, with today's stars
        let old = before(&list);
        assert_eq!((old.len(), old.get("leanderlorenzo/violet-snowfall")), (2, Some(&e)));
        let now = stamped(&e, None, 12);
        assert_eq!(Index::parse(&format!("{{\"violet\":1,\"github\":true,\"changes\":[{now}]}}")).map(|x| (x.items[0].stars, x.items[0].checked)), Some((12.0, false)));
    }

    #[test]
    fn the_phone_makes_the_list_itself_and_asks_only_for_what_is_new() {
        let (one, two) = ("1".repeat(40), "2".repeat(40));
        let asked = Mutex::new(Vec::new());
        let github = |stars: u32, pushed: &str, good: &str| {
            let (one, asked) = (one.clone(), &asked);
            let answer = format!("{{\"items\":[{{\"full_name\":\"ann/violet-snow\",\"pushed_at\":\"{pushed}\",\"stargazers_count\":{stars}}},{{\"full_name\":\"bo/violet-gone\",\"pushed_at\":\"x\"}}]}}");
            let good = good.to_string();
            move |url: &str| -> Result<String, String> {
                asked.lock().unwrap().push(url.to_string());
                match url {
                    SEARCH => Ok(answer.clone()),
                    CHECKED => Ok(format!("{{\"checked\":[{{\"repo\":\"ann/violet-snow\",\"commit\":\"{good}\"}}]}}")),
                    u if u.contains("ann/violet-snow/info/refs") => Ok(format!("001e# service=git-upload-pack\n00000159{one} HEAD\0x")),
                    u if u.ends_with("violet.json") => Ok(ABOUT.into()),
                    _ => Err("GitHub answered 404.".into()),
                }
            }
        };
        let see = |raw: &str| Index::parse(raw).unwrap().items.iter().map(|i| (i.commit.clone(), i.stars as u32, i.checked)).collect::<Vec<_>>();
        // its maker sees the newest, though only an older one was checked; everybody else gets the one that was
        let mine = read(&github(1, "2026-12-24T08:00:03Z", &two), None, "Ann").unwrap();
        assert_eq!(see(&mine), [(one.clone(), 1, false)], "what cannot be read is left out");
        let others = read(&github(1, "2026-12-24T08:00:03Z", &two), None, "cy").unwrap();
        assert_eq!(see(&others), [(two.clone(), 1, true)]);
        // the next time: only the question itself, what is checked, and what was missing
        asked.lock().unwrap().clear();
        let again = read(&github(5, "2026-12-24T08:00:03Z", &two), Some(&others), "cy").unwrap();
        assert_eq!(see(&again), [(two.clone(), 5, true)]);
        assert!(!asked.lock().unwrap().iter().any(|u| u.contains("ann/violet-snow")), "nothing new in it");
        // a newer one was checked since
        assert_eq!(see(&read(&github(5, "2026-12-24T08:00:03Z", &one), Some(&again), "cy").unwrap()), [(one, 5, true)]);
    }

    #[test]
    fn what_is_no_change_is_left_out() {
        let f = Found { repo: "a/b".into(), pushed: String::new(), stars: 0 };
        let at = "b".repeat(40);
        assert!(entry(&f, &at, "{\"violet\":1,\"name\":\"\",\"line\":\"x\"}", false).is_none(), "no name");
        assert!(entry(&f, &at, "{\"violet\":2,\"name\":\"a\",\"line\":\"x\"}", false).is_none(), "not this format");
        assert!(entry(&f, &at, &format!("{{\"violet\":1,\"name\":\"{}\",\"line\":\"x\"}}", "n".repeat(25)), false).is_none(), "too long");
        assert!(!sound("a/..") && !sound("a/b/c") && !sound("a") && sound("A-b/violet_x.y"));
    }

    #[test]
    fn git_says_which_commit_is_the_newest() {
        let c = "be863fc5943995952202397fe1780f0e292b7c05";
        assert_eq!(head(&format!("001e# service=git-upload-pack\n00000159{c} HEAD\0multi_ack\n003d{c} refs/heads/main\n0000")).as_deref(), Some(c));
        assert!(head("nothing").is_none());
        assert_eq!(checked(&format!("{{\"checked\":[{{\"repo\":\"A/B\",\"commit\":\"{c}\"}},{{\"repo\":\"x\",\"commit\":\"y\"}}]}}")).get("a/b").map(String::as_str), Some(c));
        assert_eq!(releases(r#"[{"tag_name":"v1.2","assets":[{"download_count":4}]},{"tag_name":"v1.1","assets":[{"download_count":7}]}]"#), Some(About { installs: 11, version: "1.2".into() }));
    }
}
