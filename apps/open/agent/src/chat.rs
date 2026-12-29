//! Pairing-scoped typed chat state. Stable turn IDs make reconnect retries safe.
use serde_json::{json, Value};
use std::io::Write;

pub const PATH: &str = "/data/agent.chat.json";
pub const CACHE_LINES: usize = 80;
const MAX_PENDING: usize = 32;
const MAX_SEEN: usize = 96;

#[derive(Clone)]
pub struct Turn {
    pub id: String,
    pub text: String,
    pub mod_package: Option<String>,
}

#[derive(Clone)]
pub struct Chat {
    pub conversation: String,
    pub timeline: Option<Timeline>,
    pub reset_pending: bool,
    pub pending: Vec<Turn>,
    seen: Vec<String>,
    retired: Vec<String>,
    pub path: Option<String>,
    pub error: String,
}

pub fn mod_package(v: &Value) -> Option<String> {
    let p = v.as_str()?;
    (!p.is_empty() && p.len() <= 23 && p.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-' || b == b'_')).then(|| p.into())
}

fn id() -> String { super::secure::hex(&super::secure::random::<16>()) }
pub fn valid_id(s: &str) -> bool { (s.len() == 32 || s.len() == 36) && s.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') }

impl Chat {
    pub fn new() -> Self {
        Self { conversation: id(), timeline: None, reset_pending: false, pending: Vec::new(), seen: Vec::new(), retired: Vec::new(), path: None, error: String::new() }
    }
    pub fn load(path: &str, pairing: &str) -> (Self, Vec<(bool, String)>) {
        let mut chat = Self::new();
        chat.path = Some(path.into());
        let mut lines = Vec::new();
        if let Ok(raw) = std::fs::read(path) {
            if raw.len() <= 8 * 1024 * 1024 {
                if let Ok(v) = serde_json::from_slice::<Value>(&raw) {
                    if v["version"] == 2 && v["pairing"].as_str() == Some(pairing) && v["conversation"].as_str().is_some_and(valid_id) {
                        chat.conversation = v["conversation"].as_str().unwrap().into();
                        chat.reset_pending = v["reset_pending"] == true;
                        chat.timeline = Timeline::load(&v["timeline"]);
                        chat.error = v["error"].as_str().unwrap_or("").chars().take(160).collect();
                        if let Some(items) = v["pending"].as_array() {
                            for t in items.iter().take(MAX_PENDING) {
                                if let (Some(id), Some(text)) = (t["id"].as_str(), t["text"].as_str()) {
                                    if !t["modPackage"].is_null() && mod_package(&t["modPackage"]).is_none() { continue; }
                                    if valid_id(id) && !text.is_empty() && text.len() <= 4096 {
                                        chat.pending.push(Turn { id: id.into(), text: text.into(), mod_package: mod_package(&t["modPackage"]) });
                                    }
                                }
                            }
                        }
                        if let Some(items) = v["retired"].as_array() {
                            chat.retired = items.iter().filter_map(Value::as_str).filter(|s| valid_id(s)).take(32).map(str::to_string).collect();
                        }
                        if let Some(items) = v["seen"].as_array() {
                            chat.seen = items.iter().filter_map(Value::as_str).filter(|s| s.len() <= 40).take(MAX_SEEN).map(str::to_string).collect();
                        }
                        if let Some(items) = v["lines"].as_array() {
                            for line in items.iter().rev().take(CACHE_LINES).rev() {
                                if let (Some(user), Some(text)) = (line[0].as_bool(), line[1].as_str()) {
                                    if text.len() <= 16384 { lines.push((user, text.into())); }
                                }
                            }
                        }
                    }
                }
            }
        }
        (chat, lines)
    }
    pub fn save(&self, pairing: &str, lines: &[(bool, String)]) -> std::io::Result<()> {
        let Some(path) = &self.path else { return Ok(()) };
        let body = json!({"version":2,"pairing":pairing,"conversation":self.conversation,
            "timeline":self.timeline.as_ref().map(Timeline::json),"reset_pending":self.reset_pending,"pending":self.pending.iter().map(|t|json!({"id":t.id,"text":t.text,"modPackage":t.mod_package})).collect::<Vec<_>>(),
            "seen":self.seen,"retired":self.retired,"lines":lines.iter().rev().take(CACHE_LINES).collect::<Vec<_>>().into_iter().rev().collect::<Vec<_>>(),"error":self.error});
        let next = format!("{path}.next");
        let mut file = std::fs::File::create(&next)?;
        file.write_all(body.to_string().as_bytes())?;
        drop(file);
        std::fs::rename(next, path)?;
        std::fs::File::open(path)?.sync_all()
    }
    pub fn enqueue(&mut self, text: String) -> Result<String, &'static str> {
        if text.is_empty() || text.len() > 4096 { return Err("Message is too long.") }
        if self.pending.len() >= MAX_PENDING { return Err("Too many waiting messages. Connect your Mac before sending more.") }
        let id = id();
        self.remember(format!("{id}:user"));
        self.pending.push(Turn { id: id.clone(), text, mod_package: None });
        Ok(id)
    }
    pub fn known_ids(&self) -> Vec<String> {
        // Ask for missing outcomes only. Replaying a terminal failure after
        // a later successful send would bring back a dismissed error.
        let mut ids: Vec<String> = self.seen.iter()
            .filter_map(|s| s.strip_suffix(":user"))
            .filter(|id| !self.seen(id, false))
            .map(str::to_string).collect();
        for turn in &self.pending { if !ids.contains(&turn.id) { ids.push(turn.id.clone()); } }
        ids.into_iter().rev().take(64).collect()
    }
    pub fn acknowledge(&mut self, id: &str) -> bool {
        let old = self.pending.len();
        self.pending.retain(|t| t.id != id);
        old != self.pending.len()
    }
    pub fn seen(&self, id: &str, user: bool) -> bool { self.seen.contains(&format!("{id}:{}", if user { "user" } else { "agent" })) }
    pub fn remember_transcript(&mut self, id: &str, user: bool) { self.remember(format!("{id}:{}", if user { "user" } else { "agent" })); }
    fn remember(&mut self, key: String) {
        if !self.seen.contains(&key) { self.seen.push(key); }
        if self.seen.len() > MAX_SEEN { self.seen.remove(0); }
    }
    pub fn retire_current(&mut self) {
        self.retired.push(self.conversation.clone());
        if self.retired.len() > 32 { self.retired.remove(0); }
    }
    pub fn retired(&self, scope: &str) -> bool { self.retired.iter().any(|s| s == scope) }
    pub fn reset(&mut self) {
        self.retired.push(self.conversation.clone());
        if self.retired.len() > 32 { self.retired.remove(0); }
        self.conversation = id(); self.pending.clear(); self.seen.clear(); self.error.clear(); self.reset_pending = true;
    }
}

/// A bounded display cache of the Mac's single authoritative timeline.
#[derive(Clone)]
pub struct Timeline {
    pub id: String,
    pub next: usize,
    pub total: usize,
    requested_at: Option<std::time::Instant>,
    pub rows: Vec<(String, bool, String, String)>,
}
impl Timeline {
    fn load(v: &Value) -> Option<Self> {
        let id = v["id"].as_str().filter(|v| valid_id(v))?.to_string();
        let next = v["next"].as_u64()? as usize;
        let rows = v["rows"].as_array()?.iter().rev().take(CACHE_LINES).rev().filter_map(|v| {
            Some((v[0].as_str()?.to_string(), v[1].as_bool()?, v[2].as_str()?.chars().take(6000).collect(), v[3].as_str().unwrap_or("").into()))
        }).collect::<Vec<_>>();
        Some(Self { id, next, total: next, rows, requested_at: None })
    }
    fn json(&self) -> Value { json!({"id":self.id,"next":self.next,"rows":self.rows}) }
    pub fn list(v: &Value) -> Option<(String, usize)> {
        let id = v["current"].as_str().filter(|v| valid_id(v))?;
        let row = v["chats"].as_array()?.iter().find(|r| r["id"] == id)?;
        Some((id.to_string(), row["n"].as_u64()? as usize))
    }
    pub fn new(id: String, total: usize) -> Self {
        Self { id, next: total.saturating_sub(CACHE_LINES), total, rows: Vec::new(), requested_at: None }
    }
    pub fn part(&mut self, v: &Value) -> bool {
        if v["id"].as_str() != Some(&self.id) || v["from"].as_u64() != Some(self.next as u64) { return false }
        let Some(total) = v["n"].as_u64().map(|n| n as usize) else { return false };
        let Some(lines) = v["lines"].as_array() else { return false };
        if lines.len() > total.saturating_sub(self.next) { return false }
        let mut rows = Vec::new();
        for line in lines {
            let (Some(id), Some(user), Some(text)) = (line["lid"].as_str(), line["u"].as_bool(), line["text"].as_str()) else { return false };
            if id.is_empty() || id.len() > 80 || text.len() > 24000 { return false }
            rows.push((id.into(), user, text.into(), line["mid"].as_str().unwrap_or("").into()));
        }
        self.next += rows.len(); self.total = total; self.requested_at = None;
        self.rows.extend(rows);
        if self.rows.len() > CACHE_LINES { self.rows.drain(..self.rows.len() - CACHE_LINES); }
        true
    }
    pub fn lines(&self) -> Vec<(bool, String)> { self.rows.iter().map(|r| (r.1, r.2.clone())).collect() }
    pub fn request(&mut self, force: bool) -> Option<Value> {
        if !force && (self.next >= self.total || self.requested_at.is_some_and(|t| t.elapsed().as_secs() < 5)) { return None }
        self.requested_at = Some(std::time::Instant::now());
        Some(self.need())
    }
    pub fn need(&self) -> Value { json!({"t":"chat_need","id":self.id,"from":self.next}) }
}

#[cfg(test)]
mod tests {
    #[test]
    fn selected_mod_survives_offline_queue_reload() {
        let path = std::env::temp_dir().join(format!("agent-mod-queue-{}", std::process::id()));
        let mut c = super::Chat::new(); c.path = Some(path.to_string_lossy().into());
        c.enqueue("Change Same name: new color".into()).unwrap();
        c.pending.last_mut().unwrap().mod_package = Some("original".into());
        c.enqueue("Ordinary followup".into()).unwrap();
        c.save("pair", &[]).unwrap();
        let (loaded, _) = super::Chat::load(path.to_str().unwrap(), "pair");
        assert_eq!(loaded.pending[0].mod_package.as_deref(), Some("original"));
        assert_eq!(loaded.pending[1].mod_package, None);
        let mut damaged: serde_json::Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        damaged["pending"][0]["modPackage"] = serde_json::json!("../wrong");
        std::fs::write(&path, damaged.to_string()).unwrap();
        let (loaded, _) = super::Chat::load(path.to_str().unwrap(), "pair");
        assert_eq!(loaded.pending.len(), 1, "damaged selection must not become a title-only edit");
        assert_eq!(loaded.pending[0].text, "Ordinary followup");
        std::fs::remove_file(path).unwrap();
        assert!(super::mod_package(&serde_json::json!("../other")).is_none());
    }
    use super::*;
    #[test]
    fn repeated_text_has_distinct_ids_and_queue_does_not_replace() {
        let mut c = Chat::new();
        let first = c.enqueue("hello".into()).unwrap();
        let second = c.enqueue("hello".into()).unwrap();
        assert_ne!(first, second); assert_eq!(c.pending.len(), 2);
        assert!(c.acknowledge(&first)); assert_eq!(c.pending[0].id, second);
        assert!(c.seen(&first, true)); assert!(!c.seen(&first, false));
    }
    #[test]
    fn maximum_bounded_state_roundtrips_with_json_escaping() {
        let path = std::env::temp_dir().join(format!("violet-chat-bound-{}", id()));
        let path = path.to_str().unwrap();
        let (mut c, _) = Chat::load(path, "pair");
        for _ in 0..32 { c.enqueue("\u{1}".repeat(4096)).unwrap(); }
        let lines = vec![(false, "\u{1}".repeat(16384)); 12];
        c.save("pair", &lines).unwrap();
        assert!(std::fs::metadata(path).unwrap().len() < 2 * 1024 * 1024);
        let (loaded, log) = Chat::load(path, "pair");
        assert_eq!(loaded.pending.len(), 32); assert_eq!(log, lines);
        std::fs::remove_file(path).unwrap();
    }
    #[test]
    fn persisted_queue_and_echo_are_bound_to_pairing() {
        let path = std::env::temp_dir().join(format!("violet-chat-{}", id()));
        let path = path.to_str().unwrap();
        let (mut c, _) = Chat::load(path, "pair-a");
        let turn = c.enqueue("safe test".into()).unwrap();
        let lines = vec![(true, "safe test".into()), (false, "reply".into())];
        c.remember_transcript(&turn, false); c.save("pair-a", &lines).unwrap();
        let (loaded, log) = Chat::load(path, "pair-a");
        assert_eq!(loaded.conversation, c.conversation); assert_eq!(loaded.pending[0].id, turn);
        assert!(loaded.seen(&turn, true)); assert!(loaded.seen(&turn, false)); assert_eq!(log, lines);
        let (foreign, log) = Chat::load(path, "pair-b");
        assert!(foreign.pending.is_empty()); assert!(log.is_empty()); assert_ne!(foreign.conversation, c.conversation);
        std::fs::remove_file(path).unwrap();
    }
}
