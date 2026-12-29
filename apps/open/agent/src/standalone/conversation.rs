//! Only completed ordinary text pairs, privately scoped to a verified account.
//! Pending prompts, partial replies, tools, actions and project payloads have no
//! disk representation. Sign-out drops RAM; New chat deletes this scope's file.
use super::Result;
use crate::secure;
use serde_json::{json, Value};
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};
const MAX_PAIRS: usize = 7; // Existing human chat retains at most fifteen lines.
const MAX_BYTES: usize = 64 << 10;
const LOAD_LIMIT: u64 = (6 * MAX_BYTES + 4096) as u64;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Ticket([u8; 16]);
pub(super) struct Session {
    root: PathBuf,
    scope: Option<String>,
    pairs: Vec<(String, String)>,
    pending: Option<(Ticket, String)>,
    blocked: bool,
}
fn valid_scope(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn root_dir(root: &Path) -> Result<()> {
    let meta = fs::symlink_metadata(root).map_err(|_| "Couldn’t open private chat storage.")?;
    if !meta.is_dir() || meta.file_type().is_symlink() {
        return Err("Private chat storage has an unexpected path.");
    }
    Ok(())
}
fn read(root: &Path, scope: &str) -> Result<Vec<(String, String)>> {
    let path = root.join(format!("{scope}.json"));
    match fs::symlink_metadata(root) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        _ => root_dir(root)?,
    }
    let meta = match fs::symlink_metadata(&path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Ok(m) if m.is_file() && !m.file_type().is_symlink() && m.len() <= LOAD_LIMIT => m,
        _ => return Err("Saved chat is unavailable; use New chat to clear it."),
    };
    let _ = meta;
    let bytes = fs::read(path).map_err(|_| "Couldn’t read saved chat.")?;
    let v: Value = serde_json::from_slice(&bytes)
        .map_err(|_| "Saved chat is corrupt; use New chat to clear it.")?;
    if v.as_object().is_none_or(|o| o.len() != 2) || v["format"] != 1 {
        return Err("Unknown saved chat format; left intact.");
    }
    let items = v["turns"]
        .as_array()
        .filter(|a| a.len() <= MAX_PAIRS)
        .ok_or("Invalid saved chat turns.")?;
    let mut pairs = vec![];
    let mut size = 0usize;
    for item in items {
        let a = item
            .as_array()
            .filter(|a| a.len() == 2)
            .ok_or("Invalid saved chat pair.")?;
        let (q, a) = (
            a[0].as_str().ok_or("Invalid saved user text.")?,
            a[1].as_str().ok_or("Invalid saved assistant text.")?,
        );
        size += q.len() + a.len();
        if q.trim().is_empty() || a.trim().is_empty() || size > MAX_BYTES {
            return Err("Saved chat exceeds its text budget.");
        }
        pairs.push((q.into(), a.into()));
    }
    Ok(pairs)
}
impl Session {
    pub fn open(root: PathBuf, scope: Option<String>) -> Self {
        let scope = scope.filter(|s| valid_scope(s));
        let loaded = scope
            .as_deref()
            .map(|key| read(&root, key))
            .unwrap_or(Ok(vec![]));
        let blocked = loaded.is_err();
        Self {
            root,
            scope,
            pairs: loaded.unwrap_or_default(),
            pending: None,
            blocked,
        }
    }
    pub fn scope(&self) -> Option<&str> {
        self.scope.as_deref()
    }
    pub fn notice(&self) -> &'static str {
        if self.blocked {
            "Saved chat is unavailable; use New chat to clear it."
        } else {
            ""
        }
    }
    pub fn lines(&self) -> Vec<(bool, String)> {
        self.pairs
            .iter()
            .flat_map(|(q, a)| [(true, q.clone()), (false, a.clone())])
            .collect()
    }
    pub fn begin(&mut self, prompt: &str) -> Ticket {
        let ticket = Ticket(secure::random());
        self.pending = Some((ticket, prompt.into()));
        ticket
    }
    #[cfg(feature = "phone-voice")]
    pub(super) fn current_ticket(&self) -> Option<Ticket> {
        self.pending.as_ref().map(|(ticket, _)| *ticket)
    }
    pub fn accepts(&self, ticket: Ticket) -> bool {
        self.pending.as_ref().is_some_and(|(id, _)| *id == ticket)
    }
    /// None is a completed action/tool offer: forget its prompt and persist
    /// neither side. The type deliberately cannot contain an action payload.
    pub fn finish(
        &mut self,
        ticket: Ticket,
        text: Option<&str>,
        current_scope: Option<&str>,
    ) -> Result<()> {
        if !self.accepts(ticket) {
            return Err("Reply belongs to an older conversation.");
        }
        let (_, question) = self.pending.take().unwrap();
        if self.scope.as_deref() != current_scope {
            return Err("ChatGPT account changed; start a new chat.");
        }
        let Some(answer) = text else { return Ok(()) };
        let Some(scope) = self.scope.clone() else {
            return Ok(());
        };
        if self.blocked {
            return Err(self.notice());
        }
        if question.trim().is_empty()
            || answer.trim().is_empty()
            || question.len() + answer.len() > MAX_BYTES
        {
            return Err("This reply exceeds the saved-chat budget; it was not saved.");
        }
        let mut pairs = self.pairs.clone();
        pairs.push((question, answer.into()));
        while pairs.len() > MAX_PAIRS
            || pairs.iter().map(|(q, a)| q.len() + a.len()).sum::<usize>() > MAX_BYTES
        {
            pairs.remove(0);
        }
        fs::create_dir_all(&self.root).map_err(|_| "Couldn’t create private chat storage.")?;
        root_dir(&self.root)?;
        let path = self.root.join(format!("{scope}.json"));
        // Leave corrupt/nonregular destinations intact until explicit New chat.
        if let Ok(m) = fs::symlink_metadata(&path) {
            if !m.is_file() || m.file_type().is_symlink() {
                return Err("Saved chat path changed; left intact.");
            }
        }
        let tmp = self
            .root
            .join(format!(".next-{}", secure::hex(&secure::random::<8>())));
        let bytes = json!({"format":1,"turns":pairs}).to_string();
        let result: Result<()> = (|| {
            let mut f = fs::OpenOptions::new()
                .write(true)
                .create_new(true)
                .open(&tmp)
                .map_err(|_| "Couldn’t stage saved chat.")?;
            f.write_all(bytes.as_bytes())
                .and_then(|_| f.sync_all())
                .map_err(|_| "Couldn’t save completed chat.")?;
            drop(f);
            fs::rename(&tmp, &path).map_err(|_| "Couldn’t commit completed chat.")?;
            Ok(())
        })();
        let _ = fs::remove_file(tmp);
        result?;
        self.pairs = pairs;
        Ok(())
    }
    pub fn discard_memory(&mut self) {
        self.pending = None;
        self.pairs.clear();
    }
    pub fn clear(&mut self) -> Result<()> {
        self.discard_memory(); // invalidates late callbacks even when disk fails
        let Some(scope) = &self.scope else {
            self.blocked = false;
            return Ok(());
        };
        if !self.root.exists() {
            self.blocked = false;
            return Ok(());
        }
        root_dir(&self.root)?;
        let path = self.root.join(format!("{scope}.json"));
        if let Ok(m) = fs::symlink_metadata(&path) {
            if !m.is_file() || m.file_type().is_symlink() {
                self.blocked = true;
                return Err("Saved chat path changed; left intact.");
            }
        }
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(_) => {
                self.blocked = true;
                return Err("Couldn’t clear saved chat.");
            }
        }
        self.blocked = false;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        std::env::temp_dir().join(format!(
            "violet-text-history-{}",
            secure::hex(&secure::random::<8>())
        ))
    }
    fn key(n: char) -> String {
        n.to_string().repeat(64)
    }
    fn pair(s: &mut Session, q: &str, a: &str) {
        let t = s.begin(q);
        let k = s.scope.clone();
        s.finish(t, Some(a), k.as_deref()).unwrap();
    }
    #[test]
    fn completed_text_survives_reopen_without_pending_or_partial_content() {
        let root = root();
        let a = key('a');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        pair(&mut s, "hello", "hello back");
        let _pending = s.begin("unfinished request");
        drop(s);
        let s = Session::open(root.clone(), Some(a.clone()));
        assert_eq!(
            s.lines(),
            vec![(true, "hello".into()), (false, "hello back".into())]
        );
        let stored = fs::read_to_string(root.join(format!("{a}.json"))).unwrap();
        assert!(!stored.contains("unfinished"));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn account_scopes_and_late_replies_never_cross_and_logout_drops_ram() {
        let root = root();
        let a = key('a');
        let b = key('b');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        pair(&mut s, "private a", "reply a");
        let pending = s.begin("late a");
        assert!(s.finish(pending, Some("late reply"), Some(&b)).is_err());
        let mut other = Session::open(root.clone(), Some(b.clone()));
        assert!(other.lines().is_empty());
        pair(&mut other, "private b", "reply b");
        let pending = s.begin("sign out");
        s.discard_memory();
        assert!(s.finish(pending, Some("late"), Some(&a)).is_err());
        assert!(s.lines().is_empty());
        assert_eq!(
            Session::open(root.clone(), Some(a)).lines()[0].1,
            "private a"
        );
        assert_eq!(
            Session::open(root.clone(), Some(b)).lines()[0].1,
            "private b"
        );
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn new_chat_clears_only_its_scope_and_stale_callbacks_cannot_restore_it() {
        let root = root();
        let a = key('a');
        let b = key('b');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        pair(&mut s, "old", "old answer");
        let mut other = Session::open(root.clone(), Some(b.clone()));
        pair(&mut other, "other", "other answer");
        let ticket = s.begin("pending");
        s.clear().unwrap();
        assert!(s.finish(ticket, Some("late"), Some(&a)).is_err());
        assert!(Session::open(root.clone(), Some(a)).lines().is_empty());
        assert!(!Session::open(root.clone(), Some(b)).lines().is_empty());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn action_or_failed_turn_has_no_serialized_tool_source_or_auth_payload() {
        let root = root();
        let a = key('a');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        pair(&mut s, "normal text", "normal reply");
        let ticket = s.begin("build the disposable app");
        // The UI never passes a Reply::Project/Native/Read/Open or their args.
        s.finish(ticket, None, Some(&a)).unwrap();
        let ticket = s.begin("failed user request");
        s.finish(ticket, None, Some(&a)).unwrap();
        assert_eq!(
            Session::open(root.clone(), Some(a.clone())).lines().len(),
            2
        );
        let v: Value =
            serde_json::from_slice(&fs::read(root.join(format!("{a}.json"))).unwrap()).unwrap();
        assert_eq!(
            v.as_object().unwrap().keys().cloned().collect::<Vec<_>>(),
            vec!["format", "turns"]
        );
        assert_eq!(v["turns"], json!([["normal text", "normal reply"]]));
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn pair_budget_evicts_whole_turns_and_oversized_reply_keeps_previous_file() {
        let root = root();
        let a = key('a');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        for i in 0..20 {
            pair(&mut s, &format!("question{i}"), &"x".repeat(9000));
        }
        assert!(s.pairs.len() <= MAX_PAIRS);
        assert!(
            s.pairs
                .iter()
                .map(|(q, a)| q.len() + a.len())
                .sum::<usize>()
                <= MAX_BYTES
        );
        let old = fs::read(root.join(format!("{a}.json"))).unwrap();
        let ticket = s.begin("too long");
        assert!(s
            .finish(ticket, Some(&"x".repeat(MAX_BYTES)), Some(&a))
            .is_err());
        assert_eq!(fs::read(root.join(format!("{a}.json"))).unwrap(), old);
        assert_eq!(Session::open(root.clone(), Some(a)).lines(), s.lines());
        fs::remove_dir_all(root).unwrap();
    }
    #[test]
    fn partial_temp_files_corrupt_formats_and_failed_writes_do_not_replace_good_chat() {
        let root = root();
        let a = key('a');
        let mut s = Session::open(root.clone(), Some(a.clone()));
        pair(&mut s, "good", "good reply");
        fs::write(root.join(".next-interrupted"), b"partial").unwrap();
        assert_eq!(
            Session::open(root.clone(), Some(a.clone())).lines(),
            s.lines()
        );
        let path = root.join(format!("{a}.json"));
        fs::write(&path, b"{broken").unwrap();
        let mut damaged = Session::open(root.clone(), Some(a.clone()));
        assert!(!damaged.notice().is_empty());
        let t = damaged.begin("new");
        assert!(damaged.finish(t, Some("reply"), Some(&a)).is_err());
        assert_eq!(fs::read(&path).unwrap(), b"{broken");
        damaged.clear().unwrap();
        pair(&mut damaged, "clean", "clean reply");
        fs::remove_file(&path).unwrap();
        fs::create_dir(&path).unwrap();
        let t = damaged.begin("new");
        assert!(damaged.finish(t, Some("reply"), Some(&a)).is_err());
        assert!(path.is_dir());
        fs::remove_dir_all(root).unwrap();
    }
    #[cfg(unix)]
    #[test]
    fn symlink_destination_cannot_overwrite_other_private_content() {
        use std::os::unix::fs::symlink;
        let root = root();
        fs::create_dir_all(&root).unwrap();
        let a = key('a');
        let target = root.join("untouched");
        fs::write(&target, b"keep").unwrap();
        symlink(&target, root.join(format!("{a}.json"))).unwrap();
        let mut s = Session::open(root.clone(), Some(a.clone()));
        let t = s.begin("new");
        assert!(s.finish(t, Some("reply"), Some(&a)).is_err());
        assert!(s.clear().is_err());
        assert_eq!(fs::read(target).unwrap(), b"keep");
        fs::remove_dir_all(root).unwrap();
    }
}
