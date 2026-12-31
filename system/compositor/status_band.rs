//! Rasterize the protected status bar using the same design tokens as Home.
use super::packed::{self, packed};
use super::{Hardware, Pen, VoiceRender, BAND_H, W};
#[allow(dead_code)]
#[path = "../../apps/lib/violet/src/faceplate/tokens.rs"]
mod tokens;
pub use self::tokens::theme::ash::light as colors;
/// What the night light leaves of red, green and blue (`0xRRGGBB`; all of it by day) on a board whose display engine cannot do that
/// (server.rs SCREEN_NIGHT). There the runtime makes the page warm, and what is printed over it here is made warm as well.
static WARM: core::sync::atomic::AtomicU32 = core::sync::atomic::AtomicU32::new(0x00ff_ffff);
/// True if it is another warmth than before.
pub fn set_warm(gains: [u8; 3]) -> bool {
    let warm = (gains[0] as u32) << 16 | (gains[1] as u32) << 8 | gains[2] as u32;
    WARM.swap(warm, core::sync::atomic::Ordering::Relaxed) != warm
}
/// A colour in that light.
fn warmed(color: u32) -> u32 {
    in_light(color, WARM.load(core::sync::atomic::Ordering::Relaxed))
}
fn in_light(color: u32, warm: u32) -> u32 {
    if warm == 0x00ff_ffff {
        return color;
    }
    let part = |shift: u32| ((color >> shift & 255) * (warm >> shift & 255) + 127) / 255 << shift;
    color & 0xff00_0000 | part(16) | part(8) | part(0)
}
/// The droplet's three dots outside Studio: the accent (in Studio they are white).
pub const DOTS_ACCENT: u32 = colors::ACCENT;

/// tools/build_faceplate_band.py: a 60-byte header, then the figures and the colon, the Wi-Fi sign, the words "LTE" and
/// "No SIM", the bolt, and the figures of the charge (see the tool for the layout).
/// `ATLAS` is for what is known at compile time; what is drawn is read from `atlas()`.
const ATLAS: &[u8] = include_bytes!("faceplate-band.alpha");
fn atlas() -> &'static [u8] {
    packed!("faceplate-band.alpha")
}
const SCALE: f32 = tokens::device::HANDSET.scale;
const INSET: u32 = (tokens::layout::INSET * SCALE) as u32;
const GAP: u32 = (tokens::space::S8 * SCALE) as u32;
/// How much lower the band's line stands than the middle of its 32: on the Moto G Play 2024 the front camera is a hole whose
/// middle is 43.7 px down (measured on 25 December 2026), and the time, the signal, the charge and the lamps stand on one
/// line with it, as what the phone's top edge says beside it does.
pub const LOWER: u32 = if cfg!(band_over_app) { 12 } else { 0 };
/// The rows of that line.
pub const LINE_ROWS: (u32, u32) = (MIDDLE - 20, MIDDLE + 20);
const MIDDLE: u32 = GAP + LOWER + 16;
const fn byte(i: usize) -> usize {
    ATLAS[i] as usize
}
/// `N` of them from `i` on. (Whatever is drawn reads such a table: `ATLAS[i]` while drawing would keep all of it in the service.)
const fn halves<const N: usize>(i: usize) -> [u32; N] {
    let (mut out, mut k) = ([0; N], 0);
    while k < N {
        out[k] = half(i + 2 * k);
        k += 1;
    }
    out
}
const fn half(i: usize) -> u32 {
    ATLAS[i] as u32 | (ATLAS[i + 1] as u32) << 8
}
const _: () = assert!(ATLAS[0] == b'F' && ATLAS[1] == b'B' && ATLAS[2] == b'A' && ATLAS[3] == b'7', "faceplate-band.alpha: run tools/build_faceplate_band.py");
/// The time is set in the size of the system's own words (14/20), each figure as wide as it is (27 December, late, the owner, of a figure 1 with a foot: "why is it always in this mono font"): a figure's cell, and how
/// far the pen goes on after each and after the colon (the eleventh), in sixteenths of a device px.
const TYPE_W: usize = byte(4);
const TYPE_H: usize = byte(5);
const fn advance(c: usize) -> u32 {
    const EACH: [u32; 11] = halves(16);
    EACH[c]
}
/// Wi-Fi; the words (their strips end where their advance ends, "LTE"'s in sixteenths); the bolt, which is not how much of a pixel it covers but how far that lies from its outline; the figures in the charge.
const WIFI_W: usize = byte(6);
const WIFI_H: usize = byte(7);
const LTE_W: usize = byte(8);
const NOSIM_W: usize = byte(9);
const BOLT_W: usize = byte(10);
const BOLT_H: usize = byte(11);
const SMALL_W: usize = byte(12);
const SMALL_H: usize = byte(13);
const LTE_ADV: u32 = half(14);
const fn small_advance(c: usize) -> u32 {
    const EACH: [u32; 11] = halves(38);
    EACH[c]
}
const TYPE_AT: usize = 60;
const WIFI_AT: usize = TYPE_AT + 11 * TYPE_W * TYPE_H;
const LTE_AT: usize = WIFI_AT + WIFI_W * WIFI_H;
const NOSIM_AT: usize = LTE_AT + LTE_W * TYPE_H;
const BOLT_AT: usize = NOSIM_AT + NOSIM_W * TYPE_H;
const SMALL_AT: usize = BOLT_AT + BOLT_W * BOLT_H;
const _: () = assert!(SMALL_AT + 10 * SMALL_W * SMALL_H == ATLAS.len(), "faceplate-band.alpha: run tools/build_faceplate_band.py");
/// Where what stands at the right ends.
const RIGHT: u32 = W - INSET;
/// What is there but not lit has so much of the ink: a line of the signal, and the rest of the charge, which has to carry its half of a figure.
const SOFT: f32 = 0.24;
const EMPTY: f32 = 0.40;
/// The charge is a body so wide and so high, round at its corners, full as far as it goes, with its figure in it (27 December, late: "having the percentage inside the bar would be better, … and then obviously lines, not this
/// weird thing with blobs"; 765 of the canvas).
pub const CHARGE: (u32, u32) = (54, 26);
/// While it charges there is no figure in it but a plain bolt over its middle, which reaches 3 px out of the body at either end, with a gap cut round it down to what lies behind (28 December: "for charging actually this icon that the Mac uses while charging is
/// good"; 904 of the canvas). The body stays as it is ("I don't like the charging battery thing expanding on being charged"). The figure is said by the phone's top edge as the cable goes in, by My Violet and by Settings.
/// How wide that gap is (device px), the same all round and round where the bolt is.
const BOLT_GAP: f32 = 2.6;
const CHARGE_ROUND: f32 = 9.4;
/// The lines of the signal: so wide, one so far from the next, so high.
const BARS: (u32, u32, [u32; 4]) = (5, 8, [8, 13, 18, 23]);
const BARS_W: u32 = 3 * BARS.1 + BARS.0;

/// Where the charge begins: always at the same place, whatever its figure.
pub const CHARGE_AT: u32 = RIGHT - CHARGE.0;
/// The band's status word past the minute, Wi-Fi, the battery and the signal (runtime/open/
/// trusted_ui.rs `band_status`): the data goes over the mobile network, LTE (bars.js `net`); the
/// battery is charging (`charging`: the bolt); the radio has no SIM (`nosim`: the words).
pub const ST_LTE: u32 = 1 << 28;
pub const ST_CHARGING: u32 = 1 << 29;
pub const ST_NO_SIM: u32 = 1 << 30;
/// The minute of the day takes the first fourteen bits. The next two say what the owner of the phone has in the battery (`fp.battery`, from the OS Store): no figure at all; or the figure while it charges too, a small bolt
/// at its right, and none over the middle.
pub const ST_PLAIN: u32 = 1 << 14;
pub const ST_BOTH: u32 = 1 << 15;
const MINUTE: u32 = ST_PLAIN - 1;
/// Studio's print (rgb 15 15 15) and its battery's number, white as its ground.
pub const STUDIO_INK: u32 = 0xff0f_0f0f;
const STUDIO_NUMBER: u32 = 0xffff_ffff;
/// The light print, over what is dark.
pub const LIGHT_INK: u32 = 0xfff2_f1ec;

/// The design's own easing for colour, opacity and size, cubic-bezier(0.2, 0, 0, 1) (faceplate
/// spring.rs `ease`): the bezier's x(s) = t found by halving, then y(s). Strong from the start,
/// a long soft end; never the symmetric smoothstep.
pub fn ease_out(t: f32) -> f32 {
    bezier(t, (0.2, 0.0, 0.0, 1.0))
}

/// cubic-bezier(x1, y1, x2, y2) at `t`: x(s) = t found by halving, then y(s).
#[inline(never)]
pub fn bezier(t: f32, (x1, y1, x2, y2): (f32, f32, f32, f32)) -> f32 {
    if t <= 0.0 {
        return 0.0;
    }
    if t >= 1.0 {
        return 1.0;
    }
    let bez = |s: f32, a: f32, b: f32| 3.0 * (1.0 - s) * (1.0 - s) * s * a + 3.0 * (1.0 - s) * s * s * b + s * s * s;
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    for _ in 0..20 {
        let mid = (lo + hi) * 0.5;
        if bez(mid, x1, x2) < t { lo = mid } else { hi = mid }
    }
    bez((lo + hi) * 0.5, y1, y2)
}

/// `under` with `ink` laid over it by `a` (0..255).
/// Straight-alpha Porter-Duff `source-over`: `rgb` (bits 23:0) at coverage `sa` (`0..=255`)
/// laid over `dst` (`0xAARRGGBB`). Opaque `dst` (`da == 255`) takes the fast path identical to
/// opaque blending; transparent `dst` (`da == 0`) emits straight coverage ARGB8888 for MDSS DPU.
pub(super) fn source_over(dst: u32, rgb: u32, sa: u32) -> u32 {
    if sa == 0 {
        return dst;
    }
    let rgb = rgb & 0x00ff_ffff;
    let da = dst >> 24;
    if sa >= 255 || da == 0 {
        return (sa.min(255) << 24) | rgb;
    }
    if da == 255 {
        let ch = |s: u32| ((((dst >> s) & 255) * (255 - sa) + ((rgb >> s) & 255) * sa + 127) / 255) << s;
        return 0xff00_0000 | ch(16) | ch(8) | ch(0);
    }
    let w_src = sa * 255;
    let w_dst = da * (255 - sa);
    let w_sum = w_src + w_dst;
    let out_a = ((w_sum + 127) / 255).clamp(1, 255);
    let half = w_sum / 2;
    let ch = |s: u32| ((((rgb >> s) & 255) * w_src + ((dst >> s) & 255) * w_dst + half) / w_sum).min(255) << s;
    (out_a << 24) | ch(16) | ch(8) | ch(0)
}

fn source_over_256(dst: u32, rgb: u32, w: u32) -> u32 {
    if w == 0 {
        return dst;
    }
    let rgb = rgb & 0x00ff_ffff;
    let da = dst >> 24;
    if w >= 256 || da == 0 {
        let a = if w >= 256 { 255 } else { ((w * 255 + 128) >> 8).max(1) };
        return (a << 24) | rgb;
    }
    if da == 255 {
        let ch = |s: u32| ((((dst >> s) & 255) * (256 - w) + ((rgb >> s) & 255) * w) >> 8) << s;
        return 0xff00_0000 | ch(16) | ch(8) | ch(0);
    }
    source_over(dst, rgb, (w * 255 + 128) >> 8)
}

fn blend(under: u32, ink: u32, a: u32) -> u32 {
    source_over(under, ink, a)
}

/// The atlas cell at `at` (w x h) laid over what is under it in `ink` at `share` (of 256), its
/// first row at screen row y and its first column at x, as far as the pen's clip lets it.
fn glyph_over(p: &mut Pen<impl Hardware>, at: usize, w: usize, h: usize, x: u32, y: u32, ink: u32, share: u32) {
    let cells = atlas();
    let (y0, y1) = (y.max(p.clip.y0), (y + h as u32).min(p.clip.y1));
    for sy in y0..y1 {
        let row = at + (sy - y) as usize * w;
        let Some((first, d)) = p.span(sy, x, x + w as u32) else { continue };
        let skip = (first - x) as usize;
        for (i, px) in d.iter_mut().enumerate() {
            let a = cells.get(row + skip + i).copied().unwrap_or(0) as u32 * share >> 8;
            if a != 0 {
                *px = blend(*px, ink, a);
            }
        }
    }
}

#[path = "voice_corners.rs"]
mod voice_corners;
pub use voice_corners::{VoiceStyle, CORNER_ROWS};

#[derive(Clone, Copy)]
pub struct HeaderColors {
    pub left: u32,
    pub accent: u32,
    pub right: u32,
}

impl HeaderColors {
    pub const INITIAL: Self = Self { left: colors::INK_1, accent: colors::ACCENT, right: colors::INK_1 };
    /// The other ink (`Passes`).
    pub fn other(self) -> Self {
        let other = |ink| between(1.0 - ((luma(ink) as f32 - DARKEST) / (LIGHTEST - DARKEST)).clamp(0.0, 1.0));
        Self { left: other(self.left), right: other(self.right), ..self }
    }
}
const DARKEST: f32 = luma(colors::INK_1) as f32;
const LIGHTEST: f32 = luma(LIGHT_INK) as f32;
/// The print's ink on its way from the dark one (0) to the light one (1); at both ends it is exactly that.
fn between(light: f32) -> u32 {
    if light >= 1.0 { LIGHT_INK } else { mix(colors::INK_1, LIGHT_INK, light) }
}

/// The ink the print has now, while it goes over from one to the other: all of it together. (On a page of the system that does not happen as it scrolls: faceplate/edges.rs keeps its ground there. It does where another page comes, or an
/// application has no such edge.)
#[derive(Clone, Copy)]
pub struct Turning {
    /// How far towards the light ink it is, and when that was (0: nothing was printed yet).
    light: f32,
    at: u64,
    /// How light it was behind it then.
    mean: u32,
}
impl Turning {
    pub const fn new() -> Self {
        Self { light: 0.0, at: 0, mean: 0 }
    }
    /// So long it takes (ns).
    const TAKES: f32 = 180e6;
    const PICTURE: u64 = 16_666_667;
    /// So far (of 255) the print has to be from what lies behind it to be read; and so much lighter or darker from one picture to the next, another page lies there.
    const READS: u32 = 72;
    const ANOTHER: u32 = 64;
    /// On towards `to`, on a ground so light (`mean`); `at_once`: nothing of the print is seen yet. It goes softly where something scrolls slowly from light to dark under it. Where another page comes from one picture to the next it is in
    /// its new ink with that picture. (It went softly there too for as long as a window was on its way: with every way Home from a dark page the time and the signs were white on white, and got dark over a fifth of a second. They were
    /// gone and came back: 28 December, the owner: "glitches and flashes all the time".)
    pub fn goes(&mut self, to: &HeaderColors, mean: u32, now: u64, at_once: bool) {
        let end = Self::end(to);
        let rests = self.light == 0.0 || self.light == 1.0;
        let another = mean.abs_diff(self.mean) >= Self::ANOTHER;
        if self.at == 0 || at_once || another || rests && luma(self.ink()).abs_diff(mean) < Self::READS {
            self.light = end;
        }
        // (one that sets off now does so by a picture's time, however long ago the last print was)
        let by = if rests { Self::PICTURE } else { now.saturating_sub(self.at).min(3 * Self::PICTURE) } as f32 / Self::TAKES;
        self.light = if end > self.light { (self.light + by).min(end) } else { (self.light - by).max(end) };
        (self.at, self.mean) = (now.max(1), mean);
    }
    fn end(to: &HeaderColors) -> f32 {
        if to.left == LIGHT_INK { 1.0 } else { 0.0 }
    }
    fn ink(&self) -> u32 {
        between(self.light * self.light * (3.0 - 2.0 * self.light))
    }
    /// Another page lies under it by now, so light. Whether all of it is still in one ink there, and needs no step.
    pub fn lies(&mut self, mean: u32) -> bool {
        let rests = self.light == 0.0 || self.light == 1.0;
        if rests && mean.abs_diff(self.mean) < Self::ANOTHER {
            self.mean = mean;
        }
        rests
    }
    pub fn there(&self, to: &HeaderColors) -> bool {
        self.light == Self::end(to)
    }
    /// The print as it is now, on its way to `to`.
    pub fn now(&self, to: HeaderColors) -> HeaderColors {
        let ink = self.ink();
        HeaderColors { left: ink, accent: if to.accent == to.left { ink } else { to.accent }, right: ink }
    }
}

fn near_accent(rgb: u32) -> bool {
    [0, 8, 16].iter().all(|shift| ((rgb >> shift) & 255u32).abs_diff((colors::ACCENT >> shift) & 255) < 76)
}

/// The ink of the whole print: what lies behind all of it says so (`printed`, `stands`; where nothing is printed, the end's 144 pt), with a margin past the middle, so that nothing scrolled under it turns it over from
/// one picture to the next. The time and every sign are of the same colour, always (28 December: they were cut into a black and a white half by what passed behind). And how light it is behind all of it (`Turning::goes`).
pub fn header_colors(mut under: impl FnMut(u32, u32) -> u32, printed: [(u32, u32); 2], last: HeaderColors) -> (HeaderColors, u32) {
    let mut sample = |(x0, x1): (u32, u32), whole: (u32, u32)| {
        let (x0, x1) = if x0 < x1 { (x0, x1) } else { whole };
        let (mut sum, mut count, mut orange) = (0, 0, 0);
        for y in (LINE_ROWS.0..LINE_ROWS.1).step_by(4) {
            for x in (x0..x1).step_by(4) {
                let rgb = under(x, y);
                sum += luma(rgb);
                count += 1;
                orange += near_accent(rgb) as u32;
            }
        }
        (sum / count.max(1), orange * 4 >= count)
    };
    let ((left, orange), (right, _)) = (sample(printed[0], (0, 288)), sample(printed[1], (W - 288, W)));
    let mean = (left + right) / 2;
    let ink = contrast(mean, last.left);
    (HeaderColors { left: ink, accent: if orange { ink } else { colors::ACCENT }, right: ink }, mean)
}

/// Where something of the system's own passes behind the print, which is all of one brightness and in the same plane (Violet's liquid): the pixels that take the other ink there.
pub struct Passes([[u32; W as usize / 32 + 1]; LINE]);
/// (none where the band has rows of its own: nothing passes behind it)
const LINE: usize = if cfg!(any(band_over_app, test)) { (LINE_ROWS.1 - LINE_ROWS.0) as usize } else { 0 };
impl Passes {
    pub const NONE: Self = Self([[0; W as usize / 32 + 1]; LINE]);
    pub fn none(&mut self) {
        self.0.iter_mut().for_each(|row| row.fill(0));
    }
    /// It lies on row `y` over the columns `spans(y)`, and is so light (`luma`); the print is in `ink`.
    pub fn over(&mut self, printed: [(u32, u32); 2], ink: u32, luma: u32, spans: impl Fn(u32) -> (u32, u32)) {
        if contrast(luma, ink) == ink {
            return;
        }
        for (y, row) in (LINE_ROWS.0..).zip(self.0.iter_mut()) {
            let (a, b) = spans(y);
            for (x0, x1) in printed {
                (a.max(x0)..b.min(x1).min(W)).for_each(|x| row[x as usize / 32] |= 1 << (x % 32));
            }
        }
    }
    fn row(&self, y: u32) -> Option<&[u32; W as usize / 32 + 1]> {
        self.0.get(y.checked_sub(LINE_ROWS.0)? as usize)
    }
    /// The print of row `y` has both inks: then pixel `x` of it is the other one where `other` says so.
    pub fn both(&self, y: u32) -> bool {
        self.row(y).is_some_and(|row| row.iter().any(|bits| *bits != 0))
    }
    pub fn other(&self, x: u32, y: u32) -> bool {
        self.row(y).is_some_and(|row| row[x as usize / 32] >> (x % 32) & 1 != 0)
    }
}

/// Light print where what lies under the band is dark, dark print where it is light: the mean
/// luma of every 4th row of `LINE_ROWS` at every 8th column, `under(x, y)` saying what lies there (the
/// app's own pixels with the liquid over them, worked out once a print: never read back from
/// scanout). It changes side only a margin past the middle (`last`: the print it is in now), so
/// a mid grey scrolled under it cannot flip it from frame to frame.
pub fn band_ink(mut under: impl FnMut(u32, u32) -> u32, last: u32) -> u32 {
    let (mut sum, mut n) = (0u32, 0u32);
    for y in (LINE_ROWS.0..LINE_ROWS.1).step_by(4) {
        for x in (0..W).step_by(8) {
            sum += luma(under(x, y));
            n += 1;
        }
    }
    contrast(sum / n.max(1), last)
}

fn contrast(mean: u32, last: u32) -> u32 {
    let light = (last & 0x00ff_ffff) == (LIGHT_INK & 0x00ff_ffff);
    if mean < if light { 140 } else { 116 } { LIGHT_INK } else { colors::INK_1 }
}

/// Preferred foreground ink for an opaque background `bg`.
pub fn ink_for(bg: u32, studio: bool) -> u32 {
    if luma(bg) < 128 {
        if studio { STUDIO_NUMBER } else { LIGHT_INK }
    } else if studio {
        STUDIO_INK
    } else {
        colors::INK_1
    }
}

/// The time, h:mm without a leading nought, from the band's inset: each figure at the whole device px nearest its place.
fn time(p: &mut Pen<impl Hardware>, minute: u32, ink: u32) {
    let mut pen = INSET * 16;
    for c in figures_of(minute) {
        glyph_over(p, TYPE_AT + c * TYPE_W * TYPE_H, TYPE_W, TYPE_H, (pen + 8) / 16, LINE_ROWS.0, ink, 256);
        pen += advance(c);
    }
}
/// What stands there at that minute: figures, and 10 for the colon.
fn figures_of(minute: u32) -> impl Iterator<Item = usize> {
    let (hour, minute) = (minute as usize / 60, minute as usize % 60);
    [hour / 10, hour % 10, 10, minute / 10, minute % 10].into_iter().skip((hour < 10) as usize)
}
/// Where it ends (device px).
fn time_end(minute: u32) -> u32 {
    INSET + (figures_of(minute).map(advance).sum::<u32>() + 8) / 16
}

/// How much of the pixel whose middle is (cx, cy) lies inside the box (x, y, w, h) whose left
/// corners are round by `rl` and right ones by `rr`.
fn round_cover(x: f32, y: f32, w: f32, h: f32, rl: f32, rr: f32, cx: f32, cy: f32) -> f32 {
    // (a square corner is taken as round by half a px: at 0 a pixel inside covered only half)
    let r = if cx < x + w / 2.0 { rl } else { rr }.min(w / 2.0).min(h / 2.0).max(0.5);
    let qx = (x + r - cx).max(cx - (x + w - r)).max(0.0);
    let qy = (y + r - cy).max(cy - (y + h - r)).max(0.0);
    let outside = super::sqrtf(qx * qx + qy * qy) - r;
    let edge = (cx - x).min(x + w - cx).min(cy - y).min(y + h - cy);
    (0.5 - outside).clamp(0.0, 1.0).min((edge + 0.5).clamp(0.0, 1.0))
}

/// The charge: its body full in the ink as far as it goes (a low one in the same ink: "I don't like red design for low battery", 28 December), the rest of it there but not lit, and in it, in the other ink, its figure; or while it charges the bolt, in the same ink as the body, and what is cut out round that.
fn charge(p: &mut Pen<impl Hardware>, pct: u32, ink: u32, status: u32) {
    let cells = atlas();
    let both = status & (ST_CHARGING | ST_BOTH) == ST_CHARGING | ST_BOTH;
    let charging = status & ST_CHARGING != 0 && !both;
    let (at, wide) = (CHARGE_AT, CHARGE.0);
    let top = MIDDLE - CHARGE.1 / 2;
    let (x, y, w, h) = (at as f32, top as f32, wide as f32, CHARGE.1 as f32);
    // (a sliver of it is always lit)
    let full = x + w * pct.clamp(4, 100) as f32 / 100.0;
    let ink = ink & 0x00ff_ffff;
    let over = if charging { (BOLT_H as u32 - CHARGE.1) / 2 } else { 0 };
    for py in (top - over).max(p.clip.y0)..(top + CHARGE.1 + over).min(p.clip.y1) {
        let Some((first, d)) = p.span(py, at, at + wide) else { continue };
        for (px, col) in d.iter_mut().zip(first..) {
            let (cx, cy) = (col as f32 + 0.5, py as f32 + 0.5);
            let mut body = round_cover(x, y, w, h, CHARGE_ROUND, CHARGE_ROUND, cx, cy);
            // (how far from the bolt's outline: beside its cell there is nothing of it, and nothing cut)
            let (bx, by) = (col.wrapping_sub(at + (wide - BOLT_W as u32) / 2) as usize, (py + over - top) as usize);
            let away = if charging && bx < BOLT_W { (cells[BOLT_AT + by * BOLT_W + bx] as f32 - 128.0) / 32.0 } else { 99.0 };
            body *= (away - BOLT_GAP + 0.5).clamp(0.0, 1.0);
            let lit = (full - col as f32).clamp(0.0, 1.0);
            *px = mix(mix(mix(*px, ink, body * (1.0 - lit) * EMPTY), ink, body * lit), ink, (0.5 - away).clamp(0.0, 1.0));
        }
    }
    if charging || status & ST_PLAIN != 0 {
        return;
    }
    // (white on the dark ink, black on the light one, and on its way between the two as that is)
    let other = mix(0xffff_ffff, 0xff00_0000, (luma(ink) as f32 - 60.0) / 110.0);
    let n = pct.min(100) as usize;
    let figures = [n / 100, n / 10 % 10, n % 10].into_iter().skip(if n >= 100 { 0 } else if n >= 10 { 1 } else { 2 });
    // (in its middle by what one sees of it: the room each figure has at its right belongs to the next)
    let mut pen = (at * 2 + wide) * 8 - (figures.clone().map(small_advance).sum::<u32>() + if both { SMALL_BOLT * 16 } else { 0 }) / 2;
    for c in figures {
        glyph_over(p, SMALL_AT + c * SMALL_W * SMALL_H, SMALL_W, SMALL_H, (pen + 8) / 16, MIDDLE - SMALL_H as u32 / 2, other, 256);
        pen += small_advance(c);
    }
    if both {
        // (half as large as the one over the middle: every second place of its cell)
        for y in 0..BOLT_H as u32 / 2 {
            for x in 0..BOLT_W as u32 / 2 {
                let away = (cells[BOLT_AT + (2 * y as usize + 1) * BOLT_W + 2 * x as usize + 1] as f32 - 128.0) / 64.0;
                self::over(p, (pen / 16 + x) as i32, (MIDDLE - BOLT_H as u32 / 4 + y) as i32, other & 0x00ff_ffff, (0.5 - away).clamp(0.0, 1.0));
            }
        }
    }
}
/// So much room the small bolt takes behind the figure (device px).
const SMALL_BOLT: u32 = 12;

/// The mobile signal: four lines that stand on the words' line, `lit` of them in the ink; the last one ends at `right`.
fn signal(p: &mut Pen<impl Hardware>, right: u32, lit: u32, ink: u32) {
    let (ink, foot, (w, each, high)) = (ink & 0x00ff_ffff, MIDDLE + 11, BARS);
    for (k, h) in (0..).zip(high) {
        let (x, share) = (right - BARS_W + k * each, if k < lit { 1.0 } else { SOFT });
        for py in (foot - h).max(p.clip.y0)..foot.min(p.clip.y1) {
            let Some((first, d)) = p.span(py, x, x + w) else { continue };
            for (px, col) in d.iter_mut().zip(first..) {
                let r = w as f32 / 2.0;
                *px = mix(*px, ink, share * round_cover(x as f32, (foot - h) as f32, w as f32, h as f32, r, r, col as f32 + 0.5, py as f32 + 0.5));
            }
        }
    }
}

/// The band over the app's own pixels (no ground of its own): the time, then from the battery
/// leftwards Wi-Fi, the mobile signal and "LTE" or "No SIM" (Faceplate bars.js FpBand, 9 December),
/// and the battery (status bits 0..14 the minute of the day, 14 and 15 what is in the battery, 16 Wi-Fi linked, 17 a battery,
/// 18..25 its charge, 25..28 cellular signal/bars [0=hidden, 1..5=0..4 bars], 28 LTE, 29
/// charging, 30 no SIM, 31 valid; runtime/open/trusted_ui.rs), the lamps, or while the agent's
/// voice is live its bars, in `ink`. `studio`: in Studio's print, its battery round at its ends
/// with a white number.
pub fn paint_over(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, ink: u32, studio: bool) {
    paint_over_on(p, status, indicators, voice, ink, studio, None);
}

/// Draw status glyphs over an existing band background, matching the battery cutout to `ground`
/// when provided and contrasting cleanly against dark/light ink.
pub fn paint_over_on(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, ink: u32, studio: bool, ground: Option<u32>) {
    let accent = if ground.is_some_and(near_accent) { ink } else { colors::ACCENT };
    paint_header(p, status, indicators, voice, HeaderColors { left: ink, accent, right: ink }, studio, ground);
}

/// One foreground for both hardware overlays and boards with a separate status area.
pub fn paint_header(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, palette: HeaderColors, studio: bool, ground: Option<u32>) {
    let adapt = |ink| warmed(if studio && ink == colors::INK_1 { STUDIO_INK } else { ink });
    let ink = adapt(palette.right);
    let (minute, timed) = ((status & MINUTE).min(1439), status & (1 << 31) != 0 && !voice.active);
    if voice.active {
        voice_corners::paint(p, voice, ink, palette.left, palette.accent);
    } else if timed {
        time(p, minute, adapt(palette.left));
        let at = signs(status);
        if let Some(x) = at.wifi {
            glyph_over(p, WIFI_AT, WIFI_W, WIFI_H, x, MIDDLE - 12, ink, 256);
        }
        match at.word {
            // (at 56 %, as words that are not the point)
            Some((end, false)) => glyph_over(p, NOSIM_AT, NOSIM_W, TYPE_H, end - NOSIM_W as u32, LINE_ROWS.0, ink, 143),
            Some((end, true)) => glyph_over(p, LTE_AT, LTE_W, TYPE_H, end - LTE_W as u32, LINE_ROWS.0, ink, 256),
            None => {}
        }
        if let Some(right) = at.bars {
            signal(p, right, ((status >> 25) & 7) - 1, ink);
        }
        if status & (1 << 17) != 0 {
            charge(p, (status >> 18) & 0x7f, ink, status);
        }
    }
    // Glow's blue edge is visible even at silence. It replaces only the
    // Agent's own mic lamp, and only while that edge is actually drawn.
    let mic_glow = voice.active && voice.style == VoiceStyle::Glow
        && voice.agent_mic_only && !voice.muted && !voice.connecting;
    // The agent's glow can be the same orange as a privacy lamp.
    // Leave a contrasting rim even at full output on a dark app.
    let rim = (voice.active && voice.style == VoiceStyle::Glow).then(|| if luma(palette.accent) > 100 { colors::INK_1 } else { LIGHT_INK });
    lamp_dots(p, if mic_glow { indicators & !1 } else { indicators }, palette.accent, rim);
    screen_share_lamp(p, indicators);
}

/// The lamps of the microphone and the camera, left of the middle. Not on the phone: there one white point says it for them and for the screen (ask_card.rs `point`), and nothing at the top is orange or red.
fn lamp_dots(p: &mut Pen<impl Hardware>, indicators: u32, accent: u32, rim: Option<u32>) {
    if cfg!(band_over_app) {
        return;
    }
    for (bit, x) in [(1, 184), (2, 204)] {
        if indicators & bit == 0 {
            continue;
        }
        if let Some(rim) = rim {
            disc(p, x as f32 + 6., 32. + LOWER as f32, 9., rim, 1.);
        }
        for dy in 0..12u32 {
            let inset = [4, 2, 1, 1, 0, 0, 0, 0, 1, 1, 2, 4][dy as usize];
            p.rect(x + inset, 26 + LOWER + dy, 12 - 2 * inset, 1, accent);
        }
    }
}

/// Where the signs left of the charge stand: Wi-Fi 10 before it, the signal 8 before that. "LTE" and "No SIM" are said only while
/// there is no Wi-Fi: with it nobody asks, and beside the camera there is no room for both.
struct Signs {
    wifi: Option<u32>,
    /// Where the word ends, and whether it is "LTE" (else "No SIM").
    word: Option<(u32, bool)>,
    /// Where the last bar ends.
    bars: Option<u32>,
    /// Where the first of all these begins.
    from: u32,
}
fn signs(status: u32) -> Signs {
    let has = |bit: u32| status & bit != 0;
    let line = has(1 << 17).then_some(CHARGE_AT);
    let mut end = line.map_or(RIGHT, |x| x - 20);
    let mut at = Signs { wifi: None, word: None, bars: None, from: line.unwrap_or(W) };
    if has(1 << 16) {
        at.from = end - WIFI_W as u32;
        (at.wifi, end) = (Some(at.from), at.from - 16);
    }
    if has(ST_NO_SIM) {
        if at.wifi.is_none() {
            (at.word, at.from) = (Some((end, false)), end - NOSIM_W as u32);
        }
    } else if (status >> 25) & 7 != 0 {
        if has(ST_LTE) && at.wifi.is_none() {
            at.word = Some((end, true));
            end -= (LTE_ADV + 8) / 16 + 10;
        }
        (at.bars, at.from) = (Some(end), end - BARS_W);
    }
    at
}

/// From where to where the band prints, left (the time) and right (the signal, Wi-Fi, the charge);
/// nothing where it ends before it begins.
pub fn stands(status: u32) -> [(u32, u32); 2] {
    if status & (1 << 31) == 0 {
        return [(0, 0); 2];
    }
    let (x0, x1) = (INSET, time_end((status & MINUTE).min(1439)));
    let from = signs(status).from;
    [(x0, x1), (from, if from < W { W - INSET + 2 } else { 0 })]
}

/// Where a touch ends that somebody sees the screen, from which column to which: on the phone at the small white point beside the camera, which says that they do
/// (ask_card.rs `point`: the server lays it over all that is drawn there); elsewhere on the lamp. Nothing at the top is red (28 December).
pub fn share_lamp() -> (u32, u32) {
    #[cfg(band_over_app)]
    return (super::POINT.0 - 18, super::POINT.0 + 18);
    #[cfg(not(band_over_app))]
    (SCREEN_SHARE_X0, SCREEN_SHARE_X1)
}

/// Trusted screen-share lamp in the top band (bit 2 of indicators, set by Display alone), where there is no such point.
/// Positioned in the left ear (`x = 224..284`, clear of the centered camera cutout)
/// so the user always sees when an app screen share is active and can tap it to revoke.
pub const SCREEN_SHARE_X0: u32 = 220;
pub const SCREEN_SHARE_X1: u32 = 288;
pub const SCREEN_SHARE_PILL: u32 = 0xffff_ffff;

pub fn screen_share_lamp(p: &mut Pen<impl Hardware>, indicators: u32) {
    if indicators & 4 == 0 || cfg!(band_over_app) {
        return;
    }
    for dy in 0..24u32 {
        let inset = if dy == 0 || dy == 23 {
            4
        } else if dy == 1 || dy == 22 {
            2
        } else if dy == 2 || dy == 21 {
            1
        } else {
            0
        };
        p.rect(SCREEN_SHARE_X0 + inset, 20 + LOWER + dy, (SCREEN_SHARE_X1 - SCREEN_SHARE_X0) - 2 * inset, 1, SCREEN_SHARE_PILL);
    }
    p.text(SCREEN_SHARE_X0 + 16, 25 + LOWER, b"SCR", 2, 0xff19_1620);
}

/// The band on its own ground (a board with the hardware layer: the app's rows start below it),
/// Studio's white in Studio.
pub fn paint(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, studio: bool) {
    paint_with(p, status, indicators, voice, studio, None);
}

/// The status band's opaque system background, including its default theme.
pub fn background(studio: bool, ground: Option<u32>) -> u32 {
    ground.map(|g| 0xff00_0000 | g).unwrap_or(if studio { STUDIO_NUMBER } else { colors::CHASSIS })
}

/// Draw the band on its own background using an explicit theme `ground` (`0xffRRGGBB`) and matching
/// adaptive ink, or falling back to Studio white / Ash stone when `ground` is `None`.
pub fn paint_with(p: &mut Pen<impl Hardware>, status: u32, indicators: u32, voice: &VoiceRender, studio: bool, ground: Option<u32>) {
    let bg = background(studio, ground);
    let ink = if ground.is_some() { ink_for(bg, studio) } else { colors::INK_1 };
    p.rect(0, 0, W, BAND_H, warmed(bg));
    paint_over_on(p, status, indicators, voice, ink, studio, Some(bg));
}

// ---------------------------------------------------------------- the island (round 22)

/// The island's versions (the setting agentIsle; 0: none is drawn).
pub const ISLE_WORD: u8 = 1;
pub const ISLE_TAB: u8 = 2;
pub const ISLE_HIDDEN: u8 = 3;
pub const ISLE_LINE: u8 = 4;
/// The agent's phase as the island shows it.
pub const PHASE_LISTENING: u8 = 0;
pub const PHASE_THINKING: u8 = 1;
pub const PHASE_SPEAKING: u8 = 2;

/// What the island shows now (Faceplate 0.22, os/agent.js `place` and os/os.css `.ag-says`).
#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct IslandView {
    pub style: u8,
    pub phase: u8,
    pub answered: bool,
    /// The island's box: the boxes' pressed key in light, key and ground mixed in dark
    /// (`raised` in os/agent.js), as the agent's own app works it out.
    pub tone: u32,
    /// The answer spring (0: at rest, 1: the agent has answered).
    pub e: f32,
    /// The dip (logical px).
    pub nod: f32,
    /// The lamp's opacity (it breathes while the agent thinks).
    pub lamp: f32,
    /// The agent's voice, 0 to 1 (the line follows it).
    pub level: f32,
}

/// The four words, after the digits and the two icons in the atlas, each in a strip
/// WORD_STRIP wide (tools/build_faceplate_band.py), and how wide each word is drawn.
/// (Round 31 put the island out of use and its words are no longer in the atlas: `word` finds
/// none and draws nothing.)
const WORDS_AT: usize = ATLAS.len();
const WORD_STRIP: usize = 160;
const WORD_WIDTH: [u32; 4] = [111, 105, 115, 124];
/// The island's sizes in logical px (handoff/data/interactions.json `island` at 8727d28:
/// word 96×24 at 6, line 72×24 at 6, tab 48×22 at −8 and 10 longer answered, hidden 48×32
/// at −8 as much as there is an answer) and its corner (8).
const WORD_BOX: [f32; 3] = [96.0, 24.0, 6.0];
const LINE_BOX: [f32; 3] = [72.0, 24.0, 6.0];
const TAB_BOX: [f32; 3] = [48.0, 22.0, -8.0];
const TAB_ANSWERED: f32 = 10.0;
const HIDDEN_BOX: [f32; 3] = [48.0, 32.0, -8.0];
const CORNER: f32 = 8.0;

// (Display has no standard library: no f32::floor)
fn floor(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) > v { i - 1 } else { i }
}

fn ceil(v: f32) -> i32 {
    let i = v as i32;
    if (i as f32) < v { i + 1 } else { i }
}

pub const fn luma(c: u32) -> u32 {
    (((c >> 16) & 255) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10
}

pub(super) fn mix(a: u32, b: u32, t: f32) -> u32 {
    source_over_256(a, b, (t.clamp(0.0, 1.0) * 256.0) as u32)
}

/// Lay `color` over the pixel at (x, y) by `alpha`, inside the band.
pub(super) fn over(p: &mut Pen<impl Hardware>, x: i32, y: i32, color: u32, alpha: f32) {
    if y >= BAND_H as i32 || alpha <= 0.0 {
        return;
    }
    if let Some(d) = p.px(x, y) {
        *d = if alpha >= 1.0 { 0xff00_0000 | color } else { mix(*d, color, alpha) };
    }
}

/// A rectangle with round corners, its edge smoothed, cut by the band.
fn round_box(p: &mut Pen<impl Hardware>, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    let r = r.min(w / 2.0).min(h / 2.0);
    for py in floor(y).max(p.clip.y0 as i32)..ceil(y + h).min(BAND_H.min(p.clip.y1) as i32) {
        for px in floor(x).max(0)..ceil(x + w).min(W as i32) {
            let (cx, cy) = (px as f32 + 0.5, py as f32 + 0.5);
            // the distance outside the box's rounded outline
            let qx = (x + r - cx).max(cx - (x + w - r)).max(0.0);
            let qy = (y + r - cy).max(cy - (y + h - r)).max(0.0);
            let outside = super::sqrtf(qx * qx + qy * qy) - r;
            let edge = (cx - x).min(x + w - cx).min(cy - y).min(y + h - cy);
            let cover = (0.5 - outside).clamp(0.0, 1.0).min((edge + 0.5).clamp(0.0, 1.0));
            over(p, px, py, color, cover);
        }
    }
}

pub(super) fn disc(p: &mut Pen<impl Hardware>, cx: f32, cy: f32, r: f32, color: u32, alpha: f32) {
    for py in (cy - r - 1.0) as i32..=(cy + r + 1.0) as i32 {
        for px in (cx - r - 1.0) as i32..=(cx + r + 1.0) as i32 {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            let cover = (r + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0);
            over(p, px, py, color, cover * alpha);
        }
    }
}

/// One of the four words, its strip's first `width` columns, at (x, y).
fn word(p: &mut Pen<impl Hardware>, index: usize, width: u32, x: i32, y: i32, ink: u32) {
    let base = WORDS_AT + index * WORD_STRIP * 32;
    for row in 0..32usize {
        for col in 0..width as usize {
            let a = atlas().get(base + row * WORD_STRIP + col).copied().unwrap_or(0);
            if a != 0 {
                over(p, x + col as i32, y + row as i32, ink, a as f32 / 255.0);
            }
        }
    }
}

/// The island between the agent's two sides, in the middle of the band.
pub fn island(p: &mut Pen<impl Hardware>, v: &IslandView) {
    let [bw, bh, by] = match v.style {
        ISLE_WORD => WORD_BOX,
        ISLE_LINE => LINE_BOX,
        ISLE_TAB => [TAB_BOX[0], TAB_BOX[1] + TAB_ANSWERED * v.e, TAB_BOX[2]],
        ISLE_HIDDEN => [HIDDEN_BOX[0], HIDDEN_BOX[1] * v.e, HIDDEN_BOX[2]],
        _ => return,
    };
    let h = (bh + v.nod) * SCALE;
    if h < 1.0 {
        return;
    }
    let (w, x, y) = (bw * SCALE, W as f32 / 2.0 - bw * SCALE / 2.0, by * SCALE);
    round_box(p, x, y, w, h, CORNER * SCALE, v.tone & 0x00ff_ffff);
    let ink = if luma(v.tone) < 128 { 0x00f2_f1ec } else { colors::INK_1 & 0x00ff_ffff };
    let accent = colors::ACCENT & 0x00ff_ffff;
    let mid = y + h / 2.0;
    match v.style {
        ISLE_WORD => {
            // a lamp of 6 and, 8 to its right, the word, together in the middle of the box
            let index = if v.answered { 3 } else { match v.phase { PHASE_THINKING => 1, PHASE_SPEAKING => 2, _ => 0 } };
            let (lamp, gap) = (6.0 * SCALE, 8.0 * SCALE);
            let left = W as f32 / 2.0 - (lamp + gap + WORD_WIDTH[index] as f32) / 2.0;
            let listening = !v.answered && v.phase == PHASE_LISTENING;
            disc(p, left + lamp / 2.0, mid, lamp / 2.0, if listening { mix(0xff00_0000 | ink, v.tone, 0.45) & 0x00ff_ffff } else { accent }, if v.answered { 1.0 } else { v.lamp });
            word(p, index, WORD_WIDTH[index], (left + lamp + gap) as i32, (mid - 16.0) as i32 + 1, ink);
        }
        ISLE_TAB | ISLE_HIDDEN => {
            // a chevron down in the accent, 2 above the foot, as much as there is an answer
            let (cx, cy) = (W as f32 / 2.0, y + h - 2.0 * SCALE - 4.0);
            for (dx, dy) in [(-8.0, -4.0), (-4.0, 0.0), (0.0, 4.0), (4.0, 0.0), (8.0, -4.0)] {
                disc(p, cx + dx, cy + dy, 1.6, accent, v.e.clamp(0.0, 1.0));
            }
        }
        _ => {
            // round 21's line: 2.5 thick, round at its ends; 20 listening, 32 thinking, and
            // with the agent's voice 20 + 26·smooth(1.6·level)
            let level = (1.6 * v.level).clamp(0.0, 1.0);
            let length = match v.phase { PHASE_THINKING => 32.0, PHASE_SPEAKING => 20.0 + 26.0 * level * level * (3.0 - 2.0 * level), _ => 20.0 } * SCALE;
            let thick = 2.5 * SCALE;
            round_box(p, W as f32 / 2.0 - length / 2.0, mid - thick / 2.0, length, thick, thick / 2.0, ink);
        }
    }
}

// ---------------------------------------------------------------- the agent's liquid edge (round 37 v)

/// The agent's edge as the design draws it (os/edge.js `createAround`, form `liquid`, edgeSpan
/// `scoop`, the default since v17): ONE black shape, the screen's edge pushed in by a height
/// along it. Summoned, it pours out of the droplet round the whole screen, a swell leading it, the
/// two fronts meeting on the far side; then it rests as an even film with long waves running
/// through it, higher with a voice; sent away, it drains back into the droplet in one movement.
/// The droplet's own outline is joined to it by a soft max, and the whole outline eased, so the
/// two are one liquid. Its numbers are os/interactions.js `POUR` and `scoop` (round 37 v).
pub mod edge {
    use super::super::{expf, sinf, sqrtf};
    use super::droplet::Outline;
    use core::f32::consts::{PI, TAU};

    const SCALE: f32 = 2.0;
    const W: f32 = 360.0;
    const H: f32 = 800.0;
    /// The screen's corner (os/agent.js `corner`; the loop runs on it, `first` 0).
    const R: f32 = 24.0;
    const Q: f32 = PI * R / 2.0;
    /// Where each stretch of the loop ends, clockwise from the top's left end: the top, its right
    /// corner, the right side, its corner, the foot, its corner, the left side, its corner.
    const B1: f32 = W - 2.0 * R;
    const B2: f32 = B1 + Q;
    const B3: f32 = B2 + H - 2.0 * R;
    const B4: f32 = B3 + Q;
    const B5: f32 = B4 + B1;
    const B6: f32 = B5 + Q;
    const B7: f32 = B6 + H - 2.0 * R;
    const L: f32 = B7 + Q;
    /// One place every 4 along it (the design's `pitch` is 2: its waves are hundreds of px long
    /// and its outline eased over ±8, so twice that is the same curve in a quarter of the memory
    /// Display's image carries).
    const N: usize = 570;
    const P: f32 = L / N as f32;
    /// Device rows from the top and the foot printed whole (the corners lie in them).
    pub const CORNER: u32 = 48;
    // POUR: it pours over SPREAD s on CURVE, drains over LEAVE s on LEAVE_CURVE; always FILM px,
    // the waves AMP above it (never less than FLOOR of that while it listens), its tip an S TIP
    // long; by the droplet a crest's height for NECK.0 and easing into the waves over NECK.1; the
    // voice spread ±2 × BLUR and remembered at TRAVEL px/s, each place following it at UP/DOWN a
    // second, the memory at ENV; the droplet's shoulders up to STRETCH × longer, joined by a soft
    // max of FILLET.0 + FILLET.1 × the thickness (/4), the outline eased (`ease` 3 passes of ±4).
    // scoop: waves WAVE long (weights 0.6, 0.4) at SPEED px/s (+ SPEED_GAIN × the voice), a swell
    // LEAD px high leading it round.
    const SPREAD: f32 = 1.9;
    const CURVE: (f32, f32, f32, f32) = (0.42, 0.0, 0.18, 1.0);
    const LEAVE: f32 = 1.4;
    const LEAVE_CURVE: (f32, f32, f32, f32) = (0.25, 0.05, 0.2, 1.0);
    const FILM: f32 = 6.0;
    const TIP: f32 = 240.0;
    const NECK: (f32, f32) = (56.0, 130.0);
    const FLOOR: f32 = 0.2;
    const BLUR: f32 = 30.0;
    const TRAVEL: f32 = 320.0;
    const UP: f32 = 22.0;
    const DOWN: f32 = 9.0;
    const ENV: (f32, f32) = (30.0, 10.0);
    const STRETCH: f32 = 1.6;
    const FILLET: (f32, f32) = (24.0, 1.5);
    const EASE: f32 = 0.3;
    const AMP: f32 = 4.5;
    const WAVE: (f32, f32) = (460.0, 300.0);
    const SPEED: f32 = 62.0;
    const SPEED_GAIN: f32 = 1.8;
    const LEAD: f32 = 2.4;
    /// The voice's memory: MEMORY samples, RATE a second (4.3 s: half the loop at TRAVEL).
    const MEMORY: usize = 128;
    const RATE: f32 = 30.0;

    pub const IDLE: u8 = 0;
    pub const LISTENING: u8 = 1;
    pub const THINKING: u8 = 2;
    pub const SPEAKING: u8 = 3;

    /// Smootherstep (its curvature never jumps: every S of the liquid, round 37 r).
    #[inline(never)]
    fn s2(x: f32) -> f32 {
        let x = x.clamp(0.0, 1.0);
        x * x * x * (x * (6.0 * x - 15.0) + 10.0)
    }
    #[inline(never)]
    fn follow(x: &mut f32, to: f32, dt: f32, up: f32, down: f32) {
        *x += (to - *x) * (1.0 - expf(-dt * if to > *x { up } else { down }));
    }
    /// 0.5 + 0.5 sin x: a wave between 0 and 1.
    #[inline(never)]
    fn wave(x: f32) -> f32 {
        0.5 + 0.5 * sinf(x)
    }

    /// What it keeps from frame to frame, in Display's static memory (its stack is two pages,
    /// and every byte of it is in Display's image): the height at each place now and as printed
    /// (device px, `dev`), and the voice's memory.
    struct Data {
        h: [f32; N],
        hp: [u8; N],
        hist: [f32; MEMORY],
    }
    const DATA0: Data = Data { h: [0.0; N], hp: [0; N], hist: [0.0; MEMORY] };

    #[cfg(not(test))]
    static mut DATA: Data = DATA0;

    #[cfg(not(test))]
    fn data() -> &'static mut Data {
        // (Display is one thread; only the one edge it has touches this)
        unsafe { &mut *core::ptr::addr_of_mut!(DATA) }
    }

    #[cfg(test)]
    fn data() -> &'static mut Data {
        std::thread_local!(static DATA: *mut Data = Box::into_raw(Box::new(DATA0)));
        unsafe { &mut *DATA.with(|d| *d) }
    }

    /// A height in device px with the pixel its edge mixes, and one to spare (0: nothing).
    fn dev(h: f32) -> u32 {
        if h > 0.0 { (h * SCALE) as u32 + 3 } else { 0 }
    }

    /// How far in it reaches (device px) between `a` and `b` along the loop.
    #[inline(never)]
    fn most(a: f32, b: f32) -> u32 {
        let h = &data().h;
        dev((0..((b - a) / P) as usize + 2).map(|k| h[((a / P) as usize + k) % N]).fold(0.0, f32::max))
    }

    /// How far in it reaches at `s` along the loop now or as printed (device px).
    #[inline(never)]
    fn side(s: f32) -> u32 {
        let (d, i) = (data(), (s / P) as usize);
        let (a, b) = (i % N, (i + 1) % N);
        dev(d.h[a].max(d.h[b])).max(d.hp[a].max(d.hp[b]) as u32)
    }

    /// The height at `s` along the loop.
    fn at(h: &[f32; N], s: f32) -> f32 {
        let mut f = s / P;
        if f < 0.0 {
            f += N as f32;
        }
        let i = f as usize;
        let a = h[i % N];
        a + (h[(i + 1) % N] - a) * (f - i as f32)
    }

    /// A logical point as (along the loop, in from the edge).
    fn place(x: f32, y: f32) -> (f32, f32) {
        let (left, up) = (x < R, y < R);
        if (left || x > W - R) && (up || y > H - R) {
            let (dx, dy) = (x - if left { R } else { W - R }, y - if up { R } else { H - R });
            let (ax, ay) = (dx.abs(), dy.abs());
            // how far round the corner, clockwise: its share of the arc by the pseudo-angle (within
            // 4°, 1.7 px along: the outline is eased over ±8)
            let k = if left == up { ay } else { ax } / (ax + ay).max(1e-6);
            let s = if up { if left { B7 } else { B1 } } else if left { B5 } else { B3 };
            return (s + Q * k, R - sqrtf(dx * dx + dy * dy));
        }
        if up {
            (x - R, y)
        } else if y > H - R {
            (B4 + W - R - x, H - y)
        } else if x < W / 2.0 {
            (B6 + H - R - y, x)
        } else {
            (B2 + y - R, W - x)
        }
    }

    pub struct Edge {
        pub phase: u8,
        on: bool,
        leaving: bool,
        born: f32,
        gone: f32,
        reach: f32,
        level: f32,
        env: f32,
        env2: f32,
        at: usize,
        acc: f32,
        fast: f32,
        cv: f32,
        nv: f32,
        fl: f32,
        flow: f32,
        /// How far in it reaches on each side (top, right, foot, left; device px), now and as
        /// printed.
        m: [u32; 4],
        mp: [u32; 4],
    }

    impl Edge {
        pub const fn new() -> Self {
            Edge { phase: IDLE, on: false, leaving: false, born: 0.0, gone: 0.0, reach: 0.0, level: 0.0, env: 0.0, env2: 0.0, at: 0, acc: 0.0, fast: 0.0, cv: 0.0, nv: 0.0, fl: FLOOR, flow: 0.0, m: [0; 4], mp: [0; 4] }
        }

        /// It pours out of the droplet; called again while it drains, it pours out again from
        /// where it stands (os/edge.js `start`).
        pub fn start(&mut self) {
            if self.on && !self.leaving {
                return;
            }
            if self.on {
                let (mut lo, mut hi) = (0.0, 1.0);
                for _ in 0..20 {
                    let mid = (lo + hi) * 0.5;
                    if super::bezier(mid, CURVE) < self.reach { lo = mid } else { hi = mid }
                }
                (self.born, self.leaving) = (lo, false);
                return;
            }
            let mp = self.mp;
            *self = Edge { on: true, mp, ..Edge::new() };
            data().hist.fill(0.0);
        }

        /// It drains back into the droplet (os/edge.js `set('idle')`).
        pub fn stop(&mut self) {
            if self.on && !self.leaving {
                (self.leaving, self.gone) = (true, 0.0);
            }
        }

        /// Gone at once: its pixels given back with the next print (`back`), or not (the agent's
        /// screen pours over it).
        pub fn cut(&mut self, back: bool) {
            let mp = if back { self.mp } else { [0; 4] };
            *self = Edge { mp, ..Edge::new() };
            let d = data();
            d.h.fill(0.0);
            if !back {
                d.hp.fill(0);
            }
        }

        pub fn visible(&self) -> bool {
            self.on
        }
        /// Draining, with more of it to go than the droplet holds (the droplet goes in with the
        /// rest of it).
        pub fn draining(&self) -> bool {
            self.on && self.leaving && self.gone < 0.7
        }
        /// On the screen now or as printed (a print gives its pixels back).
        pub fn printing(&self) -> bool {
            self.on || self.mp != [0; 4]
        }
        /// How far in from each side of the screen (top, right, foot, left; device px) the app's
        /// frames leave the pixels to it, as it stands or as printed: the top's and the foot's
        /// CORNER rows at least, its corners in them. Nowhere: all 0.
        pub fn frame(&self) -> [u32; 4] {
            if !self.printing() {
                return [0; 4];
            }
            let m = |k: usize| self.m[k].max(self.mp[k]);
            [m(0).max(CORNER), m(1), m(2).max(CORNER), m(3)]
        }

        /// The voice now, 0 to 1.
        pub fn push(&mut self, v: f32) {
            self.level = v.clamp(0.0, 1.0);
        }

        /// The voice that has reached `s` from the droplet, spread ±2 BLUR along the edge (os/edge.js
        /// `vAt`): what it remembers of it from when it left.
        #[inline(never)]
        fn voice(&self, hist: &[f32; MEMORY], s: f32) -> f32 {
            let mut v = 0.0;
            for o in -2..=2 {
                let f = ((s + o as f32 * BLUR).max(0.0) / TRAVEL * RATE).min((MEMORY - 2) as f32);
                let i = f as usize;
                let a = hist[(self.at + MEMORY - i) % MEMORY];
                v += a + (hist[(self.at + MEMORY - i - 1) % MEMORY] - a) * (f - i as f32);
            }
            (v * 0.28).min(1.0)
        }

        /// One frame. `drop`: the droplet's outline, on the top edge (`top`) or beside the key.
        pub fn step(&mut self, dt: f32, drop: &Outline, top: bool) {
            if !self.on {
                return;
            }
            let dt = dt.clamp(0.0, 0.05);
            self.born = (self.born + dt / SPREAD).min(1.0);
            if self.leaving {
                self.gone += dt / LEAVE;
                if self.gone >= 1.0 {
                    self.on = false;
                    self.m = [0; 4];
                    data().h.fill(0.0);
                    return;
                }
            }
            let reach = super::bezier(self.born, CURVE) * if self.leaving { 1.0 - super::bezier(self.gone, LEAVE_CURVE) } else { 1.0 };
            self.reach = reach;
            let d = data();
            let idle = self.leaving;
            let lvl = if idle { 0.0 } else { self.level };
            // (each place follows the voice at UP/DOWN as it reaches it: the same easing laid on the
            // memory as it is written, so no place keeps a voice of its own)
            follow(&mut self.env, lvl, dt, ENV.0, ENV.1);
            follow(&mut self.env2, self.env, dt, UP, DOWN);
            self.acc += dt * RATE;
            while self.acc >= 1.0 {
                self.acc -= 1.0;
                self.at = (self.at + 1) % MEMORY;
                d.hist[self.at] = self.env2;
            }
            follow(&mut self.fast, (lvl * 1.4).min(1.0), dt, 30.0, 6.0);
            follow(&mut self.cv, self.fast, dt, UP, DOWN);
            self.flow += dt * SPEED * (0.7 + SPEED_GAIN * self.cv);
            follow(&mut self.fl, if self.phase == THINKING { 0.5 } else { FLOOR }, dt, 3.0, 3.0);
            let v_at = |e: &Edge, s: f32| if idle { 0.0 } else { e.voice(&d.hist, s) };
            let v0 = v_at(self, 0.0);
            follow(&mut self.nv, v0, dt, UP, DOWN);
            let (fl, flow) = (self.fl, self.flow);
            let neck = FILM + AMP * (fl + (1.0 - fl) * self.nv);
            // (1 − born)^0.6, as its square root: Display has no powf
            let lead = if idle { 0.0 } else { LEAD * sqrtf(1.0 - self.born) };
            let front = reach * (L / 2.0 + TIP);
            let thin = if idle { 0.5 + 0.5 * s2(reach * 1.6) } else { 1.0 };
            let s0 = if top { 180.0 - R } else { B2 + super::droplet::KEY_Y - R };
            let stretch = 1.0 + (STRETCH - 1.0) * reach;
            for i in 0..N {
                let s = i as f32 * P;
                let ds = (s - s0).abs();
                let dist = ds.min(L - ds);
                let e = v_at(self, dist);
                let fill = s2((front - dist) / TIP);
                let mut h = 0.0;
                if fill > 0.0 {
                    let wv = 0.6 * wave(TAU * (dist - flow) / WAVE.0) + 0.4 * wave(TAU * (dist - flow * 0.7) / WAVE.1 + 1.7);
                    let mut hg = FILM + AMP * (fl + (1.0 - fl) * e) * wv;
                    let a = (dist - (front - TIP * 0.9)).abs();
                    if lead > 0.0 && a < TIP {
                        // scoop: a swell leads the liquid round, and the two meet on the far side
                        hg += lead * wave(PI * a / TIP + PI / 2.0);
                    }
                    let wn = s2(1.0 - (dist - NECK.0).max(0.0) / NECK.1);
                    h = (hg + (hg.max(neck) - hg) * wn) * fill * thin;
                }
                // the droplet's own outline on its edge, joined by a soft max (a polynomial one as
                // wide as the design's soft plus: k ln 2 at the crossing)
                let along = if top { (s < B1).then_some(s + R) } else { (s >= B2 && s < B3).then(|| s - B2 + R) };
                if let Some(a) = along {
                    let p = drop.profile(a, stretch);
                    let w = 0.6925 * (FILLET.0 + FILLET.1 * h);
                    let k = (0.5 + 0.5 * (p - h) / w).clamp(0.0, 1.0);
                    h += (p - h) * k + w * k * (1.0 - k);
                }
                d.h[i] = h;
            }
            // the whole outline eased, the easing faded in with the pour (nothing poured: the
            // droplet's own outline). The design runs 3 moving averages of ±4 places (2 px each):
            // here one smoothing each way round the loop (EASE a place), about as wide
            let we = s2(reach * 4.0);
            for back in [false, true] {
                let mut y = 0.0;
                for k in 0..N + 24 {
                    let i = if back { (2 * N + 23 - k) % N } else { (k + N - 24) % N };
                    let x = d.h[i];
                    y += (x - y) * EASE;
                    if k >= 24 {
                        d.h[i] = x + (y - x) * we;
                    }
                }
            }
            // how far in it reaches on each side, its corners with both
            self.m = [most(B7, L + B2), most(B1, B4), most(B3, B6), most(B5, L)];
        }

        /// The print has put it on the screen as it stands.
        pub fn printed(&mut self) {
            self.mp = self.m;
            let d = data();
            for i in 0..N {
                d.hp[i] = dev(d.h[i]).min(255) as u8;
            }
        }

        /// The columns of device row `y` it prints: 0..a and b..W (a >= b: the whole row). Between
        /// the top's and the foot's rows, at each side as far as it reaches there now or as
        /// printed; `whole`: all the band the app's frames left to it.
        pub fn spans(&self, y: u32, whole: bool) -> (u32, u32) {
            let (f, w, h) = (self.frame(), (W * SCALE) as u32, (H * SCALE) as u32);
            if f == [0; 4] {
                return (0, w);
            }
            if y < f[0] || y >= h - f[2] {
                return (w, 0);
            }
            if whole {
                return (f[3], w - f[1]);
            }
            let yl = (y as f32 + 0.5) / SCALE;
            (side(B6 + H - R - yl), w - side(B2 + yl - R))
        }

        /// Between the corners' rows: how far in it reaches at the left and the right of device
        /// row `y` (device px, less the half pixel to a pixel's middle).
        pub fn sides(&self, y: u32) -> Option<(f32, f32)> {
            if y < CORNER || y >= (H * SCALE) as u32 - CORNER || !self.on {
                return None;
            }
            let (h, yl) = (&data().h, (y as f32 + 0.5) / SCALE);
            Some((at(h, B6 + H - R - yl) * SCALE - 0.5, at(h, B2 + yl - R) * SCALE - 0.5))
        }

        /// How much of the device pixel (px, py) it covers, 0 to 1.
        pub fn cover(&self, px: u32, py: u32) -> f32 {
            let (s, depth) = place((px as f32 + 0.5) / SCALE, (py as f32 + 0.5) / SCALE);
            let h = at(&data().h, s);
            if !self.on || h <= 0.02 {
                return 0.0;
            }
            // (past a corner's arc, as on it: where the liquid is thin there, it is thin there too)
            ((h - depth.max(0.0)) * SCALE).clamp(0.0, 1.0)
        }
    }
}

/// The liquid edge over the pen's rows, in black.
pub fn paint_edge(p: &mut Pen<impl Hardware>, e: &edge::Edge) {
    if !e.visible() {
        return;
    }
    let c = p.clip;
    for py in c.y0..c.y1 {
        // between the corners' rows each side is one height a row (device px)
        let sides = e.sides(py);
        let Some((first, row)) = p.span(py, c.x0, c.x1) else { continue };
        for (i, px) in row.iter_mut().enumerate() {
            let x = first + i as u32;
            let k = match sides {
                Some((l, r)) => if x < W / 2 { l - x as f32 } else { r - (W - 1 - x) as f32 }.clamp(0.0, 1.0),
                None => e.cover(x, py),
            };
            if k > 0.0 {
                *px = mix(*px, 0, k);
            }
        }
    }
}

/// A dot, cut by the rows the edge owns.
fn disc_rows(p: &mut Pen<impl Hardware>, cx: f32, cy: f32, r: f32, color: u32, alpha: f32, rows: i32) {
    // within the pen's clip: the band is painted strip by strip, each strip only its own rows
    let clip = p.clip;
    let (top, foot) = ((clip.y0 as i32).max(0), (clip.y1 as i32).min(rows) - 1);
    let (left, right) = ((clip.x0 as i32).max(0), (clip.x1 as i32).min(W as i32) - 1);
    for py in floor(cy - r - 1.0).max(top)..=ceil(cy + r + 1.0).min(foot) {
        for px in floor(cx - r - 1.0).max(left)..=ceil(cx + r + 1.0).min(right) {
            let (dx, dy) = (px as f32 + 0.5 - cx, py as f32 + 0.5 - cy);
            // a small dot (a few pixels across, round 32's solid dots) by how many of 16 points
            // in the pixel lie inside it, so it stays round; a larger one by its distance
            let cover = if r < 2.5 {
                let mut n = 0;
                for k in 0..16 {
                    let (sx, sy) = (dx - 0.5 + ((k & 3) as f32 + 0.5) / 4.0, dy - 0.5 + ((k >> 2) as f32 + 0.5) / 4.0);
                    if sx * sx + sy * sy <= r * r {
                        n += 1;
                    }
                }
                n as f32 / 16.0
            } else {
                (r + 0.5 - super::sqrtf(dx * dx + dy * dy)).clamp(0.0, 1.0)
            };
            if cover > 0.0 {
                if let Some(d) = p.px(px, py) {
                    *d = mix(*d, color, cover * alpha);
                }
            }
        }
    }
}

// ---------------------------------------------------------------- the power key's droplet

#[path = "droplet.rs"]
pub mod droplet;

/// How far the top droplet reaches down at each column (device px), for a print to fill once:
/// a row composed at a time then reads it rather than working the curve out at every pixel.
pub fn reach_columns(d: &droplet::Droplet, out: &mut [f32]) {
    let o = d.outline();
    for (x, r) in out.iter_mut().enumerate() {
        *r = if d.visible() { o.at((x as f32 + 0.5) / 2.0) * 2.0 } else { 0.0 };
    }
}

/// `a` with `b` laid over it by `w` of 256 (the whole-cover pixels of a translucent print share
/// one weight, worked out once).
fn mix_w(a: u32, b: u32, w: u32) -> u32 {
    source_over_256(a, b, w)
}

/// The side outline alone over transparent scanout, identical to paint_droplet.
pub fn side_mask(row: &mut [u32], x: u32, y: u32, d: &droplet::Droplet, o: &droplet::Outline) {
    let edge = W as f32 - o.at((y as f32 + 0.5) / 2.0) * 2.0;
    let i = (edge as u32).saturating_sub(x).min(row.len() as u32) as usize;
    row[..i].fill(0);
    if i < row.len() {
        let rgb = d.colour() & 0x00ff_ffff;
        let alpha = d.alpha();
        row[i..].fill(mix_w(0, rgb, (alpha * 256.0) as u32));
        let cover = (x + i as u32 + 1) as f32 - edge;
        if cover < 1.0 {
            row[i] = mix(0, rgb, cover * alpha);
        }
    }
}

/// The droplet over what is under it, inside its bounds and the pen's clip: beside the power key
/// each row a span from the edge, its inner end the only pixel mixed by its cover; at the top each
/// column one (`cols`: its reach, `reach_columns`); then its three dots in the accent. Translucent
/// (the page seen through it), every pixel is mixed by one integer weight.
/// `body`: false while the liquid edge holds it (one outline, drawn by the edge: os/edge.js
/// `data-holds`, the droplet keeps only its dots).
pub fn paint_droplet(p: &mut Pen<impl Hardware>, d: &droplet::Droplet, o: &droplet::Outline, cols: Option<&[f32]>, dots: bool, body: bool) {
    let (x0, y0, x1, y1) = d.bounds();
    let y1 = if body { y1 } else { y0 };
    let colour = d.colour() & 0x00ff_ffff;
    let alpha = d.alpha();
    if alpha <= 0.0 || !d.visible() {
        // (the agent's page whole under a finger at the bottom edge: nothing of it over the page,
        // and no dots, which are gone past a twelfth of the pour)
        return;
    }
    let solid = 0xff00_0000 | colour;
    let weight = (alpha.clamp(0.0, 1.0) * 256.0) as u32;
    let clip = p.clip;
    for py in y0.max(clip.y0)..y1.min(super::H).min(clip.y1) {
        if d.top() {
            let Some((first, row)) = p.span(py, x0, x1) else { continue };
            for (i, px) in row.iter_mut().enumerate() {
                let x = first as usize + i;
                let reach = match cols {
                    Some(c) => c.get(x).copied().unwrap_or(0.0),
                    None => o.at((x as f32 + 0.5) / 2.0) * 2.0,
                };
                let cover = (reach - py as f32).clamp(0.0, 1.0);
                if cover >= 1.0 {
                    *px = if alpha >= 1.0 { solid } else { mix_w(*px, colour, weight) };
                } else if cover > 0.0 {
                    *px = mix(*px, colour, cover * alpha);
                }
            }
        } else {
            let reach = o.at((py as f32 + 0.5) / 2.0) * 2.0;
            if reach <= 0.0 {
                continue;
            }
            let edge = W as f32 - reach;
            let Some((first, row)) = p.span(py, floor(edge).max(0) as u32, x1) else { continue };
            for (i, px) in row.iter_mut().enumerate() {
                let cover = ((first + i as u32) as f32 + 1.0 - edge).clamp(0.0, 1.0);
                if cover >= 1.0 {
                    *px = if alpha >= 1.0 { solid } else { mix_w(*px, colour, weight) };
                } else if cover > 0.0 {
                    *px = mix(*px, colour, cover * alpha);
                }
            }
        }
    }
    if dots {
        let ink = d.dots_ink & 0x00ff_ffff;
        d.dots(|cx, cy, r| disc_rows(p, cx, cy, r, ink, 1.0, super::H as i32));
    }
}

/// Where the droplet stands over row `y` (device px), as one print sees it: the columns it
/// covers at all (x0..x1, its inner edge's pixel mixed). None: not on this row. `o`: its outline
/// (`Droplet::outline`), `cols`: the top one's reach a column.
pub fn droplet_row(d: &droplet::Droplet, o: &droplet::Outline, y: u32, cols: Option<&[f32]>) -> Option<(u32, u32)> {
    if !d.visible() || d.alpha() <= 0.0 {
        return None;
    }
    let (x0, y0, x1, y1) = d.bounds();
    if y < y0 || y >= y1 {
        return None;
    }
    if d.top() {
        let c = cols?;
        let (mut a, mut b) = (x1, x0);
        // (the reach rises to the middle and falls after it: the first and last columns over y)
        for x in x0..x1.min(c.len() as u32) {
            if c[x as usize] > y as f32 {
                a = x;
                break;
            }
        }
        for x in (x0..x1.min(c.len() as u32)).rev() {
            if c[x as usize] > y as f32 {
                b = x + 1;
                break;
            }
        }
        (a < b).then_some((a, b))
    } else {
        let reach = o.at((y as f32 + 0.5) / 2.0) * 2.0;
        (reach > 0.0).then(|| ((floor(W as f32 - reach).max(0) as u32), W))
    }
}

/// The box (x0, y0, x1, y1) the droplet's three loading dots stand in, if they show.
pub fn dots_box(d: &droplet::Droplet) -> Option<(u32, u32, u32, u32)> {
    if !d.visible() || d.alpha() <= 0.0 {
        return None;
    }
    // The guide is ink inside the drop too. Repaint its interior even
    // when only the dots or the voice action change.
    if d.guide != 0 {
        return Some(d.bounds());
    }
    let mut b = (W, super::H, 0, 0);
    d.dots(|cx, cy, r| {
        b = (
            b.0.min(floor(cx - r - 1.0).max(0) as u32),
            b.1.min(floor(cy - r - 1.0).max(0) as u32),
            b.2.max((ceil(cx + r + 1.0).max(0) as u32 + 1).min(W)),
            b.3.max((ceil(cy + r + 1.0).max(0) as u32 + 1).min(super::H)),
        );
    });
    (b.0 < b.2 && b.1 < b.3).then_some(b)
}

#[cfg(test)]
mod night_light {
    /// White is as warm as the page under it, black stays black, and by day nothing is touched. (`warmed` itself is one for the whole
    /// process: a test that set it would colour what the others paint.)
    #[test]
    fn a_print_in_the_night_s_light() {
        let warm = 0x00ff_a046;
        assert_eq!(super::in_light(0xffff_ffff, warm), 0xffff_a046);
        assert_eq!(super::in_light(0xff00_0000, warm), 0xff00_0000);
        assert_eq!(super::in_light(0xff80_8080, warm), 0xff80_5023);
        for ink in [0xffff_ffff, 0xff17_1717, 0x8012_3456] {
            assert_eq!(super::in_light(ink, 0x00ff_ffff), ink);
        }
    }
}

pub fn tip_moving(ns: u64, reduced: bool) -> bool {
    !reduced && (ns < 360_000_000 || (3_700_000_000..4_000_000_000).contains(&ns))
}

/// Low byte opens the drop. Bit 8 selects the action of the next single press.
pub fn tip_frame(ns: u64, reduced: bool, active: bool) -> u16 {
    if ns >= 4_000_000_000 { return 0; }
    let ms = ns as f32 / 1_000_000.;
    let t = if reduced { 1. } else { (ms / 360.).min((4000. - ms) / 300.).min(1.) };
    let open = (255. * t * t * (3. - 2. * t)) as u16;
    if open == 0 { 0 } else { open | ((active as u16) << 8) }
}

/// Print both actions in the agent's liquid. Without an overlay the same
/// words use the separate system band, leaving privacy lamps priority.
pub fn lock_tip(p: &mut Pen<impl Hardware>, frame: u16, top: Option<bool>) {
    let open = frame as u8 as u32;
    if open == 0 { return; }
    if top.is_none() {
        p.rect(0, 0, W, BAND_H, 0xff000000);
    }
    let alpha = if top.is_some() { open.saturating_sub(230) * 255 / 25 } else { open };
    if alpha == 0 { return; }
    let y0 = match top {
        Some(true) => 92,
        Some(false) => (droplet::KEY_Y * 2.) as u32 - 36,
        None => 0,
    };
    let text: &[u8] = packed!("lock-tip.alpha");
    let mut at = 0;
    for i in 0..3 {
        let w = u16::from_le_bytes([text[at], text[at + 1]]) as u32;
        at += 2;
        let mask = &text[at..at + (w * 18) as usize];
        at += mask.len();
        if i != 2 && i != frame >> 8 { continue; }
        let x0 = if top == Some(false) { W - 352 } else { (W - w) / 2 };
        let y = y0 + if i == 2 { 36 } else { 0 };
        let ink = if i == 2 { 0xffffffff } else { 0xffbdbdbd };
        for row in y.max(p.clip.y0)..(y + 36).min(p.clip.y1) {
            let Some((start, pixels)) = p.span(row, x0, x0 + w) else { continue };
            let first = ((row - y) * w + start - x0) as usize;
            for (k, px) in pixels.iter_mut().enumerate() {
                let n = first + k;
                let byte = mask[n / 2];
                let a = if n % 2 == 0 { byte >> 4 } else { byte & 15 };
                *px = source_over(*px, ink, a as u32 * alpha / 15);
            }
        }
    }
}
