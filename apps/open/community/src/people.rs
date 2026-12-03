//! The project's contributors (HANDOFF round 25, "Community"; for the port: "the contributors
//! of the project with their numbers and a place, and the time of their last push").
//!
//! The handset has no network for this: the list is a snapshot, data/contributors.tsv, written
//! by tools/community_data.py from `git log origin/main` (names, how many commits, the time of
//! the last one; no e-mail addresses). The log says nothing of places, so none is filled in
//! and those people have no dot on the globe. "At work now" is a push in the last quarter of
//! an hour; the log knows commits, not pushes, so a commit's time stands in for its push.

/// A push within this many seconds means the person is at work now.
pub const AT_WORK: i64 = 15 * 60;

#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    pub name: String,
    pub lat: f64,
    pub lon: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    /// How many contributions.
    pub n: u32,
    /// The time of the last push, Unix seconds.
    pub last: i64,
    pub place: Option<Place>,
}

impl Person {
    /// At work now: a push in the last quarter of an hour.
    pub fn on(&self, now: i64) -> bool {
        (0..=AT_WORK).contains(&(now - self.last))
    }
}

/// The snapshot the application was built with.
pub fn snapshot() -> Vec<Person> {
    parse(include_str!("../data/contributors.tsv"))
}

/// Lines of `name, count, last, place, latitude, longitude`, tab-separated; `#` begins a note.
/// A place counts only with its name and both of its numbers.
pub fn parse(text: &str) -> Vec<Person> {
    text.lines()
        .filter(|line| !line.trim().is_empty() && !line.starts_with('#'))
        .filter_map(|line| {
            let cols: Vec<&str> = line.split('\t').map(str::trim).collect();
            let name = cols.first().filter(|n| !n.is_empty())?.to_string();
            let n = cols.get(1)?.parse().ok()?;
            let last = cols.get(2)?.parse().ok()?;
            let place = match (cols.get(3), cols.get(4).and_then(|v| v.parse().ok()), cols.get(5).and_then(|v| v.parse().ok())) {
                (Some(p), Some(lat), Some(lon)) if !p.is_empty() => Some(Place { name: p.to_string(), lat, lon }),
                _ => None,
            };
            Some(Person { name, n, last, place })
        })
        .collect()
}

/// Everyone, the most contributions first (a tie keeps the order of the snapshot).
pub fn ranked(people: &[Person]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..people.len()).collect();
    order.sort_by(|&a, &b| people[b].n.cmp(&people[a].n));
    order
}

/// Who pushed last.
pub fn latest(people: &[Person]) -> Option<usize> {
    (0..people.len()).max_by_key(|&i| people[i].last)
}

/// How long ago, as the reference says it ("just now", "12 min ago", "5 h ago"). The
/// reference's people are never away longer than a few hours; past two days the port says
/// days ("3 d ago") instead of a large number of hours.
pub fn ago(seconds: i64) -> String {
    let s = seconds.max(0);
    if s < 50 {
        "just now".into()
    } else if s < 3600 {
        format!("{} min ago", (s as f64 / 60.0).round() as i64)
    } else if s < 48 * 3600 {
        format!("{} h ago", (s as f64 / 3600.0).round() as i64)
    } else {
        format!("{} d ago", (s as f64 / 86400.0).round() as i64)
    }
}

/// A count as `toLocaleString('en-US')` writes it: 2,987.
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, ch) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i) % 3 == 0 {
            out.push(',');
        }
        out.push(ch);
    }
    out
}

/// The fine print under a name: place and state ("berlin · at work now"), in lower case. A
/// row of the list says the state only while they are at work; the line under the globe always
/// says it ("last push 12 min ago").
pub fn fine(person: &Person, now: i64, always: bool) -> String {
    let state = if person.on(now) {
        Some("at work now".to_string())
    } else if always {
        Some(format!("last push {}", ago(now - person.last)))
    } else {
        None
    };
    let parts: Vec<String> = person.place.iter().map(|p| p.name.clone()).chain(state).collect();
    parts.join(" · ").to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_snapshot_is_the_projects_log_without_places() {
        let people = snapshot();
        assert!(!people.is_empty());
        assert!(people.iter().all(|p| p.n > 0 && p.last > 1_700_000_000 && p.place.is_none() && !p.name.contains('@')));
    }

    #[test]
    fn a_line_reads_name_count_time_and_a_place_only_when_it_is_whole() {
        let people = parse("# a note\nnorth roof\t940\t1796000000\tBerlin\t52.52\t13.4\nquiet\t3\t1796000100\t\t\t\nhalf\t2\t1796000200\tLisbon\t\t\nbroken\tx\t1\n");
        assert_eq!(people.len(), 3);
        assert_eq!(people[0].place, Some(Place { name: "Berlin".into(), lat: 52.52, lon: 13.4 }));
        assert_eq!((people[1].place.clone(), people[2].place.clone()), (None, None));
        assert_eq!(ranked(&people), vec![0, 1, 2]);
        assert_eq!(latest(&people), Some(2));
    }

    #[test]
    fn at_work_is_a_push_in_the_last_quarter_of_an_hour() {
        let p = Person { name: "a".into(), n: 1, last: 1000, place: None };
        assert!(p.on(1000) && p.on(1000 + AT_WORK));
        assert!(!p.on(1001 + AT_WORK));
        // a clock behind the snapshot says nothing of work
        assert!(!p.on(999));
    }

    #[test]
    fn the_time_since_and_the_counts_read_as_the_reference_writes_them() {
        assert_eq!(ago(10), "just now");
        assert_eq!(ago(12 * 60), "12 min ago");
        assert_eq!(ago(5 * 3600), "5 h ago");
        assert_eq!(ago(3 * 86400), "3 d ago");
        assert_eq!(ago(-40), "just now");
        assert_eq!(grouped(2987), "2,987");
        assert_eq!(grouped(940), "940");
        assert_eq!(grouped(1_234_567), "1,234,567");
    }

    #[test]
    fn the_fine_print_is_place_and_state_in_lower_case() {
        let mut p = Person { name: "Paper Lane".into(), n: 422, last: 0, place: Some(Place { name: "San Francisco".into(), lat: 37.77, lon: -122.42 }) };
        assert_eq!(fine(&p, 60, false), "san francisco · at work now");
        assert_eq!(fine(&p, 12 * 60 + AT_WORK, true), "san francisco · last push 27 min ago");
        assert_eq!(fine(&p, 12 * 60 + AT_WORK, false), "san francisco");
        p.place = None;
        assert_eq!(fine(&p, 7200, true), "last push 2 h ago");
        assert_eq!(fine(&p, 7200, false), "");
    }
}
