//! Linear local Git history. Only verified installs advance its branch.
use super::{projects::Project, Result};
use crate::secure;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
/// One verified installed version. Python keeps its existing Git tree format;
/// native versions additionally preserve the exact executable, not a rebuild.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Python,
    C,
    Rust,
}
impl Kind {
    pub fn name(self) -> &'static str {
        match self {
            Self::Python => "python",
            Self::C => "c",
            Self::Rust => "rust",
        }
    }
    pub fn source_name(self) -> &'static str {
        match self {
            Self::Python => "main.py",
            Self::C => "main.c",
            Self::Rust => "main.rs",
        }
    }
}
#[derive(Clone, Debug)]
pub struct Snapshot {
    pub project: Project,
    pub kind: Kind,
    pub program: Option<Vec<u8>>,
}
impl std::ops::Deref for Snapshot {
    type Target = Project;
    fn deref(&self) -> &Project {
        &self.project
    }
}
impl Snapshot {
    pub fn python(p: &Project) -> Self {
        Self {
            project: p.clone(),
            kind: Kind::Python,
            program: None,
        }
    }
    pub fn into_python(self) -> Result<Project> {
        if self.kind != Kind::Python || self.program.is_some() {
            Err("This history version is not Python.")
        } else {
            Ok(self.project)
        }
    }
    fn metadata(&self) -> Value {
        let mut v = json!({"name":self.name,"title":self.title,"capabilities":self.capabilities});
        if self.kind != Kind::Python {
            v["language"] = json!(self.kind.name());
            v["program_sha256"] = json!(secure::hex(&secure::sha256(&[self
                .program
                .as_deref()
                .unwrap_or_default()])));
        }
        v
    }
    pub fn fingerprint(&self) -> String {
        secure::hex(&secure::sha256(&[
            self.metadata().to_string().as_bytes(),
            self.source.as_bytes(),
        ]))
    }
}
const REF: &str = "refs/heads/main";
fn valid_id(id: &str) -> bool {
    id.len() == 40
        && id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn digest(bytes: &[u8]) -> String {
    secure::hex(ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, bytes).as_ref())
}
fn atomic(path: &Path, bytes: &[u8]) -> Result<()> {
    let tmp = path.with_extension(format!("tmp-{}", secure::hex(&secure::random::<5>())));
    let result = (|| {
        let mut f = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&tmp)
            .map_err(|_| "Couldn’t stage Git history.")?;
        f.write_all(bytes)
            .and_then(|_| f.sync_all())
            .map_err(|_| "Couldn’t save Git history.")?;
        fs::rename(&tmp, path).map_err(|_| "Couldn’t commit Git history.")
    })();
    let _ = fs::remove_file(tmp);
    result
}
fn object(repo: &Path, kind: &str, body: &[u8]) -> Result<String> {
    let mut bytes = format!("{kind} {}\0", body.len()).into_bytes();
    bytes.extend_from_slice(body);
    let id = digest(&bytes);
    let path = repo.join("objects").join(&id[..2]).join(&id[2..]);
    fs::create_dir_all(path.parent().unwrap()).map_err(|_| "Couldn’t create Git history.")?;
    if !path.exists() {
        atomic(
            &path,
            &miniz_oxide::deflate::compress_to_vec_zlib(&bytes, 6),
        )?;
    }
    if read_object(repo, &id, kind)? != body {
        return Err("Git object verification failed.");
    }
    Ok(id)
}
fn read_object(repo: &Path, id: &str, kind: &str) -> Result<Vec<u8>> {
    if !valid_id(id) {
        return Err("Invalid history version.");
    }
    let raw = fs::read(repo.join("objects").join(&id[..2]).join(&id[2..]))
        .map_err(|_| "History object is unavailable.")?;
    let bytes = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(&raw, 16 << 20)
        .map_err(|_| "History object is corrupt.")?;
    if digest(&bytes) != id {
        return Err("History object checksum differs.");
    }
    let n = bytes
        .iter()
        .position(|b| *b == 0)
        .ok_or("Invalid history object.")?;
    if bytes[..n] != *format!("{kind} {}", bytes.len() - n - 1).as_bytes() {
        return Err("Invalid history object type.");
    }
    Ok(bytes[n + 1..].to_vec())
}
pub fn head(repo: &Path) -> Result<Option<String>> {
    match fs::read_to_string(repo.join(REF)) {
        Ok(s) if valid_id(s.trim()) => Ok(Some(s.trim().into())),
        Ok(_) => Err("Invalid history branch."),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(_) => Err("Couldn’t read project history."),
    }
}
pub(super) fn commit_parts(repo: &Path, id: &str) -> Result<(String, Option<String>)> {
    let b = read_object(repo, id, "commit")?;
    let c = std::str::from_utf8(&b).map_err(|_| "Invalid history commit.")?;
    let mut lines = c.lines();
    let tree = lines
        .next()
        .and_then(|l| l.strip_prefix("tree "))
        .filter(|s| valid_id(s))
        .ok_or("Invalid history tree.")?
        .to_string();
    let next = lines.next().ok_or("Invalid history commit.")?;
    let parent = next.strip_prefix("parent ").map(str::to_owned);
    if parent.as_deref().is_some_and(|s| !valid_id(s)) {
        return Err("Invalid history parent.");
    }
    Ok((tree, parent))
}
pub fn load(repo: &Path, id: &str) -> Result<Snapshot> {
    let (tree, _) = commit_parts(repo, id)?;
    let tree = read_object(repo, &tree, "tree")?;
    let mut at = 0;
    let mut files = std::collections::BTreeMap::new();
    while at < tree.len() {
        let n = tree[at..]
            .iter()
            .position(|x| *x == 0)
            .ok_or("Invalid history tree.")?
            + at;
        let key = std::str::from_utf8(&tree[at..n]).map_err(|_| "Invalid history filename.")?;
        let (mode, name) = key.split_once(' ').ok_or("Invalid history mode.")?;
        if !matches!(mode, "100644" | "100755")
            || !matches!(
                name,
                "main.py" | "main.c" | "main.rs" | "program" | "project.json"
            )
        {
            return Err("Unexpected history entry.");
        }
        let id = secure::hex(tree.get(n + 1..n + 21).ok_or("Invalid history tree.")?);
        if files.insert(name.to_owned(), id).is_some() {
            return Err("Duplicate history entry.");
        }
        at = n + 21;
    }
    let meta = read_object(
        repo,
        files
            .get("project.json")
            .ok_or("Missing historical metadata.")?,
        "blob",
    )?;
    let mut value: Value =
        serde_json::from_slice(&meta).map_err(|_| "Invalid historical metadata.")?;
    let kind = match value["language"].as_str().unwrap_or("python") {
        "python" => Kind::Python,
        "c" => Kind::C,
        "rust" => Kind::Rust,
        _ => return Err("Unsupported historical language."),
    };
    if files.len() != if kind == Kind::Python { 2 } else { 3 } {
        return Err("Unexpected historical files.");
    }
    let src = read_object(
        repo,
        files
            .get(kind.source_name())
            .ok_or("Missing historical source.")?,
        "blob",
    )?;
    value["source"] = json!(String::from_utf8(src).map_err(|_| "Invalid historical source.")?);
    let program = if kind == Kind::Python {
        None
    } else {
        Some(read_object(
            repo,
            files.get("program").ok_or("Missing historical program.")?,
            "blob",
        )?)
    };
    let project = if kind == Kind::Python {
        Project::from_args(&value)?
    } else {
        let language = if kind == Kind::C {
            violet_native_build::Language::C
        } else {
            violet_native_build::Language::Rust
        };
        if value["capabilities"] != json!([]) {
            return Err("Unexpected native history permissions.");
        }
        let source = super::native::Source::from_args(&value, language)?;
        let bytes = program.as_deref().unwrap();
        if value["program_sha256"] != json!(secure::hex(&secure::sha256(&[bytes]))) {
            return Err("Historical program checksum differs.");
        }
        Project {
            name: source.name,
            title: source.title,
            source: source.source,
            capabilities: vec![],
        }
    };
    Ok(Snapshot {
        project,
        kind,
        program,
    })
}
fn snapshot(
    repo: &Path,
    p: &Snapshot,
    parent: Option<&str>,
    time: u64,
    message: &str,
) -> Result<String> {
    let src = object(repo, "blob", p.source.as_bytes())?;
    let meta = p.metadata().to_string();
    let meta = object(repo, "blob", meta.as_bytes())?;
    fn binary(id: &str) -> [u8; 20] {
        let mut b = [0; 20];
        for (i, v) in b.iter_mut().enumerate() {
            *v = u8::from_str_radix(&id[i * 2..i * 2 + 2], 16).unwrap();
        }
        b
    }
    let mut files = std::collections::BTreeMap::new();
    files.insert(
        p.kind.source_name(),
        (
            if p.kind == Kind::Python {
                "100755"
            } else {
                "100644"
            },
            src,
        ),
    );
    files.insert("project.json", ("100644", meta));
    if let Some(program) = &p.program {
        files.insert("program", ("100755", object(repo, "blob", program)?));
    }
    let mut tree = vec![];
    for (name, (mode, id)) in files {
        tree.extend_from_slice(format!("{mode} {name}\0").as_bytes());
        tree.extend_from_slice(&binary(&id));
    }
    let tree = object(repo, "tree", &tree)?;
    let parent = parent.map(|p| format!("parent {p}\n")).unwrap_or_default();
    let who = format!("Violet Phone <phone@violet.invalid> {time} +0000");
    object(
        repo,
        "commit",
        format!("tree {tree}\n{parent}author {who}\ncommitter {who}\n\n{message}\n").as_bytes(),
    )
}
fn same(a: &Snapshot, b: &Snapshot) -> bool {
    a.name == b.name
        && a.title == b.title
        && a.source == b.source
        && a.capabilities == b.capabilities
        && a.kind == b.kind
        && a.program == b.program
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
/// Preserve the current verified installation before replacing its bundle.
/// Older trial apps may not yet have a Git version. Failure here must leave
/// their installed executable untouched rather than relying on a RAM copy.
pub fn checkpoint(
    repo: &Path,
    old: Option<&Snapshot>,
    expected: Option<&str>,
) -> Result<Option<String>> {
    let _writer = crate::llm::writer_guard()?;
    let actual = head(repo)?;
    if actual.as_deref() != expected {
        return Err("History changed. Prepare the request again.");
    }
    let Some(old) = old else { return Ok(actual) };
    if actual
        .as_deref()
        .map(|id| load(repo, id))
        .transpose()?
        .as_ref()
        .is_some_and(|saved| same(saved, old))
    {
        return Ok(actual);
    }
    record(repo, None, old, expected, None).map(Some)
}
/// Call only after a verified install. Preserve an unrecorded previous install too.
pub fn record(
    repo: &Path,
    old: Option<&Snapshot>,
    p: &Snapshot,
    expected: Option<&str>,
    restored: Option<&str>,
) -> Result<String> {
    let _writer = crate::llm::writer_guard()?;
    fs::create_dir_all(repo.join("refs/heads")).map_err(|_| "Couldn’t create project history.")?;
    let path = repo.join(format!("{REF}.lock"));
    let mut lock = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(&path)
        .map_err(|_| "Project history is locked. Retry later.")?;
    let _guard = Lock(path.clone());
    let mut parent = head(repo)?;
    if parent.as_deref() != expected {
        return Err("History changed. Prepare the request again.");
    }
    atomic(&repo.join("HEAD"), b"ref: refs/heads/main\n")?;
    atomic(
        &repo.join("config"),
        b"[core]\nrepositoryformatversion = 0\nbare = true\n",
    )?;
    let time = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_err(|_| "Phone time is unavailable.")?
        .as_secs();
    if let Some(old) = old {
        let known = parent.as_deref().map(|id| load(repo, id)).transpose()?;
        if !known.as_ref().is_some_and(|known| same(known, old)) {
            parent = Some(snapshot(
                repo,
                old,
                parent.as_deref(),
                time,
                "Previous verified install",
            )?);
        }
    }
    let message = restored
        .map(|id| format!("Restore {id}"))
        .unwrap_or_else(|| "Install".into());
    let id = snapshot(repo, p, parent.as_deref(), time, &message)?;
    lock.write_all(format!("{id}\n").as_bytes())
        .and_then(|_| lock.sync_all())
        .map_err(|_| "Couldn’t save history reference.")?;
    fs::rename(&path, repo.join(REF)).map_err(|_| "Couldn’t advance project history.")?;
    Ok(id)
}
pub fn versions(repo: &Path, name: &str) -> Result<Value> {
    let mut at = head(repo)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut out = vec![];
    while let Some(id) = at {
        if !seen.insert(id.clone()) {
            return Err("History contains a cycle.");
        }
        let p = load(repo, &id)?;
        if p.name != name {
            return Err("History belongs to another project.");
        }
        let (_, parent) = commit_parts(repo, &id)?;
        out.push(json!({"revision":id,"title":p.title,"source_sha256":secure::hex(&secure::sha256(&[p.source.as_bytes()])),"parent":parent}));
        at = parent;
    }
    Ok(Value::Array(out))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn project(title: &str, text: &str, cap: &[&str]) -> Snapshot {
        Snapshot::python(&Project::from_args(&json!({"name":"counter","title":title,"source":format!("#!/bin/python3\n{text}\n"),"capabilities":cap})).unwrap())
    }
    fn temp() -> PathBuf {
        crate::llm::test_owner();
        std::env::temp_dir().join(format!(
            "violet-git-{}",
            secure::hex(&secure::random::<8>())
        ))
    }
    #[test]
    fn full_tree_assets_and_exact_binary_survive_restore_and_redo() {
        use violet_native_build::{
            tree::{File, Tree},
            Language,
        };
        let repo = temp();
        let tree = Tree {
            entry: "src/main.rs".into(),
            units: vec![],
            origin: None,
            files: vec![
                File {
                    path: "src/main.rs".into(),
                    hex: secure::hex(b"fn main(){}"),
                },
                File {
                    path: "assets/image.bin".into(),
                    hex: "0080ff".into(),
                },
            ],
        };
        let mut a = project("Tree game", "", &[]);
        a.kind = Kind::Rust;
        a.project.source = tree.encode(Language::Rust).unwrap();
        a.program = Some(b"exact program A".to_vec());
        let first = record(&repo, None, &a, None, None).unwrap();
        let mut b = a.clone();
        let mut changed = tree.clone();
        changed.files[1].hex = "aabbcc".into();
        b.project.source = changed.encode(Language::Rust).unwrap();
        b.program = Some(b"exact program B".to_vec());
        let second = record(&repo, Some(&a), &b, Some(&first), None).unwrap();
        let restored = load(&repo, &first).unwrap();
        assert_eq!(restored.source, a.source);
        assert_eq!(restored.program, a.program);
        let undo = record(&repo, Some(&b), &restored, Some(&second), Some(&first)).unwrap();
        let redone = load(&repo, &second).unwrap();
        let redo = record(&repo, Some(&restored), &redone, Some(&undo), Some(&second)).unwrap();
        assert_eq!(load(&repo, &redo).unwrap().source, b.source);
        assert_eq!(load(&repo, &redo).unwrap().program, b.program);
        assert_eq!(
            versions(&repo, "counter")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            4
        );
        fs::remove_dir_all(repo).unwrap();
    }
    #[test]
    fn exact_source_metadata_and_parentage_match_desktop_git() {
        let repo = temp();
        let a = project("First counter", "print(1)", &["net"]);
        let b = project("Second counter", "print(2)", &[]);
        let first = record(&repo, None, &a, None, None).unwrap();
        let second = record(&repo, Some(&a), &b, Some(&first), None).unwrap();
        let recovered = load(&repo, &first).unwrap();
        assert!(same(&a, &recovered));
        let restored = record(&repo, Some(&b), &recovered, Some(&second), Some(&first)).unwrap();
        assert_eq!(
            commit_parts(&repo, &first).unwrap().0,
            commit_parts(&repo, &restored).unwrap().0
        );
        assert_eq!(
            commit_parts(&repo, &restored).unwrap().1,
            Some(second.clone())
        );
        let versions = versions(&repo, "counter").unwrap();
        assert_eq!(versions.as_array().unwrap().len(), 3);
        assert_eq!(versions[0]["revision"], restored);
        let run = |args: &[&str]| {
            let out = std::process::Command::new("git")
                .arg(format!("--git-dir={}", repo.display()))
                .args(args)
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            out.stdout
        };
        run(&["fsck", "--full", "--no-dangling"]);
        assert_eq!(
            run(&["show", &format!("{restored}:main.py")]),
            a.source.as_bytes()
        );
        let metadata: Value =
            serde_json::from_slice(&run(&["show", &format!("{restored}:project.json")])).unwrap();
        assert_eq!(metadata["title"], a.title);
        assert_eq!(metadata["capabilities"], json!(["net"]));
        fs::remove_dir_all(repo).unwrap();
    }
    #[test]
    fn unrecorded_previous_install_and_stale_or_locked_refs_are_safe() {
        let repo = temp();
        let a = project("First", "print(1)", &[]);
        let b = project("Next", "print(2)", &[]);
        let second = record(&repo, Some(&a), &b, None, None).unwrap();
        let (_, parent) = commit_parts(&repo, &second).unwrap();
        assert!(same(&load(&repo, parent.as_deref().unwrap()).unwrap(), &a));
        assert!(record(&repo, Some(&b), &a, None, None).is_err());
        assert_eq!(head(&repo).unwrap(), Some(second.clone()));
        let lock = repo.join(format!("{REF}.lock"));
        fs::write(&lock, b"busy").unwrap();
        assert!(record(&repo, Some(&b), &a, Some(&second), None).is_err());
        assert_eq!(head(&repo).unwrap(), Some(second));
        assert_eq!(fs::read(&lock).unwrap(), b"busy");
        fs::remove_dir_all(repo).unwrap();
    }
    #[test]
    fn verified_native_checkpoint_survives_failed_install_without_duplicate_version() {
        let repo = temp();
        let mut old = project("Legacy native", "old source", &[]);
        old.kind = Kind::C;
        old.program = Some(b"only existing executable".to_vec());
        let first = checkpoint(&repo, Some(&old), None).unwrap().unwrap();
        // The bundle replacement never happened. The old bytes are already
        // recoverable from disk, including after restarting the Agent.
        assert!(same(&load(&repo, &first).unwrap(), &old));
        assert_eq!(
            checkpoint(&repo, Some(&old), Some(&first)).unwrap(),
            Some(first.clone())
        );
        assert_eq!(
            versions(&repo, &old.name)
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        assert!(checkpoint(&repo, Some(&old), None).is_err());
        let lock = repo.join(format!("{REF}.lock"));
        fs::write(&lock, b"active or unresolved writer").unwrap();
        let mut unrecorded = old.clone();
        unrecorded.program = Some(b"different verified install".to_vec());
        assert!(checkpoint(&repo, Some(&unrecorded), Some(&first)).is_err());
        assert_eq!(head(&repo).unwrap(), Some(first));
        fs::remove_dir_all(repo).unwrap();
    }
    #[test]
    fn native_versions_restore_exact_program_and_source_without_compiler() {
        for kind in [Kind::C, Kind::Rust] {
            let repo = temp();
            let mut a = project("Native original", "native source", &[]);
            a.kind = kind;
            a.program = Some(b"exact original ELF payload".to_vec());
            let mut b = a.clone();
            b.project.source = "new source".into();
            b.program = Some(b"different compiled ELF".to_vec());
            let first = record(&repo, None, &a, None, None).unwrap();
            let second = record(&repo, Some(&a), &b, Some(&first), None).unwrap();
            let old = load(&repo, &first).unwrap();
            assert!(same(&a, &old));
            assert!(old.clone().into_python().is_err());
            let third = record(&repo, Some(&b), &old, Some(&second), Some(&first)).unwrap();
            assert_eq!(
                commit_parts(&repo, &first).unwrap().0,
                commit_parts(&repo, &third).unwrap().0
            );
            let out = std::process::Command::new("git")
                .arg(format!("--git-dir={}", repo.display()))
                .args(["fsck", "--full", "--no-dangling"])
                .output()
                .unwrap();
            assert!(
                out.status.success(),
                "{}",
                String::from_utf8_lossy(&out.stderr)
            );
            let out = std::process::Command::new("git")
                .arg(format!("--git-dir={}", repo.display()))
                .args(["show", &format!("{third}:program")])
                .output()
                .unwrap();
            assert!(out.status.success());
            assert_eq!(out.stdout, a.program.unwrap());
            fs::remove_dir_all(repo).unwrap();
        }
    }
    #[test]
    fn damaged_objects_and_cross_project_versions_are_rejected() {
        let repo = temp();
        let a = project("First", "print(1)", &[]);
        let id = record(&repo, None, &a, None, None).unwrap();
        assert!(versions(&repo, "other").is_err());
        assert!(load(&repo, "../outside").is_err());
        let object = repo.join("objects").join(&id[..2]).join(&id[2..]);
        fs::write(object, b"broken").unwrap();
        assert!(load(&repo, &id).is_err());
        fs::remove_dir_all(repo).unwrap();
    }
}
