//! Health (os/apps/health.js): a place on Home and a picture. Its screens are not designed.
//!
//! In the phone's own look (Studio) its page says so, and what one can do about it: its picture, one line, and the key that hands work to
//! Violet, which puts the beginning of the wish into her field.
use std::time::{Duration, Instant};
use violet::{
    device,
    faceplate::{self as fp, kit, parts, studio as st, Typography},
    shop::parts::{self as p, Look, Says},
    Canvas, Rect, Screen,
};

const LINE: &str = "Nothing is kept here yet. Say what it should be, and Violet builds it.";
const KEY: &str = "Build with Violet";
/// What stands in Violet's field then, for the finger to go on with.
const WISH: &str = "Make a health app that keeps ";
const PICTURE: f32 = 96.0;
/// The ring turns a few times a second less than the panel, in a box of its own (as in every key that hands work to Violet).
const RING_EVERY: Duration = Duration::from_millis(33);

fn studio_on() -> bool {
    fp::studio::on()
}

#[cfg(test)]
fn draw(canvas: &mut Canvas, fonts: &Typography) {
    draw_at(canvas, fonts, 0.0, 0, &parts::Presses::default(), false);
}

/// Where the picture stands: in the middle between the page's name and the key.
fn picture_at() -> [f32; 2] {
    [180.0 - PICTURE / 2.0, ((st::HEAD_END + kit::FOOT_KEY[1]) / 2.0 - PICTURE / 2.0 - 40.0).round()]
}

/// The page: in Studio its picture at `frame`, the line, the key as it is held, the ring at `t` seconds; otherwise the title alone.
fn draw_at(canvas: &mut Canvas, fonts: &Typography, t: f64, frame: usize, presses: &parts::Presses, held: bool) {
    if studio_on() {
        canvas.in_the_dark(fp::look::exchanged());
        st::page(canvas);
        kit::name(canvas, fonts, "Health", 0.0, st::NAME_TOP);
        let [x, y] = picture_at();
        fp::picture(canvas, "health", frame, x, y, PICTURE, (fp::Hold::Centre, fp::Hold::Centre), p::INK, None);
        kit::empty(canvas, fonts, LINE, 0.0, y + PICTURE + 4.0);
        p::key(canvas, fonts, kit::FOOT_KEY, st::FOOT_CORNER, &Says::violet(KEY), Look::DARK, presses.of(0, held), t);
        return;
    }
    parts::ground(canvas);
    parts::title(canvas, fonts, "Health", false);
    fp::home_indicator(canvas);
}

/// What moves on the page, as the loop keeps it.
struct Face {
    shown: Instant,
    /// The picture has drawn itself and played: it stands.
    rests: bool,
    frame: usize,
    held: bool,
    presses: parts::Presses,
    ring_due: Instant,
}
impl Face {
    fn new() -> Face {
        let now = Instant::now();
        Face { shown: now, rests: still(), frame: 0, held: false, presses: Default::default(), ring_due: now }
    }
    fn t(&self) -> f64 {
        if still() { 0.0 } else { self.shown.elapsed().as_secs_f64() }
    }
    fn draw(&self, cv: &mut Canvas, f: &Typography, area: Rect) {
        let clip = cv.clip();
        cv.set_clip(area);
        draw_at(cv, f, self.t(), self.frame, &self.presses, self.held);
        cv.set_clip(clip);
    }
    /// What is to be drawn again now.
    fn due(&mut self, f: &Typography) -> Vec<Rect> {
        let mut areas = Vec::new();
        if self.presses.moving() {
            areas.push(key_area());
        } else if !still() && Instant::now() >= self.ring_due {
            self.ring_due = Instant::now() + RING_EVERY;
            let (cx, cy, side) = p::ring_at(f, kit::FOOT_KEY, KEY);
            areas.push(fp::bounds(cx - side / 2.0, cy - side / 2.0, side, side));
        }
        if !self.rests {
            let ms = self.t() * 1000.0;
            let frame = fp::film_frame_with("health", ms, false, 0.0);
            // (a film that never ends rests where it began)
            self.rests = ms > 2000.0 && frame == 0;
            if frame != self.frame {
                self.frame = frame;
                let [x, y] = picture_at();
                areas.push(fp::bounds(x - 8.0, y - 8.0, PICTURE + 16.0, PICTURE + 16.0));
            }
        }
        areas
    }
    /// How long nothing of it moves.
    fn wait(&self) -> Option<Duration> {
        if self.presses.moving() || !self.rests {
            return Some(violet::frame::due());
        }
        (!still()).then(|| self.ring_due.saturating_duration_since(Instant::now()))
    }
}
fn still() -> bool {
    !studio_on() || fp::look().settings.is("reduce", "on")
}
fn key_area() -> Rect {
    let [x, y, w] = kit::FOOT_KEY;
    st::rect(x - 2.0, y - 2.0, w + 4.0, st::KEY_H + 4.0)
}

fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    let fonts = Typography::load();
    let mut face = Face::new();
    let full = canvas.bounds();
    face.draw(&mut canvas, &fonts, full);
    screen.show_all(&canvas);
    println!("health: ready");
    let mut active = true;
    loop {
        let event = match face.wait().filter(|_| active) {
            Some(wait) => match input.recv_timeout(wait) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            },
            None => match input.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            },
        };
        let Some(event) = event else {
            for area in face.due(&fonts) {
                face.draw(&mut canvas, &fonts, area);
                screen.show(&canvas, area);
            }
            continue;
        };
        if event.kind == device::LIFECYCLE && event.value == device::FOCUS_LOST {
            active = false;
            face.held = false;
            face.presses.clear();
        } else if event.focus_gained() {
            active = true;
            // a setting of Appearance may have changed while another application was in front
            fp::refresh();
            face = Face::new();
            face.draw(&mut canvas, &fonts, full);
            screen.show_all(&canvas);
        } else if studio_on() && matches!(event.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
            let on = kit::on_key(kit::FOOT_KEY, event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
            let was = face.held;
            match event.kind {
                device::TOUCH_DOWN => {
                    face.held = on;
                    if on {
                        fp::feel::haptic("press");
                    }
                }
                device::TOUCH_MOVE => face.held &= on,
                _ => {
                    if face.held && on {
                        // Violet, to say what it should keep
                        let _ = fp::ask_agent(WISH);
                    }
                    face.held = false;
                }
            }
            if face.held != was {
                face.draw(&mut canvas, &fonts, key_area());
                screen.show(&canvas, key_area());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use violet::faceplate::look::{settings_from, wear};

    /// The screen is the ground, the title in the first ink of the ground, and nothing else
    /// above the mark at the foot: it follows the look in use, with no colour of its own.
    #[test]
    fn the_title_stands_alone_on_the_ground_of_the_look_in_use() {
        let fonts = Typography::load();
        for pairs in [&[][..], &[("ground", "800"), ("box", "700")][..], &[("typeScale", "large")][..]] {
            wear(settings_from(pairs));
            let mut canvas = Canvas::new(violet::W, violet::H);
            draw(&mut canvas, &fonts);
            let (ground, ink) = (fp::g().chassis | 0xff00_0000, fp::g().ink_1 | 0xff00_0000);
            let foot = fp::px(parts::title_top(false) + fp::t().readout_md.line + fp::t().readout_md.size);
            let rows = |from: i32, to: i32| (from..to).flat_map(|y| (0..violet::W as i32).map(move |x| (x, y)));
            assert!(rows(0, foot).any(|(x, y)| canvas.get(x, y) == ink), "the title is printed");
            let mark = fp::px(fp::tokens::device::HANDSET.height - fp::tokens::device::HANDSET.safe_bottom);
            assert!(rows(foot, mark).all(|(x, y)| canvas.get(x, y) == ground), "nothing under the title");
        }
        wear(settings_from(&[]));
        // in the phone's own look its page says what it is for: name, picture, line and key, each with its room
        wear(settings_from(fp::look::PHONE_BASE));
        let [_, y] = picture_at();
        assert!(y > st::HEAD_END + 32.0 && y + PICTURE + 24.0 + 60.0 + 32.0 < kit::FOOT_KEY[1]);
        let mut canvas = Canvas::new(violet::W, violet::H);
        draw(&mut canvas, &fonts);
        // what is drawn alone, the ring in its key, is the whole page there
        let mut face = Face::new();
        face.ring_due = Instant::now();
        let mut part = Canvas::new(violet::W, violet::H);
        part.copy_rows(&canvas, 0, violet::H as i32);
        let areas = face.due(&fonts);
        assert!(!areas.is_empty() && areas[0].y0 > fp::px(kit::FOOT_KEY[1]) && areas[0].y1 < fp::px(kit::FOOT_KEY[1] + st::KEY_H));
        if kit::shots::wanted() {
            kit::shots::wear(&[]);
            draw(&mut canvas, &fonts);
            kit::shots::keep("health-1", &canvas);
        }
    }
}
