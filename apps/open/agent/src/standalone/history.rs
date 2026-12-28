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
fn commit_parts(repo: &Path, id: &str) -> Result<(String, Option<String>)> {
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
pub fn load(repo: &Path, id: &str) -> Result<Project> {
    let (tree, _) = commit_parts(repo, id)?;
    let tree = read_object(repo, &tree, "tree")?;
    let rest = tree
        .strip_prefix(b"100755 main.py\0")
        .ok_or("Missing historical source.")?;
    let src_id = rest.get(..20).ok_or("Invalid history tree.")?;
    let rest = rest[20..]
        .strip_prefix(b"100644 project.json\0")
        .ok_or("Missing historical metadata.")?;
    if rest.len() != 20 {
        return Err("Invalid historical metadata.");
    }
    let src = read_object(repo, &secure::hex(src_id), "blob")?;
    let meta = read_object(repo, &secure::hex(rest), "blob")?;
    let mut value: Value =
        serde_json::from_slice(&meta).map_err(|_| "Invalid historical metadata.")?;
    value["source"] =
        Value::String(String::from_utf8(src).map_err(|_| "Invalid historical source.")?);
    Project::from_args(&value)
}
fn snapshot(
    repo: &Path,
    p: &Project,
    parent: Option<&str>,
    time: u64,
    message: &str,
) -> Result<String> {
    let src = object(repo, "blob", p.source.as_bytes())?;
    let meta = json!({"name":p.name,"title":p.title,"capabilities":p.capabilities}).to_string();
    let meta = object(repo, "blob", meta.as_bytes())?;
    fn binary(id: &str) -> [u8; 20] {
        let mut b = [0; 20];
        for (i, v) in b.iter_mut().enumerate() {
            *v = u8::from_str_radix(&id[i * 2..i * 2 + 2], 16).unwrap();
        }
        b
    }
    let mut tree = b"100755 main.py\0".to_vec();
    tree.extend_from_slice(&binary(&src));
    tree.extend_from_slice(b"100644 project.json\0");
    tree.extend_from_slice(&binary(&meta));
    let tree = object(repo, "tree", &tree)?;
    let parent = parent.map(|p| format!("parent {p}\n")).unwrap_or_default();
    let who = format!("Violet Phone <phone@violet.invalid> {time} +0000");
    object(
        repo,
        "commit",
        format!("tree {tree}\n{parent}author {who}\ncommitter {who}\n\n{message}\n").as_bytes(),
    )
}
fn same(a: &Project, b: &Project) -> bool {
    a.name == b.name
        && a.title == b.title
        && a.source == b.source
        && a.capabilities == b.capabilities
}
struct Lock(PathBuf);
impl Drop for Lock {
    fn drop(&mut self) {
        let _ = fs::remove_file(&self.0);
    }
}
/// Call only after a verified install. Preserve an unrecorded previous install too.
pub fn record(
    repo: &Path,
    old: Option<&Project>,
    p: &Project,
    expected: Option<&str>,
    restored: Option<&str>,
) -> Result<String> {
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
    fn project(title: &str, text: &str, cap: &[&str]) -> Project {
        Project::from_args(&json!({"name":"counter","title":title,"source":format!("#!/bin/python3\n{text}\n"),"capabilities":cap})).unwrap()
    }
    fn temp() -> PathBuf {
        std::env::temp_dir().join(format!(
            "violet-git-{}",
            secure::hex(&secure::random::<8>())
        ))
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
