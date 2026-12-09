//! (9 Dec) Home under a card another application draws over it (Faceplate os/pairsheet.js: the
//! first run's "Pair with your Mac" is a card over Home, under the sheet's scrim; reference
//! owner-setup-pair-sheet).
//!
//! The card is the agent's: the pairing code's secret, the relay, the camera and the pairing
//! itself live only there, and none of it may pass through anything another application can
//! read. What the agent lacks is Home's picture, which only Home has (every application draws
//! into a surface of its own). So Home hands its picture over: when its first-run key is touched
//! it writes the frame it shows to `PATH`, a reserved /tmp name only Home and the agent may reach
//! (both name it in their manifests: `tmp: .home-under`), says `ui.agent sheet` and opens the
//! agent, which takes the picture (and removes the file) and draws its card over it.
//!
//! The picture is kept as runs of one colour (Home is mostly flat: a few hundred KiB, not the
//! 4.6 MiB of the frame): "VHU1", the width and the height (u16 each), then (count u16, colour
//! u32) pairs, little-endian, until every pixel is said.
use crate::Canvas;

/// The reserved /tmp name (runtime policy: a dot name only image apps whose manifests name it reach).
pub const PATH: &str = "/tmp/.home-under";
/// The shared setting Home sets before it opens the agent, and the word that asks for the card.
pub const HINT: &str = "ui.agent";
pub const SHEET: &str = "sheet";
/// What the agent leaves in the hint once it has read it.
pub const READ: &str = "-";
const MAGIC: &[u8; 4] = b"VHU1";

/// The picture of `w` × `h` pixels as runs.
pub fn encode(px: &[u32], w: usize, h: usize) -> Vec<u8> {
    let mut out = Vec::with_capacity(64 * 1024);
    out.extend_from_slice(MAGIC);
    out.extend_from_slice(&(w as u16).to_le_bytes());
    out.extend_from_slice(&(h as u16).to_le_bytes());
    let px = &px[..(w * h).min(px.len())];
    let mut i = 0;
    while i < px.len() {
        let c = px[i];
        let mut n = 1;
        while i + n < px.len() && px[i + n] == c && n < u16::MAX as usize {
            n += 1;
        }
        out.extend_from_slice(&(n as u16).to_le_bytes());
        out.extend_from_slice(&c.to_le_bytes());
        i += n;
    }
    out
}

/// The picture back: (width, height, pixels), or None when the bytes are not one whole picture.
pub fn decode(bytes: &[u8]) -> Option<(usize, usize, Vec<u32>)> {
    if bytes.len() < 8 || &bytes[..4] != MAGIC {
        return None;
    }
    let w = u16::from_le_bytes([bytes[4], bytes[5]]) as usize;
    let h = u16::from_le_bytes([bytes[6], bytes[7]]) as usize;
    let mut px = Vec::with_capacity(w * h);
    for run in bytes[8..].chunks(6) {
        if run.len() != 6 {
            return None;
        }
        let n = u16::from_le_bytes([run[0], run[1]]) as usize;
        if n == 0 || px.len() + n > w * h {
            return None;
        }
        px.resize(px.len() + n, u32::from_le_bytes([run[2], run[3], run[4], run[5]]));
    }
    (px.len() == w * h).then_some((w, h, px))
}

/// Home: leave the picture it shows for the agent.
pub fn leave(c: &Canvas) -> bool {
    std::fs::write(PATH, encode(&c.px, c.w, c.h)).is_ok()
}

/// The agent: take the picture Home left (the file goes), as a canvas of the screen's size.
pub fn take() -> Option<Canvas> {
    let bytes = std::fs::read(PATH).ok()?;
    let _ = std::fs::remove_file(PATH);
    let (w, h, px) = decode(&bytes)?;
    if w != crate::W || h != crate::H {
        return None;
    }
    let mut c = Canvas::new(w, h);
    c.px.copy_from_slice(&px);
    Some(c)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_comes_back_as_it_was_and_flat_ones_are_small() {
        let (w, h) = (720, 1600);
        let mut px = vec![0xffff_ffffu32; w * h];
        for (i, p) in px.iter_mut().enumerate().skip(1000).step_by(7).take(5000) {
            *p = 0xff00_0000 | i as u32;
        }
        // a run longer than a count can say
        for p in px[200_000..300_000].iter_mut() {
            *p = 0xff0f_0f0f;
        }
        let bytes = encode(&px, w, h);
        assert!(bytes.len() < 64 * 1024, "{}", bytes.len());
        assert_eq!(decode(&bytes), Some((w, h, px)));
    }

    #[test]
    fn what_is_not_one_whole_picture_is_refused() {
        let px = vec![1u32; 12];
        let bytes = encode(&px, 4, 3);
        assert!(decode(&bytes[..bytes.len() - 1]).is_none());
        assert!(decode(&bytes[..bytes.len() - 6]).is_none(), "a pixel short");
        assert!(decode(b"VHU0\x04\x00\x03\x00").is_none());
        let mut more = bytes.clone();
        more.extend_from_slice(&[1, 0, 0, 0, 0, 0]);
        assert!(decode(&more).is_none(), "a pixel too many");
    }
}
