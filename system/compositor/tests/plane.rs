//! What of Display's plane is written in a picture (plane.rs): never less than what is another thing in it, and hardly more.
use super::*;
use super::super::{ask_card::Way, pad_page::{Pad, Page}, things::things};
use crate::{display::{CLASSIC_W, PIXELS}, trusted::Mode};

/// Two buffers, and what is written into which.
struct Two {
    fb: [Vec<u32>; 2],
    at: usize,
    written: u64,
}
impl Hardware for Two {
    fn classic_row(&mut self, _client: u32, _y: usize, _out: &mut [u32; CLASSIC_W]) {}
    fn scanout(&mut self) -> &mut [u32] {
        panic!("nothing is drawn there directly, and nothing read")
    }
    fn put_row(&mut self, y: u32, x0: u32, px: &[u32]) {
        let from = (y * W + x0) as usize;
        self.fb[self.at][from..from + px.len()].copy_from_slice(px);
        self.written += px.len() as u64;
    }
    fn ticks(&mut self) -> u32 { 0 }
    fn ticks_per_ms(&mut self) -> u32 { 1000 }
    fn glyph(&self, _c: u8) -> Option<[u8; 5]> { None }
}
fn pad() -> Pad {
    Pad { mode: Mode::Entry, keyboard: false, shift: false, title: "NEW PASSCODE", note: "", wait: 0, notes: 0, warnings: 0, finger: "", typed: 4, wrong: None }
}
/// Each picture of the way there, a rest, and the way back, turned round once in the middle.
fn ways(card: bool) -> Vec<Way> {
    let mut w = Way::SHUT;
    let mut all = Vec::new();
    for open in [true, false, true, false] {
        for i in 0..60 {
            let there = w.step(1.0 / 60.0, open, card);
            all.push(w);
            if there || all.len() < 40 && i == 7 && !open {
                break;
            }
        }
        all.extend([w; 2]);
    }
    all
}

/// Whatever was in a buffer, afterwards it is this picture, every pixel of it, as if all of it had been drawn there anew; and it is what `Page::draw` draws over a page (so the black is that of the outline asked at every pixel, but for a hundredth). A picture of the pad's way writes half of the glass at the
/// most, and one in which nothing is another nothing but the rows of the time.
#[test]
fn what_is_written_is_what_differs() {
    let it = pad();
    let mut hw = Two { fb: [vec![0; PIXELS], vec![0; PIXELS]], at: 0, written: 0 };
    let (mut plane, mut strip) = (Box::new(Plane::new()), Box::new([0; W as usize * STRIP]));
    let mut clear = [0u32; 2];
    let mut spent = Vec::new();
    let ways = ways(false);
    for (i, way) in ways.iter().enumerate() {
        let page = Page::new(&it, way, &Body::new(0.0, 0.0, 0.0));
        things().begin(|t| page.lay(t));
        let rows = page.rows().clamp(TOP, H);
        let picture = Picture { body: &page.body, things: things(), stands: page.stands() };
        hw.at = i % 2;
        hw.written = 0;
        let n = plane.paint(&mut hw, &mut strip, i % 2, clear[i % 2], rows, &picture, |_| (), |_| ());
        clear[i % 2] = rows;
        assert_eq!(n, hw.written);
        spent.push(n);
        // the same, drawn onto nothing
        let mut new = Two { fb: [vec![0; PIXELS], Vec::new()], at: 0, written: 0 };
        Box::new(Plane::new()).paint(&mut new, &mut strip, 0, 0, rows, &picture, |_| (), |_| ());
        let (have, want) = (&hw.fb[i % 2][..(rows * W) as usize], &new.fb[0][..(rows * W) as usize]);
        if let Some(k) = (0..want.len()).find(|k| have[*k] != want[*k]) {
            panic!("picture {i}, at {}: ({}, {}) is {:08x} and not {:08x}", way.at, k as u32 % W, k as u32 / W, have[k], want[k]);
        }
        // and over a page: as it is drawn there
        if i % 5 == 0 {
            let drawn = super::super::ask_card::tests::on_page(|p| page.draw(p));
            let far = (0..want.len()).map(|k| {
                let (over, page) = (want[k], super::super::ask_card::tests::PAGE);
                let a = over >> 24;
                (0..3).map(|s| (((over >> (8 * s) & 255) * a + (page >> (8 * s) & 255) * (255 - a)) / 255).abs_diff(drawn[k] >> (8 * s) & 255)).max().unwrap()
            }).max().unwrap();
            assert!(far <= 6, "picture {i}: {far} from what is drawn over a page");
        }
    }
    let top = (TOP * W) as u64;
    let rests: Vec<u64> = (2..ways.len()).filter(|i| ways[*i] == ways[i - 2] && ways[*i] == ways[i - 1]).map(|i| spent[i]).collect();
    println!("pixels written, of 1152000: {spent:?}");
    // (the first two are the whole of a buffer each; what stands there is written again in every picture)
    assert!(spent[2..].iter().all(|n| *n < 600_000) && !rests.is_empty(), "{spent:?}");
    assert!(spent.iter().sum::<u64>() / (spent.len() as u64) < 400_000 && spent.iter().all(|n| *n >= top));
}

/// `PAD_COST=1`: what each picture of the pad's way and of a question's costs on this machine, compiled as the phone does it (`-Copt-level=z`; there it is eight times as much, measured on 28 December).
#[test]
fn what_a_picture_costs() {
    if std::env::var_os("PAD_COST").is_none() {
        return;
    }
    let (it, ask) = (pad(), crate::trusted::Ask::new(7, crate::trusted::CAP_SCREEN_APP, b"Notes", false));
    let (pair, system) = (crate::trusted::Ask::pair(7, b"Headphones", b"482913", crate::trusted::PAIR_NUMERIC), crate::trusted::Ask::owner_os(7, crate::trusted::CAP_OWNER_TRY, b"A MacBook Pro with a long name", *b"1A2B-3C4D"));
    for (what, ask) in [("the pad", None), ("a question", Some(ask)), ("a pairing", Some(pair)), ("a system", Some(system))] {
        let ways = ways(ask.is_some());
        let asked = super::super::asked(ask.as_ref(), false);
        let mut best = vec![(f64::MAX, 0u64); ways.len()];
        for _ in 0..std::env::var("PAD_TIMES").map_or(12, |n| n.parse().unwrap()) {
            let mut hw = Two { fb: [vec![0; PIXELS], vec![0; PIXELS]], at: 0, written: 0 };
            let (mut plane, mut strip) = (Box::new(Plane::new()), Box::new([0; W as usize * STRIP]));
            let mut clear = [0u32; 2];
            for (i, way) in ways.iter().enumerate() {
                let t = std::time::Instant::now();
                hw.at = i % 2;
                let (page, card);
                let (body, stands, rows) = if ask.is_none() {
                    page = Page::new(&it, way, &Body::new(0.0, 0.0, 0.0));
                    things().begin(|t| page.lay(t));
                    (&page.body, page.stands(), page.rows())
                } else {
                    card = super::super::Card::new(&asked, way, 0.0);
                    things().begin(|t| card.lay(t));
                    (&card.body, card.stands(), card.rows())
                };
                let rows = rows.clamp(TOP, H);
                let n = plane.paint(&mut hw, &mut strip, i % 2, clear[i % 2], rows, &Picture { body, things: things(), stands }, |_| (), |_| ());
                clear[i % 2] = rows;
                best[i] = (best[i].0.min(t.elapsed().as_secs_f64() * 1000.0), n);
            }
        }
        let (all, most) = (best.iter().map(|b| b.0).sum::<f64>() / best.len() as f64, best.iter().map(|b| b.0).fold(0.0, f64::max));
        println!("{what}: {all:.2} ms a picture, {most:.2} at the most; {} px written, {} at the most", best.iter().map(|b| b.1).sum::<u64>() / best.len() as u64, best.iter().map(|b| b.1).max().unwrap());
    }
}
