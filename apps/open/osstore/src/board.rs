//! Who is on the leaderboard: the project's own (docs/leaderboard.json), as Missions shows it. The one the
//! image was built with stands there until a newer one has come.
use violet::agent::Json;

pub const URL: &str = "https://raw.githubusercontent.com/Immortal-Protocols/VioletOS/main/docs/leaderboard.json";
const BUILT: &str = include_str!("../../../../docs/leaderboard.json");
const KEPT: &str = "/data/osstore.board";

#[derive(Clone, Debug, PartialEq)]
pub struct Person {
    pub name: String,
    pub points: u32,
}

pub fn parse(raw: &str) -> Option<Vec<Person>> {
    let j = Json::parse(raw)?;
    let mut v: Vec<Person> = j
        .get("contributors")?
        .as_array()?
        .iter()
        .filter_map(|c| Some(Person { name: c.get("handle")?.as_str()?.trim().to_string(), points: c.get("points")?.as_f64()? as u32 }))
        .filter(|p| !p.name.is_empty())
        .collect();
    v.sort_by(|a, b| b.points.cmp(&a.points).then_with(|| a.name.cmp(&b.name)));
    (!v.is_empty()).then_some(v)
}

pub fn first() -> Vec<Person> {
    std::fs::read_to_string(KEPT).ok().and_then(|t| parse(&t)).or_else(|| parse(BUILT)).unwrap_or_default()
}

pub fn keep(raw: &str) {
    let _ = std::fs::write(KEPT, raw);
}

/// Your GitHub name, as Missions keeps it: the owner's until another is given.
pub fn me() -> String {
    let own = |k: &str| Some(violet::sys(&format!("get fp.{k}")).trim().to_string()).filter(|v| !v.is_empty() && !v.starts_with("error"));
    if own("missionsGithubOn").as_deref() == Some("not yet") {
        return String::new();
    }
    own("missionsGithub").unwrap_or_else(|| "Leanderlorenzo".into()).trim_start_matches('@').to_string()
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_projects_leaderboard_is_read_most_points_first() {
        let v = super::parse(super::BUILT).expect("docs/leaderboard.json");
        assert!(v.windows(2).all(|w| w[0].points >= w[1].points));
        assert!(super::parse("{}").is_none());
    }
}
