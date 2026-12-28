//! Compass. In Studio (the owner's phone, 8 Dec) the page of handoff/screens/owner-compass
//! (studio.rs); otherwise atlas's Compass as it was. Atlas keeps its parts to itself (only its
//! loop is public), so its files are compiled in here as they are, unchanged: the Compass of
//! the system's own form, the map set, the springs and the place handed over from Maps.
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/archive.rs"]
mod archive;
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/camera.rs"]
mod camera;
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/compass.rs"]
mod compass;
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/destination.rs"]
mod destination;
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/draw.rs"]
mod draw;
#[allow(dead_code, unused_imports)]
#[path = "../../../lib/atlas/src/world.rs"]
mod world;
mod studio;

use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use violet::{device, faceplate as fp, Screen};

/// The look is one for the whole process: tests that put one in place take turns.
#[cfg(test)]
pub(crate) fn worn() -> std::sync::MutexGuard<'static, ()> {
    static LOOK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOOK.lock().unwrap_or_else(|e| e.into_inner())
}

enum View {
    Faceplate(Box<compass::Compass>),
    Studio(Box<studio::Compass>),
}

impl View {
    /// The Compass of the design in use.
    fn new() -> Self {
        if fp::studio::on() {
            View::Studio(Box::new(studio::Compass::new()))
        } else {
            View::Faceplate(Box::new(compass::Compass::new()))
        }
    }
    fn studio(&self) -> bool {
        matches!(self, View::Studio(_))
    }
}

/// atlas's loop (interface.rs) for the Compass alone: read where the handset is once a second,
/// move what moves, draw when something changed (in Studio only what changed), and hand every
/// touch to the screen. The design is chosen again each time the Compass comes to the front.
fn main() {
    // (white in the light, in the tones of the look that is worn; in the dark every grey for the dark's)
    fp::look::dark_by_exchange();
    fp::look::by_day();
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut cv = screen.canvas();
    let mut view = View::new();
    let mut active = true;
    let mut next = Instant::now();
    let mut dirty = true;
    println!("compass: ready");
    loop {
        let now = Instant::now();
        let mut moving = false;
        if active {
            if now >= next {
                dirty |= match &mut view {
                    View::Faceplate(c) => c.poll(),
                    View::Studio(c) => c.poll(),
                };
                next = now + Duration::from_secs(1);
            }
            moving = match &mut view {
                View::Faceplate(c) => c.advance(now),
                View::Studio(c) => c.advance(now),
            };
            match &mut view {
                View::Faceplate(c) => {
                    if dirty || moving {
                        c.draw(&mut cv);
                        screen.show_all(&cv);
                    }
                }
                View::Studio(c) => {
                    for area in c.frame(&mut cv) {
                        screen.show(&cv, area);
                    }
                }
            }
            dirty = false;
        }
        let wait = next.saturating_duration_since(Instant::now());
        let first = if !active {
            match input.recv() {
                Ok(event) => event,
                Err(_) => break,
            }
        } else {
            match input.recv_timeout(if moving { violet::frame::due() } else { wait }) {
                Ok(event) => event,
                Err(RecvTimeoutError::Timeout) => continue,
                Err(_) => break,
            }
        };
        // every touch that has come in by now, before the next picture is drawn
        let mut event = Some(first);
        while let Some(evt) = event {
            event = input.try_recv().ok();
            if evt.kind == device::LIFECYCLE {
                if evt.value == device::FOCUS_LOST {
                    active = false;
                    match &mut view {
                        View::Faceplate(c) => c.leave(),
                        View::Studio(c) => c.leave(),
                    }
                }
                if evt.focus_gained() {
                    match &mut view {
                        View::Faceplate(c) => c.arrive(),
                        View::Studio(c) => c.arrive(),
                    }
                    // the design may have changed while another application was in front
                    if view.studio() != fp::studio::on() {
                        view = View::new();
                    }
                    active = true;
                    dirty = true;
                    next = Instant::now();
                }
                continue;
            }
            if !active {
                continue;
            }
            let (x, y) = (evt.x as f32 / 2.0, evt.y as f32 / 2.0);
            let at = Instant::now();
            match (&mut view, evt.kind) {
                (View::Faceplate(c), device::TOUCH_DOWN) => c.down(x, y),
                (View::Faceplate(c), device::TOUCH_MOVE) => c.moved(x, y, at),
                (View::Faceplate(c), device::TOUCH_UP) => c.up(at),
                (View::Studio(c), device::TOUCH_DOWN) => c.down(x, y),
                (View::Studio(c), device::TOUCH_MOVE) => c.moved(x, y, at),
                (View::Studio(c), device::TOUCH_UP) => c.up(at),
                _ => continue,
            }
            dirty = true;
        }
    }
}
