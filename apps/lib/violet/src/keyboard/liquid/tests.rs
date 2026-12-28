//! The colour the liquid under the likely word has: that of the page over the keyboard. (How it lies there, comes and goes with a keyboard is asked in keyboard.rs.)
use super::*;

const LIGHT: (Color, Color, Color) = (0xFFE3_E3E3, 0xFFFF_FFFF, 0xFF0F_0F0F);
const DARK: (Color, Color, Color) = (0xFF22_2222, 0xFF46_4646, 0xFFFF_FFFF);
const TOP: i32 = 60;

/// A page with the tray on it, and the liquid round a word in its middle; `page` says the colour of each of its pixels.
struct Shows {
    c: Canvas,
    l: Liquid,
    now: Instant,
    tones: (Color, Color, Color),
}
impl Shows {
    fn new(tones: (Color, Color, Color)) -> Shows {
        let now = Instant::now();
        let mut l = Liquid::new(now);
        l.goes(Some(Word { at: 1, word: "nach".into(), middle: 180.0, half: 26.2, finger: false }), now, 0.1, true);
        Shows { c: Canvas::new(720, 220), l, now, tones }
    }
    /// The next picture, 16.7 ms on: what the liquid is in its middle.
    fn picture(&mut self, page: impl Fn(i32, i32) -> Color) -> Color {
        self.now += Duration::from_micros(16_667);
        self.l.tick(self.now);
        for y in 0..220 {
            for x in 0..720 {
                self.c.px[(y * 720 + x) as usize] = page(x, y);
            }
        }
        self.c.soft_rect(Rect::new(0, TOP, 720, 600), TRAY_ROUND * SCALE, self.tones.0);
        self.l.draw(&mut self.c, TOP, self.tones, None, 0.0);
        self.c.px[((TOP + 40) * 720 + 360) as usize]
    }
}
fn far(a: Color, b: Color) -> f32 {
    channels(a).iter().zip(channels(b)).map(|(a, b)| (a - b).abs()).fold(0.0, f32::max)
}

/// (The owner, 28 December: "on black it also has to be black, basically whatever colour the background is you are on, this key becomes that".)
#[test]
fn it_is_the_colour_of_the_page_over_the_keyboard() {
    // white, black, and a page in a colour, with either keyboard
    for page in [0xFFFF_FFFFu32, 0xFF00_0000, 0xFF30_90D0, 0xFFFA_F6EC, 0xFF7A_2E1C] {
        for tones in [LIGHT, DARK] {
            let mut s = Shows::new(tones);
            assert!(far(s.picture(|_, _| page), page) <= 1.0, "{page:x} on {:x}", tones.0);
            // (with it the page and the liquid are one: at the edge of the tray there is no line between them)
            let row = |y: i32| s.c.px[((TOP + y) * 720 + 360) as usize];
            assert!((-3..10).all(|y| far(row(y), page) <= 1.0) && s.c.px[((TOP + 40) * 720 + 60) as usize] == tones.0 && !s.l.moving(), "{page:x}");
        }
    }
    // lines of text over the keyboard, wherever they are just now: the page is white all the same, and nothing flickers while they run by
    let mut s = Shows::new(LIGHT);
    for n in 0..80 {
        let ink = s.picture(|x, y| if (y + 3 * n) % 46 < 22 && (x * 7 + (y + 3 * n) / 46 * 31) % 19 < 9 && x > 40 { 0xFF11_1111 } else { 0xFFFF_FFFF });
        assert!(far(ink, 0xFFFF_FFFF) <= 1.0 && !s.l.moving(), "{n}: {ink:x}");
    }
    // a picture: what it is over the keyboard, all in all
    let mut s = Shows::new(LIGHT);
    let of = |x: i32, y: i32| 0xFF00_0000 | (40 + x / 5) as u32 * 0x1_0000 | (90 + (x * 13 + y * 7) % 60) as u32 * 0x100 | (200 - x / 6) as u32;
    let tone = channels(s.picture(of));
    assert!((tone[0] - 112.0).abs() < 4.0 && (tone[1] - 119.5).abs() < 4.0 && (tone[2] - 140.0).abs() < 4.0, "{tone:?}");
    // a page as grey as the tray: a little lighter by day, darker in the dark, or one would not see it
    for (tones, is) in [(LIGHT, 0xF5), (DARK, 0x10)] {
        let mut s = Shows::new(tones);
        assert_eq!(s.picture(|_, _| tones.0) & 255, is);
    }
    // the keyboard is drawn for itself, over nothing: it is a key's; with the page only beside the tray's corners, that page's
    assert_eq!(Shows::new(LIGHT).picture(|_, _| 0) & 0xFF_FFFF, 0xFF_FFFF);
    assert!(far(Shows::new(DARK).picture(|_, y| if y < TOP { 0 } else { 0xFF60_2010 }), 0xFF60_2010) <= 1.0);
}

/// Another page while it is there: it goes to that evenly, in a fifth of a second, and rests.
#[test]
fn it_goes_to_another_colour_without_a_jump() {
    for (from, to) in [(0xFFFF_FFFFu32, 0xFF20_6048u32), (0xFF00_0000, 0xFFFF_FFFF), (0xFFFF_FFFF, 0xFF00_0000)] {
        let mut s = Shows::new(LIGHT);
        for _ in 0..5 { s.picture(|_, _| from); }
        let way: Vec<f32> = (0..24).map(|_| { let c = s.picture(|_, _| to); far(c, from) / far(from, to) }).collect();
        assert!(way.windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] < 0.2) && way[0] < 0.05 && way[12] > 0.94 && way[23] > 0.995, "{way:?}");
        assert!(!s.l.moving() && !s.l.tick(s.now + Duration::from_millis(16)), "and then nothing is drawn");
    }
}

/// Its word is to be read on any page: at least 4.5 to 1, with the tray's own ink where that is enough.
#[test]
fn the_word_on_it_is_read_on_any_page() {
    let mut own = 0;
    for tones in [LIGHT, DARK] {
        for page in (0..=255u32).step_by(15).flat_map(|v| [0xFF00_0000 | v * 0x1_0101, 0xFF00_0000 | v << 16 | (255 - v) << 8 | 0x40, 0xFF20_0000 | v << 8 | v]) {
            let mut s = Shows::new(tones);
            let ground = s.picture(|_, _| page);
            let ink = s.l.ink(tones.2).unwrap_or(tones.2);
            assert!(contrast(ground, ink) >= 4.5, "{page:x}: {ink:x} on {ground:x} is {}", contrast(ground, ink));
            own += usize::from(ink == tones.2);
        }
    }
    assert!(own > 40, "{own}");
}

/// A light keyboard over a black page: on the liquid the word is white, beside it words are black, and a letter that is half on it is both.
#[test]
fn a_letter_half_on_it_has_both_inks() {
    let mut s = Shows::new(LIGHT);
    s.picture(|_, _| 0xFF00_0000);
    let own = s.l.ink(LIGHT.2).expect("black is not read on black");
    let was = s.l.under(&s.c);
    let before = s.c.px.to_vec();
    let mut words = Canvas::new(720, s.l.rows());
    words.fill(words.bounds(), 0xFF00_0000);
    words.fill(Rect::new(0, 38, 720, 42), 0xFFFF_FFFF);
    s.l.writes(&mut s.c, &words, [LIGHT.2, own], was.clone());
    let at = |c: &[Color], x: i32, y: i32| c[((TOP + y) * 720 + x) as usize];
    assert_eq!((own, at(&s.c.px, 360, 40), at(&s.c.px, 360, 30)), (0xFFFF_FFFF, 0xFFFF_FFFF, 0xFF00_0000));
    // (outside of it nothing is written: those letters are there already)
    let changed: Vec<i32> = (0..720).filter(|x| at(&s.c.px, *x, 40) != at(&before, *x, 40)).collect();
    assert!(changed[0] > was.0.x0 && changed[changed.len() - 1] < was.0.x1 && changed.len() > 120, "{} to {}", changed[0], changed[changed.len() - 1]);
    let edge: Vec<u32> = changed.iter().map(|x| at(&s.c.px, *x, 40) & 255).collect();
    assert!(edge[0] < 0xFF && edge[edge.len() / 2] == 0xFF, "where it ends there is some of both: {:x}", edge[0]);
}
