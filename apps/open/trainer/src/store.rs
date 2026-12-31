//! Where Trainer keeps things under /data/trainer: profile.json, plan.json
//! (the current plan), live.json (a workout in progress: plan + session
//! snapshot, written after every set so a restart resumes it), and
//! history.jsonl (history.rs). Writes go to a temporary name, fsync, rename.
//!
//! Missing or damaged files read as nothing (a fresh start), never as an
//! error; a failed write is reported on stderr and the app carries on.
use crate::history;
use crate::model::{Plan, Profile, SessionLog};
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

/// /data/trainer, or $VIOLET_HOST_DATA/trainer on the Mac host; created if missing.
pub fn dir() -> PathBuf {
    let d = root(std::env::var_os("VIOLET_HOST_DATA").filter(|v| !v.is_empty()).map(PathBuf::from));
    let _ = fs::create_dir_all(&d);
    d
}
pub fn load_profile() -> Option<Profile> {
    Store(dir()).load_profile()
}
pub fn save_profile(p: &Profile) {
    Store(dir()).save_profile(p)
}
pub fn load_plan() -> Option<Plan> {
    Store(dir()).load_plan()
}
pub fn save_plan(p: Option<&Plan>) {
    Store(dir()).save_plan(p)
}
pub fn load_live() -> Option<(Plan, serde_json::Value)> {
    Store(dir()).load_live()
}
pub fn save_live(live: Option<(&Plan, &serde_json::Value)>) {
    Store(dir()).save_live(live)
}
pub fn load_history() -> Vec<SessionLog> {
    Store(dir()).load_history()
}
pub fn append_history(s: &SessionLog) {
    Store(dir()).append_history(s)
}

fn root(host_data: Option<PathBuf>) -> PathBuf {
    host_data.unwrap_or_else(|| PathBuf::from("/data")).join("trainer")
}

#[derive(Serialize)]
struct LiveOut<'a> {
    plan: &'a Plan,
    session: &'a serde_json::Value,
}

#[derive(Deserialize)]
struct LiveIn {
    plan: Plan,
    session: serde_json::Value,
}

/// The files in one directory.
struct Store(PathBuf);

impl Store {
    fn load_profile(&self) -> Option<Profile> {
        self.read("profile.json")
    }
    fn save_profile(&self, p: &Profile) {
        self.write("profile.json", p)
    }
    fn load_plan(&self) -> Option<Plan> {
        self.read("plan.json")
    }
    fn save_plan(&self, p: Option<&Plan>) {
        match p {
            Some(p) => self.write("plan.json", p),
            None => self.remove("plan.json"),
        }
    }
    fn load_live(&self) -> Option<(Plan, serde_json::Value)> {
        self.read::<LiveIn>("live.json").map(|l| (l.plan, l.session))
    }
    fn save_live(&self, live: Option<(&Plan, &serde_json::Value)>) {
        match live {
            Some((plan, session)) => self.write("live.json", &LiveOut { plan, session }),
            None => self.remove("live.json"),
        }
    }
    fn load_history(&self) -> Vec<SessionLog> {
        fs::read_to_string(self.0.join("history.jsonl")).map(|t| history::parse(&t)).unwrap_or_default()
    }
    fn append_history(&self, s: &SessionLog) {
        report("history.jsonl", self.append("history.jsonl", history::line(s).as_bytes()));
    }

    fn read<T: DeserializeOwned>(&self, name: &str) -> Option<T> {
        let text = fs::read(self.0.join(name)).ok()?;
        serde_json::from_slice(&text).ok()
    }

    fn write<T: Serialize>(&self, name: &str, value: &T) {
        let result = serde_json::to_vec(value).map_err(io::Error::other).and_then(|bytes| write_atomic(&self.0.join(name), &bytes));
        report(name, result);
    }

    fn remove(&self, name: &str) {
        match fs::remove_file(self.0.join(name)) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => report(name, Err(e)),
            _ => {}
        }
    }

    /// Appends a whole line. A line cut short by a crash is closed first, so
    /// it costs only itself.
    fn append(&self, name: &str, line: &[u8]) -> io::Result<()> {
        fs::create_dir_all(&self.0)?;
        let mut f = OpenOptions::new().read(true).append(true).create(true).open(self.0.join(name))?;
        let len = f.seek(SeekFrom::End(0))?;
        let mut bytes = Vec::with_capacity(line.len() + 1);
        if len > 0 {
            let mut last = [0u8; 1];
            f.seek(SeekFrom::Start(len - 1))?;
            f.read_exact(&mut last)?;
            if last[0] != b'\n' {
                bytes.push(b'\n');
            }
        }
        bytes.extend_from_slice(line);
        f.write_all(&bytes)?;
        f.sync_all()
    }
}

/// Write to `name.tmp`, fsync, rename over `path`.
fn write_atomic(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(".tmp");
    let tmp = PathBuf::from(tmp);
    let mut f = File::create(&tmp)?;
    f.write_all(bytes)?;
    f.sync_all()?;
    drop(f);
    fs::rename(&tmp, path)
}

fn report(name: &str, result: io::Result<()>) {
    if let Err(e) = result {
        eprintln!("trainer: could not save {name}: {e}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::{Ask, Block, BlockKind, Exercise, Focus, Source, Units, Work};

    fn temp(name: &str) -> Store {
        let d = std::env::temp_dir().join(format!("trainer-store-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        Store(d)
    }

    fn plan() -> Plan {
        Plan {
            id: "p1".into(),
            title: "Legs".into(),
            summary: "Squats.".into(),
            minutes: 20,
            intensity: 3,
            blocks: vec![Block {
                name: "Main".into(),
                kind: BlockKind::Straight,
                rounds: 1,
                round_rest_secs: 0,
                exercises: vec![Exercise {
                    name: "Goblet squat".into(),
                    key: Some("goblet_squat".into()),
                    sets: 3,
                    work: Work::Reps { min: 8, max: 10 },
                    load: Some(35.0),
                    per_side: false,
                    rest_secs: 90,
                    cue: "Chest up".into(),
                    rpe: None,
                }],
            }],
            source: Source::Local,
            created_ms: 1,
            ask: Ask::default(),
        }
    }

    fn log(title: &str) -> SessionLog {
        SessionLog {
            plan_id: "p1".into(),
            title: title.into(),
            focus: Focus::Lower,
            started_ms: 0,
            ended_ms: 1,
            sets: vec![],
            efforts: vec![],
            completed: true,
            units: Units::Lb,
            debrief: None,
        }
    }

    #[test]
    fn root_follows_host_data() {
        assert_eq!(root(None), PathBuf::from("/data/trainer"));
        assert_eq!(root(Some("/tmp/x".into())), PathBuf::from("/tmp/x/trainer"));
    }

    #[test]
    fn missing_and_corrupt_files_read_as_nothing() {
        let s = temp("corrupt");
        assert!(s.load_profile().is_none() && s.load_plan().is_none() && s.load_live().is_none());
        assert!(s.load_history().is_empty());
        fs::create_dir_all(&s.0).unwrap();
        fs::write(s.0.join("profile.json"), b"{not json").unwrap();
        fs::write(s.0.join("plan.json"), b"").unwrap();
        assert!(s.load_profile().is_none() && s.load_plan().is_none());
        let _ = fs::remove_dir_all(&s.0);
    }

    #[test]
    fn saves_round_trip_and_clear() {
        let s = temp("round");
        let p = Profile { minutes: 45, notes: "10k in March".into(), ..Profile::default() };
        s.save_profile(&p);
        assert_eq!(s.load_profile(), Some(p));
        s.save_plan(Some(&plan()));
        assert_eq!(s.load_plan(), Some(plan()));
        assert!(!s.0.join("plan.json.tmp").exists());
        s.save_plan(None);
        assert!(s.load_plan().is_none());
        s.save_plan(None); // clearing twice is fine
        let snap = serde_json::json!({"step": 4});
        s.save_live(Some((&plan(), &snap)));
        assert_eq!(s.load_live(), Some((plan(), snap)));
        s.save_live(None);
        assert!(s.load_live().is_none());
        let _ = fs::remove_dir_all(&s.0);
    }

    #[test]
    fn history_appends_and_survives_a_torn_line() {
        let s = temp("history");
        s.append_history(&log("one"));
        // A crash mid-write leaves half a line with no newline.
        let mut f = OpenOptions::new().append(true).open(s.0.join("history.jsonl")).unwrap();
        f.write_all(b"{\"plan_id\":\"p").unwrap();
        drop(f);
        s.append_history(&log("two"));
        let titles: Vec<String> = s.load_history().into_iter().map(|l| l.title).collect();
        assert_eq!(titles, ["one", "two"]);
        let _ = fs::remove_dir_all(&s.0);
    }
}
