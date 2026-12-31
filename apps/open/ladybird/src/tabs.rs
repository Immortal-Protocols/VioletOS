//! Multi-tab browser state with bounded memory (only active + 1 most recent
//! background tab retain rendered `Layout` buffers).
use std::collections::HashMap;
use crate::layout::Layout;
use crate::reader::Article;
use crate::url::Url;

pub const MAX_TABS: usize = 12;
/// Retain rendered layout for at most this many tabs (active + 1 recent).
const MAX_CACHED_LAYOUTS: usize = 2;
/// Retain at most this many Back/Forward layout snapshots per tab (instant 0ms Back!).
const MAX_BFCACHE_PER_TAB: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Location {
    Start,
    Web(Url),
}

impl Location {
    pub fn text(&self) -> String {
        match self {
            Location::Start => "about:home".into(),
            Location::Web(u) => u.document(),
        }
    }

    pub fn display_host(&self) -> String {
        match self {
            Location::Start => "Ladybird".into(),
            Location::Web(u) => {
                let h = u.host();
                h.strip_prefix("www.").unwrap_or(h).to_string()
            }
        }
    }

    pub fn same_document(&self, other: &Location) -> bool {
        match (self, other) {
            (Location::Web(a), Location::Web(b)) => a.document() == b.document(),
            (a, b) => a == b,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SecurityKind {
    Internal,
    SecureHttps,
    InsecureHttp,
    Error,
}

#[derive(Clone, Debug)]
pub struct ErrorInfo {
    pub title: String,
    pub url: String,
    pub reason: String,
    pub is_tls: bool,
    /// Offer to open the same address over HTTP: Ladybird chose HTTPS, not the user or a link.
    pub over_http: bool,
}

/// Extracted reader article kept per loaded page.
#[derive(Clone, Debug)]
pub struct ReaderArticle {
    pub host: String,
    pub article: Article,
}

/// Bounded in-memory Back/Forward snapshot so Back/Forward is 0 ms even on
/// `Cache-Control: private/no-cache` sites like GitHub and Wikipedia.
pub struct BfEntry {
    pub location: Location,
    pub title: String,
    pub security: SecurityKind,
    pub layout: Layout,
    pub reader: Option<ReaderArticle>,
    pub blocked_trackers: u32,
}

pub struct Tab {
    pub id: u64,
    pub location: Location,
    pub title: String,
    pub security: SecurityKind,
    pub layout: Option<Layout>,
    pub reader: Option<ReaderArticle>,
    pub reader_mode: bool,
    pub error: Option<ErrorInfo>,
    /// The address was typed without `http://` or `https://`, so HTTPS was Ladybird's choice.
    pub https_first: bool,
    /// Scroll offset in logical pixels (for start page, reader mode, or web page / SCALE).
    pub scroll: f32,
    pub back_stack: Vec<(Location, f32)>,
    pub forward_stack: Vec<(Location, f32)>,
    /// Bounded LRU of rendered layouts for instant Back/Forward restoration.
    pub bfcache: Vec<BfEntry>,
    /// Generation of any in-flight load for this tab.
    pub loading_gen: Option<u64>,
    pub status: String,
    /// Monotonic touch counter for LRU layout eviction across tabs.
    pub last_active: u64,
    /// Per-page blocked tracker count (when available from `@netsec`).
    pub blocked_trackers: u32,
    /// User-edited values for interactive `<input>`/`<textarea>` controls by form index.
    pub form_values: HashMap<usize, String>,
}

impl Tab {
    pub fn new(id: u64, tick: u64) -> Self {
        Self {
            id,
            location: Location::Start,
            title: "Start".into(),
            security: SecurityKind::Internal,
            layout: None,
            reader: None,
            reader_mode: false,
            error: None,
            https_first: false,
            scroll: 0.0,
            back_stack: Vec::new(),
            forward_stack: Vec::new(),
            bfcache: Vec::new(),
            loading_gen: None,
            status: String::new(),
            last_active: tick,
            blocked_trackers: 0,
            form_values: HashMap::new(),
        }
    }

    /// Snapshot the current rendered web page into this tab's bounded BFCache.
    pub fn save_current_to_bfcache(&mut self) {
        if self.location == Location::Start || self.error.is_some() {
            return;
        }
        let Some(layout) = self.layout.take() else {
            return;
        };
        let entry = BfEntry {
            location: self.location.clone(),
            title: self.title.clone(),
            security: self.security,
            layout,
            reader: self.reader.clone(),
            blocked_trackers: self.blocked_trackers,
        };
        self.bfcache.retain(|e| !e.location.same_document(&entry.location));
        self.bfcache.push(entry);
        while self.bfcache.len() > MAX_BFCACHE_PER_TAB {
            self.bfcache.remove(0);
        }
    }

    /// Pop a matching BFCache snapshot for `target` if present.
    pub fn take_bfcache(&mut self, target: &Location) -> Option<BfEntry> {
        let idx = self.bfcache.iter().rposition(|e| e.location.same_document(target))?;
        Some(self.bfcache.remove(idx))
    }

    pub fn label(&self) -> String {
        if self.location == Location::Start {
            "Start Page".into()
        } else if !self.title.trim().is_empty() {
            self.title.trim().to_string()
        } else {
            self.location.display_host()
        }
    }

    pub fn subtitle(&self) -> String {
        match &self.location {
            Location::Start => "about:home".into(),
            Location::Web(u) => {
                let path = if u.path == "/" { "" } else { &u.path };
                format!("{}{}", u.authority, path)
            }
        }
    }

    pub fn can_back(&self) -> bool {
        !self.back_stack.is_empty()
    }

    pub fn can_forward(&self) -> bool {
        !self.forward_stack.is_empty()
    }
}

pub struct TabManager {
    pub tabs: Vec<Tab>,
    pub active: usize,
    next_id: u64,
    tick: u64,
}

impl TabManager {
    pub fn new() -> Self {
        Self {
            tabs: vec![Tab::new(1, 1)],
            active: 0,
            next_id: 2,
            tick: 2,
        }
    }

    pub fn current(&self) -> &Tab {
        &self.tabs[self.active]
    }

    pub fn current_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.active]
    }

    pub fn by_id_mut(&mut self, id: u64) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|t| t.id == id)
    }

    pub fn add_tab(&mut self, switch: bool) -> u64 {
        if self.tabs.len() >= MAX_TABS {
            // Evict oldest non-active tab if full.
            if let Some((idx, _)) = self
                .tabs
                .iter()
                .enumerate()
                .filter(|(i, _)| *i != self.active)
                .min_by_key(|(_, t)| t.last_active)
            {
                self.tabs.remove(idx);
                if idx < self.active {
                    self.active -= 1;
                }
            }
        }
        let id = self.next_id;
        self.next_id += 1;
        self.tick += 1;
        self.tabs.push(Tab::new(id, self.tick));
        if switch {
            self.active = self.tabs.len() - 1;
            self.evict_old_layouts();
        }
        id
    }

    pub fn switch_to(&mut self, idx: usize) -> bool {
        if idx >= self.tabs.len() || idx == self.active {
            return false;
        }
        self.active = idx;
        self.tick += 1;
        self.tabs[self.active].last_active = self.tick;
        self.evict_old_layouts();
        true
    }

    pub fn close_tab(&mut self, idx: usize) -> bool {
        if idx >= self.tabs.len() {
            return false;
        }
        if self.tabs.len() == 1 {
            // Reset the last tab to Start Page rather than closing the browser.
            let id = self.next_id;
            self.next_id += 1;
            self.tick += 1;
            self.tabs[0] = Tab::new(id, self.tick);
            self.active = 0;
            return true;
        }
        self.tabs.remove(idx);
        if self.active >= self.tabs.len() {
            self.active = self.tabs.len() - 1;
        } else if idx < self.active {
            self.active -= 1;
        }
        self.tick += 1;
        self.tabs[self.active].last_active = self.tick;
        self.evict_old_layouts();
        true
    }

    /// Cap memory: drop `Layout` on background tabs beyond `MAX_CACHED_LAYOUTS`.
    pub fn evict_old_layouts(&mut self) {
        let mut with_layout: Vec<(usize, u64)> = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(i, t)| *i != self.active && t.layout.is_some())
            .map(|(i, t)| (i, t.last_active))
            .collect();
        // Keep active tab + (MAX_CACHED_LAYOUTS - 1) most recent background tabs.
        let keep_bg = MAX_CACHED_LAYOUTS.saturating_sub(1);
        if with_layout.len() <= keep_bg {
            return;
        }
        with_layout.sort_by_key(|&(_, tick)| tick);
        let drop_count = with_layout.len() - keep_bg;
        for (idx, _) in with_layout.into_iter().take(drop_count) {
            self.tabs[idx].layout = None;
            self.tabs[idx].bfcache.clear();
        }
    }

    /// Release all BFCache entries and non-active tab layouts under memory pressure.
    pub fn clear_memory_caches(&mut self) {
        for (i, tab) in self.tabs.iter_mut().enumerate() {
            tab.bfcache.clear();
            if i != self.active {
                tab.layout = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dummy_layout() -> Layout {
        Layout {
            height: 100,
            ..Layout::default()
        }
    }

    #[test]
    fn evicts_oldest_background_tab_layouts() {
        let mut mgr = TabManager::new();
        mgr.current_mut().layout = Some(dummy_layout());
        mgr.add_tab(true);
        mgr.current_mut().layout = Some(dummy_layout());
        mgr.add_tab(true);
        mgr.current_mut().layout = Some(dummy_layout());
        mgr.evict_old_layouts();
        assert!(mgr.tabs[0].layout.is_none(), "oldest background tab evicted");
        assert!(mgr.tabs[1].layout.is_some(), "most recent background tab kept");
        assert!(mgr.tabs[2].layout.is_some(), "active tab kept");
    }

    #[test]
    fn bfcache_retains_two_most_recent_pages_and_evicts_on_low_memory() {
        let mut mgr = TabManager::new();
        let u1 = Location::Web(Url::parse("https://a.example/1").unwrap());
        let u2 = Location::Web(Url::parse("https://b.example/2").unwrap());
        let u3 = Location::Web(Url::parse("https://c.example/3").unwrap());
        for (u, t) in [(&u1, "A"), (&u2, "B"), (&u3, "C")] {
            let tab = mgr.current_mut();
            tab.location = u.clone();
            tab.title = t.into();
            tab.layout = Some(dummy_layout());
            tab.save_current_to_bfcache();
        }
        assert!(mgr.current_mut().take_bfcache(&u1).is_none(), "oldest evicted beyond cap 2");
        let b = mgr.current_mut().take_bfcache(&u2).expect("u2 in bfcache");
        assert_eq!(b.title, "B");
        mgr.clear_memory_caches();
        assert!(mgr.current_mut().take_bfcache(&u3).is_none(), "cleared on low memory");
    }
}
