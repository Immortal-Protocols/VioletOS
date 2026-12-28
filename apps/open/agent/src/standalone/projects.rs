//! Source owned by the phone Agent and installed through the shared bundle path.
use super::Result;
use crate::{bundle_install, secure};
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::Instant,
};

// /data/agent is the pairing file. Keep projects in an Agent-owned sibling.
const ROOT: &str = "/data/agent.projects";
#[derive(Clone, Debug)]
pub struct Project {
    pub name: String,
    pub title: String,
    pub source: String,
    pub capabilities: Vec<String>,
}
impl Project {
    pub fn from_args(args: &Value) -> Result<Self> {
        let field = |key| super::auth::field(args, key).map(str::to_owned);
        let project = Self {
            name: field("name")?,
            title: field("title")?,
            source: args["source"]
                .as_str()
                .ok_or("Missing Python source.")?
                .into(),
            capabilities: args["capabilities"]
                .as_array()
                .ok_or("Missing app permissions.")?
                .iter()
                .map(|v| {
                    v.as_str()
                        .map(str::to_owned)
                        .ok_or("Invalid app permission.")
                })
                .collect::<Result<Vec<_>>>()?,
        };
        if !valid_name(&project.name)
            || project.title.len() > 512
            || project.title.chars().any(char::is_control)
            || !project.source.starts_with("#!/bin/python3\n")
            || project.source.contains('\0')
        {
            return Err("Invalid app name, title or Python source.");
        }
        if project
            .capabilities
            .iter()
            .any(|c| !matches!(c.as_str(), "net" | "mic" | "camera" | "audio-out" | "llm"))
        {
            return Err("Unsupported app permission.");
        }
        Ok(project)
    }
    fn value(&self) -> Value {
        json!({"name":self.name,"title":self.title,"source":self.source,"capabilities":self.capabilities})
    }
    pub fn bundle(&self) -> Result<Vec<u8>> {
        bundle_install::format::encode_with(
            "main.py",
            &format!("caps: {}\n", self.capabilities.join(" ")),
            &[("main.py", 0o755, self.source.as_bytes())],
            true,
        )
    }
}
#[derive(Clone, Debug)]
pub struct InstallPlan {
    pub project: Project,
    pub restored: Option<String>,
    expected: Option<String>,
    head: Option<String>,
}
fn fingerprint(p: &Project) -> String {
    secure::hex(&secure::sha256(&[p.value().to_string().as_bytes()]))
}
fn repo(name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err("Invalid project name.");
    }
    Ok(Path::new(ROOT).join("history").join(format!("{name}.git")))
}
fn current(name: &str) -> Result<Option<Project>> {
    let catalog = fs::read_to_string("/apps/.home").map_err(|_| "Couldn’t read installed apps.")?;
    if !catalog.lines().any(|l| l.split('\t').next() == Some(name)) {
        return Ok(None);
    }
    Project::from_args(&read(name))
        .map(Some)
        .map_err(|_| "Installed source differs. Keep the original app intact.")
}
pub fn prepare(p: Project) -> Result<InstallPlan> {
    let old = current(&p.name)?;
    Ok(InstallPlan {
        head: super::history::head(&repo(&p.name)?)?,
        expected: old.as_ref().map(fingerprint),
        project: p,
        restored: None,
    })
}
pub fn list_history(name: &str) -> Value {
    let result = (|| -> Result<Value> {
        current(name)?.ok_or("No matching phone-owned installed project.")?;
        super::history::versions(&repo(name)?, name)
    })();
    match result {
        Ok(v) => json!({"versions":v}),
        Err(e) => json!({"error":e}),
    }
}
pub fn prepare_restore(name: &str, revision: &str) -> Result<InstallPlan> {
    let versions = list_history(name);
    if !versions["versions"]
        .as_array()
        .is_some_and(|v| v.iter().any(|v| v["revision"] == revision))
    {
        return Err("Choose a listed history version for this project.");
    }
    let p = super::history::load(&repo(name)?, revision)?.into_python()?;
    if p.name != name {
        return Err("History project identity differs.");
    }
    let mut plan = prepare(p)?;
    plan.restored = Some(revision.into());
    Ok(plan)
}
impl InstallPlan {
    fn validate(&self, current: Option<&Project>, head: Option<&str>) -> Result<()> {
        if current.map(fingerprint) != self.expected || head != self.head.as_deref() {
            return Err("Project changed. Prepare the install or restore again.");
        }
        Ok(())
    }
}
pub(super) fn valid_name(name: &str) -> bool {
    crate::secure_name(name)
        && name.len() <= 12
        && !matches!(
            name,
            "agent" | "home" | "settings" | "python" | "violet-auth"
        )
}
fn path(root: &Path, name: &str) -> Result<PathBuf> {
    if !valid_name(name) {
        return Err("Invalid project name.");
    }
    Ok(root.join(format!("{name}.json")))
}
pub fn list() -> Value {
    let root = Path::new(ROOT);
    let mut names = std::collections::BTreeSet::new();
    for dir in [root.to_path_buf(), root.join("pending")] {
        for item in list_at(&dir).as_array().unwrap_or(&vec![]) {
            if let Some(name) = item["name"].as_str() {
                names.insert(name.to_string());
            }
        }
    }
    json!(names
        .into_iter()
        .filter_map(|n| {
            let p = read(&n);
            p["source"]
                .is_string()
                .then(|| json!({"name":p["name"],"title":p["title"]}))
        })
        .collect::<Vec<_>>())
}
fn list_at(root: &Path) -> Value {
    let mut entries = vec![];
    if let Ok(dir) = fs::read_dir(root) {
        for f in dir.flatten() {
            let name = f
                .file_name()
                .to_string_lossy()
                .trim_end_matches(".json")
                .to_owned();
            if let Ok(p) = read_at(root, &name) {
                entries.push(json!({"name":p.name,"title":p.title}));
            }
        }
    }
    json!(entries)
}
fn owned_installed(root: &Path, name: &str) -> bool {
    let Ok(installed) = fs::read(format!("/apps/{name}/main.py")) else {
        return false;
    };
    [root.to_path_buf(), root.join("pending")]
        .iter()
        .any(|dir| read_at(dir, name).is_ok_and(|p| p.source.as_bytes() == installed))
}
pub fn read(name: &str) -> Value {
    let root = Path::new(ROOT);
    if !owned_installed(root, name) {
        return json!({"error":"Installed app does not match the phone-owned source."});
    }
    let installed = fs::read(format!("/apps/{name}/main.py")).unwrap_or_default();
    for dir in [root.to_path_buf(), root.join("pending")] {
        if let Ok(p) = read_at(&dir, name) {
            if p.source.as_bytes() == installed {
                return p.value();
            }
        }
    }
    json!({"error":"Source unavailable."})
}
fn read_at(root: &Path, name: &str) -> Result<Project> {
    let bytes =
        fs::read(path(root, name)?).map_err(|_| "Project source is unavailable on this phone.")?;
    let p = Project::from_args(
        &serde_json::from_slice(&bytes).map_err(|_| "Invalid project source.")?,
    )?;
    if p.name != name {
        return Err("Project source identity differs.");
    }
    Ok(p)
}
fn save_at(root: &Path, p: &Project) -> Result<()> {
    fs::create_dir_all(root).map_err(|_| "Couldn’t save app source.")?;
    let dest = path(root, &p.name)?;
    let staged = dest.with_extension("next");
    let mut f = fs::File::create(&staged).map_err(|_| "Couldn’t save app source.")?;
    f.write_all(p.value().to_string().as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "Couldn’t save app source.")?;
    drop(f);
    fs::rename(staged, dest).map_err(|_| "Couldn’t save app source.")
}
/// The UI calls this only after its Install button is pressed.
pub fn install(plan: &InstallPlan) -> std::result::Result<(), String> {
    let p = &plan.project;
    let old = current(&p.name)?;
    let repo = repo(&p.name)?;
    plan.validate(old.as_ref(), super::history::head(&repo)?.as_deref())?;
    if !Path::new("/bin/python3").exists() {
        return Err("Python isn’t installed on this phone.".into());
    }
    let catalog =
        fs::read_to_string("/apps/.home").map_err(|_| "Couldn’t read the installed app list.")?;
    let exists = catalog
        .lines()
        .any(|line| line.split('\t').next() == Some(p.name.as_str()));
    if exists && !owned_installed(Path::new(ROOT), &p.name) {
        return Err("Choose a new name to keep the original app intact.".into());
    }
    let pending = Path::new(ROOT).join("pending");
    save_at(&pending, p).map_err(str::to_owned)?;
    let raw = p.bundle().map_err(str::to_owned)?;
    install_payload(&p.name, &p.title, &raw)?;
    if fs::read(format!("/apps/{}/main.py", p.name))
        .map_err(|_| "Couldn’t verify installed source.")?
        != p.source.as_bytes()
    {
        return Err("Installed source verification failed.".into());
    }
    fs::rename(path(&pending, &p.name)?, path(Path::new(ROOT), &p.name)?)
        .map_err(|_| "App installed; source is preserved in pending recovery.")?;
    super::history::record(
        &repo,
        old.as_ref().map(super::history::Snapshot::python).as_ref(),
        &super::history::Snapshot::python(p),
        plan.head.as_deref(),
        plan.restored.as_deref(),
    )
    .map_err(|_| "App installed; Git history could not be saved. Keep the source and retry.")?;
    Ok(())
}

pub(super) fn install_payload(
    name: &str,
    title: &str,
    raw: &[u8],
) -> std::result::Result<(), String> {
    let id = secure::hex(&secure::random::<8>());
    let spec = bundle_install::Spec::checked(
        name,
        title,
        &id,
        raw.len() as u64,
        raw.len() as u64,
        &secure::hex(&secure::sha256(&[raw])),
    )?;
    let mut sys = |cmd: &str| violet::sys(cmd);
    let mut backend = crate::RuntimeBundle {
        stage: "/data/agent.bundle-chunk",
        sys: &mut sys,
    };
    let mut transfer = bundle_install::Transfer::new(spec, Instant::now());
    for (i, chunk) in raw.chunks(bundle_install::MAX_CHUNK).enumerate() {
        transfer.push(
            (i * bundle_install::MAX_CHUNK) as u32,
            chunk,
            Instant::now(),
            &mut backend,
        )?;
    }
    transfer
        .finish(Instant::now(), &mut backend)
        .map_err(|(_, e)| e)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(name: &str) -> Project {
        Project::from_args(&json!({"name":name,"title":"Phone app","source":"#!/bin/python3\nimport violet\n","capabilities":[]})).unwrap()
    }
    #[test]
    fn bundle_is_the_shared_disk_format_and_keeps_exact_source() {
        let p = project("phoneapp");
        let b = p.bundle().unwrap();
        let m = bundle_install::format::parse_metadata(&b).unwrap();
        assert!(m.header.chunked());
        assert_eq!(m.entrypoint, "main.py");
        let f = &m.files[0];
        assert_eq!(
            &b[f.offset as usize..(f.offset + f.len) as usize],
            p.source.as_bytes()
        );
        for n in ["../app", "home", "agent", "foo/bar", "toolongforname"] {
            assert!(Project::from_args(
                &json!({"name":n,"title":"Hi","source":"#!/bin/python3\n","capabilities":[]})
            )
            .is_err());
        }
    }
    #[test]
    fn source_roundtrip_preserves_identity_for_repeated_edits() {
        let dir = std::env::temp_dir().join(format!(
            "violet-project-{}",
            secure::hex(&secure::random::<8>())
        ));
        let p = project("counter");
        save_at(&dir, &p).unwrap();
        assert_eq!(read_at(&dir, "counter").unwrap().source, p.source);
        assert_eq!(list_at(&dir)[0]["name"], "counter");
        assert!(read_at(&dir, "../counter").is_err());
        fs::remove_dir_all(dir).unwrap();
    }
    #[test]
    fn project_storage_does_not_replace_the_pairing_file() {
        let base = std::env::temp_dir().join(format!(
            "violet-project-location-{}",
            secure::hex(&secure::random::<8>())
        ));
        fs::create_dir_all(&base).unwrap();
        let pairing = base.join(Path::new(crate::SAVED).file_name().unwrap());
        fs::write(&pairing, b"paired test device").unwrap();
        let root = base.join(ROOT.strip_prefix("/data/").unwrap());
        let p = project("counter");
        save_at(&root.join("pending"), &p).unwrap();
        assert_eq!(
            read_at(&root.join("pending"), "counter").unwrap().source,
            p.source
        );
        assert_eq!(fs::read(&pairing).unwrap(), b"paired test device");
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn approval_binds_exact_project_metadata_and_history() {
        let a = project("counter");
        let plan = InstallPlan {
            project: a.clone(),
            restored: Some("a".repeat(40)),
            expected: Some(fingerprint(&a)),
            head: Some("b".repeat(40)),
        };
        assert!(plan.validate(Some(&a), Some(&"b".repeat(40))).is_ok());
        let mut changed = a.clone();
        changed.title = "changed".into();
        assert!(plan
            .validate(Some(&changed), Some(&"b".repeat(40)))
            .is_err());
        assert!(plan.validate(Some(&a), Some(&"c".repeat(40))).is_err());
        assert!(plan.validate(None, Some(&"b".repeat(40))).is_err());
    }
}
