//! What java/violet/Glass.java calls: the app's screen, text and touches.
//! The app opens the same /dev/violet files any app does, so what it may see
//! and draw on is the Open Runtime's decision, not this library's.
//! Everything here is called from the one thread that runs the activity.
use jni_sys::{jclass, jfloat, jint, jintArray, jlong, jstring, JNIEnv};
use std::time::Duration;
use violet::{device, Canvas, Events, Face, Fonts, Rect, Screen};

// It keeps what is freed. musl's gives it back at once: parsing one font is
// then 600 mmap and munmap calls, which take the phone's runtime a second.
#[global_allocator]
static MEMORY: dlmalloc::GlobalDlmalloc = dlmalloc::GlobalDlmalloc;

struct Glass {
    screen: Screen,
    canvas: Canvas,
    events: Events,
    fonts: Fonts,
    /// Faces by size and weight, the latest last.
    faces: Vec<(u32, bool, Face)>,
}
struct Cell(std::cell::UnsafeCell<Option<Glass>>);
// One thread draws (above).
unsafe impl Sync for Cell {}
static GLASS: Cell = Cell(std::cell::UnsafeCell::new(None));
/// `open` succeeded before anything else is called (Glass.java).
#[allow(clippy::mut_from_ref)]
fn glass() -> &'static mut Glass {
    unsafe { &mut *GLASS.0.get() }.as_mut().expect("Glass.open first")
}

const FACES: usize = 8;
fn face(size: f32, bold: bool) -> &'static Face {
    let g = glass();
    let key = (size.to_bits(), bold);
    if let Some(i) = g.faces.iter().position(|f| (f.0, f.1) == key) {
        let f = g.faces.remove(i);
        g.faces.push(f);
    } else {
        if g.faces.len() == FACES {
            g.faces.remove(0);
        }
        let made = if bold { g.fonts.medium(size) } else { g.fonts.regular(size) };
        g.faces.push((key.0, key.1, made));
    }
    &g.faces.last().unwrap().2
}

fn string(env: *mut JNIEnv, s: jstring) -> String {
    if s.is_null() {
        return String::new();
    }
    unsafe {
        let n = (**env).GetStringLength.unwrap()(env, s);
        let mut units = vec![0u16; n as usize];
        (**env).GetStringRegion.unwrap()(env, s, 0, n, units.as_mut_ptr());
        String::from_utf16_lossy(&units)
    }
}

fn rect(l: jfloat, t: jfloat, r: jfloat, b: jfloat) -> Rect {
    Rect::new(l.round() as i32, t.round() as i32, r.round() as i32, b.round() as i32)
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_open(_: *mut JNIEnv, _: jclass) -> jint {
    let (Ok(mut screen), Ok(events)) = (Screen::open(), device::events()) else { return 0 };
    let canvas = screen.canvas();
    unsafe { *GLASS.0.get() = Some(Glass { screen, canvas, events, fonts: Fonts::faceplate(), faces: Vec::new() }) };
    ((device::W << 16) | device::H) as jint
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_clip(_: *mut JNIEnv, _: jclass, l: jint, t: jint, r: jint, b: jint) {
    glass().canvas.set_clip(Rect::new(l, t, r, b));
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_roundRect(_: *mut JNIEnv, _: jclass, l: jfloat, t: jfloat, r: jfloat, b: jfloat, radius: jfloat, color: jint) {
    let (c, color) = (&mut glass().canvas, color as u32);
    match (color >> 24, radius > 0.0) {
        (0, _) => {}
        (255, false) => c.fill(rect(l, t, r, b), color),
        (a, _) => c.round_rect_alpha(rect(l, t, r, b), radius.max(0.0), color | 0xff00_0000, a as f32 / 255.0),
    }
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_circle(_: *mut JNIEnv, _: jclass, x: jfloat, y: jfloat, radius: jfloat, color: jint) {
    glass().canvas.circle(x, y, radius, color as u32 | 0xff00_0000);
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_line(_: *mut JNIEnv, _: jclass, x0: jfloat, y0: jfloat, x1: jfloat, y1: jfloat, width: jfloat, color: jint) {
    glass().canvas.line(x0, y0, x1, y1, width, color as u32 | 0xff00_0000);
}

/// `y` is the baseline, as in Android's Canvas.drawText.
#[no_mangle]
pub extern "system" fn Java_violet_Glass_text(env: *mut JNIEnv, _: jclass, s: jstring, x: jfloat, y: jfloat, size: jfloat, bold: jint, color: jint) {
    let f = face(size, bold != 0);
    f.draw(&mut glass().canvas, &string(env, s), x.round() as i32, y.round() as i32, color as u32 | 0xff00_0000);
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_textWidth(env: *mut JNIEnv, _: jclass, s: jstring, size: jfloat, bold: jint) -> jint {
    face(size, bold != 0).width(&string(env, s))
}

/// The face's ascent in the high half, its descent in the low one, in pixels.
#[no_mangle]
pub extern "system" fn Java_violet_Glass_textHeight(_: *mut JNIEnv, _: jclass, size: jfloat, bold: jint) -> jint {
    let f = face(size, bold != 0);
    (f.ascent() << 16) | (-f.descent() & 0xffff)
}

#[no_mangle]
pub extern "system" fn Java_violet_Glass_show(_: *mut JNIEnv, _: jclass, l: jint, t: jint, r: jint, b: jint) {
    let g = glass();
    g.screen.show(&g.canvas, Rect::new(l, t, r, b));
}

/// The next event into `out`: kind, code, x, y, value. Its time in
/// microseconds, 0 if none came in `millis` (below 0: waits), -1 once the
/// stream has ended.
#[no_mangle]
pub extern "system" fn Java_violet_Glass_event(env: *mut JNIEnv, _: jclass, out: jintArray, millis: jint) -> jlong {
    use std::sync::mpsc::RecvTimeoutError::Timeout;
    let events = &glass().events;
    let e = if millis < 0 {
        match events.recv() {
            Ok(e) => e,
            Err(_) => return -1,
        }
    } else {
        match events.recv_timeout(Duration::from_millis(millis as u64)) {
            Ok(e) => e,
            Err(Timeout) => return 0,
            Err(_) => return -1,
        }
    };
    let words = [e.kind as jint, e.code as jint, e.x, e.y, e.value];
    unsafe { (**env).SetIntArrayRegion.unwrap()(env, out, 0, words.len() as jint, words.as_ptr()) };
    e.t_us.max(1) as jlong
}
