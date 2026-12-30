//! Immutable GitHub source acquisition into Agent-owned private storage.
//! Release artifact verification is independent from source availability.
use super::Result;
use serde_json::{json, Value};
use std::{fs, io::Write, path::Path};
use violet_native_build::tree::{File, Tree};
const ROOT: &str = "/data/agent.projects/imports";
fn repo_ok(s: &str) -> bool {
    s.len() <= 160
        && s.split('/').count() == 2
        && s.split('/').all(|c| {
            !c.is_empty()
                && c != "."
                && c != ".."
                && c.bytes()
                    .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        })
}
fn commit_ok(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn get(url: &str, max: usize) -> std::result::Result<Vec<u8>, String> {
    let r = violet::http::request_with_limit(
        "GET",
        url,
        &[
            ("User-Agent", "VioletOS"),
            ("Accept", "application/vnd.github+json"),
        ],
        &[],
        max,
    )
    .map_err(|e| format!("Source download failed: {e}"))?;
    if r.status != 200 {
        return Err(format!("Source server returned {}.", r.status));
    }
    Ok(r.body)
}
fn blob_id(bytes: &[u8]) -> String {
    let mut raw = format!("blob {}\0", bytes.len()).into_bytes();
    raw.extend_from_slice(bytes);
    crate::secure::hex(ring::digest::digest(&ring::digest::SHA1_FOR_LEGACY_USE_ONLY, &raw).as_ref())
}
pub fn acquire(package: &str, repo: &str, commit: &str) -> std::result::Result<Value, String> {
    if !super::projects::valid_name(package) {
        return Err("Select an exact installed Store package.".into());
    }
    let digest = super::projects::installed_digest(package).map_err(str::to_owned)?;
    let mut record = acquire_at(repo, commit, Path::new(ROOT), &mut get)?;
    record["original_package"] = json!(package);
    record["original_installed_sha256"] = json!(digest);
    let id = crate::secure::hex(&crate::secure::sha256(&[
        record["id"].as_str().unwrap().as_bytes(),
        package.as_bytes(),
        digest.as_bytes(),
    ]));
    record["id"] = json!(id);
    publish(Path::new(ROOT), &record)?;
    Ok(record)
}
fn acquire_at(
    repo: &str,
    commit: &str,
    root: &Path,
    fetch: &mut impl FnMut(&str, usize) -> std::result::Result<Vec<u8>, String>,
) -> std::result::Result<Value, String> {
    if !repo_ok(repo) || !commit_ok(commit) {
        return Err("Choose an exact author/repository and full immutable commit.".into());
    }
    let raw = fetch(
        &format!("https://api.github.com/repos/{repo}/git/trees/{commit}?recursive=1"),
        1 << 20,
    )?;
    let catalog: Value =
        serde_json::from_slice(&raw).map_err(|_| "Invalid source tree response.")?;
    if catalog["truncated"] != false {
        return Err("Source tree is incomplete.".into());
    }
    let items = catalog["tree"].as_array().ok_or("Missing source tree.")?;
    let blobs = items
        .iter()
        .filter(|i| i["type"] == "blob")
        .collect::<Vec<_>>();
    if blobs.len() > 128 {
        return Err("Source has more than 128 files; no files were omitted.".into());
    }
    let mut files = Vec::new();
    let mut total = 0usize;
    let mut license = None;
    for i in items {
        if i["type"] == "tree" {
            continue;
        }
        if i["type"] != "blob" || i["mode"] != "100644" && i["mode"] != "100755" {
            return Err("Source contains links or submodules; import was refused.".into());
        }
        let p = i["path"].as_str().ok_or("Missing source path.")?;
        if !violet_native_build::tree::path_ok(p) {
            return Err("Unsupported source path.".into());
        }
        let size = i["size"].as_u64().ok_or("Missing source size.")?;
        total = total
            .checked_add(usize::try_from(size).map_err(|_| "Source too large.")?)
            .ok_or("Source too large.")?;
        if total > 8 << 20 {
            return Err("Source exceeds 8 MiB; no files were omitted.".into());
        }
        let bytes = fetch(
            &format!("https://raw.githubusercontent.com/{repo}/{commit}/{p}"),
            (size as usize + 1).max(16384),
        )?;
        if bytes.len() != size as usize || i["sha"].as_str() != Some(blob_id(&bytes).as_str()) {
            return Err("Downloaded source identity differs.".into());
        }
        if matches!(
            p.to_ascii_lowercase().as_str(),
            "license" | "license.md" | "license.txt" | "copying"
        ) {
            license = Some(String::from_utf8(bytes.clone()).map_err(|_| "License is not text.")?)
        }
        files.push(File {
            path: p.into(),
            hex: crate::secure::hex(&bytes),
        });
    }
    let license = license
        .ok_or("Source has no readable license. Choose source permission before making a mod.")?;
    let id = crate::secure::hex(&crate::secure::sha256(&[
        repo.as_bytes(),
        commit.as_bytes(),
    ]));
    let record = json!({"format":1,"id":id,"repo":repo,"commit":commit,"tree":catalog["sha"],"license":license,"files":files,"source_verified":true,"artifact_source_equivalence_verified":false});
    publish(root, &record)?;
    Ok(record)
}
fn publish(root: &Path, record: &Value) -> std::result::Result<(), String> {
    let id = record["id"].as_str().ok_or("Missing source identity.")?;
    fs::create_dir_all(root).map_err(|_| "Couldn’t create private source directory.")?;
    let target = root.join(format!("{id}.json"));
    if target.exists() {
        let old: Value = serde_json::from_slice(
            &fs::read(&target).map_err(|_| "Couldn’t read original source.")?,
        )
        .map_err(|_| "Invalid original source.")?;
        if &old != record {
            return Err("Original source record changed; import refused.".into());
        }
        return Ok(());
    }
    let temp = root.join(format!(
        ".{}",
        crate::secure::hex(&crate::secure::random::<12>())
    ));
    let mut f = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)
        .map_err(|_| "Couldn’t stage source.")?;
    f.write_all(record.to_string().as_bytes())
        .and_then(|_| f.sync_all())
        .map_err(|_| "Couldn’t save source.")?;
    drop(f);
    fs::rename(&temp, target).map_err(|_| "Couldn’t commit source.")?;
    Ok(())
}
pub fn original(id: &str) -> Result<Value> {
    if id.len() != 64
        || !id
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    {
        return Err("Invalid source import ID.");
    };
    serde_json::from_slice(
        &fs::read(Path::new(ROOT).join(format!("{id}.json")))
            .map_err(|_| "Source must be imported first.")?,
    )
    .map_err(|_| "Invalid original source.")
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_repository_and_commit() {
        for s in ["a/b/c", "../b", "a/..", "https://a/b", "a/b?ref=x"] {
            assert!(!repo_ok(s))
        }
        assert!(repo_ok("wonderdawg/violetos-bastion"));
        assert!(commit_ok(&"a".repeat(40)));
        assert!(!commit_ok("main"));
        assert_eq!(
            blob_id(b"hello\n"),
            "ce013625030ba8dba906f756967f9e9ca394464a"
        );
    }
}

#[cfg(test)]
mod imports {
    use super::*;
    fn fixture(root: &Path, wrong: bool) -> std::result::Result<Value, String> {
        let files = [
            ("LICENSE", b"MIT license".as_slice()),
            ("src/game.c", b"int main(void){return 0;}".as_slice()),
        ];
        let listing = json!({"sha":"b".repeat(40),"truncated":false,"tree":files.iter().map(|(p,b)|json!({"type":"blob","mode":"100644","path":p,"size":b.len(),"sha":blob_id(b)})).collect::<Vec<_>>()});
        acquire_at("author/game", &"a".repeat(40), root, &mut |url, _| {
            if url.contains("api.github.com") {
                Ok(listing.to_string().into_bytes())
            } else {
                let b = files.iter().find(|(p, _)| url.ends_with(p)).unwrap().1;
                Ok(if wrong { vec![0; b.len()] } else { b.to_vec() })
            }
        })
    }
    #[test]
    fn immutable_source_is_copied_once_and_mismatch_never_publishes() {
        let root = std::env::temp_dir().join(format!(
            "violet-source-{}",
            crate::secure::hex(&crate::secure::random::<8>())
        ));
        assert!(fixture(&root, true).is_err());
        assert!(!root.exists());
        let first = fixture(&root, false).unwrap();
        assert_eq!(first["repo"], "author/game");
        assert_eq!(first["source_verified"], true);
        assert_eq!(first["artifact_source_equivalence_verified"], false);
        assert_eq!(fixture(&root, false).unwrap(), first);
        let path = root.join(format!("{}.json", first["id"].as_str().unwrap()));
        fs::write(&path, b"{}").unwrap();
        assert!(fixture(&root, false).is_err());
        assert_eq!(fs::read(path).unwrap(), b"{}");
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    #[ignore]
    fn live_pinned_source_import() {
        let repo = std::env::var("VIOLET_STORE_SOURCE_REPO").unwrap();
        let commit = std::env::var("VIOLET_STORE_SOURCE_COMMIT").unwrap();
        let root = std::env::temp_dir().join(format!(
            "violet-live-source-{}",
            crate::secure::hex(&crate::secure::random::<8>())
        ));
        let record = acquire_at(&repo, &commit, &root, &mut get).unwrap();
        println!(
            "source import {} {} files={} tree={}",
            repo,
            commit,
            record["files"].as_array().unwrap().len(),
            record["tree"]
        );
        assert_eq!(record["commit"], commit);
        fs::remove_dir_all(root).unwrap();
    }
}

pub fn check_original(record: &Value) -> Result<()> {
    let package = record["original_package"]
        .as_str()
        .ok_or("Source was not selected from an installed Store app.")?;
    if super::projects::installed_digest(package)?
        != record["original_installed_sha256"]
            .as_str()
            .ok_or("Missing original content identity.")?
    {
        return Err("Original installed app changed; select its source again.");
    };
    Ok(())
}
pub fn preserve_license(tree: &Tree, record: &Value) -> Result<()> {
    for original in record["files"]
        .as_array()
        .ok_or("Missing original files.")?
    {
        let p = original["path"].as_str().ok_or("Invalid original file.")?;
        let leaf = p.rsplit('/').next().unwrap_or("").to_ascii_lowercase();
        if leaf.starts_with("license") || leaf.starts_with("copying") || leaf.starts_with("notice")
        {
            if !tree.files.iter().any(|f| {
                f.path == p && Some(f.hex.to_ascii_lowercase().as_str()) == original["hex"].as_str()
            }) {
                return Err("Keep the original license and attribution files.");
            }
        }
    }
    Ok(())
}

pub fn read_file(id: &str, path: &str) -> Value {
    let result = (|| -> std::result::Result<Value, String> {
        let original = original(id).map_err(str::to_owned)?;
        let files: Vec<File> = serde_json::from_value(original["files"].clone())
            .map_err(|_| "Invalid original files.")?;
        let file = files
            .iter()
            .find(|f| f.path == path)
            .ok_or("Source file not found.")?;
        let bytes = decode(&file.hex)?;
        let text = String::from_utf8(bytes.clone()).ok();
        Ok(
            json!({"path":path,"sha256":crate::secure::hex(&crate::secure::sha256(&[&bytes])),"text":text,"bytes":bytes.len()}),
        )
    })();
    match result {
        Ok(v) => v,
        Err(e) => json!({"error":e}),
    }
}
pub fn decode(hex: &str) -> std::result::Result<Vec<u8>, String> {
    if hex.len() % 2 != 0 {
        return Err("Invalid bytes.".into());
    }
    hex.as_bytes()
        .chunks_exact(2)
        .map(|c| {
            u8::from_str_radix(std::str::from_utf8(c).unwrap_or(""), 16)
                .map_err(|_| "Invalid bytes.".into())
        })
        .collect()
}
pub fn patch_files(files: &mut [File], changes: &Value) -> Result<()> {
    let changes = changes.as_array().ok_or("Missing source edits.")?;
    if changes.len() > 64 {
        return Err("Too many edits.");
    }
    for c in changes {
        let path = super::auth::field(c, "path")?;
        let old = c["old"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or("An edit needs exact existing text.")?;
        let new = c["new"].as_str().ok_or("Missing replacement text.")?;
        let file = files
            .iter_mut()
            .find(|f| f.path == path)
            .ok_or("Source edit path not found.")?;
        let text = String::from_utf8(decode(&file.hex).map_err(|_| "Invalid source bytes.")?)
            .map_err(|_| "Use an asset file tool for binary changes.")?;
        if text.matches(old).count() != 1 {
            return Err("Source edit must match exactly once. Read the file and retry.");
        };
        file.hex = crate::secure::hex(text.replacen(old, new, 1).as_bytes());
    }
    Ok(())
}
pub fn summary(record: Value) -> Value {
    let mut result = record.clone();
    result["files"] = json!(record["files"]
        .as_array()
        .map(|a| a
            .iter()
            .map(|f| json!({"path":f["path"],"bytes":f["hex"].as_str().map(|s|s.len()/2)}))
            .collect::<Vec<_>>())
        .unwrap_or_default());
    result
}

#[cfg(test)] mod edits {
 use super::*;
 #[test] fn text_edits_preserve_assets_and_ambiguous_old_text_fails(){
  let mut files=vec![File{path:"src/main.c".into(),hex:crate::secure::hex(b"one two one")},File{path:"assets/pixel.bin".into(),hex:"00ff".into()}];
  let before=files[0].hex.clone();assert!(patch_files(&mut files,&json!([{"path":"src/main.c","old":"one","new":"three"}])).is_err());assert_eq!(files[0].hex,before);
  patch_files(&mut files,&json!([{"path":"src/main.c","old":"two","new":"three"}])).unwrap();assert_eq!(decode(&files[0].hex).unwrap(),b"one three one");assert_eq!(files[1].hex,"00ff");
  let record=json!({"files":[{"path":"LICENSE","hex":"4d4954"}]});let tree=Tree{entry:"src/main.c".into(),units:vec![],origin:None,files};assert!(preserve_license(&tree,&record).is_err());
 }
}
