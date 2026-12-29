//! A session owns one catalog. A send during startup joins the in-flight
//! request on its worker thread. The UI only reads completed snapshots.
use super::{auth, responses, Result};
use crate::models::Model;
use std::{
    fs,
    path::Path,
    sync::{Arc, OnceLock},
};

#[derive(Clone, Default)]
pub(super) struct ChatModels {
    scope: Option<String>,
    preferred: Option<String>,
    list: Arc<OnceLock<Result<Vec<Model>>>>,
}

impl ChatModels {
    pub fn open(scope: Option<&str>, root: &Path) -> Self {
        let preferred = scope.and_then(|key| {
            let path = root.join(format!("agent.model-{key}"));
            let m = fs::symlink_metadata(&path).ok()?;
            if !m.is_file() || m.len() > 256 {
                return None;
            }
            fs::read_to_string(path).ok()
        });
        Self {
            scope: scope.map(String::from),
            preferred,
            ..Self::default()
        }
    }

    pub fn load(&self) -> Result<&[Model]> {
        self.list
            .get_or_init(|| {
                let token = auth::access()?;
                self.check_account()?;
                responses::catalog(&token)
            })
            .as_deref()
            .map_err(|e| *e)
    }

    pub fn check_account(&self) -> Result<()> {
        if auth::conversation_scope() != self.scope {
            return Err("ChatGPT account changed; start a new chat.");
        }
        Ok(())
    }

    pub fn snapshot(&self) -> Option<Result<&[Model]>> {
        self.list.get().map(|r| r.as_deref().map_err(|e| *e))
    }

    pub fn selected(&self) -> Option<&str> {
        let rows = self.snapshot()?.ok()?;
        let m = rows
            .iter()
            .find(|m| Some(m.id.as_str()) == self.preferred.as_deref())
            .or_else(|| rows.first())?;
        Some(&m.id)
    }

    pub fn choose(&mut self, id: &str, root: &Path) -> Result<()> {
        if !matches!(self.snapshot(), Some(Ok(rows)) if rows.iter().any(|m| m.id == id)) {
            return Err("Model unavailable.");
        }
        self.preferred = Some(id.to_owned());
        let Some(key) = &self.scope else {
            return Ok(());
        };
        let tmp = root.join(format!(
            "agent.model-{}.tmp",
            crate::secure::hex(&crate::secure::random::<8>())
        ));
        let saved = (|| {
            use std::io::Write;
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)?;
            f.write_all(id.as_bytes())?;
            f.sync_all()?;
            drop(f);
            fs::rename(&tmp, root.join(format!("agent.model-{key}")))
        })();
        if saved.is_err() {
            let _ = fs::remove_file(tmp);
            return Err("Model changed for this session only.");
        }
        Ok(())
    }

    pub fn invalidate(&mut self) {
        self.list = Arc::default();
    }
}

#[cfg(test)]
impl ChatModels {
    pub fn seed(&self, names: &[&str]) {
        let rows = names
            .iter()
            .map(|id| Model {
                id: id.to_string(),
                name: id.to_uppercase(),
                levels: vec![],
                usable: true,
            })
            .collect();
        self.list.set(Ok(rows)).unwrap();
    }
}

#[test]
fn model_preference_is_private_and_must_still_be_listed() {
    let root = std::env::temp_dir().join(crate::secure::hex(&crate::secure::random::<16>()));
    fs::create_dir(&root).unwrap();
    let mut a = ChatModels::open(Some("a"), &root);
    a.seed(&["first", "second"]);
    assert_eq!(a.selected(), Some("first"));
    assert!(a.choose("hidden", &root).is_err());
    a.choose("second", &root).unwrap();
    let mut restored = ChatModels::open(Some("a"), &root);
    restored.seed(&["first", "second"]);
    assert_eq!(restored.selected(), Some("second"));
    let other = ChatModels::open(Some("b"), &root);
    other.seed(&["first", "second"]);
    assert_eq!(other.selected(), Some("first"));
    restored.invalidate();
    restored.seed(&["first"]);
    assert_eq!(restored.selected(), Some("first"));
    fs::remove_dir_all(root).unwrap();
}
