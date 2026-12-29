//! The list of who answers on its way out of its key and back into it: one body, as every card of the phone that comes out of a key (violet's faceplate/pours.rs). The key itself becomes the card, its lower
//! edge stands, and what is written on either is on the body and goes with it, as much smaller as that is. (28 December: the box opened over words that stood, and the key's own name lay under two of them.)
//!
//! One spring moves all of it: `far` is also how dark the page behind it is, and how much of the microphone is still beside it. Where the card rests it is drawn as ever (menus.rs `listed`); on its way it is
//! one picture, made again only when something in it is another.
use super::*;
use fp::{carried::Mask, pours::{Pour, Shape}};

/// What the key says goes in the first of these parts of the way, and comes back in the second: as it is gone the list can be seen, and neither is read over the other.
const SAID: [(f32, f32); 2] = [(0.08, 0.46), (0.06, 0.50)];

#[derive(Default)]
pub struct Poured {
    pour: Option<Pour>,
    /// The picture before this one, while it moves.
    at: Option<Instant>,
    /// What stands on the card, where, and which writing that is.
    px: Vec<u32>,
    room: Option<(Rect, u64)>,
}

impl View {
    /// The list goes on: into the open where it is `there`, else into its key. How far it is out.
    pub(super) fn list_goes(&self, there: bool, now: Instant) -> f32 {
        let mut it = self.list_out.borrow_mut();
        let nowhere = Shape::round([0., 0., 1., 1.], KEY);
        let pour = it.pour.get_or_insert_with(|| Pour::new(nowhere, nowhere).itself());
        if there == pour.goes() {
            if there { pour.opens() } else { pour.closes() }
        }
        if !self.settled.get() {
            pour.at_once();
        }
        let (moves, far) = (pour.moving(), pour.far());
        // (the picture of the touch is the first of its way)
        let dt = it.at.map_or(1. / 60., |at| now.saturating_duration_since(at).as_secs_f32()).min(0.05);
        let far = if let (true, Some(pour)) = (moves, it.pour.as_mut()) { pour.step(dt); pour.far() } else { far };
        it.at = moves.then_some(now);
        self.menu_in.set(motion::Slide::at(far));
        far
    }
    /// It is on its way, or its key still swings a little as it has come back.
    pub(super) fn list_moves(&self) -> bool {
        self.list_out.borrow().pour.as_ref().is_some_and(Pour::moving)
    }
    /// Something else has taken its place.
    pub(super) fn list_ends(&self) {
        self.list_out.borrow_mut().pour = None;
    }
}

/// The body on its way from the key `from` to the card at `to`. `what`: a number that is another one when something else is written on the card; `write` draws that where it stands once the card rests.
/// None: it rests, and nothing was drawn.
pub(super) fn draw(p: &mut Pen, a: &Agent, from: menus::Out, to: Box4, what: u64, write: impl FnOnce(&mut Pen)) -> Option<Box4> {
    let v = p.view;
    let mut it = v.list_out.borrow_mut();
    let it = &mut *it;
    let pour = it.pour.as_mut().filter(|pour| !pour.stands())?;
    let on = |b: Box4| [b.0, b.1 + p.down, b.2, b.3];
    pour.key = Shape { at: on(from.at), corner: from.corner, tone: p.ink(from.fill) };
    pour.card = Shape { at: on(to), corner: fp::studio::POP_CORNER, tone: p.ink(BOX) };
    let card = p.rect(to.0, to.1, to.2, to.3).intersect(p.cv.bounds());
    if it.room != Some((card, what)) {
        // (it is drawn at its place, and taken from there: what lies there is kept)
        let (clip, wide) = (p.cv.clip(), p.cv.w);
        let rows = |y: i32| (y as usize * wide + card.x0 as usize)..(y as usize * wide + card.x1 as usize);
        let kept: Vec<u32> = (card.y0..card.y1).flat_map(|y| p.cv.px[rows(y)].to_vec()).collect();
        p.cv.set_clip(card);
        p.cv.fill(card, pour.card.tone);
        p.on(BOX, write);
        p.cv.set_clip(clip);
        it.px.clear();
        for (n, y) in (card.y0..card.y1).enumerate() {
            let row = &mut p.cv.px[rows(y)];
            it.px.extend_from_slice(row);
            row.copy_from_slice(&kept[n * card.width() as usize..(n + 1) * card.width() as usize]);
        }
        it.room = Some((card, what));
    }
    let px = &it.px;
    pour.draw(p.cv, [0, 0], what, |cv, dx, dy| {
        let wide = card.width() as usize;
        for (n, row) in px.chunks_exact(wide.max(1)).enumerate() {
            let (x, y) = (card.x0 + dx, card.y0 + dy + n as i32);
            if (0..cv.h as i32).contains(&y) && x >= 0 && x as usize + wide <= cv.w {
                let at = y as usize * cv.w + x as usize;
                cv.px[at..at + wide].copy_from_slice(row);
            }
        }
    });
    // what the key says is on the body as well, as long as that is as good as the key
    let ((middle, size, _), there) = (pour.sign(), pour.signed(SAID));
    let body = pour.body().at;
    if there > 0. {
        let rests = [from.at.0 + from.at.2 / 2., from.at.1 + p.down + from.at.3 / 2.];
        for (mask, ink) in compose::who_masks(p, a, from.at) {
            mask.lay_sized(p.cv, rests.map(|v| v * fp::SCALE), size, [0, 1].map(|k| (middle[k] - rests[k]) * fp::SCALE), there, p.ink(ink));
        }
    }
    Some((body[0], body[1] - p.down, body[2], body[3]))
}
/// A line of words at its place, as it is carried.
pub(super) fn line(p: &Pen, text: &str, x: f32, top: f32) -> Mask {
    let (style, w) = (super::pen::small(), p.width(super::pen::small(), text));
    Mask::of(p.rect(x - 2., top - 2., w + 4., style.line + 4.), |cv, dx, dy| {
        p.f.label(cv, style, text, x + dx as f32 / fp::SCALE, top + p.down + dy as f32 / fp::SCALE, WHITE);
    })
}
