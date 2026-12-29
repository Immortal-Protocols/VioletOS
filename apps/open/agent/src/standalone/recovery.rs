//! Startup-only reconciliation of an abandoned Agent-owned Git reference.
//! The bound listener is held, but no UI, worker or writer guard exists yet.
use super::{history, projects, Result};
use crate::llm::StartupRecovery;
use serde_json::Value;
use std::{collections::BTreeSet, fs, path::Path};

fn directory(path: &Path) -> Result<()> {
    let m = fs::symlink_metadata(path).map_err(|_| "Recovery directory is unavailable.")?;
    if m.file_type().is_symlink() || !m.is_dir() {
        return Err("Recovery path is not a private directory.");
    }
    Ok(())
}
fn ancestors(path: &Path) -> Result<()> {
    if !path.is_absolute() {
        return Err("Recovery needs an absolute private path.");
    }
    for parent in path.ancestors() {
        directory(parent)?;
    }
    Ok(())
}
fn file(path: &Path, max: u64) -> Result<Vec<u8>> {
    let m = fs::symlink_metadata(path).map_err(|_| "Recovery file is unavailable.")?;
    if !m.is_file() || m.file_type().is_symlink() || m.len() > max {
        return Err("Recovery file type or size differs.");
    }
    fs::read(path).map_err(|_| "Couldn’t read recovery file.")
}
fn hex(s: &str, n: usize) -> bool {
    s.len() == n
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn entries(path: &Path) -> Result<Vec<String>> {
    directory(path)?;
    fs::read_dir(path)
        .map_err(|_| "Couldn’t inspect project recovery.")?
        .map(|e| {
            e.map_err(|_| "Couldn’t inspect project recovery.")?
                .file_name()
                .into_string()
                .map_err(|_| "Unknown recovery filename.")
        })
        .collect()
}
fn optional_exact(path: &Path, expected: &[u8]) -> Result<bool> {
    match fs::symlink_metadata(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        _ => {
            if file(path, 1024)? != expected {
                return Err("Unexpected Git configuration; keep recovery intact.");
            }
            Ok(true)
        }
    }
}
/// Validate the whole narrow bare-repo layout before reading through any object path.
/// Unrecognized or staged atomic files remain intact for explicit investigation.
fn layout(repo: &Path) -> Result<bool> {
    for entry in entries(repo)? {
        match entry.as_str() {
            "HEAD" | "config" => {
                file(&repo.join(entry), 1024)?;
            }
            "refs" => {
                if entries(&repo.join("refs"))? != ["heads"] {
                    return Err("Unknown Git reference namespace.");
                }
                for name in entries(&repo.join("refs/heads"))? {
                    if !matches!(name.as_str(), "main" | "main.lock") {
                        return Err("Unknown Git reference.");
                    }
                    file(&repo.join("refs/heads").join(name), 41)?;
                }
            }
            "objects" => {
                for prefix in entries(&repo.join("objects"))? {
                    if !hex(&prefix, 2) {
                        return Err("Unknown Git object directory.");
                    }
                    for name in entries(&repo.join("objects").join(&prefix))? {
                        if !hex(&name, 38) {
                            return Err("Unknown staged Git object.");
                        }
                        file(&repo.join("objects").join(&prefix).join(name), 20 << 20)?;
                    }
                }
            }
            _ => return Err("Unknown Git recovery path."),
        }
    }
    let h = optional_exact(&repo.join("HEAD"), b"ref: refs/heads/main\n")?;
    let c = optional_exact(
        &repo.join("config"),
        b"[core]\nrepositoryformatversion = 0\nbare = true\n",
    )?;
    Ok(h && c)
}
fn reference(bytes: &[u8]) -> Result<String> {
    let s = std::str::from_utf8(bytes).map_err(|_| "Invalid staged history reference.")?;
    if s.len() != 41 || !s.ends_with('\n') || !hex(&s[..40], 40) {
        return Err("Incomplete staged history reference; keep it intact.");
    }
    Ok(s[..40].into())
}
fn chain(repo: &Path, name: &str, mut at: Option<String>) -> Result<Vec<String>> {
    let mut out = vec![];
    let mut seen = BTreeSet::new();
    while let Some(id) = at {
        if !seen.insert(id.clone()) || seen.len() > 4096 {
            return Err("History recovery chain is invalid or too long.");
        }
        if history::load(repo, &id)?.name != name {
            return Err("History belongs to another project.");
        }
        at = history::commit_parts(repo, &id)?.1;
        out.push(id);
    }
    Ok(out)
}
fn owns(root: &Path, name: &str) -> Result<()> {
    // Source records are private Agent state. Git snapshots below independently
    // verify the project's identity and every reachable object before mutation.
    for (dir, pending) in [
        (root.to_path_buf(), false),
        (root.join("pending"), false),
        (root.join("native"), false),
        (root.join("native/pending"), true),
    ] {
        let path = dir.join(format!("{name}.json"));
        if fs::symlink_metadata(&path).is_err() {
            continue;
        }
        ancestors(&dir)?;
        let v: Value = serde_json::from_slice(&file(&path, violet_native_build::MAX_REQUEST as u64)?)
            .map_err(|_| "Invalid project recovery record.")?;
        let meta = if pending {
            if v["format"] != 1 {
                return Err("Unknown native pending format.");
            }
            &v["metadata"]
        } else {
            &v
        };
        let valid = if meta["language"].is_null() {
            projects::Project::from_args(meta).is_ok_and(|p| p.name == name)
                && (meta["bundle_format"].is_null() || meta["bundle_format"] == 1)
        } else {
            let language = match meta["language"].as_str() {
                Some("c") => violet_native_build::Language::C,
                Some("rust") => violet_native_build::Language::Rust,
                _ => return Err("Unknown source language."),
            };
            super::native::Source::from_args(meta, language).is_ok_and(|p| p.name == name)
                && meta["capabilities"] == serde_json::json!([])
        };
        if valid {
            return Ok(());
        }
        return Err("Project source identity differs; keep recovery intact.");
    }
    Err("No validated private project record; keep recovery intact.")
}
fn recover(_startup: &StartupRecovery, root: &Path, name: &str) -> Result<()> {
    if !projects::valid_name(name) {
        return Err("Invalid recovery project name.");
    }
    ancestors(root)?;
    let history = root.join("history");
    directory(&history)?;
    let repo = history.join(format!("{name}.git"));
    directory(&repo)?;
    let lock = repo.join("refs/heads/main.lock");
    match fs::symlink_metadata(&lock) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        _ => {}
    }
    owns(root, name)?;
    let complete_layout = layout(&repo)?;
    let staged = file(&lock, 41)?;
    let current = match fs::symlink_metadata(repo.join("refs/heads/main")) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        _ => Some(reference(&file(&repo.join("refs/heads/main"), 41)?)?),
    };
    let current_chain = chain(&repo, name, current.clone())?;
    if staged.is_empty() {
        if current.is_some() && !complete_layout {
            return Err("Incomplete Git configuration.");
        }
        return fs::remove_file(lock).map_err(|_| "Couldn’t clear empty abandoned reference.");
    }
    if !complete_layout {
        return Err("Incomplete staged Git configuration.");
    }
    let staged = reference(&staged)?;
    let staged_chain = chain(&repo, name, Some(staged.clone()))?;
    if current_chain.contains(&staged) {
        fs::remove_file(lock).map_err(|_| "Couldn’t clear already recorded reference.")
    } else if current
        .as_ref()
        .is_none_or(|head| staged_chain.contains(head))
    {
        // Complete staged child (including an unrecorded previous installation)
        // is preserved as the main branch, never discarded in favor of retry.
        fs::rename(lock, repo.join("refs/heads/main"))
            .map_err(|_| "Couldn’t preserve staged history.")
    } else {
        Err("Conflicting history branches; keep both references intact.")
    }
}
pub(super) fn run(startup: &StartupRecovery, root: &Path) {
    let history = root.join("history");
    if !history.exists() {
        return;
    }
    if ancestors(&history).is_err() {
        eprintln!("Agent history recovery: invalid private root; left intact");
        return;
    }
    let Ok(names) = entries(&history) else { return };
    for entry in names {
        let Some(name) = entry.strip_suffix(".git") else {
            continue;
        };
        if let Err(e) = recover(startup, root, name) {
            eprintln!("Agent history recovery {name}: {e}");
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    fn setup() -> (std::path::PathBuf, std::path::PathBuf, history::Snapshot) {
        crate::llm::test_owner();
        let root = std::env::temp_dir().join(format!(
            "violet-startup-recovery-{}",
            crate::secure::hex(&crate::secure::random::<8>())
        ));
        fs::create_dir_all(root.join("history")).unwrap();
        let root = root.canonicalize().unwrap();
        let repo = root.join("history/counter.git");
        let p = projects::Project::from_args(&json!({"name":"counter","title":"Counter","source":"#!/bin/python3\nprint(7)\n","capabilities":[]})).unwrap();
        fs::write(root.join("counter.json"), json!({"name":p.name,"title":p.title,"source":p.source,"capabilities":p.capabilities}).to_string()).unwrap(); // legacy supported
        (root, repo, history::Snapshot::python(&p))
    }
    fn run_one(root: &Path) -> Result<()> {
        let mut result = Ok(());
        crate::llm::startup_fixture(|token| result = recover(token, root, "counter"));
        result
    }
    #[test]
    fn empty_lock_recovers_only_known_project_and_retry_does_not_duplicate() {
        let (root, repo, a) = setup();
        fs::create_dir_all(repo.join("refs/heads")).unwrap();
        fs::write(repo.join("refs/heads/main.lock"), b"").unwrap();
        run_one(&root).unwrap(); // death immediately after acquiring the first ref
        assert!(!repo.join("refs/heads/main.lock").exists());
        let first = history::record(&repo, None, &a, None, None).unwrap();
        let lock = repo.join("refs/heads/main.lock");
        fs::write(&lock, b"").unwrap();
        run_one(&root).unwrap();
        assert!(!lock.exists());
        assert_eq!(
            history::checkpoint(&repo, Some(&a), Some(&first)).unwrap(),
            Some(first)
        );
        assert_eq!(
            history::versions(&repo, "counter")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            1
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn complete_staged_child_or_already_reachable_commit_is_preserved() {
        let (root, repo, a) = setup();
        let first = history::record(&repo, None, &a, None, None).unwrap();
        let mut b = a.clone();
        b.project.source.push_str("print(8)\n");
        let second = history::record(&repo, None, &b, Some(&first), None).unwrap();
        fs::write(repo.join("refs/heads/main"), format!("{first}\n")).unwrap();
        fs::write(repo.join("refs/heads/main.lock"), format!("{second}\n")).unwrap();
        run_one(&root).unwrap();
        assert_eq!(history::head(&repo).unwrap(), Some(second.clone()));
        assert_eq!(history::load(&repo, &second).unwrap().source, b.source);
        fs::write(repo.join("refs/heads/main.lock"), format!("{first}\n")).unwrap();
        run_one(&root).unwrap();
        assert_eq!(history::head(&repo).unwrap(), Some(second));
        assert_eq!(
            history::versions(&repo, "counter")
                .unwrap()
                .as_array()
                .unwrap()
                .len(),
            2
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn first_staged_commit_is_promoted_and_partial_or_corrupt_state_stays() {
        let (root, repo, a) = setup();
        let first = history::record(&repo, None, &a, None, None).unwrap();
        fs::remove_file(repo.join("refs/heads/main")).unwrap();
        let lock = repo.join("refs/heads/main.lock");
        fs::write(&lock, format!("{first}\n")).unwrap();
        run_one(&root).unwrap();
        assert_eq!(history::head(&repo).unwrap(), Some(first.clone()));
        for bytes in [
            b"1234".to_vec(),
            format!("{}\n", "0".repeat(40)).into_bytes(),
        ] {
            fs::write(&lock, &bytes).unwrap();
            assert!(run_one(&root).is_err());
            assert_eq!(fs::read(&lock).unwrap(), bytes);
            assert_eq!(history::head(&repo).unwrap(), Some(first.clone()));
        }
        fs::write(&lock, b"").unwrap();
        fs::write(
            repo.join("objects").join(&first[..2]).join(&first[2..]),
            b"damaged",
        )
        .unwrap();
        assert!(run_one(&root).is_err());
        assert!(lock.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn conflicting_branches_unknown_paths_and_unowned_repo_are_left_intact() {
        let (root, repo, a) = setup();
        let first = history::record(&repo, None, &a, None, None).unwrap();
        let other = root.join("history/other.git");
        let mut b = a.clone();
        b.project.source.push_str("print(8)\n");
        let branch = history::record(&other, None, &b, None, None).unwrap();
        // Copy objects without changing either reference, to model a complete
        // unrelated staged history. There is no external repository or traffic.
        fn copy(from: &Path, to: &Path) {
            fs::create_dir_all(to).unwrap();
            for e in fs::read_dir(from).unwrap() {
                let e = e.unwrap();
                if e.file_type().unwrap().is_dir() {
                    copy(&e.path(), &to.join(e.file_name()));
                } else {
                    fs::copy(e.path(), to.join(e.file_name())).unwrap();
                }
            }
        }
        copy(&other.join("objects"), &repo.join("objects"));
        let lock = repo.join("refs/heads/main.lock");
        fs::write(&lock, format!("{branch}\n")).unwrap();
        assert!(run_one(&root).is_err());
        assert_eq!(history::head(&repo).unwrap(), Some(first));
        fs::write(&lock, b"").unwrap();
        fs::write(repo.join("unexpected"), b"keep").unwrap();
        assert!(run_one(&root).is_err());
        fs::remove_file(repo.join("unexpected")).unwrap();
        fs::remove_file(root.join("counter.json")).unwrap();
        assert!(run_one(&root).is_err());
        assert!(lock.exists());
        // Per-project failure does not prevent independent known repositories.
        fs::write(root.join("counter.json"), json!({"name":a.name,"title":a.title,"source":a.source,"capabilities":a.capabilities}).to_string()).unwrap();
        crate::llm::startup_fixture(|token| run(token, &root));
        assert!(!lock.exists());
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn symlinks_at_repo_object_and_source_boundaries_are_never_followed() {
        use std::os::unix::fs::symlink;
        let (root, repo, a) = setup();
        let first = history::record(&repo, None, &a, None, None).unwrap();
        let lock = repo.join("refs/heads/main.lock");
        fs::write(&lock, b"").unwrap();
        let source = root.join("counter.json");
        fs::rename(&source, root.join("kept.json")).unwrap();
        symlink(root.join("kept.json"), &source).unwrap();
        assert!(run_one(&root).is_err());
        fs::remove_file(&source).unwrap();
        fs::rename(root.join("kept.json"), &source).unwrap();
        let object = repo.join("objects").join(&first[..2]).join(&first[2..]);
        fs::rename(&object, root.join("kept-object")).unwrap();
        symlink(root.join("kept-object"), &object).unwrap();
        assert!(run_one(&root).is_err());
        assert!(lock.exists());
        fs::remove_file(object).unwrap();
        let moved = root.join("kept-repo");
        fs::rename(&repo, &moved).unwrap();
        symlink(&moved, &repo).unwrap();
        assert!(run_one(&root).is_err());
        assert!(moved.join("refs/heads/main.lock").exists());
        fs::remove_dir_all(root).unwrap();
    }
}
