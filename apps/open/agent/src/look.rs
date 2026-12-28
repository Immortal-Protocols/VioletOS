//! A picture that goes with a question: one taken with the rear camera, or one of the application the person came from. It
//! waits small in the composer, lies in /data until the Mac has it, and goes there in pieces before its message
//! (docs/agent-protocol.md).
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::sync::Arc;
use std::time::Duration;

use violet::Canvas;

use crate::{chat::PICTURE, control, jpeg, secure};

/// The small picture in the composer, device px.
pub const THUMB: usize = 112;
/// The long side of what is sent.
const LONG: usize = 1024;
/// A piece on its way: as an app's picture for the model (llm.rs).
pub const PIECE: usize = 12 << 10;

#[derive(Clone)]
pub struct Held {
    pub path: String,
    pub thumb: Vec<u32>,
    /// "a photo" or "a picture of the screen", as the talk says it.
    pub what: &'static str,
}

pub enum Seen {
    /// What the camera sees, upright: width, height, pixels.
    Preview(usize, usize, Vec<u32>),
    Taken(Result<Held, String>),
}

fn hold(w: usize, h: usize, rgb: &[u8], what: &'static str, exact: bool) -> Result<Held, String> {
    let (w, h, rgb) = jpeg::within(w, h, rgb, LONG);
    // (letters on a screen stay sharp in a PNG, and it is small there)
    let data = if exact { control::png(w as u32, h as u32, &rgb) } else { jpeg::encode(w, h, &rgb, 82) };
    let path = format!("{PICTURE}{}", secure::hex(&secure::random::<8>()));
    std::fs::write(&path, data).map_err(|_| "There is no room left for a picture.".to_string())?;
    let side = w.min(h);
    let (x0, y0) = ((w - side) / 2, (h - side) / 2);
    let thumb = (0..THUMB * THUMB)
        .map(|i| {
            let p = ((y0 + i / THUMB * side / THUMB) * w + x0 + i % THUMB * side / THUMB) * 3;
            0xff00_0000 | u32::from(rgb[p]) << 16 | u32::from(rgb[p + 1]) << 8 | u32::from(rgb[p + 2])
        })
        .collect();
    Ok(Held { path, thumb, what })
}

/// The rear camera in colour until `stop`, or until `take`: then that picture.
pub fn camera(stop: Arc<AtomicBool>, take: Arc<AtomicBool>, out: Sender<Seen>) {
    std::thread::spawn(move || {
        let mut camera = match violet::camera::Camera::open() {
            Ok(c) => c,
            Err(e) => {
                println!("agent: camera: {e}");
                let _ = out.send(Seen::Taken(Err("The camera did not start.".into())));
                return;
            }
        };
        let mut develop = violet::camera::Develop::default();
        while !stop.load(Ordering::Relaxed) {
            let Ok(frame) = camera.next() else {
                std::thread::sleep(Duration::from_millis(200));
                continue;
            };
            develop.balance(&frame);
            let mut c = Canvas::new(frame.info.height as usize / 2, frame.info.width as usize / 2);
            let all = c.bounds();
            develop.draw(&frame, &mut c, all, 1);
            let taken = take.load(Ordering::Relaxed);
            let rgb: Vec<u8> = if taken { c.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]).collect() } else { Vec::new() };
            let (w, h) = (c.w, c.h);
            if out.send(Seen::Preview(w, h, c.px.to_vec())).is_err() {
                return;
            }
            if taken {
                let _ = out.send(Seen::Taken(hold(w, h, &rgb, "a photo", false)));
                return;
            }
        }
    });
}

/// What the application the person came from shows: the agent steps aside for it, looks, and comes back whatever came of it. `pairing`: the system lets only the paired
/// agent look, and only while its owner has that on (control.rs `see_once`).
pub fn before(name: String, pairing: Option<String>, out: Sender<Seen>) {
    std::thread::spawn(move || {
        let opened = violet::sys(&format!("open /apps/{name} explicit"));
        let seen = if opened.starts_with("ok") {
            std::thread::sleep(Duration::from_millis(700));
            control::see_once(pairing.as_deref())
        } else {
            Err("That application is not open any more.".into())
        };
        violet::sys("open /apps/agent");
        let _ = out.send(Seen::Taken(seen.and_then(|(w, h, rgb)| hold(w as usize, h as usize, &rgb, "a picture of the screen", true))));
    });
}

/// The records a picture goes to the Mac in (kind 0x42): its number, its size, where the piece belongs, the piece.
pub fn pieces(id: u32, data: &[u8]) -> impl Iterator<Item = Vec<u8>> + '_ {
    data.chunks(PIECE).enumerate().map(move |(n, piece)| [&id.to_le_bytes()[..], &(data.len() as u32).to_le_bytes(), &((n * PIECE) as u32).to_le_bytes(), piece].concat())
}

/// The number a message's picture goes under.
pub fn number(message: &str) -> u32 {
    u32::from_str_radix(message.get(..8).unwrap_or("0"), 16).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_in_pieces_that_say_where_they_belong() {
        let data: Vec<u8> = (0..30_000u32).map(|i| i as u8).collect();
        let all: Vec<Vec<u8>> = pieces(0x0102_0304, &data).collect();
        assert_eq!(all.len(), 3);
        let mut back = vec![0; data.len()];
        for p in &all {
            let word = |at: usize| u32::from_le_bytes(p[at..at + 4].try_into().unwrap()) as usize;
            assert_eq!((word(0), word(4)), (0x0102_0304, data.len()));
            back[word(8)..word(8) + p.len() - 12].copy_from_slice(&p[12..]);
        }
        assert_eq!(back, data);
        assert_eq!(number("0102030405060708"), 0x0102_0304);
    }
}
