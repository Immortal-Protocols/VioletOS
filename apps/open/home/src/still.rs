//! Edit mode's still picture made from Home at rest as it stands on the screen, and Home at
//! rest made from the still picture again: the long press and Done.
//!
//! Edit mode draws Home otherwise than at rest in three things only (bento.rs): the field's
//! words are dimmer, a row leaves its picture out (its key stands there), and every tile has
//! its key, drawn last over it. So the still picture is the screen with those three laid over
//! it (the field and the rows drawn anew, a key over every other tile), and Home at rest is the
//! still picture with them taken away again (the field, the rows, every key's place and every
//! picture that moves drawn anew). Home drawn whole was 50 ms on the phone, and it was drawn
//! twice as edit mode began (for the screen, then for the still picture) and once at Done.
use crate::bento::{self, Home};
use crate::ui::State;
use violet::faceplate as fp;
use violet::{Canvas, Fonts, Rect};

/// The field and its key, when it is on Home (they scroll with the tiles).
fn field(home: &Home) -> Option<Rect> {
    (bento::bar_always() && !home.bar_hidden && !home.searching)
        .then(|| bento::field().union(bento::mic()).offset(0, -fp::px(home.scroll)).inset(-2))
}

/// The rows Home prints its own time and charge in, over the tiles, on the Mac (on the
/// handset the system's band does).
fn status() -> Option<Rect> {
    use fp::tokens::{size, space};
    cfg!(target_os = "macos").then(|| Rect::new(0, 0, violet::W as i32, fp::px(space::S8 + size::ICON_XS.max(fp::t().caption.line)) + 2))
}

/// What is drawn anew both ways, within `area`: the field and the rows (and Home's own status,
/// drawn over the tiles that have scrolled under it).
fn anew(home: &Home, s: &State, area: Rect) -> Vec<Rect> {
    let rows = (0..s.apps.len()).filter(|&i| !home.index && home.cell(i).is_some_and(|c| c.height == 1)).filter_map(|i| home.tile_rect(i));
    let status = status().filter(|_| home.scroll > 0.0);
    field(home).into_iter().chain(rows).map(|r| r.intersect(area)).chain(status).filter(|r| !r.is_empty()).collect()
}

/// The tiles Home draws, by index (not one going into the bin, nor one drawn apart over the
/// still picture).
fn drawn<'a>(home: &'a Home, s: &'a State) -> impl Iterator<Item = usize> + 'a {
    let s_apps = &s.apps;
    (0..s_apps.len().min(home.cells.len())).filter(move |&i| home.gone.as_deref() != Some(s_apps[i].name.as_str()) && !home.is_apart(&s_apps[i].name))
}

/// `c` holds Home at rest within `area` (drawn whole, nothing pressed, not searching): after
/// this it holds edit mode's still picture there (Home drawn with `editing` and `still`).
/// `home.editing` is set.
pub fn mark(c: &mut Canvas, home: &mut Home, s: &State, fonts: &Fonts, area: Rect) {
    let still = home.still;
    home.editing = true;
    home.still = true;
    c.reset_clip();
    if !home.index {
        for i in drawn(home, s).collect::<Vec<_>>() {
            let (Some(cell), Some(r)) = (home.cell(i), home.tile_rect(i)) else { continue };
            if cell.height != 1 && r.touches(area) {
                home.draw_key(c, r, cell, area, 1.0);
            }
        }
    }
    // (after the keys: what is drawn over a tile, as the status on the Mac, is drawn anew)
    c.reset_clip();
    for r in anew(home, s, area) {
        home.draw(c, fonts, s, r);
    }
    c.reset_clip();
    home.still = still;
}

/// `c` holds edit mode's still picture within `area` (every tile in its place): after this it
/// holds Home at rest there, as Home draws it whole (without the key at the foot).
/// `home.editing` is cleared.
pub fn unmark(c: &mut Canvas, home: &mut Home, s: &State, fonts: &Fonts, area: Rect) {
    let still = home.still;
    home.editing = false;
    home.still = true;
    c.reset_clip();
    let mut parts = anew(home, s, area);
    if !home.index {
        for i in drawn(home, s) {
            let (Some(cell), Some(r)) = (home.cell(i), home.tile_rect(i)) else { continue };
            if cell.height != 1 && r.touches(area) {
                parts.push(bento::key_rect(r, cell).inset(-2).intersect(area));
            }
        }
    }
    // (a picture that moves shows the frame of now: the still picture's is the one of the
    // moment it was taken)
    parts.extend(drawn(home, s).filter_map(|i| home.moving_picture(s, i)).map(|r| r.intersect(area)));
    for r in parts.into_iter().filter(|r| !r.is_empty()) {
        home.draw(c, fonts, s, r);
    }
    c.reset_clip();
    home.still = still;
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};
    use violet::{H, W};

    fn whole(home: &mut Home, s: &State, fonts: &Fonts, editing: bool) -> Canvas {
        let mut c = Canvas::new(W, H);
        home.editing = editing;
        home.still = true;
        let all = c.bounds();
        home.draw(&mut c, fonts, s, all);
        home.still = false;
        c
    }

    fn first_unlike(a: &Canvas, b: &Canvas) -> Option<(i32, i32, u32, u32)> {
        let k = a.px.iter().zip(b.px.iter()).position(|(x, y)| x != y)?;
        Some(((k % W) as i32, (k / W) as i32, a.px[k], b.px[k]))
    }

    /// Home at rest with edit mode's marks laid over it is, pixel for pixel, Home drawn whole in
    /// edit mode (still); and taken away again, Home at rest drawn whole: with the field on Home
    /// and not, at rest and scrolled (tiles under the top), with running and moving pictures,
    /// rows among the tiles, and the index layout.
    #[test]
    fn the_marks_of_edit_mode_laid_over_home_at_rest_are_home_drawn_in_edit_mode() {
        let _look = violet::faceplate::look::hold_worn();
        let fonts = Fonts::faceplate();
        for (settings, index) in [(vec![], false), (vec![("searchBar", "always")], false), (vec![("searchBar", "always"), ("motion", "always")], false), (vec![], true)] {
            wear(settings_from(&settings));
            let mut s = crate::preview::state(0);
            s.apps = crate::carrysim::apps();
            s.running = ["/apps/music".to_string(), "/apps/compass".to_string(), "/apps/notes".to_string()].into_iter().collect();
            let mut home = Home::new();
            home.layout = Default::default();
            home.index = index;
            home.arrange(&s.apps);
            assert!(home.cells.iter().any(|c| c.height == 1) || index, "a row among the tiles");
            for scroll in [0.0, 37.5, home.max_scroll()] {
                for t in [0.0, 1234.0, 5821.0] {
                    home.scroll = scroll;
                    home.motion_ms = t;
                    let rest = whole(&mut home, &s, &fonts, false);
                    let edit = whole(&mut home, &s, &fonts, true);
                    assert!(index || rest.px[..] != edit.px[..], "edit mode is drawn otherwise");
                    let mut c = whole(&mut home, &s, &fonts, false);
                    let all = c.bounds();
                    mark(&mut c, &mut home, &s, &fonts, all);
                    assert!(home.editing);
                    assert_eq!(first_unlike(&c, &edit), None, "{settings:?} index {index}, scrolled {scroll}: marked is not edit mode's");
                    unmark(&mut c, &mut home, &s, &fonts, all);
                    assert!(!home.editing);
                    assert_eq!(first_unlike(&c, &rest), None, "{settings:?} index {index}, scrolled {scroll}: unmarked is not Home at rest");
                    // the still picture taken at another moment: its moving pictures are of then,
                    // and at Done they are the ones of now
                    home.motion_ms = t + 777.0;
                    let later = whole(&mut home, &s, &fonts, false);
                    home.motion_ms = t;
                    let mut c = whole(&mut home, &s, &fonts, true);
                    home.motion_ms = t + 777.0;
                    unmark(&mut c, &mut home, &s, &fonts, all);
                    assert_eq!(first_unlike(&c, &later), None, "{settings:?} index {index}, scrolled {scroll}: a picture of then at Done");
                }
            }
        }
    }
}
