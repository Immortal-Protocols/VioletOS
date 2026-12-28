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
fn available(name: &str) -> Result<(), String> {
    let catalog =
        fs::read_to_string("/apps/.home").map_err(|_| "Couldn’t read the installed app list.")?;
    if catalog.lines().any(|l| l.split('\t').next() == Some(name)) {
        return Err(
            "Choose a new native app name. This trial never replaces an existing package.".into(),
        );
    }
    Ok(())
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
    available(&source.name)?;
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
    let stdout = thread::spawn(move || collect(out, violet_native_build::MAX_ELF + 1026));
    let stderr = thread::spawn(move || collect(err, 32768));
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
            ))
        }
        Err(e) => return Err(e),
    }
    let (receipt, elf) = violet_native_build::read_result(output.as_slice())?;
    Ok(Plan {
        source,
        elf,
        sha256: receipt.sha256,
    })
}
pub fn install(plan: &Plan) -> Result<(), String> {
    available(&plan.source.name)?;
    let actual = secure::hex(&secure::sha256(&[&plan.elf]));
    if actual != plan.sha256 {
        return Err("Prepared native build changed.".into());
    }
    let meta = plan.source.value().to_string();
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
    let root = Path::new("/data/agent.projects/native");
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
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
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
