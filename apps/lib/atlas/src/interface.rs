//! The two applications' common loop: read where the handset is once a second, move what
//! moves, draw when something changed, and hand every touch to the screen in front.
use super::compass::Compass;
use super::maps::Maps;
use std::sync::mpsc::RecvTimeoutError;
use std::time::{Duration, Instant};
use violet::{device, keyboard, Fonts, Screen};

enum View {
    Maps(Box<Maps>),
    Compass(Box<Compass>),
}

impl View {
    /// What moves goes on to `now`; true: the next picture is another.
    fn advance(&mut self, now: Instant) -> bool {
        match self {
            View::Maps(maps) => maps.advance(now),
            View::Compass(compass) => compass.advance(now),
        }
    }
}

pub fn run(compass: bool) {
    let mut screen = Screen::open().expect("display");
    let input = violet::events().expect("input");
    let mut cv = screen.canvas();
    let old = Fonts::load();
    let mut view = if compass { View::Compass(Box::new(Compass::new())) } else { View::Maps(Box::new(Maps::new())) };
    let mut active = true;
    let mut next = Instant::now();
    let mut dirty = true;
    println!("{}: ready", if compass { "compass" } else { "maps" });
    // something moved in the last picture; and a picture was said to be due as the loop went to sleep
    // (`due` says "now" once for each)
    let (mut moving, mut said) = (false, false);
    loop {
        let mut early = Duration::ZERO;
        let said_so = std::mem::take(&mut said);
        if active {
            let now = Instant::now();
            if now >= next {
                dirty |= match &mut view {
                    View::Maps(maps) => maps.poll(),
                    View::Compass(compass) => compass.poll(),
                };
                next = now + Duration::from_secs(1);
            }
            if let View::Maps(maps) = &mut view {
                dirty |= maps.tick();
            }
            if !dirty && !moving {
                moving = view.advance(now);
            }
            // a picture is drawn when one is due, on the panel's grid, however many touches came since the
            // last, and what moves, or goes with a finger, is where it is at that picture's own instant
            if dirty || moving {
                early = if said_so { Duration::ZERO } else { violet::frame::due() };
                if early.is_zero() {
                    moving = view.advance(violet::frame::time());
                    match &mut view {
                        View::Maps(maps) => maps.draw(&mut cv, &old),
                        View::Compass(compass) => compass.draw(&mut cv),
                    }
                    screen.show_all(&cv);
                    dirty = false;
                }
            }
        }
        let mut wait = next.saturating_duration_since(Instant::now());
        if let View::Maps(maps) = &view {
            if let Some(at) = maps.wake() {
                wait = wait.min(at.saturating_duration_since(Instant::now()));
            }
        }
        if !early.is_zero() {
            wait = early;
        } else if active && moving {
            wait = violet::frame::due();
            said = wait.is_zero();
        }
        let first = if !active {
            match input.recv() {
                Ok(event) => event,
                Err(_) => break,
            }
        } else {
            match input.recv_timeout(wait) {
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
                        View::Maps(maps) => maps.leave(),
                        View::Compass(compass) => compass.leave(),
                    }
                }
                if evt.focus_gained() {
                    match &mut view {
                        View::Maps(maps) => maps.arrive(),
                        View::Compass(compass) => compass.arrive(),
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
                (View::Maps(maps), device::TOUCH_DOWN) => maps.down(x, y, at),
                (View::Maps(maps), device::TOUCH_MOVE) => maps.moved(x, y, at),
                (View::Maps(maps), device::TOUCH_UP) => maps.up(x, y, at),
                (View::Compass(compass), device::TOUCH_DOWN) => compass.down(x, y),
                (View::Compass(compass), device::TOUCH_MOVE) => compass.moved(x, y, at),
                (View::Compass(compass), device::TOUCH_UP) => compass.up(at),
                (View::Maps(maps), _) => {
                    if let Some(key) = keyboard::from_event(&evt) {
                        maps.typed(key);
                    }
                }
                _ => continue,
            }
            dirty = true;
        }
    }
}
