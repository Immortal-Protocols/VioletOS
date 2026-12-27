//! What Missions says in Studio (faceplate os/apps/missions.js, 8 Dec), from the live missions:
//! the GitHub issues the app fetches (model.rs, github.rs), the contributors' leaderboard, the
//! missions taken on (store.rs) and what is built. The design's own words stay where the
//! missions do not say anything: the line under each figure, what is built.

use crate::model::{self, Contributor};

/// A mission as Studio's pages print it.
#[derive(Clone, Debug, PartialEq)]
pub struct Mission {
    /// The GitHub issue's number (what a page and the agent's brief are kept by).
    pub number: u64,
    pub name: String,
    pub kind: &'static str,
    pub approved: bool,
    pub points: Option<u32>,
    pub size: &'static str,
    pub icon: &'static str,
    /// The problem (what is there today) and the goal (what it builds).
    pub today: String,
    pub builds: String,
    pub closed: bool,
}

impl Mission {
    pub fn status(&self) -> &'static str {
        if self.approved { "Approved" } else { "Proposal" }
    }
}

pub const KINDS: [&str; 3] = ["Apps", "OS", "Security"];

/// How many of a kind the first page shows (the design's draft: two of each); See all has all.
pub const FIRST: usize = 2;

/// The design's line pictures for its own missions (by name); any other mission has its
/// kind's.
fn icon(m: &model::Mission) -> &'static str {
    const OWN: &[(&str, &str)] = &[
        ("Focus Timer", "clock"),
        ("Converter", "sliders"),
        ("Keyboard", "keys"),
        ("Battery Monitor", "battery"),
        ("File Safety", "file"),
        ("App Sandbox", "box"),
        ("Camera", "camera"),
        ("Messages", "message"),
        ("Offline Maps", "pin"),
        ("Podcasts", "volume"),
        ("Phone Internet", "wifi"),
        ("All Eight Cores", "grid"),
        ("Bluetooth", "bluetooth"),
        ("Verified Boot", "check"),
        ("Encrypted Storage", "lock"),
    ];
    if let Some((_, i)) = OWN.iter().find(|(n, _)| n.eq_ignore_ascii_case(m.title.trim())) {
        return i;
    }
    match m.category {
        model::Category::App => "grid",
        model::Category::Os => "sliders",
        model::Category::Security => "lock",
    }
}

impl Mission {
    pub fn from_model(m: &model::Mission) -> Self {
        let or = |a: &str, b: &str| if a.trim().is_empty() { b.trim().to_string() } else { a.trim().to_string() };
        Mission {
            number: m.number,
            name: m.title.clone(),
            kind: m.category.label(),
            approved: m.approved,
            points: m.points,
            size: m.tier.label(),
            icon: icon(m),
            today: or(&m.problem, &m.summary),
            builds: or(&m.goal, &m.summary),
            closed: m.closed,
        }
    }
}

/// The leaderboard: each person's GitHub name and points, the most first.
pub fn people(contributors: &[Contributor]) -> Vec<(String, u32)> {
    let mut out: Vec<(String, u32)> = contributors.iter().map(|c| (c.handle.clone(), c.points)).collect();
    out.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.to_lowercase().cmp(&b.0.to_lowercase())));
    out
}

/// What is built (the Mac companion's list): its name and its kind.
pub const BUILT: &[(&str, &str)] = &[
    ("Violet OS starts on the Moto G Play", "OS"), ("An agent that builds apps", "Apps"), ("The open app store", "Apps"),
    ("Pairing with your Mac", "OS"), ("Online through your other phone", "OS"), ("Violet Shield", "Security"), ("Twelve apps on Home", "Apps"),
];

/// Points as en-US writes them: 26,176.
pub fn pts(n: impl ToString) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// You on the leaderboard (`standing()`): your place (None when your name is not on it), your
/// points, the one just ahead, and what it takes to pass them.
pub struct Standing {
    pub at: Option<usize>,
    pub mine: u32,
    pub ahead: Option<(String, u32)>,
    pub to_pass: u32,
}

pub fn standing(people: &[(String, u32)], github: &str) -> Standing {
    let at = if github.is_empty() { None } else { people.iter().position(|(n, _)| n.eq_ignore_ascii_case(github)) };
    let mine = at.map_or(0, |i| people[i].1);
    let ahead = match at {
        Some(0) => None,
        Some(i) => Some(people[i - 1].clone()),
        None => people.last().cloned(),
    };
    Standing { at, mine, to_pass: ahead.as_ref().map_or(0, |(_, p)| p.saturating_sub(mine) + 1), ahead }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_are_written_as_the_design_writes_them() {
        assert_eq!(pts(26176), "26,176");
        assert_eq!(pts(980), "980");
        assert_eq!(pts(1000000), "1,000,000");
    }

    #[test]
    fn the_one_ahead_and_what_it_takes_to_pass_them() {
        let people: Vec<(String, u32)> = [("nskpaun", 26176), ("kaito-n", 980), ("Leanderlorenzo", 630)].iter().map(|(n, p)| (n.to_string(), *p)).collect();
        let st = standing(&people, "leanderlorenzo");
        assert_eq!(st.at, Some(2));
        assert_eq!(st.mine, 630);
        assert_eq!(st.ahead.as_ref().map(|a| a.0.as_str()), Some("kaito-n"));
        assert_eq!(st.to_pass, 351);
        assert!(standing(&people, "nskpaun").ahead.is_none());
        // not on the board: the last one is the one to pass
        let off = standing(&people, "someone");
        assert_eq!((off.at, off.to_pass), (None, 631));
    }

    #[test]
    fn a_live_mission_reads_as_the_design_words_it() {
        let raw = include_bytes!("../../../../docs/missions.json");
        let all = crate::github::parse_issues_json(raw).expect("docs/missions.json parses");
        let focus = all.iter().find(|m| m.number == 178).expect("Focus Timer");
        let m = Mission::from_model(focus);
        assert_eq!((m.kind, m.icon), ("Apps", "clock"));
        assert!(!m.today.is_empty() && !m.builds.is_empty());
        for kind in KINDS {
            assert!(all.iter().any(|m| m.category.label() == kind));
        }
    }
}
