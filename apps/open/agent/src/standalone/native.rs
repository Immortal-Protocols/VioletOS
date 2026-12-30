//! Narrow C preparation through the separately owned native-tools worker.
use crate::{bundle_install, secure};
use serde_json::{json, Value};
use std::{
    fs,
    io::{Read, Write},
    path::Path,
    process::{Command, Stdio},
    thread,
    time::{Duration, Instant},
};
#[derive(Debug)]
pub struct Source {
    pub name: String,
    pub title: String,
    pub source: String,
    pub language: violet_native_build::Language,
}
pub struct Plan {
    expected: Option<String>,
    head: Option<String>,
    pub restored: Option<String>,
    pub source: Source,
    pub elf: Vec<u8>,
    pub sha256: String,
}
impl Source {
    pub fn from_args(v: &Value, language: violet_native_build::Language) -> super::Result<Self> {
        let s = Self {
            language,
            name: super::auth::field(v, "name")?.into(),
            title: super::auth::field(v, "title")?.into(),
            source: v["source"].as_str().ok_or("Missing native source.")?.into(),
        };
        if !super::projects::valid_name(&s.name)
            || s.title.len() > 512
            || s.title.chars().any(char::is_control)
            || s.source.len() > violet_native_build::MAX_ELF
            || s.source.trim().is_empty()
            || s.source.contains('\0')
        {
            return Err("Invalid native app name, title or source.");
        }
        Ok(s)
    }
    pub fn from_store_args(v: &Value) -> super::Result<Self> {
        let original = super::store_source::original(super::auth::field(v, "import_id")?)?;
        super::store_source::check_original(&original)?;
        let name = super::auth::field(v, "name")?;
        if !super::projects::valid_name(name)
            || has_project(name)
            || Path::new("/apps").join(name).exists()
        {
            return Err(
                "Choose a new private mod identity; keep the original and existing copies intact.",
            );
        }
        let mut args = v.clone();
        args["origin"] = original["id"].clone();
        let mut files: Vec<violet_native_build::tree::File> =
            serde_json::from_value(original["files"].clone())
                .map_err(|_| "Invalid original source files.")?;
        super::store_source::patch_files(&mut files, &v["changes"])?;
        args["files"] = json!(files);
        Self::from_tree_args(&args)
    }
    pub fn from_tree_args(v: &Value) -> super::Result<Self> {
        let language = match v["language"].as_str() {
            Some("c") => violet_native_build::Language::C,
            Some("rust") => violet_native_build::Language::Rust,
            _ => return Err("Unsupported project language."),
        };
        let tree: violet_native_build::tree::Tree = serde_json::from_value(json!({"entry":v["entry"],"files":v["files"],"units":v.get("units").cloned().unwrap_or(json!([])),"origin":v.get("origin").unwrap_or(&Value::Null)})).map_err(|_| "Invalid project files.")?;
        let mut args = v.clone();
        args["source"] = json!(tree.encode(language).map_err(|_| "Invalid project tree.")?);
        Self::from_args(&args, language)
    }
    fn value(&self) -> Value {
        json!({"name":self.name,"title":self.title,"source":self.source,"language":self.language,"capabilities":[]})
    }
}
const ROOT: &str = "/data/agent.projects/native";
fn repo(name: &str) -> super::Result<std::path::PathBuf> {
    if !super::projects::valid_name(name) {
        return Err("Invalid native project name.");
    }
    Ok(Path::new("/data/agent.projects/history").join(format!("{name}.git")))
}
fn record_path(name: &str) -> super::Result<std::path::PathBuf> {
    if !super::projects::valid_name(name) {
        return Err("Invalid native project name.");
    }
    Ok(Path::new(ROOT).join(format!("{name}.json")))
}
pub fn has_project(name: &str) -> bool {
    record_path(name).is_ok_and(|p| p.exists())
        || pending_path(Path::new(ROOT), name).is_ok_and(|p| p.exists())
}
fn snapshot(source: &Source, program: Vec<u8>) -> super::history::Snapshot {
    super::history::Snapshot {
        project: super::projects::Project {
            name: source.name.clone(),
            title: source.title.clone(),
            source: source.source.clone(),
            capabilities: vec![],
        },
        kind: match source.language {
            violet_native_build::Language::C => super::history::Kind::C,
            violet_native_build::Language::Rust => super::history::Kind::Rust,
        },
        program: Some(program),
    }
}
fn current(name: &str) -> super::Result<Option<super::history::Snapshot>> {
    let catalog =
        fs::read_to_string("/apps/.home").map_err(|_| "Couldn’t read installed app list.")?;
    let exists = catalog.lines().any(|l| l.split('\t').next() == Some(name));
    if !exists {
        return Ok(None);
    }
    verify_installed_manifest(name)?;
    let root = Path::new(ROOT);
    let app = Path::new("/apps").join(name);
    recover_at(root, &app, &repo(name)?, name)?;
    let record: Value = serde_json::from_slice(
        &fs::read(record_path(name)?)
            .map_err(|_| "Choose a new name to keep the original app intact.")?,
    )
    .map_err(|_| "Invalid native project record.")?;
    installed_snapshot(name, &record, &app).map(Some)
}
fn verify_installed_manifest(name: &str) -> super::Result<()> {
    let metadata = super::projects::installed_metadata(name)?;
    check_manifest(&metadata)?;
    let record: Value = serde_json::from_slice(
        &fs::read(format!("/apps/{name}/project.json")).map_err(|_| "Missing project record.")?,
    )
    .map_err(|_| "Invalid project record.")?;
    let language = match record["language"].as_str() {
        Some("c") => violet_native_build::Language::C,
        Some("rust") => violet_native_build::Language::Rust,
        _ => return Err("Unsupported native language."),
    };
    let tree = violet_native_build::tree::Tree::parse(
        record["source"].as_str().ok_or("Missing project source.")?,
        language,
    )
    .map_err(|_| "Invalid source tree.")?;
    let expected = tree
        .as_ref()
        .map(|t| {
            t.files
                .iter()
                .filter(|f| f.path.starts_with("assets/"))
                .map(|f| f.path.as_str())
                .collect::<std::collections::BTreeSet<_>>()
        })
        .unwrap_or_default();
    let actual = metadata
        .files
        .iter()
        .filter(|f| f.path.starts_with("assets/"))
        .map(|f| f.path.as_str())
        .collect::<std::collections::BTreeSet<_>>();
    if actual != expected {
        return Err("Installed resource list differs.");
    };
    Ok(())
}
fn check_manifest(metadata: &bundle_install::format::BundleMeta) -> super::Result<()> {
    if metadata.entrypoint != "program"
        || metadata.manifest != "caps:\n"
        || metadata.files.len() < 3
    {
        return Err("Installed native permissions or entrypoint differ.");
    }
    let mut names = std::collections::BTreeSet::new();
    for file in &metadata.files {
        let mode = match file.path.as_str() {
            "program" => 0o755,
            "project.json" | "main.c" | "main.rs" => 0o644,
            p if p.starts_with("assets/") && violet_native_build::tree::path_ok(p) => 0o644,
            _ => return Err("Installed native file layout differs."),
        };
        let flags = if mode & 0o111 != 0 {
            bundle_install::format::FLAG_EXEC
        } else {
            bundle_install::format::FLAG_REG
        };
        if !names.insert(file.path.as_str())
            || file.mode != (0o100000 | mode)
            || file.flags != flags
        {
            return Err("Installed native file permissions differ.");
        }
    }
    if !names.contains("program") || !names.contains("project.json") {
        return Err("Installed native metadata is incomplete.");
    }
    Ok(())
}
fn installed_snapshot(
    name: &str,
    record: &Value,
    app: &Path,
) -> super::Result<super::history::Snapshot> {
    let language = match record["language"].as_str() {
        Some("c") => violet_native_build::Language::C,
        Some("rust") => violet_native_build::Language::Rust,
        _ => return Err("Unsupported native project."),
    };
    let source = Source::from_args(record, language)?;
    if source.name != name {
        return Err("Native project identity differs.");
    }
    let installed: Value = serde_json::from_slice(
        &fs::read(app.join("project.json"))
            .map_err(|_| "Installed native metadata is unavailable.")?,
    )
    .map_err(|_| "Invalid installed native metadata.")?;
    if &installed != record {
        return Err("Installed native metadata differs. Keep it intact.");
    }
    let source_name = match language {
        violet_native_build::Language::C => "main.c",
        violet_native_build::Language::Rust => "main.rs",
    };
    if fs::read(app.join(source_name)).map_err(|_| "Installed native source is unavailable.")?
        != source.source.as_bytes()
    {
        return Err("Installed native source differs. Keep it intact.");
    }
    if let Some(tree) = violet_native_build::tree::Tree::parse(&source.source, language)
        .map_err(|_| "Invalid installed source tree.")?
    {
        for file in tree.files.iter().filter(|f| f.path.starts_with("assets/")) {
            let bytes =
                fs::read(app.join(&file.path)).map_err(|_| "Installed resource missing.")?;
            if secure::hex(&bytes) != file.hex.to_ascii_lowercase() {
                return Err("Installed resource differs.");
            }
        }
    }
    let program =
        fs::read(app.join("program")).map_err(|_| "Installed native program is unavailable.")?;
    if record["program_sha256"]
        .as_str()
        .is_some_and(|h| h != secure::hex(&secure::sha256(&[&program])))
    {
        return Err("Installed native program differs. Keep it intact.");
    }
    // Older trial records predate persistent executable hashes. Exact bundle
    // metadata and source must still match that Agent-owned installation.
    Ok(snapshot(&source, program))
}
fn pending_path(root: &Path, name: &str) -> super::Result<std::path::PathBuf> {
    if !super::projects::valid_name(name) {
        return Err("Invalid native project name.");
    }
    Ok(root.join("pending").join(format!("{name}.json")))
}
fn save_json(path: &Path, value: &Value) -> super::Result<()> {
    fs::create_dir_all(path.parent().ok_or("Missing native record directory.")?)
        .map_err(|_| "Couldn’t stage native project recovery.")?;
    let tmp = path.with_extension(format!("next-{}", secure::hex(&secure::random::<8>())));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| "Couldn’t stage native project recovery.")?;
        f.write_all(value.to_string().as_bytes())
            .and_then(|_| f.sync_all())
            .map_err(|_| "Couldn’t save native project recovery.")?;
        drop(f);
        fs::rename(&tmp, path).map_err(|_| "Couldn’t commit native project recovery.")
    })();
    let _ = fs::remove_file(&tmp);
    result
}
/// Recover only a private Agent-staged operation whose complete installed
/// bundle matches. Neither a public source file nor a guessed app name grants
/// ownership. A changed history reference remains a conflict.
fn recover_at(root: &Path, app: &Path, repo: &Path, name: &str) -> super::Result<bool> {
    let _writer = crate::llm::writer_guard()?;
    let pending = pending_path(root, name)?;
    let bytes = match fs::read(&pending) {
        Ok(b) => b,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(false),
        Err(_) => return Err("Couldn’t read native project recovery."),
    };
    let journal: Value =
        serde_json::from_slice(&bytes).map_err(|_| "Invalid native recovery record.")?;
    if journal["format"] != 1
        || journal.get("expected").is_none()
        || journal.get("restored").is_none()
    {
        return Err("Invalid native recovery format.");
    }
    let metadata = journal
        .get("metadata")
        .filter(|v| v.is_object())
        .ok_or("Missing native recovery metadata.")?;
    if !metadata["program_sha256"].as_str().is_some_and(|h| {
        h.len() == 64
            && h.bytes()
                .all(|c| c.is_ascii_digit() || (b'a'..=b'f').contains(&c))
    }) {
        return Err("Missing native recovery executable checksum.");
    }
    if !journal["expected"].is_null() && !journal["expected"].is_string() {
        return Err("Invalid recovery history reference.");
    }
    if !journal["restored"].is_null() && !journal["restored"].is_string() {
        return Err("Invalid restore reference.");
    }
    // Before the installer commits, the old bundle can legitimately remain.
    // Leave the journal intact; it cannot authorize adopting mismatching bytes.
    let installed = match installed_snapshot(name, metadata, app) {
        Ok(p) => p,
        Err(_) => return Ok(false),
    };
    let expected = journal["expected"].as_str();
    let head = super::history::head(repo)?;
    if head.as_deref() != expected {
        let saved = head
            .as_deref()
            .map(|id| super::history::load(repo, id))
            .transpose()?;
        if !saved
            .as_ref()
            .is_some_and(|p| p.fingerprint() == installed.fingerprint())
        {
            return Err("Native recovery history changed. Keep the installed app intact.");
        }
    } else {
        let old = expected
            .map(|id| super::history::load(repo, id))
            .transpose()?;
        super::history::record(
            repo,
            old.as_ref(),
            &installed,
            expected,
            journal["restored"].as_str(),
        )?;
    }
    save_json(&root.join(format!("{name}.json")), metadata)?;
    fs::remove_file(pending).map_err(|_| "App and history saved; recovery cleanup needs retry.")?;
    Ok(true)
}
pub fn read(name: &str) -> Value {
    match current(name) {
        Ok(Some(p)) => {
            let language=if p.kind==super::history::Kind::C{violet_native_build::Language::C}else{violet_native_build::Language::Rust};
            let origin=violet_native_build::tree::Tree::parse(&p.source,language).ok().flatten().and_then(|t|t.origin).map(|id|match super::store_source::original(&id){Ok(v)=>super::store_source::summary(v),Err(e)=>json!({"id":id,"error":e})});
            json!({"name":p.name,"title":p.title,"source":p.source,"language":p.kind.name(),"origin":origin,"capabilities":[],"program_sha256":secure::hex(&secure::sha256(&[p.program.as_deref().unwrap_or_default()]))})
        }
        Ok(None) => json!({"error":"No installed native project."}),
        Err(e) => json!({"error":e}),
    }
}
pub fn list() -> Vec<Value> {
    let mut out = vec![];
    for dir in [
        Path::new(ROOT).to_path_buf(),
        Path::new(ROOT).join("pending"),
    ] {
        if let Ok(entries) = fs::read_dir(dir) {
            for e in entries.flatten() {
                if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".json")) {
                    let p = read(n);
                    if p["source"].is_string() {
                        out.push(
                            json!({"name":p["name"],"title":p["title"],"language":p["language"]}),
                        );
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a["name"].as_str().cmp(&b["name"].as_str()));
    out.dedup_by(|a, b| a["name"] == b["name"]);
    out
}
pub fn list_history(name: &str) -> Value {
    let result = (|| {
        current(name)?.ok_or("No matching phone-owned native project.")?;
        super::history::versions(&repo(name)?, name)
    })();
    match result {
        Ok(v) => json!({"versions":v}),
        Err(e) => json!({"error":e}),
    }
}
pub fn prepare_restore(name: &str, revision: &str) -> super::Result<Plan> {
    if !list_history(name)["versions"]
        .as_array()
        .is_some_and(|a| a.iter().any(|v| v["revision"] == revision))
    {
        return Err("Choose a listed native history version.");
    }
    let saved = super::history::load(&repo(name)?, revision)?;
    let old = current(name)?.ok_or("No installed native project.")?;
    if saved.name != name || saved.kind != old.kind {
        return Err("Historical native identity differs.");
    }
    let language = match saved.kind {
        super::history::Kind::C => violet_native_build::Language::C,
        super::history::Kind::Rust => violet_native_build::Language::Rust,
        _ => return Err("Not a native history version."),
    };
    let source = Source {
        name: saved.name.clone(),
        title: saved.title.clone(),
        source: saved.source.clone(),
        language,
    };
    let elf = saved.program.ok_or("Missing historical native program.")?;
    Ok(Plan {
        sha256: secure::hex(&secure::sha256(&[&elf])),
        elf,
        source,
        expected: Some(old.fingerprint()),
        head: super::history::head(&repo(name)?)?,
        restored: Some(revision.into()),
    })
}
fn collect(mut r: impl Read, max: usize) -> Vec<u8> {
    let mut b = vec![];
    let mut buf = [0; 4096];
    while let Ok(n) = r.read(&mut buf) {
        if n == 0 {
            break;
        }
        let k = n.min(max.saturating_sub(b.len()));
        b.extend_from_slice(&buf[..k]);
    }
    b
}
pub fn prepare(mut source: Source) -> Result<Plan, String> {
    let old = current(&source.name).map_err(str::to_owned)?;
    if old.as_ref().is_some_and(|p| {
        p.kind.name()
            != match source.language {
                violet_native_build::Language::C => "c",
                violet_native_build::Language::Rust => "rust",
            }
    }) {
        return Err("Keep the project’s existing language.".into());
    }
    let mut tree = violet_native_build::tree::Tree::parse(&source.source, source.language)?;
    if let Some(old) = &old {
        if let Some(previous) =
            violet_native_build::tree::Tree::parse(&old.source, source.language)?
        {
            let next = tree
                .as_mut()
                .ok_or("Keep the existing complete project tree and assets.")?;
            if next.origin.is_some() && next.origin != previous.origin {
                return Err("Keep the project's original source provenance.".into());
            }
            next.origin = previous.origin;
        }
    }
    if let Some(tree) = tree {
        if let Some(id) = &tree.origin {
            let original = super::store_source::original(id).map_err(str::to_owned)?;
            super::store_source::preserve_license(&tree, &original).map_err(str::to_owned)?;
        }
        source.source = tree.encode(source.language)?;
    }
    let expected = old.as_ref().map(super::history::Snapshot::fingerprint);
    let head =
        super::history::head(&repo(&source.name).map_err(str::to_owned)?).map_err(str::to_owned)?;
    super::support::ensure("native-tools")?;
    super::support::ensure("violet-sdk")?;
    if !Path::new("/apps/native-tools/bin/native-build").exists() {
        return Err("Install the matching Native Tools package first.".into());
    }
    let mut child = Command::new("/apps/native-tools/bin/native-build")
        .env_clear()
        .env("PATH", "/apps/native-tools/bin")
        .current_dir("/apps/native-tools")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|_| "Couldn’t start the on-phone native worker.")?;

    let out = child.stdout.take().ok_or("Missing build output.")?;
    let err = child.stderr.take().ok_or("Missing build diagnostics.")?;
    let stdout = thread::spawn(move || {
        let b = collect(out, violet_native_build::MAX_ELF + 1026);

        b
    });
    let stderr = thread::spawn(move || {
        let b = collect(err, 32768);

        b
    });
    let data = json!({"language":source.language,"source":source.source}).to_string();
    let sent = child
        .stdin
        .take()
        .ok_or("Missing worker input.")?
        .write_all(data.as_bytes());
    if sent.is_err() {
        let _ = child.kill();
    }

    let start = Instant::now();
    let status = loop {
        match child.try_wait() {
            Ok(Some(s)) => break Ok(s),
            Err(e) => break Err(e.to_string()),
            _ => {}
        }
        if start.elapsed() > Duration::from_secs(240) {
            let _ = child.kill();
            let _ = child.wait();
            break Err("On-phone native build timed out.".into());
        }
        thread::sleep(Duration::from_millis(50));
    };
    if status.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }

    let output = stdout.join().unwrap_or_default();

    let errors = stderr.join().unwrap_or_default();

    match status {
        Ok(s) if s.success() => {}
        Ok(_) => {
            return Err(format!(
                "Native build failed: {}",
                String::from_utf8_lossy(&errors)
            ));
        }
        Err(e) => return Err(e),
    }
    let (receipt, elf) = violet_native_build::read_result(output.as_slice())?;

    Ok(Plan {
        expected,
        head,
        restored: None,
        source,
        elf,
        sha256: receipt.sha256,
    })
}
impl Plan {
    fn validate(
        &self,
        old: Option<&super::history::Snapshot>,
        head: Option<&str>,
    ) -> super::Result<()> {
        if old.map(super::history::Snapshot::fingerprint) != self.expected
            || head != self.head.as_deref()
        {
            Err("Native project changed. Prepare the request again.")
        } else {
            Ok(())
        }
    }
}
pub fn install(plan: &Plan) -> Result<(), String> {
    let _writer = crate::llm::writer_guard()?;
    let old = current(&plan.source.name)?;
    let repo = repo(&plan.source.name)?;
    plan.validate(old.as_ref(), super::history::head(&repo)?.as_deref())?;
    let actual = secure::hex(&secure::sha256(&[&plan.elf]));
    if actual != plan.sha256 {
        return Err("Prepared native build changed.".into());
    }
    let before = super::history::checkpoint(&repo, old.as_ref(), plan.head.as_deref())?;
    let mut metadata = plan.source.value();
    metadata["program_sha256"] = json!(plan.sha256);
    let meta = metadata.to_string();
    let source_name = match plan.source.language {
        violet_native_build::Language::C => "main.c",
        violet_native_build::Language::Rust => "main.rs",
    };
    let mut owned = vec![
        ("program".to_owned(), 0o755, plan.elf.clone()),
        (
            source_name.to_owned(),
            0o644,
            plan.source.source.as_bytes().to_vec(),
        ),
        ("project.json".to_owned(), 0o644, meta.as_bytes().to_vec()),
    ];
    if let Some(tree) =
        violet_native_build::tree::Tree::parse(&plan.source.source, plan.source.language)?
    {
        for f in tree
            .files
            .into_iter()
            .filter(|f| f.path.starts_with("assets/"))
        {
            let bytes = f
                .hex
                .as_bytes()
                .chunks_exact(2)
                .map(|c| {
                    u8::from_str_radix(std::str::from_utf8(c).unwrap_or(""), 16)
                        .map_err(|_| "Invalid resource bytes.")
                })
                .collect::<Result<Vec<_>, _>>()?;
            owned.push((f.path, 0o644, bytes));
        }
    }
    let files = owned
        .iter()
        .map(|(p, m, b)| (p.as_str(), *m, b.as_slice()))
        .collect::<Vec<_>>();
    let raw = bundle_install::format::encode_with("program", "caps:\n", &files, true)
        .map_err(str::to_owned)?;
    save_json(
        &pending_path(Path::new(ROOT), &plan.source.name)?,
        &json!({"format":1,"metadata":metadata,"expected":before,"restored":plan.restored}),
    )?;
    super::projects::install_payload(&plan.source.name, &plan.source.title, &raw)?;
    if fs::read(format!("/apps/{}/program", plan.source.name))
        .map_err(|_| "Couldn’t verify the installed program.")?
        != plan.elf
    {
        return Err("Installed native program differs.".into());
    }
    verify_installed_manifest(&plan.source.name)?;
    installed_snapshot(
        &plan.source.name,
        &metadata,
        &Path::new("/apps").join(&plan.source.name),
    )
    .map_err(|_| "Installed native metadata or source differs; recovery is preserved.")?;
    let completed = recover_at(
        Path::new(ROOT),
        &Path::new("/apps").join(&plan.source.name),
        &repo,
        &plan.source.name,
    )
    .map_err(|_| {
        "Native app installed; its pending record is preserved. Retry project recovery."
    })?;
    require_recovered(completed)?;
    Ok(())
}
fn require_recovered(completed: bool) -> super::Result<()> {
    if completed {
        Ok(())
    } else {
        Err("Native installation recovery is incomplete. Keep the pending record and retry.")
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn install_preference_applies_only_to_ordinary_builds() {
        for (enabled, restoring) in [(true, false), (false, false), (true, true), (false, true)] {
            let restored = restoring.then(|| "revision".to_string());
            let plan = super::super::AppPlan::Native(Plan { source: source("int main(void){return 0;}"), elf: vec![], sha256: String::new(), expected: None, head: None, restored });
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
    fn native_same_source_cannot_authorize_changed_installed_permissions() {
        let encoded = |caps, entry| {
            let raw = bundle_install::format::encode_with(
                entry,
                caps,
                &[
                    ("program", 0o755, b"program".as_slice()),
                    ("main.c", 0o644, b"source".as_slice()),
                    ("project.json", 0o644, b"{}".as_slice()),
                ],
                true,
            )
            .unwrap();
            bundle_install::format::parse_metadata(&raw).unwrap()
        };
        assert!(check_manifest(&encoded("caps:\n", "program")).is_ok());
        assert!(check_manifest(&encoded("caps: net\n", "program")).is_err());
        assert!(check_manifest(&encoded("caps:\n", "main.c")).is_err());
        let mut changed = encoded("caps:\n", "program");
        changed
            .files
            .iter_mut()
            .find(|f| f.path == "program")
            .unwrap()
            .mode = 0o100644;
        assert!(check_manifest(&changed).is_err());
    }
    fn fixture() -> std::path::PathBuf {
        crate::llm::test_owner();
        let root = std::env::temp_dir().join(format!(
            "native-recovery-{}",
            secure::hex(&secure::random::<8>())
        ));
        fs::create_dir_all(&root).unwrap();
        root
    }
    fn source(text: &str) -> Source {
        Source::from_args(
            &json!({"name":"cqa","title":"QA C","source":text}),
            violet_native_build::Language::C,
        )
        .unwrap()
    }
    fn metadata(s: &Source, program: &[u8]) -> Value {
        let mut v = s.value();
        v["program_sha256"] = json!(secure::hex(&secure::sha256(&[program])));
        v
    }
    fn install_fixture(app: &Path, s: &Source, program: &[u8]) {
        fs::create_dir_all(app).unwrap();
        fs::write(app.join("main.c"), &s.source).unwrap();
        fs::write(app.join("program"), program).unwrap();
        save_json(&app.join("project.json"), &metadata(s, program)).unwrap();
    }
    fn pending_fixture(root: &Path, s: &Source, program: &[u8], head: Option<&str>) {
        save_json(
            &pending_path(root, "cqa").unwrap(),
            &json!({"format":1,"metadata":metadata(s,program),"expected":head,"restored":null}),
        )
        .unwrap();
    }
    #[test]
    fn installed_source_tree_checks_binary_resource_bytes() {
        let base=fixture();let app=base.join("app");
        let source=Source::from_tree_args(&json!({"name":"cqa","title":"Tree","language":"c","entry":"src/main.c","units":[],"files":[{"path":"src/main.c","hex":secure::hex(b"int main(void){return 0;}")},{"path":"assets/pixel.bin","hex":"0080ff"}]})).unwrap();
        install_fixture(&app,&source,b"program bytes");fs::create_dir_all(app.join("assets")).unwrap();fs::write(app.join("assets/pixel.bin"),[0,128,255]).unwrap();
        assert!(installed_snapshot("cqa",&metadata(&source,b"program bytes"),&app).is_ok());
        fs::write(app.join("assets/pixel.bin"),[0,128,254]).unwrap();assert!(installed_snapshot("cqa",&metadata(&source,b"program bytes"),&app).is_err());fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn native_install_recovers_from_each_durable_handoff_without_losing_old_bytes() {
        let base = fixture();
        let root = base.join("registry");
        let app = base.join("app");
        let repo = base.join("history.git");
        let old = source("old source");
        let new = source("new source");
        install_fixture(&app, &old, b"old executable");
        save_json(&root.join("cqa.json"), &metadata(&old, b"old executable")).unwrap();
        let old_snapshot = snapshot(&old, b"old executable".to_vec());
        let first = super::super::history::checkpoint(&repo, Some(&old_snapshot), None)
            .unwrap()
            .unwrap();
        pending_fixture(&root, &new, b"new executable", Some(&first));
        // Death after checkpoint and staging, before the installer commits.
        recover_at(&root, &app, &repo, "cqa").unwrap();
        assert_eq!(
            super::super::history::head(&repo).unwrap().as_deref(),
            Some(first.as_str())
        );
        assert_eq!(
            fs::read(root.join("cqa.json")).unwrap(),
            metadata(&old, b"old executable").to_string().as_bytes()
        );
        assert!(pending_path(&root, "cqa").unwrap().exists());
        // Death after bundle commit, before source registry or Git advance.
        install_fixture(&app, &new, b"new executable");
        recover_at(&root, &app, &repo, "cqa").unwrap();
        let second = super::super::history::head(&repo).unwrap().unwrap();
        assert_ne!(first, second);
        assert_eq!(
            super::super::history::load(&repo, &first)
                .unwrap()
                .program
                .unwrap(),
            b"old executable"
        );
        assert_eq!(
            super::super::history::load(&repo, &second)
                .unwrap()
                .program
                .unwrap(),
            b"new executable"
        );
        assert_eq!(
            fs::read(root.join("cqa.json")).unwrap(),
            metadata(&new, b"new executable").to_string().as_bytes()
        );
        assert!(!pending_path(&root, "cqa").unwrap().exists());
        // Death after Git advance (or registry promotion), before cleanup.
        for _ in 0..2 {
            pending_fixture(&root, &new, b"new executable", Some(&first));
            recover_at(&root, &app, &repo, "cqa").unwrap();
            assert_eq!(
                super::super::history::head(&repo).unwrap().as_deref(),
                Some(second.as_str())
            );
            assert_eq!(
                super::super::history::versions(&repo, "cqa")
                    .unwrap()
                    .as_array()
                    .unwrap()
                    .len(),
                2
            );
        }
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn native_recovery_preserves_conflicts_and_refuses_unverified_or_locked_state() {
        let base = fixture();
        let root = base.join("registry");
        let app = base.join("app");
        let repo = base.join("history.git");
        let old = source("old source");
        let new = source("new source");
        let first =
            super::super::history::checkpoint(&repo, Some(&snapshot(&old, b"old".to_vec())), None)
                .unwrap()
                .unwrap();
        save_json(&root.join("cqa.json"), &metadata(&old, b"old")).unwrap();
        pending_fixture(&root, &new, b"new", Some(&first));
        install_fixture(&app, &new, b"wrong program");
        recover_at(&root, &app, &repo, "cqa").unwrap();
        assert_eq!(
            super::super::history::head(&repo).unwrap().as_deref(),
            Some(first.as_str())
        );
        assert!(pending_path(&root, "cqa").unwrap().exists());
        install_fixture(&app, &new, b"new");
        let lock = repo.join("refs/heads/main.lock");
        fs::write(&lock, b"unresolved writer").unwrap();
        assert!(recover_at(&root, &app, &repo, "cqa").is_err());
        assert_eq!(fs::read(&lock).unwrap(), b"unresolved writer");
        assert_eq!(
            fs::read(root.join("cqa.json")).unwrap(),
            metadata(&old, b"old").to_string().as_bytes()
        );
        fs::remove_file(&lock).unwrap(); // The fixture explicitly ends its writer.
        let foreign = snapshot(&source("different verified source"), b"foreign".to_vec());
        super::super::history::record(&repo, None, &foreign, Some(&first), None).unwrap();
        assert!(recover_at(&root, &app, &repo, "cqa").is_err());
        assert!(pending_path(&root, "cqa").unwrap().exists());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn install_success_requires_completed_recovery_even_after_a_prior_good_read() {
        let base = fixture();
        let root = base.join("registry");
        let app = base.join("app");
        let repo = base.join("history.git");
        let new = source("new source");
        pending_fixture(&root, &new, b"prepared executable", None);
        install_fixture(&app, &new, b"prepared executable");
        installed_snapshot("cqa", &metadata(&new, b"prepared executable"), &app).unwrap();
        // A late read failure/change cannot become an Installed success merely
        // because the immediately preceding verification was successful.
        fs::remove_file(app.join("main.c")).unwrap();
        let completed = recover_at(&root, &app, &repo, "cqa").unwrap();
        assert!(!completed);
        assert!(require_recovered(completed).is_err());
        assert!(super::super::history::head(&repo).unwrap().is_none());
        assert!(pending_path(&root, "cqa").unwrap().exists());
        // Restoring the matching fixture permits the same approved transaction
        // to finish, without inventing another project or losing its journal.
        install_fixture(&app, &new, b"prepared executable");
        require_recovered(recover_at(&root, &app, &repo, "cqa").unwrap()).unwrap();
        assert_eq!(
            super::super::history::versions(&repo, "cqa")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(!pending_path(&root, "cqa").unwrap().exists());
        assert!(require_recovered(recover_at(&root, &app, &repo, "cqa").unwrap()).is_err());
        fs::remove_dir_all(base).unwrap();
    }
    #[test]
    fn stale_native_program_or_history_cannot_be_installed() {
        let source = Source::from_args(
            &json!({"name":"cqa","title":"C app","source":"int main(){return 0;}"}),
            violet_native_build::Language::C,
        )
        .unwrap();
        let old = snapshot(&source, b"previous exact program".to_vec());
        let p = Plan {
            expected: Some(old.fingerprint()),
            head: Some("version".into()),
            restored: None,
            sha256: String::new(),
            elf: vec![],
            source,
        };
        assert!(p.validate(Some(&old), Some("version")).is_ok());
        let mut changed = old.clone();
        changed.program = Some(b"foreign binary".to_vec());
        assert!(p.validate(Some(&changed), Some("version")).is_err());
        assert!(p.validate(Some(&old), Some("later")).is_err());
        assert!(p.validate(None, Some("version")).is_err());
    }
    #[test]
    fn native_names_cannot_target_system_apps() {
        for n in ["agent", "settings", "../bad", "a/b"] {
            assert!(Source::from_args(
                &json!({"name":n,"title":"C app","source":"int main(){return 0;}"}),
                violet_native_build::Language::C
            )
            .is_err());
        }
        let s = Source::from_args(
            &json!({"name":"cqa","title":"C app","source":"#include <stdint.h>\nint main(){return 0;}\n"}), violet_native_build::Language::C,
        )
        .unwrap();
        assert_eq!(s.value()["language"], "c");
        assert_eq!(s.value()["capabilities"], json!([]));
        let rust = Source::from_args(
            &json!({"name":"rustqa","title":"Rust app","source":"#![no_std]\n#![no_main]\n"}),
            violet_native_build::Language::Rust,
        )
        .unwrap();
        assert_eq!(rust.value()["language"], "rust");
    }
}

/// Read and patch a verified owned native project without sending binary assets to the model.
pub fn read_file(name: &str, path: &str) -> Value {
    match read_file_inner(name, path) {
        Ok(v) => v,
        Err(e) => json!({"error":e}),
    }
}
fn read_file_inner(name: &str, path: &str) -> super::Result<Value> {
    let old = current(name)?.ok_or("Choose an installed phone-owned project.")?;
    let language = if old.kind == super::history::Kind::C {
        violet_native_build::Language::C
    } else {
        violet_native_build::Language::Rust
    };
    let bytes = if let Some(tree) = violet_native_build::tree::Tree::parse(&old.source, language)
        .map_err(|_| "Invalid project tree.")?
    {
        let f = tree
            .files
            .iter()
            .find(|f| f.path == path)
            .ok_or("Project file not found.")?;
        super::store_source::decode(&f.hex).map_err(|_| "Invalid source bytes.")?
    } else {
        if path != old.kind.source_name() {
            return Err("Project file not found.");
        }
        old.source.as_bytes().to_vec()
    };
    Ok(
        json!({"name":name,"path":path,"sha256":secure::hex(&secure::sha256(&[&bytes])),"bytes":bytes.len(),"text":String::from_utf8(bytes).ok()}),
    )
}
pub fn prepare_edit(name: &str, changes: &Value) -> Result<Plan, String> {
    let old = current(name)?.ok_or("Choose an installed phone-owned project.")?;
    let language = if old.kind == super::history::Kind::C {
        violet_native_build::Language::C
    } else {
        violet_native_build::Language::Rust
    };
    let mut source = Source {
        name: old.name.clone(),
        title: old.title.clone(),
        source: old.source.clone(),
        language,
    };
    if let Some(mut tree) = violet_native_build::tree::Tree::parse(&old.source, language)? {
        super::store_source::patch_files(&mut tree.files, changes)?;
        source.source = tree.encode(language)?;
    } else {
        let mut files = vec![violet_native_build::tree::File {
            path: old.kind.source_name().into(),
            hex: secure::hex(old.source.as_bytes()),
        }];
        super::store_source::patch_files(&mut files, changes)?;
        source.source = String::from_utf8(super::store_source::decode(&files[0].hex)?)
            .map_err(|_| "Source must be text.")?;
    }
    let plan = prepare(source)?;
    if plan.expected.as_deref() != Some(old.fingerprint().as_str()) {
        return Err("Project changed while preparing the edit. Read it again.".into());
    }
    Ok(plan)
}
