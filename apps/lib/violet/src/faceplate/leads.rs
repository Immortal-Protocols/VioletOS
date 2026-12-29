//! One application leads to Violet: she comes out of what was touched. The key or the row itself grows until it is her page, and when she is left she goes back into it, and that page is in front
//! again. (The runtime's one rule, runtime/open/places.rs: what came from a place goes back to that place. 27 December, the owner, of a key in Settings: "it opens the agent glitchy". It was
//! Home that opened her: that page went, Home came, and then she did, with the talk of before.) The same with any other application that is opened from a page (`to`: Settings opens those it lists,
//! the OS Store and My Violet so).
//!
//! Whoever asks for her need not know where that was. An application that has keys and rows says it as one of them is let go of (`touched`); of one that does not it is a round spot where the
//! finger came down last.
use super::SCALE;
use crate::device::{Event, H, TOUCH_DOWN, W};
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// A place on the glass, in points: left, top, width, height; and how round its corners are.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Place {
    at: [f32; 4],
    corner: f32,
}
#[derive(Clone, Copy)]
struct Last {
    /// Where a finger came down last, and what was touched last; each with when that was.
    finger: Option<((f32, f32), Instant)>,
    touched: Option<(Place, Instant)>,
}
static LAST: Mutex<Last> = Mutex::new(Last { finger: None, touched: None });

/// What is asked for longer after a touch has nothing to do with it.
const STILL: Duration = Duration::from_secs(3);
/// Half the width of the spot where a finger was: as large as a round key.
const SPOT: f32 = 22.0;

/// An event on its way to the application (device.rs).
pub(crate) fn heard(e: &Event) {
    if e.kind == TOUCH_DOWN {
        LAST.lock().unwrap().finger = Some(((e.x as f32 / SCALE, e.y as f32 / SCALE), Instant::now()));
    }
}

/// This was touched and does something now, as it stands on the glass (points): left, top, width, height, and how round its corners are.
pub fn touched(at: [f32; 4], corner: f32) {
    LAST.lock().unwrap().touched = Some((Place { at, corner }, Instant::now()));
}

impl Last {
    /// Where something comes out of now, as the runtime reads it (device px): left, top, width, height, corner.
    fn place(&self, now: Instant) -> Option<[i32; 5]> {
        let new = |at: Instant| now.saturating_duration_since(at) < STILL;
        let spot = self.finger.filter(|f| new(f.1)).map(|((x, y), _)| Place { at: [x - SPOT, y - SPOT, 2.0 * SPOT, 2.0 * SPOT], corner: SPOT });
        let place = self.touched.filter(|t| new(t.1)).map(|t| t.0).or(spot)?;
        let px = |v: f32| (v * SCALE).round() as i32;
        // (a row may be partly over the edge of the glass)
        let ([x, y, w, h], (wide, high)) = (place.at, (W as i32, H as i32));
        let (x0, y0, x1, y1) = (px(x).clamp(0, wide), px(y).clamp(0, high), px(x + w).clamp(0, wide), px(y + h).clamp(0, high));
        (x1 - x0 >= 8 && y1 - y0 >= 8).then(|| [x0, y0, x1 - x0, y1 - y0, px(place.corner).clamp(0, (x1 - x0).min(y1 - y0) / 2)])
    }
}

/// Violet, or another application that Home has, comes out of what was touched. (What she is asked for is said before: `write_agent_draft`, `ui.agent`.) False: it is not known where, or
/// the system does not know this yet: then it is opened as everything is.
pub fn to(app: &str) -> bool {
    let place = LAST.lock().unwrap().place(Instant::now());
    let Some([x, y, w, h, corner]) = place else { return false };
    let said = crate::sys(&format!("open-here {app} {x} {y} {w} {h} {corner} 0"));
    if said != "ok" {
        println!("{app} does not come out of there: {said}");
    }
    said == "ok"
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn she_comes_out_of_what_was_touched_or_from_under_the_finger() {
        let t = Instant::now();
        let at = |s: u64| t + Duration::from_secs(s);
        let mut l = Last { finger: None, touched: None };
        assert_eq!(l.place(t), None, "nobody touched anything");
        l.finger = Some(((300.0, 700.0), t));
        assert_eq!(l.place(at(1)), Some([556, 1356, 88, 88, 44]));
        assert_eq!(l.place(at(4)), None, "long ago");
        // (near the edge of the glass, as much of it as is there)
        l.finger = Some(((355.0, 5.0), t));
        assert_eq!(l.place(t), Some([666, 0, 54, 54, 27]));
        // a key says where it is; a row that is half scrolled away too
        l.touched = Some((Place { at: [76.0, 726.0, 272.0, 56.0], corner: 28.0 }, at(1)));
        assert_eq!(l.place(at(2)), Some([152, 1452, 544, 112, 56]));
        l.touched = Some((Place { at: [8.0, 770.0, 344.0, 60.0], corner: 24.0 }, at(1)));
        assert_eq!(l.place(at(2)), Some([16, 1540, 688, 60, 30]));
        // (out of sight there is nothing to come out of)
        l.touched = Some((Place { at: [8.0, 798.0, 344.0, 60.0], corner: 24.0 }, at(1)));
        assert_eq!(l.place(at(2)), None);
    }

    #[test]
    fn a_finger_that_comes_down_is_heard_of() {
        let e = Event { t_us: 0, kind: TOUCH_DOWN, code: 0, x: 200, y: 900, value: 0 };
        heard(&e);
        heard(&Event { kind: crate::device::TOUCH_MOVE, x: 700, ..e });
        assert_eq!(LAST.lock().unwrap().finger.map(|f| f.0), Some((100.0, 450.0)));
    }
}
