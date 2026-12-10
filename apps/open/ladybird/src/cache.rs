#![allow(dead_code)]
//! Bounded in-memory LRU resource cache for pages, stylesheets, and raw images.
//!
//! Keeps Back/Forward navigation and repeat stylesheet/image loads instant while
//! enforcing a strict total memory budget (6 MiB default) so RAM stays light on
//! VioletOS handsets.
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use crate::url::Url;

/// Total in-memory cache budget across all cached pages, stylesheets, and images.
pub const DEFAULT_MAX_BYTES: usize = 6 << 20; // 6 MiB
/// Maximum size of a single cached item so one huge resource cannot evict everything.
pub const MAX_ENTRY_BYTES: usize = 2 << 20; // 2 MiB
/// Maximum number of cached items regardless of byte size.
pub const MAX_ENTRIES: usize = 128;

const DEFAULT_PAGE_TTL: Duration = Duration::from_secs(5 * 60);
const DEFAULT_SUBRESOURCE_TTL: Duration = Duration::from_secs(15 * 60);
const MAX_TTL: Duration = Duration::from_secs(30 * 60);

#[derive(Clone, Debug)]
pub struct CachedResource {
    pub final_url: Url,
    pub status: u16,
    pub content_type: String,
    pub body: Vec<u8>,
    pub downgraded: bool,
}

struct Slot {
    key: String,
    resource: CachedResource,
    bytes: usize,
    expires_at: Instant,
}

pub struct ResourceCache {
    entries: Vec<Slot>,
    total_bytes: usize,
    max_bytes: usize,
}

impl ResourceCache {
    pub fn new(max_bytes: usize) -> Self {
        Self {
            entries: Vec::new(),
            total_bytes: 0,
            max_bytes,
        }
    }

    pub fn get(&mut self, key: &str) -> Option<CachedResource> {
        let now = Instant::now();
        let idx = self.entries.iter().position(|s| s.key == key)?;
        if self.entries[idx].expires_at <= now {
            let removed = self.entries.remove(idx);
            self.total_bytes = self.total_bytes.saturating_sub(removed.bytes);
            return None;
        }
        let slot = self.entries.remove(idx);
        let res = slot.resource.clone();
        self.entries.push(slot);
        Some(res)
    }

    pub fn put(&mut self, key: String, resource: CachedResource, ttl: Duration) {
        if ttl.is_zero() || self.max_bytes == 0 {
            return;
        }
        let bytes = estimate_bytes(&key, &resource);
        let entry_cap = MAX_ENTRY_BYTES.min(self.max_bytes);
        if bytes > entry_cap {
            return;
        }
        // Remove existing entry for the same key first.
        if let Some(idx) = self.entries.iter().position(|s| s.key == key) {
            let old = self.entries.remove(idx);
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        // Evict expired entries first, then LRU until budget & entry cap fit.
        let now = Instant::now();
        let mut i = 0;
        while i < self.entries.len() {
            if self.entries[i].expires_at <= now {
                let old = self.entries.remove(i);
                self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
            } else {
                i += 1;
            }
        }
        while !self.entries.is_empty()
            && (self.total_bytes + bytes > self.max_bytes || self.entries.len() >= MAX_ENTRIES)
        {
            let old = self.entries.remove(0);
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        if self.total_bytes + bytes > self.max_bytes {
            return;
        }
        self.total_bytes += bytes;
        self.entries.push(Slot {
            key,
            resource,
            bytes,
            expires_at: now + ttl.min(MAX_TTL),
        });
    }

    pub fn clear(&mut self) {
        self.entries.clear();
        self.total_bytes = 0;
    }

    pub fn bytes(&self) -> usize {
        self.total_bytes
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

fn estimate_bytes(key: &str, r: &CachedResource) -> usize {
    key.len()
        + r.final_url.authority.len()
        + r.final_url.path.len()
        + r.content_type.len()
        + r.body.len()
        + 128
}

/// Determine whether a response may be stored in the in-memory cache and for how long.
/// Respects `Cache-Control: no-store`, `no-cache`, `max-age=0`, and `Pragma: no-cache`.
pub fn cache_ttl(status: u16, headers: &[(String, String)], is_subresource: bool) -> Option<Duration> {
    if status != 200 {
        return None;
    }
    let mut max_age: Option<u64> = None;
    for (k, v) in headers {
        if k.eq_ignore_ascii_case("pragma") && v.to_ascii_lowercase().contains("no-cache") {
            return None;
        }
        if k.eq_ignore_ascii_case("cache-control") {
            for directive in v.split(',') {
                let d = directive.trim().to_ascii_lowercase();
                if d == "no-store" || d == "no-cache" {
                    return None;
                }
                if !is_subresource && d == "private" {
                    // Private HTML pages (e.g. logged-in views) shouldn't be cached long-term.
                    return None;
                }
                if let Some(secs) = d.strip_prefix("max-age=") {
                    if let Ok(n) = secs.trim_matches('"').parse::<u64>() {
                        if n == 0 {
                            return None;
                        }
                        max_age = Some(n);
                    }
                }
            }
        }
    }
    let default_ttl = if is_subresource {
        DEFAULT_SUBRESOURCE_TTL
    } else {
        DEFAULT_PAGE_TTL
    };
    Some(match max_age {
        Some(secs) => Duration::from_secs(secs).min(MAX_TTL),
        None => default_ttl,
    })
}

fn global_cache() -> &'static Mutex<ResourceCache> {
    static CACHE: OnceLock<Mutex<ResourceCache>> = OnceLock::new();
    CACHE.get_or_init(|| Mutex::new(ResourceCache::new(DEFAULT_MAX_BYTES)))
}

pub fn get(key: &str) -> Option<CachedResource> {
    global_cache().lock().unwrap_or_else(|e| e.into_inner()).get(key)
}

pub fn put(key: String, resource: CachedResource, ttl: Duration) {
    global_cache()
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .put(key, resource, ttl);
}

pub fn clear() {
    global_cache().lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub fn bytes() -> usize {
    global_cache().lock().unwrap_or_else(|e| e.into_inner()).bytes()
}

pub fn len() -> usize {
    global_cache().lock().unwrap_or_else(|e| e.into_inner()).len()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_res(size: usize, url: &str) -> CachedResource {
        CachedResource {
            final_url: Url::parse(url).unwrap(),
            status: 200,
            content_type: "text/html".into(),
            body: vec![b'a'; size],
            downgraded: false,
        }
    }

    #[test]
    fn enforces_byte_budget_and_lru_eviction() {
        let mut cache = ResourceCache::new(1024);
        cache.put("a".into(), sample_res(300, "https://example.com/a"), Duration::from_secs(60));
        cache.put("b".into(), sample_res(300, "https://example.com/b"), Duration::from_secs(60));
        assert_eq!(cache.len(), 2);
        // Touch "a" so "b" becomes LRU.
        assert!(cache.get("a").is_some());
        cache.put("c".into(), sample_res(350, "https://example.com/c"), Duration::from_secs(60));
        assert!(cache.bytes() <= 1024);
        assert!(cache.get("a").is_some());
        assert!(cache.get("b").is_none());
        assert!(cache.get("c").is_some());

        cache.clear();
        assert_eq!(cache.len(), 0);
        assert_eq!(cache.bytes(), 0);
    }

    #[test]
    fn respects_cache_control_directives() {
        assert!(cache_ttl(200, &[], false).is_some());
        assert!(cache_ttl(404, &[], false).is_none());
        assert!(cache_ttl(200, &[("Cache-Control".into(), "no-store".into())], true).is_none());
        assert!(cache_ttl(200, &[("Cache-Control".into(), "max-age=0".into())], true).is_none());
        assert!(cache_ttl(200, &[("Cache-Control".into(), "private".into())], false).is_none());
        assert!(cache_ttl(200, &[("Cache-Control".into(), "private".into())], true).is_some());
        assert_eq!(
            cache_ttl(200, &[("Cache-Control".into(), "public, max-age=120".into())], false),
            Some(Duration::from_secs(120))
        );
    }
}
