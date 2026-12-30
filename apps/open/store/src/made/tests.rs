use super::*;

const BERLIN: Clock = Clock { zone: "CET-1CEST,M3.5.0,M10.5.0/3", all_24: true };
const NOON: i64 = 1_798_196_400; // 25 December 2026, 11:00 UTC

fn raw() -> Vec<u8> {
    let asset = |name: &str, n: u32| format!("{{\"name\":\"{name}\",\"download_count\":{n},\"size\":900,\"digest\":\"sha256:{}\",\"browser_download_url\":\"https://github.com/a/b/{name}\"}}", "a1".repeat(32));
    format!(
        "[{{\"tag_name\":\"v1.2\",\"draft\":true,\"assets\":[{}]}},{{\"tag_name\":\"v1.1\",\"body\":\"## New\\n\\nIt begins **slower**.\",\"published_at\":\"2026-12-21T08:00:00Z\",\"assets\":[{},{},{}]}},{{\"tag_name\":\"v1.0\",\"published_at\":\"2026-12-20T08:00:00Z\",\"assets\":[]}}]",
        asset("x.elf", 99),
        asset("x-aarch64.elf", 7),
        asset("x-armv7.ELF", 2),
        asset("violet-install.json", 9)
    )
    .into_bytes()
}

#[test]
fn a_download_is_a_program_that_was_fetched() {
    let f = releases(&raw(), "x").unwrap();
    let first = Release { tag: "v1.1".into(), at: 1_797_840_000, downloads: Some(9), fits: true, news: "It begins slower.".into() };
    assert_eq!(f.releases, [first, Release { tag: "v1.0".into(), at: 1_797_753_600, downloads: Some(0), ..Release::default() }], "both builds, not the policy beside them, and no draft; the first one had no build");
    assert_eq!((f.total(), f.size), (Some(9), 900));
    assert_eq!(releases(b"[]", "x"), Some(Figures::default()), "none yet");
    assert_eq!(releases(b"{\"message\":\"API rate limit exceeded\"}", "x"), None);
    assert_eq!((seconds("1970-01-02T00:00:01Z"), seconds("2026-12-25T11:00:00Z"), seconds("soon"), seconds("")), (86_401, NOON, 0, 0));
}

#[test]
fn what_came_out_for_two_kinds_of_phone_is_one_version() {
    let asset = |name: &str, n: u32| format!("{{\"name\":\"{name}\",\"download_count\":{n},\"size\":900,\"digest\":\"sha256:{}\",\"browser_download_url\":\"https://github.com/a/b/{name}\"}}", "a1".repeat(32));
    let one = |tag: &str, day: u32, asset: String, says: &str| format!("{{\"tag_name\":\"{tag}\",\"body\":\"{says}\",\"published_at\":\"2026-12-{day}T08:00:00Z\",\"assets\":[{asset}]}}");
    let raw = format!("[{},{},{}]", one("violetos-armv7-v0.2.0", 21, asset("x-armv7.elf", 3), ""), one("violetos-aarch64-v0.2.0", 21, asset("x-aarch64.elf", 4), "A bell"), one("violetos-aarch64-v0.1.0", 20, asset("x-aarch64.elf", 5), ""));
    let f = releases(raw.as_bytes(), "x").unwrap();
    assert_eq!(f.releases.iter().map(|r| (r.tag.as_str(), r.downloads.unwrap(), r.fits, r.news.as_str())).collect::<Vec<_>>(), [("violetos-aarch64-v0.2.0", 7, true, "A bell."), ("violetos-aarch64-v0.1.0", 5, true, "")]);
    assert_eq!(f.total(), Some(12));
}

/// What makers write of their releases, as one reads it on the page of a version.
#[test]
fn what_is_new_is_said_in_plain_words() {
    for (notes, says) in [
        ("", ""),
        ("First release", "First release."),
        ("## What's Changed\n* Slower start by @somebody in https://github.com/a/b/pull/3\n* **Redder** sand by @somebody in https://github.com/a/b/pull/4\n\n**Full Changelog**: https://github.com/a/b/compare/v1...v2", "Slower start. Redder sand."),
        ("The glider leans into its turns,\r\nand its shadow runs along under it.\r\n\r\nBuilt with `make moto`.", "The glider leans into its turns, and its shadow runs along under it. Built with make moto."),
        ("![shot](https://x.y/z.png)\n<!-- note -->\n| a | b |\n```\ncargo build\n```\n---\nSee [the guide](https://x.y) first", "See the guide first."),
        ("1.2.0", ""),
        ("https://github.com/a/b", ""),
    ] {
        assert_eq!(news(notes), says, "{notes:?}");
    }
    // as much as a page has room for: whole sentences, or one to the end of a word
    let many = news(&"This is one more sentence of them. ".repeat(20));
    assert!(many.len() <= 240 && many.ends_with("of them.") && many.len() > 180, "{many}");
    let long = news(&"word ".repeat(100));
    assert!(long.chars().count() <= 241 && long.ends_with("word\u{2026}"), "{long}");
}

/// My Violet reads it line by line (apps/open/myviolet/src/facts.rs `known`): nothing in it may break a line.
#[test]
fn my_violet_is_told_what_came_out() {
    let f = releases(&raw(), "x").unwrap();
    let (none, was) = (Figures::default(), Figures { days: vec![(20_800, 2), (20_811, 5)], ..f.clone() });
    let one = |figures| Told { id: "synth", since: "2026-12-20", line: "Keys\tand knobs\n", text: "Two waves.\nOne filter.", is: None, figures };
    assert_eq!(known(&[one(&f), Told { id: "none", since: "", line: "", text: "", is: Some("1.0+"), figures: &none }], 20_812), "app\tsynth\t2026-12-20\tKeys and knobs\ntext\tTwo waves. One filter.\nrelease\t1.1\t1797840000\t9\t1\tIt begins slower.\nrelease\t1.0\t1797753600\t0\t0\t\napp\tnone\t\t\nis\t1.0+\n");
    assert!(known(&[one(&was)], 20_812).contains("One filter.\nlate\t20812\t7 since 13 December\nrelease\t1.1"));
    assert!(!news("a\tb\nc\u{b}d").contains(['\t', '\n', '\u{b}']));
}

fn counted(days: &[(i64, u64)], now: u64) -> Figures {
    Figures { releases: vec![Release { tag: "v1".into(), at: 1, downloads: Some(now), ..Release::default() }], days: days.to_vec(), ..Figures::default() }
}

#[test]
fn what_came_lately_is_said_once_there_is_something_to_compare() {
    assert!(counted(&[], 5).lately(100).is_empty());
    assert!(counted(&[(100, 5)], 9).lately(100).is_empty(), "the first day");
    assert_eq!(counted(&[(99, 40), (100, 50)], 52).lately(100), [(1, 12)]);
    // looked at on some days only: each figure says since when
    assert_eq!(counted(&[(95, 10), (98, 40)], 52).lately(100), [(2, 12), (5, 42)]);
    assert_eq!(counted(&[(88, 1), (91, 4), (93, 10), (99, 40)], 52).lately(100), [(1, 12), (7, 42)], "a week");
    assert_eq!(counted(&[(88, 1), (91, 4), (99, 40)], 52).lately(100), [(1, 12), (9, 48)], "nobody looked a week ago");
    assert_eq!(counted(&[(90, 80)], 52).lately(100), [(10, 0)], "a release that was taken back is no download less than none");
    let day = BERLIN.day(NOON);
    assert_eq!([1, 2, 7, 12].map(|n| since(n, day)), ["since yesterday", "since Wednesday", "in the last 7 days", "since 13 December"]);
}

#[test]
fn the_last_figures_stay_with_the_time_they_are_from() {
    let file = std::env::temp_dir().join(format!("violet-made-{}", std::process::id())).display().to_string();
    let _ = std::fs::remove_file(&file);
    let mut k = Kept::load(Some(file.clone()));
    let f = releases(&raw(), "x").unwrap();
    for (now, today) in [(1_000, 7), (2_000, 7), (90_000, 8)] {
        k.learn("Ann/X", f.clone(), now, today);
    }
    assert_eq!((k.build("x", 400, 5), k.build("x", 400, 6), k.build("x", 410, 7), k.build("x", 410, 8)), (0, 0, 7, 7), "one that was there already has no date, a new one has");
    let mut k = Kept::load(Some(file.clone()));
    let was = k.get("ann/x").unwrap();
    assert_eq!((was.at, was.days.clone(), was.releases.clone(), was.size), (90_000, vec![(7, 9), (8, 9)], f.releases.clone(), 900), "one count a day");
    assert_eq!(k.build("x", 410, 99), 7);
    // the clock was set back
    k.learn("ann/x", f.clone(), 3, 5);
    assert_eq!(k.get("ann/x").unwrap().days, [(5, 9)]);
    for day in 6..100 {
        k.learn("ann/x", f.clone(), 3, day);
    }
    assert_eq!(k.get("ann/x").unwrap().days.len(), DAYS);
    k.only(&["bo/y".into()], &[], 86_400);
    assert!(k.get("ann/x").is_some(), "not with the first list it is missing in");
    k.only(&["bo/y".into()], &[], 40 * 86_400);
    assert!(k.get("ann/x").is_none() && Kept::load(Some(file.clone())).get("ann/x").is_none());
    assert_eq!(Kept::read("app\tx\nrelease\tv1\t1\t1\nnonsense\nday\t1\t2\n").all.len(), 0, "what is broken is asked for again");
    // (as it was kept before there was more to keep)
    let was = &Kept::read("app\tx/y\t70\t1\nrelease\tv1\t2\t3\n").all["x/y"];
    assert_eq!((was.at, &was.releases[..]), (0, &[Release { tag: "v1".into(), at: 2, downloads: Some(3), ..Release::default() }][..]), "and is asked for again");
    assert_eq!(Kept::read("app\tx/y\t70\t1\nrelease\tv1\t2\t3\t0\t\n").all["x/y"].at, 70);
    let _ = std::fs::remove_file(file);
}

#[test]
fn a_line_says_from_when_they_are_and_why_there_are_none_newer() {
    let say = |at: i64, why: Option<Why>| note(at, why, NOON, &BERLIN);
    assert!(say(NOON - 600, None).is_empty(), "as good as new");
    assert_eq!(say(NOON - 7200, None), ["Updated 10:00"]);
    assert_eq!(say(NOON - 86_400, Some(Why::Offline)), ["No connection", "Updated yesterday, 12:00"]);
    assert_eq!(say(NOON - 600, Some(Why::Limit(NOON + 1800))), ["GitHub limit reached until 12:30", "Updated 11:50"]);
    assert_eq!(say(0, Some(Why::Limit(0))), ["GitHub limit reached"]);
    assert_eq!((say(0, Some(Why::Offline)), say(0, None)), (vec!["No connection".to_string()], vec![]));
    assert_eq!(say(NOON - 5 * 86_400, Some(Why::Answer(404))), ["Not on GitHub any more", "Updated 20 December"]);
    assert_eq!(Clock { all_24: false, ..BERLIN }.time(NOON), "12:00 pm");
}

#[test]
fn a_newer_build_is_one_the_store_did_not_install_and_that_came_later() {
    let f = |at: i64| Figures { releases: vec![Release { tag: "v2".into(), at, ..Release::default() }], ..Figures::default() };
    let copy = |bytes: u64, since: i64, receipt: Option<(&str, u64)>| Copy { bytes, since, receipt: receipt.map(|(t, b)| (t.into(), b)) };
    assert!(!newer(&copy(400, 0, Some(("v2", 400))), Some(&f(100)), 0), "the release itself");
    assert!(!newer(&copy(400, 0, Some(("v1", 400))), Some(&f(100)), 0), "an older one: the store updates the phone, not the other way");
    assert!(newer(&copy(410, 0, Some(("v2", 400))), Some(&f(100)), 0), "the agent changed it since");
    assert!(newer(&copy(410, 200, None), Some(&f(100)), 0) && !newer(&copy(410, 90, None), Some(&f(100)), 0));
    assert!(!newer(&copy(410, 0, None), Some(&f(100)), 0), "nobody knows since when it is here: nothing is claimed");
    // and which one it is, for My Violet
    let f = |at: i64, size: u64| Figures { releases: vec![Release { tag: "v2.0.0".into(), at, ..Release::default() }, Release { tag: "v1.0.0".into(), at: 50, ..Release::default() }], size, ..Figures::default() };
    for (of, is) in [
        (copy(400, 0, Some(("v1.0.0", 400))), Some("1.0.0")),
        (copy(410, 0, Some(("v2.0.0", 400))), Some("2.0.0+")),
        (copy(500, 0, None), Some("2.0.0")),
        (copy(510, 200, None), Some("2.0.0+")),
        (copy(510, 0, None), None),
    ] {
        assert_eq!(which(&of, Some(&f(100, 500)), 0).as_deref(), is, "{of:?}");
    }
    assert_eq!(which(&copy(410, 200, None), None, 150), None);
    // put there without a release: by when its repository changed
    assert!(newer(&copy(410, 200, None), None, 150) && !newer(&copy(410, 200, None), Some(&Figures::default()), 300));
}

#[test]
fn daily_totals_do_not_grant_installs_or_invent_counts_for_new_releases() {
    use violet::store_index::{History, Statistics};
    let mut stats = Statistics {
        sampled_at: NOON as u64,
        downloads: [("v2".into(), 4), ("armv7-v1.0".into(), 3), ("aarch64-v1.0".into(), 2)].into(),
        history: vec![History { tag: "v2".into(), published_at: "2026-12-20T12:00:00Z".into(), notes: "- A **bell**".into() }],
        truncated: false,
    };
    let choices = || [("v3", "2026-12-25T14:00:00Z", true), ("aarch64-v1.0", "2026-12-01T12:00:00Z", true)].into_iter();
    let f = signed(Some(&stats), choices(), Some(("v3", 123)));
    assert_eq!((f.total(), f.at, f.size, f.releases.len()), (Some(9), NOON, 123, 3));
    assert!(f.releases[0].fits && f.releases[0].downloads.is_none());
    assert!(!f.releases[1].fits && f.releases[1].news == "A bell.");
    assert_eq!((f.releases[2].downloads, f.releases[2].tag.as_str()), (Some(5), "aarch64-v1.0"));
    stats.truncated = true;
    let partial = signed(Some(&stats), choices(), Some(("v3", 123)));
    assert_eq!(partial.total(), None);
    let out = known(&[Told { id: "bell", since: "", line: "", text: "", is: None, figures: &partial }], BERLIN.day(NOON));
    assert!(out.contains("sample\t-\n") && out.contains("\t-\t1\t"));
    stats.truncated = false;
    stats.downloads.remove("v2");
    assert_eq!(signed(Some(&stats), choices(), Some(("v3", 123))).total(), None);
    let old = signed(None, choices(), Some(("v3", 123)));
    assert_eq!((old.total(), old.releases.len()), (None, 2));
}

#[test]
fn signed_days_follow_sample_time_and_numeric_source_across_restarts() {
    let mut f = Figures { sample: Sample::Daily(8), at: NOON, ..Figures::default() };
    let mut k = Kept::default();
    let day = BERLIN.day(NOON);
    k.samples(std::iter::once(("1/2".into(), &mut f)), &BERLIN);
    let mut k = Kept::read(&k.text());
    k.samples(std::iter::once(("1/2".into(), &mut f)), &BERLIN);
    assert_eq!(f.days, [(day, 8)]);
    f.at += 86400;
    f.sample = Sample::Daily(11);
    k.samples(std::iter::once(("1/2".into(), &mut f)), &BERLIN);
    assert_eq!(f.lately(day + 1), [(1, 3)]);
    assert!(f.lately(day + 2).is_empty());
    k.samples(std::iter::once(("3/2".into(), &mut f)), &BERLIN);
    assert_eq!(f.days, [(day + 1, 11)]);
}
