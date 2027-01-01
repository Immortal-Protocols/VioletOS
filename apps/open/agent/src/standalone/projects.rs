//! Source owned by the phone Agent and installed through the shared bundle path.
use super::Result;
use crate::{bundle_install, secure, twin::TwinBackend};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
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
    fn manifest(&self) -> String {
        format!("caps: {}\n", self.capabilities.join(" "))
    }
    fn record(&self) -> Value {
        let mut record = self.value();
        record["bundle_format"] = json!(1);
        record
    }
    pub fn bundle(&self) -> Result<Vec<u8>> {
        let metadata = self.record().to_string();
        bundle_install::format::encode_with(
            "main.py",
            &self.manifest(),
            &[
                ("main.py", 0o755, self.source.as_bytes()),
                ("project.json", 0o644, metadata.as_bytes()),
            ],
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
    owned_project(name).map(Some)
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
    fn checkpoint_before_replace(&self, repo: &Path, old: Option<&Project>) -> Result<Option<String>> {
        super::history::checkpoint(repo, old.map(super::history::Snapshot::python).as_ref(), self.head.as_deref())
    }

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
/// Read the manifest from the installed sealed bundle itself. A file alongside
/// the source cannot establish which permissions the installer actually used.
fn bundle_metadata(reader: &mut impl Read) -> Result<bundle_install::format::BundleMeta> {
    let bad = "Installed bundle metadata is unavailable or invalid.";
    let mut bytes = vec![0; bundle_install::format::HEADER_SIZE];
    reader.read_exact(&mut bytes).map_err(|_| bad)?;
    let header = bundle_install::format::parse_header(&bytes).map_err(|_| bad)?;
    let end = header.metadata_end().ok_or(bad)? as usize;
    if end > bundle_install::format::MAX_METADATA as usize {
        return Err(bad);
    }
    bytes.resize(end, 0);
    reader
        .read_exact(&mut bytes[bundle_install::format::HEADER_SIZE..])
        .map_err(|_| bad)?;
    bundle_install::format::parse_metadata(&bytes).map_err(|_| bad)
}
fn open_installed(name: &str) -> std::io::Result<Box<dyn Read>> {
    if !valid_name(name) {
        return Err(std::io::Error::new(
            std::io::ErrorKind::InvalidInput,
            "Invalid project name.",
        ));
    }
    crate::twin::SysTwinBackend.open_app(&format!("/apps/{name}"))
}
pub(super) fn installed_digest(name: &str) -> Result<String> {
    let mut reader =
        open_installed(name).map_err(|_| "Couldn’t read the selected installed app.")?;
    let mut hash = ring::digest::Context::new(&ring::digest::SHA256);
    let mut part = [0u8; 65536];
    let mut total = 0usize;
    loop {
        let n = reader
            .read(&mut part)
            .map_err(|_| "Couldn’t verify the original installed app.")?;
        if n == 0 {
            break;
        }
        total = total.checked_add(n).ok_or("Original app too large.")?;
        if total > bundle_install::format::MAX_BUNDLE as usize {
            return Err("Original app too large.");
        }
        hash.update(&part[..n]);
    }
    Ok(secure::hex(hash.finish().as_ref()))
}
/// Actual sealed bundle metadata, including the manifest used by the installer.
/// Shared with native project verification; no ordinary manifest file is inferred.
pub(super) fn installed_metadata(name: &str) -> Result<bundle_install::format::BundleMeta> {
    let mut reader =
        open_installed(name).map_err(|_| "Couldn’t inspect installed bundle metadata.")?;
    bundle_metadata(&mut reader)
}
fn verify_bundle(p: &Project, modern: bool, mut reader: impl Read) -> Result<()> {
    let bad = "Installed app differs from its phone-owned source or permissions.";
    let meta = bundle_metadata(&mut reader)?;
    if meta.entrypoint != "main.py"
        || meta.manifest != p.manifest()
        || meta.files.len() != if modern { 2 } else { 1 }
    {
        return Err(bad);
    }
    let names: &[&str] = if modern {
        &["main.py", "project.json"]
    } else {
        &["main.py"]
    };
    if names
        .iter()
        .any(|name| meta.files.iter().filter(|f| f.path == *name).count() != 1)
    {
        return Err(bad);
    }
    let metadata = p.record().to_string();
    let mut files = meta.files;
    files.sort_by_key(|f| f.offset);
    let mut at = meta.header.metadata_end().ok_or(bad)? as usize;
    let mut buffer = [0; 4096];
    for f in files {
        let (mode, expected) = match f.path.as_str() {
            "main.py" => (0o755, p.source.as_bytes()),
            "project.json" if modern => (0o644, metadata.as_bytes()),
            _ => return Err(bad),
        };
        let flags = if mode & 0o111 != 0 {
            bundle_install::format::FLAG_EXEC
        } else {
            bundle_install::format::FLAG_REG
        };
        if f.mode != (0o100000 | mode)
            || f.flags != flags
            || f.len as usize != expected.len()
            || (f.offset as usize) < at
        {
            return Err(bad);
        }
        while at < f.offset as usize {
            let n = buffer.len().min(f.offset as usize - at);
            reader.read_exact(&mut buffer[..n]).map_err(|_| bad)?;
            at += n;
        }
        for expected in expected.chunks(buffer.len()) {
            reader
                .read_exact(&mut buffer[..expected.len()])
                .map_err(|_| bad)?;
            if &buffer[..expected.len()] != expected {
                return Err(bad);
            }
            at += expected.len();
        }
    }
    Ok(())
}
fn owned_project_at(
    root: &Path,
    name: &str,
    mut open: impl FnMut() -> std::io::Result<Box<dyn Read>>,
) -> Result<Project> {
    let current = read_record_at(root, name);
    // A leftover legacy pending record cannot downgrade an already versioned installation.
    let metadata_required = match &current {
        Ok((_, modern)) => *modern,
        Err(_) => path(root, name)?.exists(),
    };
    for candidate in [current, read_record_at(&root.join("pending"), name)] {
        if let Ok((p, modern)) = candidate {
            if (modern || !metadata_required)
                && open().is_ok_and(|r| verify_bundle(&p, modern, r).is_ok())
            {
                return Ok(p);
            }
        }
    }
    Err("Installed app does not match the phone-owned project metadata or permissions.")
}
fn owned_project(name: &str) -> Result<Project> {
    if !valid_name(name) {
        return Err("Invalid project name.");
    }
    let catalog = fs::read_to_string("/apps/.home").map_err(|_| "Couldn’t read installed apps.")?;
    if !catalog.lines().any(|l| l.split('\t').next() == Some(name)) {
        return Err("No installed project.");
    }
    owned_project_at(Path::new(ROOT), name, || open_installed(name))
}
pub fn read(name: &str) -> Value {
    match owned_project(name) {
        Ok(p) => p.value(),
        Err(error) => json!({"error":error}),
    }
}
fn read_record_at(root: &Path, name: &str) -> Result<(Project, bool)> {
    let bytes =
        fs::read(path(root, name)?).map_err(|_| "Project source is unavailable on this phone.")?;
    let record: Value = serde_json::from_slice(&bytes).map_err(|_| "Invalid project source.")?;
    let modern = match record.get("bundle_format") {
        None => false,
        Some(v) if v.as_u64() == Some(1) => true,
        _ => return Err("Unsupported project bundle format."),
    };
    let p = Project::from_args(&record)?;
    if p.name != name {
        return Err("Project source identity differs.");
    }
    Ok((p, modern))
}
fn read_at(root: &Path, name: &str) -> Result<Project> {
    read_record_at(root, name).map(|(p, _)| p)
}
fn save_at(root: &Path, p: &Project) -> Result<()> {
    fs::create_dir_all(root).map_err(|_| "Couldn’t save app source.")?;
    let dest = path(root, &p.name)?;
    let staged = dest.with_extension("next");
    let mut f = fs::File::create(&staged).map_err(|_| "Couldn’t save app source.")?;
    f.write_all(p.record().to_string().as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "Couldn’t save app source.")?;
    drop(f);
    fs::rename(staged, dest).map_err(|_| "Couldn’t save app source.")
}
/// Called after automatic or manual approval. Revalidate the plan before writing.
pub fn install(plan: &InstallPlan) -> std::result::Result<(), String> {
    let _writer = crate::llm::writer_guard()?;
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
    if exists && owned_project(&p.name).is_err() {
        return Err("Choose a new name to keep the original app intact.".into());
    }
    let before = plan.checkpoint_before_replace(&repo, old.as_ref())?;
    let pending = Path::new(ROOT).join("pending");
    save_at(&pending, p).map_err(str::to_owned)?;
    let raw = p.bundle().map_err(str::to_owned)?;
    install_payload(&p.name, &p.title, &raw)?;
    if owned_project(&p.name)?.value() != p.value() {
        return Err("Installed project verification failed.".into());
    }
    fs::rename(path(&pending, &p.name)?, path(Path::new(ROOT), &p.name)?)
        .map_err(|_| "App installed; source is preserved in pending recovery.")?;
    super::history::record(
        &repo,
        None,
        &super::history::Snapshot::python(p),
        before.as_deref(),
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
pub(super) fn test_install() -> InstallPlan {
    let project = Project {
        name: "counter".into(), title: "Counter".into(), source: String::new(), capabilities: vec![],
    };
    InstallPlan { project, restored: None, expected: None, head: None }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(name: &str) -> Project {
        Project::from_args(&json!({"name":name,"title":"Phone app","source":"#!/bin/python3\nimport violet\n","capabilities":[]})).unwrap()
    }
    #[test]
    fn install_preference_applies_only_to_ordinary_builds() {
        for (enabled, restoring) in [(true, false), (false, false), (true, true), (false, true)] {
            let restored = restoring.then(|| "revision".to_string());
            let plan = super::super::AppPlan::Python(InstallPlan { project: project("counter"), expected: None, head: None, restored });
            let mut page = super::super::Page::new(None, false);
            let ready = page.offer(Ok(plan), || enabled);
            let automatic = enabled && !restoring;
            assert_eq!(ready.is_some(), automatic);
            assert_eq!(page.action.is_some(), !automatic);
            assert_eq!(page.lines.is_empty(), automatic);
            if !automatic {
                assert_eq!(page.lines.last().unwrap().1.starts_with("Restore"), restoring);
            }
        }
    }
    #[test]
    fn verified_python_install_survives_interrupted_final_history_save() {
        crate::llm::test_owner();
        let root = std::env::temp_dir().join(format!("violet-python-checkpoint-{}", secure::hex(&secure::random::<8>())));
        let old = Project::from_args(&json!({"name":"counter","title":"Previous","source":"#!/bin/python3\nprint(7)\n","capabilities":[]})).unwrap();
        let new = Project::from_args(&json!({"name":"counter","title":"Changed","source":"#!/bin/python3\nprint(8)\n","capabilities":[]})).unwrap();
        let mut plan = InstallPlan { project: new.clone(), restored: None, expected: Some(fingerprint(&old)), head: None };
        let before = plan.checkpoint_before_replace(&root, Some(&old)).unwrap();
        assert_eq!(super::super::history::versions(&root, "counter").unwrap().as_array().unwrap().len(), 1);
        // The payload replacement has succeeded, but the final ref cannot be saved.
        fs::write(root.join("refs/heads/main.lock"), b"").unwrap();
        assert!(super::super::history::record(&root, None, &super::super::history::Snapshot::python(&new), before.as_deref(), None).is_err());
        assert_eq!(super::super::history::load(&root, before.as_deref().unwrap()).unwrap().source, old.source);
        // An ordinary retry after startup recovery checkpoints the known previous
        // version idempotently, including legacy Python bundles.
        fs::remove_file(root.join("refs/heads/main.lock")).unwrap();
        plan.head = before.clone();
        assert_eq!(plan.checkpoint_before_replace(&root, Some(&old)).unwrap(), before);
        super::super::history::record(&root, None, &super::super::history::Snapshot::python(&new), before.as_deref(), None).unwrap();
        assert_eq!(super::super::history::versions(&root, "counter").unwrap().as_array().unwrap().len(), 2);
        fs::remove_dir_all(root).unwrap();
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
    fn fixture() -> PathBuf {
        let root = std::env::temp_dir().join(format!(
            "python-ownership-{}",
            secure::hex(&secure::random::<8>())
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn archived(p: &Project, manifest: &str, metadata: Option<Value>) -> Vec<u8> {
        let metadata = metadata.map(|v| v.to_string());
        let mut files = vec![("main.py", 0o755, p.source.as_bytes())];
        if let Some(m) = &metadata {
            files.push(("project.json", 0o644, m.as_bytes()));
        }
        bundle_install::format::encode_with("main.py", manifest, &files, true).unwrap()
    }
    fn owned(root: &Path, p: &Project, archive: &[u8]) -> Result<Project> {
        owned_project_at(root, &p.name, || {
            Ok(Box::new(std::io::Cursor::new(archive.to_vec())))
        })
    }
    #[test]
    fn installed_project_checks_source_metadata_and_actual_bundle_permissions() {
        let root = fixture();
        let p = project("counter");
        save_at(&root, &p).unwrap();
        assert_eq!(
            owned(&root, &p, &p.bundle().unwrap()).unwrap().value(),
            p.value()
        );
        for field in ["title", "name", "capabilities", "source"] {
            let mut foreign = p.record();
            foreign[field] = if field == "capabilities" {
                json!(["mic"])
            } else {
                json!("changed")
            };
            let archive = archived(&p, &p.manifest(), Some(foreign));
            assert!(
                owned(&root, &p, &archive).is_err(),
                "changed metadata field {field}"
            );
        }
        for manifest in ["caps: net\n", "caps: mic\n", "caps: \nserve: apps\n"] {
            let archive = archived(&p, manifest, Some(p.record()));
            assert!(
                owned(&root, &p, &archive).is_err(),
                "changed encoded manifest {manifest}"
            );
        }
        let mut edited = p.clone();
        edited.source.push_str("print(2)\n");
        let archive = archived(&edited, &p.manifest(), Some(p.record()));
        assert!(owned(&root, &p, &archive).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn fully_matching_pending_project_is_recoverable() {
        let root = fixture();
        let old = project("counter");
        save_at(&root, &old).unwrap();
        let mut p = old.clone();
        p.source.push_str("print(2)\n");
        p.title = "Next phone app".into();
        p.capabilities.push("net".into());
        save_at(&root.join("pending"), &p).unwrap();
        assert_eq!(
            owned(&root, &p, &p.bundle().unwrap()).unwrap().value(),
            p.value()
        );
        assert_eq!(read_at(&root, &p.name).unwrap().source, old.source);
        let archive = archived(&p, "caps: camera\n", Some(p.record()));
        assert!(owned(&root, &p, &archive).is_err());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn legacy_projects_keep_exact_source_and_encoded_permissions_without_downgrading_new_records() {
        let root = fixture();
        let p = project("counter");
        fs::write(path(&root, &p.name).unwrap(), p.value().to_string()).unwrap();
        let legacy = archived(&p, &p.manifest(), None);
        assert_eq!(owned(&root, &p, &legacy).unwrap().value(), p.value());
        assert!(owned(&root, &p, &archived(&p, "caps: net\n", None)).is_err());
        save_at(&root, &p).unwrap();
        assert!(
            owned(&root, &p, &legacy).is_err(),
            "new metadata cannot silently become a legacy app"
        );
        fs::create_dir_all(root.join("pending")).unwrap();
        fs::write(
            path(&root.join("pending"), &p.name).unwrap(),
            p.value().to_string(),
        )
        .unwrap();
        assert!(
            owned(&root, &p, &legacy).is_err(),
            "a stale legacy pending record cannot downgrade a new installation"
        );
        let mut record = p.record();
        record["bundle_format"] = json!(2);
        fs::write(path(&root, &p.name).unwrap(), record.to_string()).unwrap();
        assert!(owned(&root, &p, &p.bundle().unwrap()).is_err());
        fs::remove_dir_all(root).unwrap();
    }
}
