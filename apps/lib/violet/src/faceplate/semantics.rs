//! Semantic UI Tree (`violet.ui_tree.v1`) metadata publisher for Faceplate apps.
//!
//! Apps call `publish(app, &snapshot)` when layout or scroll settles (never per-frame).
//! The Open Runtime aggregates `/tmp/.ui-tree-<app>.json` with live compositor/lock/foreground
//! state in `/dev/violet/sys` (`ui-tree`) and exposes it identically over Emulator VSHM and
//! Physical Device PhoneLink/USB.
use crate::{Color, Rect};
use std::fmt::Write as _;

/// Maximum serialized JSON size accepted by runtime `ui-tree` aggregation.
pub const MAX_TREE_BYTES: usize = 16 * 1024;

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
    std::fs::write(path_for(&snap.app), json)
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
}
