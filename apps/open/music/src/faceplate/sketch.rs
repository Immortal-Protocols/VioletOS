//! The genres drawn by hand (faceplate os/genre-sketch.js, round 42): one instrument each on a
//! 64 grid, drawn as a marker draws, roughened by a turbulence filter whose seed steps through
//! `SEEDS` seeds `FPS` times a second (8 Dec, the owner: "make music icons animate"), three
//! filters a third of a cycle apart so neighbours do not move in step.
//!
//! (9 Dec, the owner: Music's genre pictures "don't look like localhost") The drawings are the
//! browser's own pixels: tools/render_marks.mjs renders every genre at every seed from the
//! design's sketchIcon and SKETCH_FILTER (the seed set in place of the <animate>) at the sizes Music
//! draws them (`.mx-gs` 56 in a genre's pill), kept in /etc/marks/pixels-112.bin. (The design's genre
//! tile at 88 and its page at 112 are gone since faceplate 8157a77: until the pills are ported, those
//! are these pixels scaled.)
//! and laid by violet's marks::pixels. A genre the design has no drawing of is House's, as there.
use violet::{
    faceplate::{interactions::genre_sketch, marks::pixels, SCALE},
    Canvas, Color,
};

/// The seeds the noise steps through, and how many steps a second.
pub const SEEDS: usize = genre_sketch::SEEDS as usize;
pub const FPS: f32 = genre_sketch::FPS;
/// How often some drawing takes its next seed: the three noises step a third of a step apart.
pub const TICKS: f32 = FPS * 3.0;

/// The genres the design draws (os/genre-sketch.js `P`, in its order), and Favourites.
pub const DRAWN: [&str; NAMES_N] = NAMES;
/// (9 Dec, item 42) and Favourites' heart in the same hand (the owner: "change it to a rough
/// marker design"), drawn beside the genres on the first page and at the head of its page.
const NAMES_N: usize = 19;
const NAMES: [&str; NAMES_N] = ["Future French House", "Latin House", "House", "Synth-Pop", "Indie Pop", "Classic Rock", "Punk Rock", "Boom Bap", "Lo-Fi Hip-Hop", "Country Pop", "Cool Jazz", "Jazz Fusion", "Techno", "Latin Techno", "Indie Folk", "Thrash Metal", "Progressive Metal", "Cinematic Hip-Hop", "Favourites"];

/// The drawing a genre has: its own, or House's.
pub fn drawing(name: &str) -> &str {
    if DRAWN.contains(&name) { name } else { "House" }
}

/// Which of the three noises a genre takes (the reference: the sum of its letters, mod 3), so
/// neighbours do not move in step.
pub fn phase(name: &str) -> usize {
    name.chars().map(|c| c as usize).sum::<usize>() % 3
}

/// The seed shown at `t` seconds by a drawing of `phase`: its filter's <animate> begins
/// `phase × SEEDS / FPS / 3` s before the page (genre-sketch.js `begin`), a third of a cycle on.
pub fn seed_at(t: f64, phase: usize) -> usize {
    ((t * FPS as f64 * 3.0 + (phase * SEEDS) as f64) / 3.0).floor() as usize % SEEDS
}

/// Lay genre `name`'s drawing at `seed`, `side` points square at (x, y), in `ink`: false when
/// there are no pixels for that size.
pub fn draw(cv: &mut Canvas, name: &str, seed: usize, x: f32, y: f32, side: f32, ink: Color) -> bool {
    pixels::draw(cv, drawing(name), seed, x * SCALE, y * SCALE, side * SCALE, ink)
        || pixels::draw_scaled(cv, drawing(name), seed, x * SCALE, y * SCALE, side * SCALE, PILL, ink)
}

/// The size the genres are made at (device px): `.mx-gs`, 56 in a genre's pill.
const PILL: u16 = 112;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_genre_has_the_browsers_drawing_at_both_sizes() {
        for name in DRAWN {
            for side in [56.0, 112.0] {
                assert!(pixels::has(name, side * SCALE), "{name} at {side}");
            }
        }
        assert_eq!(drawing("Polka"), "House");
        // the reference's three noises: the letters of "House" sum to 516
        assert_eq!(phase("House"), 516 % 3);
    }

    #[test]
    fn the_three_noises_step_a_third_of_a_step_apart() {
        // phase 0 steps at 0, 1/8 …; phase 1 is 4/3 of a step on, so it steps at 1/24 after
        let step = 1.0 / FPS as f64;
        assert_eq!(seed_at(0.0, 0), 0);
        assert_eq!(seed_at(step * 0.5, 1), 1);
        assert_eq!(seed_at(step * 0.7, 1), 2);
        assert_eq!(seed_at(step * 0.5, 2), 3);
        assert_eq!(seed_at(step * 4.0, 0), 0);
    }

    #[test]
    fn a_drawing_lays_ink() {
        let mut cv = Canvas::new(400, 400);
        assert!(draw(&mut cv, "Techno", 2, 10.0, 10.0, 56.0, 0xff00_0000));
        // (the old tiles' 88: the pill's pixels, scaled)
        let mut big = Canvas::new(400, 400);
        big.fill(big.bounds(), 0xffff_ffff);
        cv.fill(cv.bounds(), 0xffff_ffff);
        assert!(draw(&mut cv, "Techno", 2, 10.0, 10.0, 56.0, 0xff00_0000));
        assert!(draw(&mut big, "Techno", 2, 10.0, 10.0, 88.0, 0xff00_0000));
        let ink = |c: &Canvas| (0..400).flat_map(|y| (0..400).map(move |x| (x, y))).filter(|&(x, y)| c.get(x, y) & 0xff < 0x80).count();
        assert!(ink(&big) > ink(&cv) * 2, "{} {}", ink(&big), ink(&cv));
    }
}
