//! The screens of Music that move: one that arrives or leaves (from the right, or the player from the bottom), or one that a finger has: a page drawn back
//! by its left edge, the player pulled down by its top. Both screens are pictures then, and each is drawn again only when what it shows is another; so a picture
//! of a movement is mostly put together from two that are there. The one under the screen in view is drawn before a finger wants it, while nothing moves.
use crate::{
    faceplate::{Music, Scene},
    kit,
    ui::{PlaylistKind, View},
};
use std::time::Instant;
use violet::{
    faceplate::{spring::Glide, SCALE},
    shop::ready::Ready,
    Canvas,
};

/// Where the moving one stands (device px from its place), from the right or from below, arriving or leaving, and the screen it came from.
struct Slide {
    pos: Glide,
    from_right: bool,
    opening: bool,
    from: View,
}

pub struct Turns {
    /// The screen in view as a picture, and what it shows, as long as it moves.
    pane: Canvas,
    print: Option<u64>,
    /// The one that is under it, as a picture.
    under: Canvas,
    ready: Ready<u64>,
    /// The one that the arriving one moves over, or that leaves.
    shot: Canvas,
    sliding: Option<Slide>,
    /// The screen shown last.
    shown: Option<View>,
}

/// How deep a screen lies: going deeper arrives from the right, the player from the bottom; leaving retraces it.
fn depth(v: &View) -> u8 {
    match v {
        View::Stations => 0,
        View::Playlist(PlaylistKind::Genre(_)) => 1,
        View::Playlist(_) => 2,
        View::Generate => 3,
        View::NowPlaying => 4,
    }
}

impl Turns {
    pub fn new() -> Turns {
        let new = || Canvas::new(violet::W, violet::H);
        Turns { pane: new(), print: None, under: new(), ready: Ready::default(), shot: new(), sliding: None, shown: None }
    }
    /// One arrives or leaves by itself.
    pub fn sliding(&self) -> bool {
        self.sliding.is_some()
    }
    /// How far the one that arrives or leaves stands from its place (device px).
    #[cfg(test)]
    pub fn at(&self) -> Option<f32> {
        self.sliding.as_ref().map(|s| s.pos.value)
    }
    /// The look may be another, or an older one of Music's was seen: nothing that was drawn counts.
    pub fn forget(&mut self) {
        self.print = None;
        self.ready.gone();
    }
    /// The screens are not these any more (the look Music had before): none is on its way.
    pub fn leave(&mut self) {
        (self.sliding, self.shown) = (None, None);
        self.forget();
    }

    /// The picture of `now` on `frame`, the glass: of `s`, the screen in view, over `below`, the one under it. False: none moves, and the screen is drawn as it stands.
    pub fn picture(&mut self, face: &mut Music, s: &Scene, below: &Scene, frame: &mut Canvas, now: Instant) -> bool {
        if let Some(before) = self.shown.replace(s.view.clone()).filter(|before| before != s.view) {
            self.turns(face, s.view, before, frame, now);
        }
        // (a finger takes a screen that is still on its way in: that waits for it where it is)
        if let Some(sl) = self.sliding.take_if(|sl| sl.opening && face.takes(sl.from_right)) {
            face.takes_at(sl.pos.value);
        }
        // (what a finger has is where that was at this picture's own moment)
        face.led(now);
        let carried = face.carried().filter(|_| self.sliding.is_none());
        if self.sliding.is_none() && carried.is_none() {
            self.print = None;
            return false;
        }
        let print = face.looks(s);
        if self.print != Some(print) {
            face.draw(&mut self.pane, s);
            self.print = Some(print);
        }
        match &mut self.sliding {
            Some(sl) => {
                sl.pos.advance(now);
                let (under, pane) = if sl.opening { (&self.shot, &self.pane) } else { (&self.pane, &self.shot) };
                kit::slide(frame, &under.px, &pane.px, sl.pos.value, sl.from_right);
                if !sl.pos.moving() {
                    frame.copy_rows(&self.pane, 0, violet::H as i32);
                    self.sliding = None;
                }
            }
            None => {
                let (off, from_right) = carried.unwrap_or_default();
                self.ready.whole(&mut self.under, face.looks_under(below, from_right), |cv| face.draw_under(cv, below, from_right));
                kit::slide(frame, &self.under.px, &self.pane.px, off * SCALE, from_right);
            }
        }
        true
    }

    /// Another screen is in view than the one shown last.
    fn turns(&mut self, face: &mut Music, view: &View, before: View, frame: &Canvas, now: Instant) {
        let from_right = !(*view == View::NowPlaying || before == View::NowPlaying);
        let opening = depth(view) > depth(&before);
        let far = if from_right { frame.w } else { frame.h } as f32;
        let thrown = face.take_thrown().filter(|_| !opening);
        match self.sliding.as_mut().filter(|sl| sl.from == *view && sl.from_right == from_right) {
            // sent back while it still moves: the same movement turns, with the speed it has; the
            // screen that was drawn live becomes the picture
            Some(sl) => {
                std::mem::swap(&mut self.shot, &mut self.pane);
                (sl.opening, sl.from) = (!sl.opening, before);
                if sl.opening { sl.pos.to(0., true, 0., now) } else { sl.pos.leave(far, 0., now) }
            }
            None => {
                // the picture of what was shown: the screen alone if a finger carried it
                if self.print.is_some() && self.sliding.is_none() { std::mem::swap(&mut self.shot, &mut self.pane) } else { self.shot.copy_rows(frame, 0, frame.h as i32) }
                let mut pos = Glide::at(if opening { far } else { thrown.map_or(0., |go| go.at.clamp(0., far)) });
                // the player thrown shut, or a page drawn back and let go, leaves from where it was
                // seen last, at the hand's speed; it goes over the glass's edge at a pace, and is gone there
                match thrown {
                    _ if opening => pos.to(0., true, 0., now),
                    Some(go) => pos.leave(far, go.speed * SCALE, go.since),
                    None => pos.leave(far, 0., now),
                }
                self.sliding = Some(Slide { pos, from_right, opening, from: before });
            }
        }
        self.print = None;
    }

    /// While nothing moves: a part of the screen under the one in view, so that a finger that draws that back, or down, need not wait for it. True: there may be
    /// more of it to draw.
    pub fn ahead(&mut self, face: &mut Music, s: &Scene, below: &Scene) -> bool {
        if matches!(s.view, View::Stations) || self.shown.as_ref() != Some(s.view) || self.sliding.is_some() || face.touched() || face.carried().is_some() {
            return false;
        }
        let deeper = *s.view != View::NowPlaying;
        self.ready.more(&mut self.under, face.looks_under(below, deeper), |cv| face.draw_under(cv, below, deeper))
    }
}

#[cfg(test)]
mod tests;
