//! Semantic UI Tree (`violet.ui_tree.v1`) metadata publisher for Faceplate apps.
//!
//! Apps call `publish(app, &snapshot)` when layout or scroll settles (never per-frame).
//! The Open Runtime aggregates `/tmp/.ui-tree-<app>.json` with live compositor/lock/foreground
//! state in `/dev/violet/sys` (`ui-tree`) and exposes it identically over Emulator VSHM and
//! Physical Device PhoneLink/USB.
use crate::{Color, Rect};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::fmt::Write as _;

/// Maximum serialized JSON size accepted by runtime `ui-tree` aggregation.
pub const MAX_TREE_BYTES: usize = 16 * 1024;

struct RecorderState {
    app: String,
    elements: Vec<UiElement>,
    counts: HashMap<String, usize>,
    used: HashSet<String>,
    clip: Option<Rect>,
}

thread_local! {
    static RECORDING: Cell<bool> = const { Cell::new(false) };
    static SUPPRESSED: Cell<u32> = const { Cell::new(0) };
    static RECORDER: RefCell<Option<RecorderState>> = const { RefCell::new(None) };
    static PUBLISH_CACHE: RefCell<Option<HashMap<String, String>>> = const { RefCell::new(None) };
}

struct ClipGuard(Option<Rect>);

impl Drop for ClipGuard {
    fn drop(&mut self) {
        RECORDER.with(|slot| {
            if let Some(state) = slot.borrow_mut().as_mut() {
                state.clip = self.0;
            }
        });
    }
}

struct SuppressGuard;

impl Drop for SuppressGuard {
    fn drop(&mut self) {
        SUPPRESSED.with(|s| s.set(s.get().saturating_sub(1)));
    }
}

/// Begin a thread-local semantic UI recording pass for `app`.
/// No-op while inside [`suppress`].
pub fn begin(app: impl AsRef<str>) {
    if SUPPRESSED.with(Cell::get) > 0 {
        return;
    }
    let app = app.as_ref();
    RECORDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        match borrow.as_mut() {
            Some(state) => {
                state.app.clear();
                state.app.push_str(app);
                state.elements.clear();
                state.counts.clear();
                state.used.clear();
                state.clip = None;
            }
            None => {
                *borrow = Some(RecorderState {
                    app: app.to_string(),
                    elements: Vec::with_capacity(32),
                    counts: HashMap::with_capacity(32),
                    used: HashSet::with_capacity(32),
                    clip: None,
                });
            }
        }
    });
    RECORDING.with(|flag| flag.set(true));
}

/// Returns `true` when a semantic UI recording pass is active on this thread and not suppressed.
/// Allocates nothing.
#[inline]
pub fn is_recording() -> bool {
    RECORDING.with(Cell::get) && SUPPRESSED.with(Cell::get) == 0
}

/// Run `f` with semantic recording and publishing temporarily suppressed (e.g. off-screen
/// swipe-back snapshots or dimmed backgrounds behind a modal sheet).
pub fn suppress<R>(f: impl FnOnce() -> R) -> R {
    SUPPRESSED.with(|s| s.set(s.get() + 1));
    let _guard = SuppressGuard;
    f()
}

/// Intersect subsequent logical/clipped recordings during `f` with `clip` (device pixels).
/// Allocates nothing when not recording.
pub fn with_clip<R>(clip: Rect, f: impl FnOnce() -> R) -> R {
    if !is_recording() {
        return f();
    }
    let prev = RECORDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let state = borrow.as_mut()?;
        let prev = state.clip;
        state.clip = Some(match prev {
            Some(existing) => existing.intersect(clip),
            None => clip,
        });
        Some(prev)
    });
    let _guard = prev.map(ClipGuard);
    f()
}

fn slug(s: &str) -> String {
    let mut out = String::with_capacity(s.len().min(48));
    let mut prev_sep = false;
    for ch in s.chars() {
        if ch.is_ascii_alphanumeric() {
            out.push(ch.to_ascii_lowercase());
            prev_sep = false;
        } else if !out.is_empty() && !prev_sep {
            out.push('_');
            prev_sep = true;
        }
        if out.len() >= 48 {
            break;
        }
    }
    while out.ends_with('_') {
        out.pop();
    }
    out
}

fn normalize_base_id(id: &str, role: &str, label: &str) -> String {
    let trimmed = id.trim();
    if !trimmed.is_empty() {
        return trimmed.to_string();
    }
    let r = slug(role);
    let l = slug(label);
    match (r.is_empty(), l.is_empty()) {
        (false, false) => format!("{r}.{l}"),
        (false, true) => r,
        (true, false) => l,
        (true, true) => String::from("element"),
    }
}

fn unique_id(state: &mut RecorderState, base: String) -> String {
    let count = state.counts.entry(base.clone()).or_insert(0);
    *count += 1;
    if *count == 1 && !state.used.contains(&base) {
        state.used.insert(base.clone());
        return base;
    }
    let mut n = (*count).max(2);
    loop {
        let candidate = format!("{base}#{n}");
        if state.used.insert(candidate.clone()) {
            *count = n;
            return candidate;
        }
        n += 1;
    }
}

/// Record a semantic element into the active frame. Normalizes empty IDs from `role` + `label`
/// and deterministically deduplicates duplicate IDs (`#2`, `#3`, ...). Allocates nothing when
/// not recording.
pub fn record(mut el: UiElement) {
    if !is_recording() {
        return;
    }
    RECORDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let Some(state) = borrow.as_mut() else {
            return;
        };
        let base = normalize_base_id(&el.id, &el.role, &el.label);
        el.id = unique_id(state, base);
        state.elements.push(el);
    });
}

fn apply_semantic_clip(r: Rect, extra_clip: Option<Rect>) -> (Rect, bool) {
    let mut clip = extra_clip;
    RECORDER.with(|slot| {
        if let Some(sc) = slot.borrow().as_ref().and_then(|s| s.clip) {
            clip = Some(match clip {
                Some(c) => c.intersect(sc),
                None => sc,
            });
        }
    });
    match clip {
        Some(c) => {
            let vis = r.intersect(c);
            if vis.is_empty() {
                (r, false)
            } else {
                (vis, true)
            }
        }
        None => (r, true),
    }
}

/// Record a semantic element given logical Faceplate coordinates `(x, y, w, h)`.
/// Allocates nothing when not recording.
#[allow(clippy::too_many_arguments)]
pub fn record_logical(
    id: &str,
    role: &str,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    value: Option<&str>,
) {
    if !is_recording() {
        return;
    }
    let r = super::bounds(x, y, w, h);
    let (rect, inside_clip) = apply_semantic_clip(r, None);
    let mut el = UiElement::from_rect(id, role, label, rect);
    if !inside_clip {
        el.visible = false;
    }
    if let Some(v) = value {
        el.value = Some(v.to_string());
    }
    record(el);
}

/// Record a semantic element given logical coordinates `(x, y, w, h)` clipped against a device-pixel
/// canvas clip `clip` (and any active [`with_clip`] viewport). Allocates nothing when not recording.
#[allow(clippy::too_many_arguments)]
pub fn record_logical_clipped(
    clip: Rect,
    id: &str,
    role: &str,
    label: &str,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    value: Option<&str>,
) {
    if !is_recording() {
        return;
    }
    let r = super::bounds(x, y, w, h);
    let (rect, inside_clip) = apply_semantic_clip(r, Some(clip));
    let mut el = UiElement::from_rect(id, role, label, rect);
    if !inside_clip {
        el.visible = false;
    }
    if let Some(v) = value {
        el.value = Some(v.to_string());
    }
    record(el);
}

/// Finish the active recording session on this thread and return the captured snapshot.
/// Returns `None` without allocating if no recording session is active (or while suppressed).
pub fn finish(scroll_y: i32, editing: bool, searching: bool) -> Option<UiTreeSnapshot> {
    if SUPPRESSED.with(Cell::get) > 0 {
        return None;
    }
    let was_recording = RECORDING.with(|flag| flag.replace(false));
    if !was_recording {
        return None;
    }
    RECORDER.with(|slot| {
        let mut borrow = slot.borrow_mut();
        let state = borrow.as_mut()?;
        state.counts.clear();
        state.used.clear();
        state.clip = None;
        Some(UiTreeSnapshot {
            app: std::mem::take(&mut state.app),
            scroll_y,
            editing,
            searching,
            elements: std::mem::take(&mut state.elements),
        })
    })
}

/// Finish the active recording session and best-effort publish it to `/tmp/.ui-tree-<app>.json`.
/// Deduplicates unchanged consecutive frames via [`publish`] and never panics when `/tmp` is
/// unavailable.
pub fn finish_and_publish(scroll_y: i32, editing: bool, searching: bool) {
    if let Some(snap) = finish(scroll_y, editing, searching) {
        let _ = publish(&snap);
    }
}

/// Clear the thread-local per-app publish deduplication cache (for tests).
pub fn reset_publish_cache() {
    PUBLISH_CACHE.with(|slot| {
        if let Some(cache) = slot.borrow_mut().as_mut() {
            cache.clear();
        }
    });
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UiElement {
    pub id: String,
    pub role: String,
    pub package: Option<String>,
    pub label: String,
    /// Screen-space device pixels: `[x, y, w, h]` in `720x1600` coordinates.
    pub rect: [i32; 4],
    pub visible: bool,
    pub running: bool,
    pub lead: bool,
    pub color: Option<Color>,
    pub value: Option<String>,
}

impl UiElement {
    pub fn from_rect(id: impl Into<String>, role: impl Into<String>, label: impl Into<String>, r: Rect) -> Self {
        let w = r.width().max(0);
        let h = r.height().max(0);
        let visible = w > 0 && h > 0 && r.x1 > 0 && r.x0 < crate::W as i32 && r.y1 > 0 && r.y0 < crate::H as i32;
        Self {
            id: id.into(),
            role: role.into(),
            package: None,
            label: label.into(),
            rect: [r.x0, r.y0, w, h],
            visible,
            running: false,
            lead: false,
            color: None,
            value: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct UiTreeSnapshot {
    pub app: String,
    pub scroll_y: i32,
    pub editing: bool,
    pub searching: bool,
    pub elements: Vec<UiElement>,
}

/// Path for an app's semantic UI tree file in `/tmp`.
pub fn path_for(app: &str) -> String {
    format!("/tmp/.ui-tree-{app}.json")
}

fn push_escaped(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Serialize a snapshot into compact `violet.ui_tree.v1` JSON without serde dependency.
pub fn to_json(snap: &UiTreeSnapshot) -> String {
    let mut out = String::with_capacity(256 + snap.elements.len() * 128);
    out.push_str("{\"schema\":\"violet.ui_tree.v1\",\"app\":");
    push_escaped(&mut out, &snap.app);
    let _ = write!(
        &mut out,
        ",\"screen\":[{},{}],\"scroll_y\":{},\"editing\":{},\"searching\":{},\"elements\":[",
        crate::W,
        crate::H,
        snap.scroll_y,
        snap.editing,
        snap.searching,
    );
    for (idx, el) in snap.elements.iter().enumerate() {
        if out.len() > MAX_TREE_BYTES - 256 {
            break;
        }
        if idx > 0 {
            out.push(',');
        }
        out.push_str("{\"id\":");
        push_escaped(&mut out, &el.id);
        out.push_str(",\"role\":");
        push_escaped(&mut out, &el.role);
        if let Some(pkg) = &el.package {
            out.push_str(",\"package\":");
            push_escaped(&mut out, pkg);
        }
        out.push_str(",\"label\":");
        push_escaped(&mut out, &el.label);
        let _ = write!(
            &mut out,
            ",\"rect\":[{},{},{},{}],\"visible\":{},\"running\":{},\"lead\":{}",
            el.rect[0], el.rect[1], el.rect[2], el.rect[3], el.visible, el.running, el.lead
        );
        if let Some(c) = el.color {
            let r = (c >> 16) & 0xff;
            let g = (c >> 8) & 0xff;
            let b = c & 0xff;
            let _ = write!(&mut out, ",\"color\":\"#{r:02X}{g:02X}{b:02X}\"");
        }
        if let Some(v) = &el.value {
            out.push_str(",\"value\":");
            push_escaped(&mut out, v);
        }
        out.push('}');
    }
    out.push_str("]}");
    out
}

/// Publish `snap` to `/tmp/.ui-tree-<app>.json`. Best-effort; never panics.
/// Skips `std::fs::write` when the serialized JSON for `snap.app` is identical to the last
/// successfully published snapshot on this thread.
pub fn publish(snap: &UiTreeSnapshot) -> std::io::Result<()> {
    if snap.app.is_empty()
        || !snap
            .app
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(std::io::Error::other("invalid app name"));
    }
    let json = to_json(snap);
    let unchanged = PUBLISH_CACHE.with(|slot| {
        slot.borrow()
            .as_ref()
            .and_then(|cache| cache.get(&snap.app))
            .is_some_and(|prev| prev == &json)
    });
    if unchanged {
        return Ok(());
    }
    std::fs::write(path_for(&snap.app), &json)?;
    PUBLISH_CACHE.with(|slot| {
        slot.borrow_mut()
            .get_or_insert_with(HashMap::new)
            .insert(snap.app.clone(), json);
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn serializes_compact_ui_tree_json() {
        let mut el = UiElement::from_rect("tile.music", "app_tile", "Music", Rect::new(24, 140, 352, 468));
        el.package = Some("music".into());
        el.color = Some(0xfff7_d94c);
        let snap = UiTreeSnapshot {
            app: "home".into(),
            scroll_y: 0,
            editing: false,
            searching: false,
            elements: vec![el],
        };
        let s = to_json(&snap);
        assert!(s.contains("\"schema\":\"violet.ui_tree.v1\""));
        assert!(s.contains("\"id\":\"tile.music\""));
        assert!(s.contains("\"package\":\"music\""));
        assert!(s.contains("\"rect\":[24,140,328,328]"));
        assert!(s.contains("\"visible\":true"));
        assert!(s.contains("\"color\":\"#F7D94C\""));
    }

    #[test]
    fn recorder_lifecycle_and_idle_noop() {
        assert!(!is_recording());
        assert_eq!(finish(0, false, false), None);
        // Recording while idle is a safe no-op.
        record_logical("ignored", "button", "Ignored", 10.0, 20.0, 100.0, 40.0, None);
        assert!(!is_recording());
        assert_eq!(finish(0, false, false), None);

        begin("settings");
        assert!(is_recording());
        record_logical("nav.back", "button", "Back", 12.0, 44.0, 32.0, 32.0, None);
        record_logical("", "switch", "Wi-Fi", 12.0, 120.0, 336.0, 64.0, Some("on"));
        let snap = finish(48, true, false).expect("snapshot");
        assert!(!is_recording());
        assert_eq!(finish(0, false, false), None, "finish resets active state");
        assert_eq!(snap.app, "settings");
        assert_eq!(snap.scroll_y, 48);
        assert!(snap.editing);
        assert!(!snap.searching);
        assert_eq!(snap.elements.len(), 2);
        assert_eq!(snap.elements[0].id, "nav.back");
        assert_eq!(snap.elements[0].rect, [24, 88, 64, 64]);
        assert!(snap.elements[0].visible);
        assert_eq!(snap.elements[1].id, "switch.wi_fi");
        assert_eq!(snap.elements[1].value.as_deref(), Some("on"));
        assert_eq!(snap.elements[1].rect, [24, 240, 672, 128]);
    }

    #[test]
    fn normalizes_empty_ids_and_deduplicates_deterministically() {
        begin("demo");
        record_logical("", "row", "Wi-Fi", 12.0, 100.0, 336.0, 56.0, None);
        record_logical("   ", "row", "Wi-Fi", 12.0, 160.0, 336.0, 56.0, None);
        record_logical("", "row", "Wi-Fi", 12.0, 220.0, 336.0, 56.0, None);
        // Explicit collision with a generated suffix also resolves deterministically.
        record_logical("btn", "button", "Go", 12.0, 300.0, 100.0, 48.0, None);
        record_logical("btn#2", "button", "Go", 12.0, 360.0, 100.0, 48.0, None);
        record_logical("btn", "button", "Go", 12.0, 420.0, 100.0, 48.0, None);
        // Empty role and label fall back to "element".
        record_logical("", "", "", 12.0, 480.0, 40.0, 40.0, None);
        record_logical("", "", "", 60.0, 480.0, 40.0, 40.0, None);
        let snap = finish(0, false, false).unwrap();
        let ids: Vec<&str> = snap.elements.iter().map(|e| e.id.as_str()).collect();
        assert_eq!(
            ids,
            [
                "row.wi_fi",
                "row.wi_fi#2",
                "row.wi_fi#3",
                "btn",
                "btn#2",
                "btn#3",
                "element",
                "element#2",
            ]
        );
    }

    #[test]
    fn suppress_and_with_clip_preserve_recording_state() {
        begin("settings");
        suppress(|| {
            assert!(!is_recording());
            record_logical("bg.row", "row", "Behind scrim", 12.0, 100.0, 336.0, 64.0, None);
            // Nested begin/finish inside suppress are no-ops and do not clobber outer session.
            begin("other");
            assert_eq!(finish(0, false, false), None);
        });
        assert!(is_recording());
        with_clip(Rect::new(0, 200, 720, 600), || {
            record_logical("in_view", "row", "Visible", 12.0, 150.0, 336.0, 64.0, None);
            record_logical("below_view", "row", "Hidden", 12.0, 350.0, 336.0, 64.0, None);
        });
        record_logical("foot", "button", "Add", 12.0, 720.0, 336.0, 63.0, None);
        let snap = finish(0, false, false).unwrap();
        assert_eq!(snap.app, "settings");
        assert_eq!(snap.elements.len(), 3);
        assert_eq!(snap.elements[0].id, "in_view");
        assert!(snap.elements[0].visible);
        assert_eq!(snap.elements[1].id, "below_view");
        assert!(!snap.elements[1].visible);
        assert_eq!(snap.elements[2].id, "foot");
        assert!(snap.elements[2].visible);
    }

    #[test]
    fn publish_caches_unchanged_frames_and_resets_cleanly() {
        let app = format!("test_cache_{}", std::process::id());
        let path = path_for(&app);
        let _ = std::fs::remove_file(&path);
        reset_publish_cache();

        let snap = UiTreeSnapshot {
            app: app.clone(),
            scroll_y: 0,
            editing: false,
            searching: false,
            elements: vec![UiElement::from_rect("btn.ok", "button", "OK", Rect::new(24, 100, 224, 196))],
        };
        let expected = to_json(&snap);

        publish(&snap).expect("first publish writes file");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected);

        // Overwrite the file externally; an unchanged second publish must skip std::fs::write.
        std::fs::write(&path, "sentinel-unchanged").unwrap();
        publish(&snap).expect("second unchanged publish succeeds");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "sentinel-unchanged");

        // Changing any field invalidates the cache entry and writes again.
        let mut changed = snap.clone();
        changed.scroll_y = 24;
        publish(&changed).expect("changed publish writes file");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), to_json(&changed));

        // Resetting the cache forces the next publish to write even if content is identical.
        std::fs::write(&path, "sentinel-after-reset").unwrap();
        reset_publish_cache();
        publish(&changed).expect("publish after reset writes file");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), to_json(&changed));

        // Invalid app names fail cleanly without panicking.
        let bad = UiTreeSnapshot { app: "../escape".into(), ..changed };
        assert!(publish(&bad).is_err());

        let _ = std::fs::remove_file(&path);
        reset_publish_cache();
    }
}
