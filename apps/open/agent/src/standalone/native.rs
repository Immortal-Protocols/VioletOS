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
    let record: Value = serde_json::from_slice(
        &fs::read(record_path(name)?)
            .map_err(|_| "Choose a new name to keep the original app intact.")?,
    )
    .map_err(|_| "Invalid native project record.")?;
    let language = match record["language"].as_str() {
        Some("c") => violet_native_build::Language::C,
        Some("rust") => violet_native_build::Language::Rust,
        _ => return Err("Unsupported native project."),
    };
    let source = Source::from_args(&record, language)?;
    if source.name != name {
        return Err("Native project identity differs.");
    }
    let installed: Value = serde_json::from_slice(
        &fs::read(format!("/apps/{name}/project.json"))
            .map_err(|_| "Installed native metadata is unavailable.")?,
    )
    .map_err(|_| "Invalid installed native metadata.")?;
    if installed != record {
        return Err("Installed native metadata differs. Keep it intact.");
    }
    let source_name = match language {
        violet_native_build::Language::C => "main.c",
        violet_native_build::Language::Rust => "main.rs",
    };
    if fs::read(format!("/apps/{name}/{source_name}"))
        .map_err(|_| "Installed native source is unavailable.")?
        != source.source.as_bytes()
    {
        return Err("Installed native source differs. Keep it intact.");
    }
    let program = fs::read(format!("/apps/{name}/program"))
        .map_err(|_| "Installed native program is unavailable.")?;
    if record["program_sha256"]
        .as_str()
        .is_some_and(|h| h != secure::hex(&secure::sha256(&[&program])))
    {
        return Err("Installed native program differs. Keep it intact.");
    }
    // Older trial records predate persistent executable hashes. Exact bundle
    // metadata and source must still match that Agent-owned installation.
    Ok(Some(snapshot(&source, program)))
}
pub fn read(name: &str) -> Value {
    match current(name) {
        Ok(Some(p)) => {
            json!({"name":p.name,"title":p.title,"source":p.source,"language":p.kind.name(),"capabilities":[],"program_sha256":secure::hex(&secure::sha256(&[p.program.as_deref().unwrap_or_default()]))})
        }
        Ok(None) => json!({"error":"No installed native project."}),
        Err(e) => json!({"error":e}),
    }
}
pub fn list() -> Vec<Value> {
    let mut out = vec![];
    if let Ok(entries) = fs::read_dir(ROOT) {
        for e in entries.flatten() {
            if let Some(n) = e.file_name().to_str().and_then(|n| n.strip_suffix(".json")) {
                let p = read(n);
                if p["source"].is_string() {
                    out.push(json!({"name":p["name"],"title":p["title"],"language":p["language"]}));
                }
            }
        }
    }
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
pub fn prepare(source: Source) -> Result<Plan, String> {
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
    let expected = old.as_ref().map(super::history::Snapshot::fingerprint);
    let head =
        super::history::head(&repo(&source.name).map_err(str::to_owned)?).map_err(str::to_owned)?;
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
    let old = current(&plan.source.name)?;
    let repo = repo(&plan.source.name)?;
    plan.validate(old.as_ref(), super::history::head(&repo)?.as_deref())?;
    let actual = secure::hex(&secure::sha256(&[&plan.elf]));
    if actual != plan.sha256 {
        return Err("Prepared native build changed.".into());
    }
    let mut metadata = plan.source.value();
    metadata["program_sha256"] = json!(plan.sha256);
    let meta = metadata.to_string();
    let raw = bundle_install::format::encode_with(
        "program",
        "caps:\n",
        &[
            ("program", 0o755, plan.elf.as_slice()),
            (
                match plan.source.language {
                    violet_native_build::Language::C => "main.c",
                    violet_native_build::Language::Rust => "main.rs",
                },
                0o644,
                plan.source.source.as_bytes(),
            ),
            ("project.json", 0o644, meta.as_bytes()),
        ],
        true,
    )
    .map_err(str::to_owned)?;
    super::projects::install_payload(&plan.source.name, &plan.source.title, &raw)?;
    if fs::read(format!("/apps/{}/program", plan.source.name))
        .map_err(|_| "Couldn’t verify the installed program.")?
        != plan.elf
    {
        return Err("Installed native program differs.".into());
    }
    let root = Path::new(ROOT);
    fs::create_dir_all(root)
        .map_err(|_| "App installed; native source remains inside its bundle.")?;
    let file = root.join(format!("{}.json", plan.source.name));
    let tmp = file.with_extension("next");
    let mut f = fs::File::create(&tmp)
        .map_err(|_| "App installed; native source remains inside its bundle.")?;
    f.write_all(meta.as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "App installed; native source remains inside its bundle.")?;
    fs::rename(tmp, file).map_err(|_| "App installed; native source remains inside its bundle.")?;
    super::history::record(
        &repo,
        old.as_ref(),
        &snapshot(&plan.source, plan.elf.clone()),
        plan.head.as_deref(),
        plan.restored.as_deref(),
    )
    .map_err(|_| "Native app installed; history could not be saved. Keep its source and retry.")?;
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
