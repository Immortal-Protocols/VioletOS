//! Bounded regular-file source trees. This format never supplies commands or flags.
use crate::{Language, MAX_ELF};
use serde::{Deserialize, Serialize};
use std::{collections::BTreeSet, fs, path::Path};
pub const PREFIX: &str = "VIOLET-SOURCE-TREE-1\n";
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: String,
    pub hex: String,
}
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Tree {
    pub entry: String,
    pub files: Vec<File>,
    #[serde(default)]
    pub units: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub origin: Option<String>,
}
pub fn path_ok(p: &str) -> bool {
    !p.is_empty()
        && p.len() <= 240
        && p.split('/').all(|s| {
            !s.is_empty()
                && s != "."
                && s != ".."
                && !s.starts_with('-')
                && s.bytes()
                    .all(|c| c.is_ascii_alphanumeric() || b"._-".contains(&c))
        })
}
impl Tree {
    pub fn validate(&self, language: Language) -> Result<(), String> {
        if self.origin.as_ref().is_some_and(|s| {
            s.len() != 64
                || !s
                    .bytes()
                    .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        }) {
            return Err("invalid source origin".into());
        }
        if self.files.is_empty() || self.files.len() > 128 || !path_ok(&self.entry) {
            return Err("invalid source tree".into());
        }
        let suffix = match language {
            Language::C => ".c",
            Language::Rust => ".rs",
        };
        if !self.entry.ends_with(suffix) {
            return Err("entry language differs".into());
        }
        let mut seen = BTreeSet::new();
        let mut total = 0usize;
        for f in &self.files {
            if !path_ok(&f.path)
                || !seen.insert(&f.path)
                || f.hex.len() % 2 != 0
                || !f.hex.bytes().all(|c| c.is_ascii_hexdigit())
            {
                return Err("invalid source file".into());
            }
            total = total
                .checked_add(f.hex.len() / 2)
                .ok_or("source tree too large")?;
            if total > MAX_ELF / 2 {
                return Err("source tree too large".into());
            }
        }
        if !seen.contains(&self.entry) {
            return Err("missing source entry".into());
        }
        let mut units = BTreeSet::new();
        for p in &self.units {
            if !matches!(language, Language::C)
                || !p.ends_with(".c")
                || p == &self.entry
                || !seen.contains(p)
                || !units.insert(p)
            {
                return Err("invalid C translation unit".into());
            }
        }
        for p in &seen {
            if p.split('/')
                .scan(String::new(), |s, c| {
                    if !s.is_empty() {
                        s.push('/');
                    }
                    s.push_str(c);
                    Some(s.clone())
                })
                .any(|a| a != **p && seen.contains(&a))
            {
                return Err("source path is also a directory".into());
            }
        }
        Ok(())
    }
    pub fn encode(&self, language: Language) -> Result<String, String> {
        self.validate(language)?;
        Ok(format!(
            "{PREFIX}{}",
            serde_json::to_string(self).map_err(|e| e.to_string())?
        ))
    }
    pub fn parse(source: &str, language: Language) -> Result<Option<Self>, String> {
        let Some(raw) = source.strip_prefix(PREFIX) else {
            return Ok(None);
        };
        let tree: Self = serde_json::from_str(raw).map_err(|_| "invalid source tree JSON")?;
        tree.validate(language)?;
        Ok(Some(tree))
    }
    pub fn write(&self, root: &Path) -> Result<(), String> {
        self.validate(if self.entry.ends_with(".c") {
            Language::C
        } else {
            Language::Rust
        })?;
        // Caller creates a fresh private workspace. No upstream permissions or links survive.
        for f in &self.files {
            let p = root.join(&f.path);
            fs::create_dir_all(p.parent().ok_or("missing parent")?).map_err(|e| e.to_string())?;
            let bytes = f
                .hex
                .as_bytes()
                .chunks_exact(2)
                .map(|c| {
                    u8::from_str_radix(std::str::from_utf8(c).unwrap_or(""), 16)
                        .map_err(|_| "Invalid source hex.")
                })
                .collect::<Result<Vec<_>, _>>()?;
            use std::io::Write;
            let mut out = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(p)
                .map_err(|e| e.to_string())?;
            out.write_all(&bytes).map_err(|e| e.to_string())?;
        }
        Ok(())
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    fn t(p: &str) -> Tree {
        Tree {
            units: vec![],
            origin: None,
            entry: "src/main.rs".into(),
            files: vec![File {
                path: p.into(),
                hex: "6162".into(),
            }],
        }
    }
    #[test]
    fn paths_and_tree_collisions() {
        for p in ["/tmp/a", "../a", "src/../a", "src//a", "-flag", "src\\a"] {
            assert!(!path_ok(p));
        }
        assert!(t("src/main.rs").validate(Language::Rust).is_ok());
        let mut a = t("src/main.rs");
        a.files.push(File {
            path: "src".into(),
            hex: "00".into(),
        });
        assert!(a.validate(Language::Rust).is_err());
    }
    #[test]
    fn exact_binary_and_duplicate_rejection() {
        let a = t("src/main.rs");
        let mut b = a.clone();
        b.files.push(a.files[0].clone());
        assert!(b.validate(Language::Rust).is_err());
        assert!(a.encode(Language::Rust).is_ok());
        assert!(
            Tree::parse(&a.encode(Language::Rust).unwrap(), Language::Rust)
                .unwrap()
                .is_some()
        );
        assert!(a.validate(Language::C).is_err());
    }
}
