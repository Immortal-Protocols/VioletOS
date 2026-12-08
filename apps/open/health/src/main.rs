//! Health (os/apps/health.js): a place on Home and a picture. Opened, it shows its title
//! alone: its screens are not designed.
//!
//! (8 Dec) In Studio its page says so as an application not built yet does (owner-health): "Health
//! is not designed yet.", its picture large in the middle, what to say, and the dark key "Build
//! with Violet" with the agent's ring, which opens the agent. The page is the Store's
//! (store/src/studio.rs, taken in here as it is).
#[allow(dead_code)]
#[path = "../../store/src/studio.rs"]
mod studio;

use std::time::Instant;
use violet::{
    device,
    faceplate::{self as fp, parts, Typography},
    Canvas, Screen,
};

/// What Health's page asks for in Studio.
const SENTENCE: &str = "Health is not designed yet.";
const LINE: &str = "Say what it should keep; Violet builds it.";

fn studio_on() -> bool {
    fp::studio::on()
}

#[cfg(test)]
fn draw(canvas: &mut Canvas, fonts: &Typography) {
    draw_at(canvas, fonts, false, 0.0, 0);
}

/// The page: in Studio the page of what is not designed, its key `pressed`, the ring at `t`
/// seconds and the picture at `frame`; otherwise the title alone.
fn draw_at(canvas: &mut Canvas, fonts: &Typography, pressed: bool, t: f64, frame: usize) {
    if studio_on() {
        studio::ask_page(canvas, fonts, SENTENCE, "health", frame, LINE, None, pressed.then_some(0), t);
        fp::home_indicator(canvas);
        return;
    }
    parts::ground(canvas);
    parts::title(canvas, fonts, "Health", false);
    fp::home_indicator(canvas);
}

/// The key that opens the agent (logical points): its top.
fn key_top() -> f32 {
    studio::ask_layout(1).0[0]
}

fn on_key(x: f32, y: f32) -> bool {
    let top = key_top();
    (8.0..352.0).contains(&x) && (top..top + studio::KEY_H).contains(&y)
}

/// What moves on the page: the ring in its key and the picture (it draws itself once, then the
/// lifter lifts for ever); nothing with reduced motion.
fn moving() -> bool {
    studio_on() && !fp::look().settings.is("reduce", "on")
}

fn main() {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut canvas = screen.canvas();
    let fonts = Typography::load();
    let mut shown = Instant::now();
    let mut pressed = false;
    let clock = |shown: Instant| if moving() { (shown.elapsed().as_secs_f64(), fp::film_frame_with("health", shown.elapsed().as_secs_f64() * 1000.0, false, 0.0)) } else { (0.0, 0) };
    let (t, frame) = clock(shown);
    draw_at(&mut canvas, &fonts, pressed, t, frame);
    screen.show_all(&canvas);
    println!("health: ready");
    let mut active = true;
    loop {
        let event = if active && moving() {
            match input.recv_timeout(violet::frame::due()) {
                Ok(e) => Some(e),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout) => None,
                Err(_) => return,
            }
        } else {
            match input.recv() {
                Ok(e) => Some(e),
                Err(_) => return,
            }
        };
        let Some(event) = event else {
            // only the ring's key and the picture are drawn again
            let (t, frame) = clock(shown);
            let (middle, top) = (studio::ask_layout(1).2, key_top());
            let area = fp::studio::rect(8.0, top, 344.0, studio::KEY_H).union(fp::studio::rect(132.0, middle - 48.0, 96.0, 96.0));
            let clip = canvas.clip();
            canvas.set_clip(area);
            draw_at(&mut canvas, &fonts, pressed, t, frame);
            canvas.set_clip(clip);
            screen.show(&canvas, area);
            continue;
        };
        if event.kind == device::LIFECYCLE && event.value == device::FOCUS_LOST {
            active = false;
            pressed = false;
        } else if event.focus_gained() {
            active = true;
            // a setting of Appearance may have changed while another application was in front
            fp::refresh();
            shown = Instant::now();
            let (t, frame) = clock(shown);
            draw_at(&mut canvas, &fonts, pressed, t, frame);
            screen.show_all(&canvas);
        } else if studio_on() && matches!(event.kind, device::TOUCH_DOWN | device::TOUCH_MOVE | device::TOUCH_UP) {
            let (x, y) = (event.x as f32 / fp::SCALE, event.y as f32 / fp::SCALE);
            let was = pressed;
            match event.kind {
                device::TOUCH_DOWN => {
                    pressed = on_key(x, y);
                    if pressed {
                        fp::feel::haptic("press");
                    }
                }
                device::TOUCH_MOVE => pressed &= on_key(x, y),
                _ => {
                    if pressed && on_key(x, y) {
                        // the agent, to say what Health should keep
                        let _ = fp::request_open("agent");
                    }
                    pressed = false;
                }
            }
            if pressed != was {
                let (t, frame) = clock(shown);
                let area = fp::studio::rect(8.0, key_top(), 344.0, studio::KEY_H);
                let clip = canvas.clip();
                canvas.set_clip(area);
                draw_at(&mut canvas, &fonts, pressed, t, frame);
                canvas.set_clip(clip);
                screen.show(&canvas, area);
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
    }
}
