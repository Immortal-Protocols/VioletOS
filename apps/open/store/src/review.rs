//! One review for Get, Update, a pinned version or a pasted repository.
//! Its source is the worker's selected download, independent of the page
//! that happens to be visible when the download finishes.
use super::*;
use github::permissions::Review;

#[derive(Clone, Copy, PartialEq)]
enum Action { Cancel, Install }

pub struct Sheet {
    details: Review,
    approve: Sender<()>,
    list: fp::scroll::Scroller,
    pressed: Option<Action>,
    drawn: bool,
}

fn deck() -> (f32, f32) {
    (H - screen().safe_bottom - Store::key_h(), (FULL - layout::SEAM) / 2.0)
}

fn hit(x: f32, y: f32) -> Option<Action> {
    let (top, width) = deck();
    if !(top..top + Store::key_h()).contains(&y) { return None; }
    let x = x - layout::MARGIN;
    if (0.0..width).contains(&x) { Some(Action::Cancel) }
    else if (width + layout::SEAM..FULL).contains(&x) { Some(Action::Install) }
    else { None }
}

impl Sheet {
    pub fn new(details: Review, approve: Sender<()>) -> Self {
        Self { details, approve, list: fp::scroll::Scroller::new(1.0, 0.0), pressed: None, drawn: false }
    }

    pub fn advance(&mut self, now: Instant) -> bool {
        self.list.step(now)
    }

    /// Return true to dismiss. A scroll or a touch already down when the
    /// sheet arrived cannot approve a download.
    pub fn touch(&mut self, kind: u16, px: i32, py: i32, stamp: u64) -> bool {
        if !self.drawn { return false; }
        let (x, y) = (px as f32 / fp::SCALE, py as f32 / fp::SCALE);
        let now = Instant::now();
        let t = fp::scroll::stamp(stamp, now);
        match kind {
            device::TOUCH_DOWN => {
                self.pressed = hit(x, y);
                if self.pressed.is_some() {
                    fp::feel::haptic("press");
                } else {
                    self.list.down(y, t, now);
                }
            }
            device::TOUCH_MOVE => {
                self.pressed = self.pressed.filter(|&a| hit(x, y) == Some(a));
                if self.list.tracking() { self.list.moved(y, t); }
            }
            device::TOUCH_UP => {
                if self.list.tracking() { self.list.up(t, now); }
                if let Some(action) = self.pressed.take().filter(|&a| hit(x, y) == Some(a)) {
                    if action == Action::Install {
                        let _ = self.approve.send(());
                    }
                    return true;
                }
            }
            _ => {}
        }
        false
    }

    pub fn draw(&mut self, cv: &mut Canvas, f: &Typography) {
        let d = &self.details;
        parts::ground(cv);
        let heading = if d.replace { "Review update" } else { "Review install" };
        let top = parts::title(cv, f, heading, false) + layout::STACK_MD;
        let (deck, width) = deck();
        let view = deck - layout::SEAM - top;
        let outer = cv.clip();
        cv.set_clip(outer.intersect(fp::bounds(0.0, top, W, view)));
        let scroll = self.list.shown();
        let mut y = top - scroll;
        let x = layout::MARGIN;
        // Row captions wrap at spaces. Also wrap a long owner, repository
        // or tag so the distinguishing part of its name remains visible.
        let wrap = |text: &str| {
            let mut out = String::new();
            let mut start = 0;
            for (i, c) in text.char_indices() {
                let end = i + c.len_utf8();
                if c.is_whitespace() {
                    start = end;
                } else if f.width(fp::t().caption, &text[start..end]) > FULL - 2.0 * layout::PAD_LG {
                    out.push('\n');
                    start = i;
                }
                out.push(c);
            }
            out
        };
        let identity = [
            Row::new(&d.title).caption(wrap(&d.repo)),
            Row::new("Version").caption(wrap(&d.release)),
        ];
        y = *parts::list(cv, f, x, y, FULL, &identity, None).last().unwrap() + layout::STACK_MD;

        let caps = d.declaration.as_ref().map(|decl| decl.caps.as_slice());
        y = parts::group_label(cv, f, catalogue::permission_label(caps), x, y, FULL);
        if let Some(decl) = &d.declaration {
            let mut rows: Vec<_> = decl.caps.iter().map(|cap| {
                let (icon, name) = catalogue::use_row(cap);
                Row::new(name).icon(icon)
            }).collect();
            if let Some(why) = &decl.why {
                rows.push(Row::new("Publisher’s reason").caption(wrap(why)));
            }
            if !rows.is_empty() {
                y = *parts::list(cv, f, x, y, FULL, &rows, None).last().unwrap() + layout::STACK_MD;
            }
        }
        if d.replace {
            y = parts::group_label(cv, f, "Since last Store install", x, y, FULL);
            let rows = match d.changes() {
                None => vec![Row::new("Comparison unavailable")],
                Some((added, removed)) if added.is_empty() && removed.is_empty() => vec![Row::new("Same permissions declared")],
                Some((added, removed)) => [("Added", added), ("Removed", removed)].into_iter()
                    .filter(|(_, caps)| !caps.is_empty())
                    .map(|(label, caps)| {
                        let names: Vec<_> = caps.into_iter().map(|cap| catalogue::use_row(cap).1).collect();
                        Row::new(label).caption(wrap(&names.join(", ")))
                    }).collect(),
            };
            y = *parts::list(cv, f, x, y, FULL, &rows, None).last().unwrap();
        }
        self.list.resize(view, (y + scroll - top + layout::STACK_MD - view).max(0.0));
        cv.set_clip(outer);
        parts::round_window(cv, x, top, FULL, view);
        let install = if d.replace { "Update" } else { "Install" };
        parts::key(cv, f, x, deck, width, Store::key_h(), "Cancel", None, Tone::Key, self.pressed == Some(Action::Cancel));
        parts::key(cv, f, x + width + layout::SEAM, deck, width, Store::key_h(), install, None, Tone::Strong, self.pressed == Some(Action::Install));
        self.drawn = true;
    }
}
