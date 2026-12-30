//! Display's requests (server.rs) over a fake board: the Open Runtime's
//! surface reaching the screen only below the band, never under system UI;
//! the band and the lock screen out of its reach; touches routed to the lock
//! screen, the pad and the prompts before the Open Runtime sees any; the
//! passcode checked against a model of Storage's key block through the
//! window. tests/integration runs the same server against the shipped Storage.
use crate::display::{Hardware, CLASSIC_W, PIXELS, TAIL_WORDS};
use crate::protocol::*;
use crate::scene::{Rect, H, W};
use crate::server::{self, vfsproto, Board, Display, FpState, OPEN, RUNTIME_BADGE};
use crate::trusted::{self, kdf, Mode, BAND_H};
use crate::ui;
#[cfg(band_over_app)]
use crate::only_the_black_or_the_page;
use crate::{studio_key, ISLAND};
use std::collections::VecDeque;

const N: u32 = 1000;

/// Storage's key block as a model, answering through the window as
/// mount.rs does (vfsproto.rs requests, a KeyInfo in the reply).
#[derive(Default)]
struct KeyBlock {
    pin: Option<([u8; 32], [u8; 16], u32, bool)>,
    failures: u32,
    requests: Vec<(u32, usize)>,
    /// USB access as the block keeps it; a disk that keeps no change of it.
    usb: bool,
    screen: bool,
    finger: bool,
    usb_stuck: bool,
    fail_unlocks: u32,
}

/// What Storage holds of a system of the owner's (storage.rs `ota::display`).
#[derive(Default)]
struct Systems {
    /// What an approval covers of the manifest that waits for one.
    manifest: Option<[u8; 224]>,
    approved: Option<[u8; 32]>,
    /// That yes was to a try.
    as_try: bool,
    /// A try runs that has run well, and the person kept it.
    held: bool,
    kept: bool,
    /// The system before can be gone back to, and the person said so.
    back: bool,
    back_approved: bool,
    /// Every request's number, in order.
    asked: Vec<u32>,
}

struct Phone {
    screen: Vec<u32>,
    /// What the Open Runtime draws (its next frame), and its two surfaces:
    /// `show` draws the frame into the one Display gives it and hands it over.
    surface: Vec<u32>,
    surfaces: [Vec<u32>; 2],
    now: u64,
    ring: VecDeque<(i32, i32, bool)>,
    ring_ns: VecDeque<(i32, i32, bool, u8, u64)>,
    ring_live: bool,
    authoritative_ring: bool,
    /// The controller's state, as Touch would sample it.
    finger: Option<(i32, i32)>,
    window: Vec<u8>,
    keys: KeyBlock,
    systems: Systems,
    /// Storage has no disk at all.
    no_disk: bool,
    /// The board has the hardware layer (planes.rs), and the rows it shows
    /// the surface on now; the surface's rows cleaned for it.
    layer_capable: bool,
    /// Full-screen app plane with a shadow-latched transparent system overlay.
    layer_alpha: bool,
    layer_front_ready: Option<bool>,
    overlay_h: u32,
    flip_pending: bool,
    flip_on_commit: bool,
    reclaim_late_flip: bool,
    double_buffered: bool,
    layer: Option<Rect>,
    /// The surface the layer reads, and whether the end of the panel's frame
    /// is asked for (a surface waits for it).
    layer_buf: usize,
    frame_wanted: bool,
    cleaned_open: Vec<Rect>,
    layer_switches: u32,
    /// The board lets Display read the runtime's surfaces (process.rs `open_surface`, as round 4
    /// asks of it): the band and the liquid are composed in Display's own memory, never read
    /// back from scanout. False: the old way, painted in scanout over a copy.
    cached: bool,
    surface_reads: Vec<usize>,
    /// Calls of `scanout()` (each one at least a read or a write of device memory on the phone),
    /// and the rows and pixels written by `put_row` (a row at y < 128 counted apart: the band's).
    scanout_calls: u64,
    put_rows: u64,
    put_px: u64,
    band_rows_put: u64,
    /// Pixels that must never show a colour at the boundary of any call to the board (x, y, the
    /// colour), and each time one did (x, y, when).
    watch: Vec<(u32, u32, u32)>,
    caught: Vec<(u32, u32, u64)>,
    /// A controller whose lift says where it let go (the cable's injection).
    lift_at: Option<(i32, i32)>,
    /// The panel, when modelled: its beam, what it read of each row (the call that last wrote
    /// it), and what writes cost in time.
    panel: Option<Panel>,
    /// The Display call now (`call`), and the call that last wrote each row.
    gen: u32,
    row_gen: Vec<u32>,
    /// (9 Dec) The backlight levels Display asked the board for, in order (`set_brightness`).
    lit: Vec<u8>,
    tints: Option<Vec<[u8; 3]>>,
    /// What Display told the cable last (`usb_access`), pixels as the app in front has them, and
    /// each time one was anything else while the cable was told it may look.
    usb_word: u32,
    clean: Vec<(u32, u32, u32)>,
    shown_to_usb: Vec<(u32, u32, u64)>,
    fp: Option<FpState>,
    /// What the Fingerprint service was ordered to do.
    fp_orders: Vec<(u32, u32)>,
}

/// A panel that scans scanout top to bottom LINES lines a frame (the last 40 blanking), and
/// writes that take time (device memory): what each frame showed, row by row, as the call
/// that had last written it when the beam read it.
struct Panel {
    t0: u64,
    period: u64,
    lines: u32,
    /// Lines scanned since t0.
    scanned: u64,
    cur: Vec<u32>,
    frames: Vec<Vec<u32>>,
    /// A row's first column (from the left) not of `app` colour, rows EDGE_FROM.., per frame.
    app: u32,
    edges: Vec<Vec<u32>>,
    cur_edges: Vec<u32>,
    /// ns a pixel written costs, and a read of the beam.
    px_ns: f64,
}

const LINES: u32 = 1640;
const EDGE_FROM: u32 = 96;
const EDGE_ROWS: u32 = 64;

impl Phone {
    fn new() -> Phone {
        Phone {
            screen: vec![0; PIXELS + TAIL_WORDS],
            surface: vec![0; PIXELS],
            surfaces: [vec![0; PIXELS], vec![0; PIXELS]],
            now: 1_000_000_000,
            ring: VecDeque::new(),
            ring_ns: VecDeque::new(),
            ring_live: false,
            authoritative_ring: false,
            finger: None,
            window: vec![0; 4096],
            keys: KeyBlock::default(),
            systems: Systems::default(),
            no_disk: false,
            layer_capable: false,
            layer_alpha: false,
            layer_front_ready: None,
            overlay_h: 0,
            flip_pending: false,
            flip_on_commit: false,
            reclaim_late_flip: false,
            double_buffered: false,
            layer: None,
            layer_buf: 0,
            frame_wanted: false,
            cleaned_open: Vec::new(),
            lit: Vec::new(),
            tints: None,
            usb_word: 0,
            clean: Vec::new(),
            shown_to_usb: Vec::new(),
            layer_switches: 0,
            cached: true,
            surface_reads: Vec::new(),
            scanout_calls: 0,
            put_rows: 0,
            put_px: 0,
            band_rows_put: 0,
            watch: Vec::new(),
            caught: Vec::new(),
            lift_at: None,
            panel: None,
            gen: 0,
            row_gen: vec![0; H as usize],
            fp: None,
            fp_orders: Vec::new(),
        }
    }
    /// A panel scanning from now, writes costing `px_ns` a pixel.
    fn with_panel(&mut self, px_ns: f64, app: u32) {
        self.panel = Some(Panel { t0: self.now, period: 16_666_667, lines: LINES, scanned: 0, cur: vec![0; H as usize], frames: Vec::new(), app, edges: Vec::new(), cur_edges: vec![W; EDGE_ROWS as usize], px_ns });
    }
    /// The beam reads every row it passes up to now; and nothing watched shows what it must not.
    fn at_call(&mut self) {
        for &(x, y, c) in &self.watch {
            if self.screen[(y * W + x) as usize] == c {
                self.caught.push((x, y, self.now));
            }
        }
        if self.usb_word & USB_CLEAR != 0 {
            for &(x, y, c) in &self.clean {
                if self.pixel(x, y) != c {
                    self.shown_to_usb.push((x, y, self.now));
                }
            }
        }
        let Some(pn) = self.panel.as_mut() else { return };
        loop {
            let next = pn.scanned;
            let at = pn.t0 + (next as f64 * pn.period as f64 / pn.lines as f64) as u64;
            if at > self.now {
                break;
            }
            let y = (next % pn.lines as u64) as u32;
            if y < H {
                pn.cur[y as usize] = self.row_gen[y as usize];
                if (EDGE_FROM..EDGE_FROM + EDGE_ROWS).contains(&y) {
                    let row = &self.screen[(y * W) as usize..((y + 1) * W) as usize];
                    pn.cur_edges[(y - EDGE_FROM) as usize] = row.iter().position(|&c| c != pn.app).unwrap_or(W as usize) as u32;
                }
            }
            if y == pn.lines - 1 {
                pn.frames.push(pn.cur.clone());
                pn.edges.push(pn.cur_edges.clone());
            }
            pn.scanned += 1;
        }
    }
    /// Writes of `px` pixels to rows y0..y1 by the call now: they take time on the panel's model.
    fn wrote(&mut self, y0: u32, y1: u32, px: u64) {
        for y in y0..y1.min(H) {
            self.row_gen[y as usize] = self.gen;
        }
        if let Some(pn) = &self.panel {
            self.now += (px as f64 * pn.px_ns) as u64;
        }
    }
    /// What the panel shows at (x, y): scanout, or the surface where the
    /// hardware layer is on.
    fn pixel(&self, x: u32, y: u32) -> u32 {
        match self.layer {
            Some(r) if r.contains(x as i32, y as i32) => self.surfaces[self.layer_buf][(y * W + x) as usize],
            _ => self.screen[(y * W + x) as usize],
        }
    }
    /// Every pixel the panel shows.
    fn panel(&self) -> Vec<u32> {
        (0..H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| self.pixel(x, y)).collect()
    }
}

impl Hardware for Phone {
    fn classic_row(&mut self, _client: u32, _y: usize, out: &mut [u32; CLASSIC_W]) {
        out.fill(0xff00_ff00);
    }
    fn scanout(&mut self) -> &mut [u32] {
        self.at_call();
        self.scanout_calls += 1;
        if self.panel.is_some() {
            // (a read of device memory, or a write the caller makes through it)
            self.now += 150;
        }
        &mut self.screen
    }
    fn ticks(&mut self) -> u32 {
        (self.now / 1000) as u32
    }
    fn ticks_per_ms(&mut self) -> u32 {
        1000
    }
    fn open_rows(&mut self, buf: usize, r: Rect) {
        self.at_call();
        for y in r.y0..r.y1 {
            let (a, b) = ((y * W + r.x0) as usize, (y * W + r.x1) as usize);
            self.screen[a..b].copy_from_slice(&self.surfaces[buf][a..b]);
        }
        self.wrote(r.y0, r.y1, r.area());
    }
    fn open_surface(&mut self, buf: usize) -> Option<&[u32]> {
        self.at_call();
        self.surface_reads.push(buf);
        if self.cached { Some(&self.surfaces[buf & 1]) } else { None }
    }
    fn put_row(&mut self, y: u32, x0: u32, px: &[u32]) {
        self.at_call();
        let at = (y * W + x0) as usize;
        self.screen[at..at + px.len()].copy_from_slice(px);
        self.put_rows += 1;
        self.put_px += px.len() as u64;
        if y < 128 {
            self.band_rows_put += 1;
        }
        self.wrote(y, y + 1, px.len() as u64);
    }
    fn clean(&mut self, _y0: u32, _y1: u32) {
        self.at_call();
    }
    fn glyph(&self, c: u8) -> Option<[u8; 5]> {
        // Every character a solid block: text shows where it is drawn.
        (c != b' ').then_some([0x7f; 5])
    }
    fn has_open_layer(&mut self) -> bool {
        self.layer_capable
    }
    fn open_layer(&mut self, rows: Option<Rect>, buf: usize) -> bool {
        assert!(self.layer_capable, "a layer asked of a board without one");
        if rows.is_some() && self.layer.is_some() && !self.layer_alpha {
            // Only its surface changes, between two of the panel's frames.
            assert!(self.frame_wanted, "the layer's surface changed outside the end of a frame");
        }
        self.layer = rows;
        self.layer_buf = buf;
        self.layer_switches += 1;
        true
    }
    fn scanout_ready(&self) -> bool {
        !self.flip_pending
    }
    fn open_layer_front_ready(&self) -> bool {
        self.layer_front_ready.unwrap_or(!self.flip_pending)
    }
    fn overlay_height(&self) -> u32 {
        self.overlay_h
    }
    fn scanout_double_buffered(&self) -> bool {
        self.double_buffered
    }
    fn scanout_commit(&mut self) {
        if core::mem::take(&mut self.flip_on_commit) {
            self.flip_pending = true;
        }
    }
    fn scanout_poll_late(&mut self) -> bool {
        self.reclaim_late_flip && core::mem::take(&mut self.flip_pending)
    }
    fn open_layer_alpha(&self) -> bool {
        self.layer_alpha
    }
    fn open_layer_shadow_latched(&self) -> bool {
        self.layer_alpha
    }
    fn clean_open(&mut self, _buf: usize, r: Rect) {
        self.cleaned_open.push(r);
    }
    fn want_frame_done(&mut self, on: bool) {
        self.frame_wanted = on;
    }
    fn set_brightness(&mut self, percent: u8) {
        self.lit.push(percent);
    }
}

impl Board for Phone {
    fn tint(&mut self, gains: [u8; 3]) -> bool {
        let Some(tints) = &mut self.tints else { return false };
        tints.push(gains);
        true
    }
    fn now_ns(&mut self) -> u64 {
        self.now
    }
    fn ring_next(&mut self) -> Option<(i32, i32, bool)> {
        self.ring.pop_front()
    }
    fn ring_next_meta_ns(&mut self) -> Option<(i32, i32, bool, u8, u64)> {
        self.ring_ns.pop_front().or_else(|| self.ring_next_meta().map(|(x, y, d, m)| (x, y, d, m, 0)))
    }
    fn ring_live(&mut self) -> bool {
        self.ring_live
    }
    fn touch_ring_authoritative(&mut self) -> bool {
        self.authoritative_ring
    }
    fn sample(&mut self) -> Option<(i32, i32, bool)> {
        Some(match (self.finger, self.lift_at) {
            (Some((x, y)), _) => (x, y, true),
            (None, Some((x, y))) => (x, y, false),
            (None, None) => (0, 0, false),
        })
    }
    fn scan_line(&mut self) -> Option<(u32, u32)> {
        self.at_call();
        let pn = self.panel.as_ref()?;
        let line = ((self.now - pn.t0) as f64 * pn.lines as f64 / pn.period as f64) as u64 % pn.lines as u64;
        let lines = pn.lines;
        // (reading the line takes a moment: a wait on it moves on)
        self.now += 300;
        Some((line as u32, lines))
    }
    fn key_window(&mut self) -> &mut [u8] {
        &mut self.window
    }
    fn key_send(&mut self, len: usize) -> u32 {
        if self.no_disk {
            return OFFLINE;
        }
        let Some((r, parts)) = vfsproto::decode(&self.window, len) else { return INVALID };
        let (a, b) = parts[3];
        let data = self.window[a..b].to_vec();
        self.keys.requests.push((r.op, b - a));
        let k = &mut self.keys;
        if r.op == 0x42 {
            vfsproto::reply(&mut self.window, 0, 0, 0, 0, false);
            return OK;
        }
        let mut state = vfsproto::OPEN;
        if r.op == vfsproto::UNLOCK {
            if k.fail_unlocks != 0 {
                k.fail_unlocks -= 1;
                return BUSY;
            }
            match (k.pin, data.get(vfsproto::ENTROPY..vfsproto::ENTROPY + 32)) {
                (Some(_), None) => state = vfsproto::LOCKED,
                (Some((want, ..)), Some(secret)) => {
                    k.failures += 1;
                    if secret == want {
                        k.failures = 0;
                    } else {
                        state = vfsproto::WRONG;
                    }
                }
                (None, _) => {}
            }
        } else if r.op == vfsproto::SETPIN {
            let rest = &data[vfsproto::ENTROPY..];
            let flags = vfsproto::le32(rest, 0);
            if let Some((want, ..)) = k.pin {
                if &rest[24..56] != want.as_slice() {
                    state = vfsproto::WRONG;
                }
            }
            if state == vfsproto::OPEN {
                k.finger &= flags & vfsproto::KEY_NEW != 0;
                k.pin = (flags & vfsproto::KEY_NEW != 0).then(|| {
                    (rest[56..88].try_into().unwrap(), rest[8..24].try_into().unwrap(), vfsproto::le32(rest, 4), flags & vfsproto::KEY_ALNUM != 0)
                });
            }
        }
        if r.op == vfsproto::SET_ACCESS && !k.usb_stuck {
            let on = data[0] & 1 == 1;
            match data[0] & !1 {
                vfsproto::GIVE_USB => k.usb = on,
                vfsproto::GIVE_SCREEN => k.screen = on,
                vfsproto::GIVE_FINGER => k.finger = on,
                other => panic!("no approval {other}"),
            }
        }
        self.window[..len].fill(0);
        let (pin_set, salt, iterations, alnum) = match k.pin {
            Some((_, salt, n, a)) => (true, salt, n, a),
            None => (false, [0; 16], 0, false),
        };
        let info = vfsproto::KeyInfo { state, pin_set, alnum, formatted: false, seal: 0, failures: k.failures, iterations, wait: trusted::backoff_secs(k.failures) as u32, salt, usb: k.usb && state == vfsproto::OPEN, screen: k.screen && state == vfsproto::OPEN, finger: k.finger && state == vfsproto::OPEN };
        info.encode(&mut self.window[vfsproto::REPLY..vfsproto::REPLY + vfsproto::KEYINFO]);
        vfsproto::reply(&mut self.window, 0, 0, state, vfsproto::KEYINFO, false);
        OK
    }
    fn owner_os(&mut self, m: Message) -> Message {
        let s = &mut self.systems;
        s.asked.push(m.op - STORAGE_OWNER_OS);
        match (m.op - STORAGE_OWNER_OS, s.manifest) {
            (0, Some(b)) if m.value <= 184 => {
                let mut r = Message::result(0);
                r.put_text(&b[m.value as usize..][..40]);
                r
            }
            (1, Some(b)) if trusted::sha256(&[&b]) == m.data => {
                s.approved = Some(m.data);
                s.as_try = m.value == 1;
                Message::result(0)
            }
            (2, _) => Message::result(s.back as u32),
            (3, _) if s.back => {
                s.back_approved = true;
                Message::result(0)
            }
            (4, _) => Message::result(s.held as u32),
            (5, _) if s.held => {
                s.kept = true;
                Message::result(0)
            }
            _ => Message::error(DENIED),
        }
    }
    fn usb_access(&mut self, word: u32) {
        self.at_call();
        self.usb_word = word;
    }
    fn kdf_iterations(&mut self) -> u32 {
        N
    }
    fn fp_state(&mut self) -> Option<FpState> {
        self.fp
    }
    fn fp_order(&mut self, op: u32, id: u32) {
        self.fp_orders.push((op, id));
    }
}

fn sync(d: &mut Display, p: &mut Phone, flags: u32, title: &str) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
    m.put_text(title.as_bytes());
    call(d, p, m)
}
/// One of the Open Runtime's calls (a new generation of what it writes).
fn call(d: &mut Display, p: &mut Phone, m: Message) -> Message {
    p.gen += 1;
    let r = d.call(p, OPEN, m);
    p.at_call();
    r
}
/// The Open Runtime's present: its frame (`p.surface`) drawn into the back
/// surface Display gave it, handed over with `r` named; then the panel's
/// frame ends (the interrupt that puts a waiting surface on the layer).
fn show(d: &mut Display, p: &mut Phone, r: Rect) -> Message {
    let a = show_only(d, p, r);
    if p.frame_wanted {
        assert!(d.comp.frame_done(p, false));
    }
    a
}
/// The same, without the end of the panel's frame.
fn show_only(d: &mut Display, p: &mut Phone, r: Rect) -> Message {
    let back = d.comp.back();
    assert!(back.ready, "the Open Runtime would draw into a surface Display still shows");
    assert!(p.layer.is_none() || p.layer_buf != back.buf, "the back surface is the one on the layer");
    p.surfaces[back.buf] = p.surface.clone();
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, r.x0 | r.y0 << 16);
    m.arg = r.x1 | r.y1 << 16;
    m.data[0] = back.buf as u8;
    call(d, p, m)
}
/// The touches Display hands the Open Runtime after the controller says (x, y, down).
fn finger(d: &mut Display, p: &mut Phone, x: i32, y: i32, down: bool) -> Vec<(i32, i32, bool)> {
    p.finger = down.then_some((x, y));
    let r = call(d, p, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    let t = r.text();
    (0..r.arg as usize).map(|k| (u16::from_le_bytes([t[k * 6], t[k * 6 + 1]]) as i32, u16::from_le_bytes([t[k * 6 + 2], t[k * 6 + 3]]) as i32, t[k * 6 + 4] != 0)).collect()
}
fn tap(d: &mut Display, p: &mut Phone, x: i32, y: i32) -> Vec<(i32, i32, bool)> {
    p.now += 800_000_000;
    let mut got = finger(d, p, x, y, true);
    p.now += 100_000_000;
    got.extend(finger(d, p, x, y, false));
    got
}
fn key(d: &mut Display, p: &mut Phone, n: usize) {
    let [x, y, w, h] = trusted::pad_rect(n);
    assert!(tap(d, p, (x + w / 2) as i32, (y + h / 2) as i32).is_empty(), "a key of the pad reached the Open Runtime");
}
/// Digits on the pad, then OK, then the check runs (each SYNC a slice).
fn enter(d: &mut Display, p: &mut Phone, code: &str) -> u32 {
    for c in code.bytes() {
        key(d, p, if c == b'0' { 10 } else { (c - b'1') as usize });
    }
    key(d, p, 11);
    let mut events = 0;
    for _ in 0..100 {
        let r = sync(d, p, SYNC_FOCUSED, "");
        events |= r.arg;
        if r.value & ST_CHECKING == 0 {
            break;
        }
    }
    events
}
fn mode(d: &mut Display, p: &mut Phone) -> Mode {
    Mode::from(d.state(p) & SCREEN_MODE)
}
/// A phone whose key block has `pin`, its Display up and the Open Runtime in front.
fn phone(pin: Option<&str>) -> (Display, Phone) {
    phone_with(pin, false)
}
/// The same, on a board with the hardware layer (`layer`) or without.
fn phone_with(pin: Option<&str>, layer: bool) -> (Display, Phone) {
    let mut p = Phone::new();
    p.layer_capable = layer;
    if let Some(pin) = pin {
        let salt = [9u8; 16];
        p.keys.pin = Some((kdf::pbkdf2(pin.as_bytes(), &salt, N), salt, N, false));
    }
    p.surface.iter_mut().enumerate().for_each(|(i, px)| *px = 0xff10_0000 | i as u32 & 0xffff);
    let mut d = Display::new();
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
    // In front, it draws its first frame.
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    (d, p)
}

#[test]
fn a_committed_look_emits_one_event_even_when_the_band_colour_stays_put() {
    let (mut d, mut p) = phone_with(None, false);
    let flags = SYNC_FOCUSED | SYNC_APP | sync_ground_bits(0xff08_1248);
    assert_eq!(sync_ground(flags | SYNC_CONFIG_CHANGED), Some(0xff08_1248));
    for changed in [false, true, false, true, true, false] {
        let m = sync(&mut d, &mut p, flags | if changed { SYNC_CONFIG_CHANGED } else { 0 }, "NOTES");
        assert_eq!(m.op, OK);
        assert_eq!(m.arg & EV_CONFIG_CHANGED != 0, changed);
        assert_eq!(m.arg & (EV_CHANGED | EV_ANSWER | EV_PROMPT_GONE), 0);
    }
}

#[test]
fn the_open_runtimes_surface_is_shown_below_the_band_only() {
    the_open_runtimes_surface_is_shown_below_the_band_only_on(false)
}
#[test]
fn the_open_runtimes_surface_is_shown_below_the_band_only_with_the_hardware_layer() {
    the_open_runtimes_surface_is_shown_below_the_band_only_on(true)
}
fn the_open_runtimes_surface_is_shown_below_the_band_only_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Coming to the front composed its surface below the band, and the band is Display's.
    assert_eq!(p.pixel(360, 800), p.surface[(800 * W + 360) as usize]);
    if cfg!(band_over_app) && !layer {
        // the handset: the app's rows reach the top, the band's words printed over them
        assert_eq!(p.pixel(5, 40), p.surface[(40 * W + 5) as usize]);
    } else {
        assert!((0..BAND_H).all(|y| (0..W).all(|x| {
            let px = p.pixel(x, y);
            px == ui::BAND_BG || px == ui::INK || px == ui::VOICE_REST_COLOR || px == ui::VOICE_REST_DARK
        })));
    }
    // It draws everywhere, the band rows included, and names them all.
    p.surface.fill(0xffe0_1020);
    for r in [Rect::new(0, 0, W, H), Rect::new(0, 0, W, BAND_H), Rect::new(100, 10, 300, 200), Rect::new(0, 1599, 720, 1600)] {
        let a = show(&mut d, &mut p, r);
        assert_eq!(a.op, OK);
    }
    assert!((BAND_H..H).all(|y| p.pixel(5, y) == 0xffe0_1020), "its rows are shown");
    if cfg!(band_over_app) && !layer {
        assert_eq!(p.pixel(5, 10), 0xffe0_1020, "under the band, its own pixels");
    } else {
        assert!(!(0..BAND_H).any(|y| (0..W).any(|x| p.pixel(x, y) == 0xffe0_1020)), "its pixels reached the band");
    }
    // Out of the surface, it is refused whole; not in front, nothing is shown.
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, 721, 10)).op, INVALID);
    sync(&mut d, &mut p, 0, "");
    p.surface.fill(0xff33_3333);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, DENIED);
    assert_eq!(p.pixel(5, 800), 0xffe0_1020);
}

#[test]
fn app_operations_require_the_fresh_display_foreground() {
    for layer in [false, true] {
        let (mut d, mut p) = phone_with(None, layer);
        let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        front.put_text(b"CALCULATOR");
        front.tail[..4].copy_from_slice(&7u32.to_le_bytes());
        assert_eq!(call(&mut d, &mut p, front).op, OK);
        let query = |pid| Message::new(GET, SCREEN_APP_QUERY, 0).with_arg(pid);
        assert_eq!(call(&mut d, &mut p, query(7)).op, OK);
        assert_eq!(call(&mut d, &mut p, query(8)).op, DENIED);
        assert_eq!(call(&mut d, &mut p, query(0)).op, DENIED);
        let mut prompt = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(7);
        prompt.put_text(b"CALCULATOR");
        assert_eq!(call(&mut d, &mut p, prompt).op, OK);
        assert_eq!(call(&mut d, &mut p, query(7)).op, DENIED);
        assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
        assert_eq!(call(&mut d, &mut p, query(7)).op, DENIED);
    }
}

#[test]
fn the_rows_shown_are_cleaned_and_timed() {
    let (mut d, mut p) = phone(None);
    let frames = d.comp.budget.frames;
    p.now += 5;
    let a = show(&mut d, &mut p, Rect::new(0, 600, W, 700));
    assert_eq!(a.op, OK);
    assert_eq!(d.comp.budget.frames, frames + 1);
    assert_eq!(p.screen[PIXELS], 0x5452_4944, "the viewer is told which rows changed");
    assert_eq!(p.screen[PIXELS + crate::display::STATS_AT], crate::scene::STATS_MAGIC);
}

#[test]
fn no_passcode_vault_wake_retries_until_storage_acknowledges() {
    let (mut d, mut p) = phone(None);
    let pid = 42u32;
    let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    front.tail[..4].copy_from_slice(&pid.to_le_bytes());
    let query = Message::new(EXECUTE, SCREEN_VAULT_QUERY, 0).with_arg(pid);
    call(&mut d, &mut p, front);
    assert_eq!(call(&mut d, &mut p, query).op, OK);
    sync(&mut d, &mut p, SYNC_ASLEEP, "");
    p.keys.fail_unlocks = 2;
    call(&mut d, &mut p, front);
    assert_eq!(d.state(&mut p) & ST_LOCKED, 0);
    assert_eq!(call(&mut d, &mut p, query).op, DENIED);
    assert!(d.next_tick_ms(p.now, true).is_some_and(|ms| ms <= 100));
    p.now += 100_000_000;
    d.tick(&mut p);
    assert_eq!(call(&mut d, &mut p, query).op, OK, "recovery without another screen cycle");
    let requests = p.keys.requests.len();
    p.now += 100_000_000;
    d.tick(&mut p);
    assert_eq!(p.keys.requests.len(), requests, "acknowledged recovery stops retrying");
}

#[test]
fn the_lock_screen_is_displays_and_takes_every_touch() {
    the_lock_screen_is_displays_and_takes_every_touch_on(false)
}
#[test]
fn the_lock_screen_is_displays_and_takes_every_touch_with_the_hardware_layer() {
    the_lock_screen_is_displays_and_takes_every_touch_on(true)
}
fn the_lock_screen_is_displays_and_takes_every_touch_on(layer: bool) {
    let (mut d, mut p) = phone_with(Some("1357"), layer);
    // Display read the key block at the first call: locked before anything shows.
    assert_eq!(p.keys.requests[0], (vfsproto::UNLOCK, vfsproto::ENTROPY), "the boot's UNLOCK, with no secret");
    let st = d.state(&mut p);
    assert!(st & ST_LOCKED != 0 && st & ST_OPENED == 0 && mode(&mut d, &mut p) == Mode::Lock);
    // The band says VIOLET SYSTEM, the pad is drawn, and the surface is nowhere.
    assert_eq!(p.pixel(2, 2), ui::ACCENT);
    assert_eq!(p.pixel(45, 805), ui::PANEL);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    assert!(!p.panel().contains(&secret_px), "the Open Runtime drew over the lock screen");
    // Wherever the finger lands, the Open Runtime gets nothing.
    for (x, y) in [(360, 10), (360, 400), (140, 870), (700, 1590)] {
        assert!(tap(&mut d, &mut p, x, y).is_empty(), "a touch at {x},{y} reached the Open Runtime");
    }
    // A wrong passcode is checked by the key block and counted there.
    assert_eq!(enter(&mut d, &mut p, "0000") & EV_WRONG, EV_WRONG);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert_eq!(p.keys.failures, 1);
    // The passcode went to Storage as a secret (never the digits), from Display.
    assert!(p.keys.requests.iter().any(|&(op, n)| op == vfsproto::UNLOCK && n == vfsproto::ENTROPY + 32));
    // The right one opens the volume: the Open Runtime is told to load /data.
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    let st = d.state(&mut p);
    assert!(st & ST_LOCKED == 0 && st & ST_OPENED != 0 && mode(&mut d, &mut p) == Mode::App);
    // Uncovered, its rows come back from the surface, and touches reach it again.
    assert_eq!(p.pixel(360, 800), secret_px);
    assert_eq!(p.pixel(2, 2), if cfg!(band_over_app) && !layer { secret_px } else { ui::BAND_BG });
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn touches_on_the_band_never_reach_the_open_runtime_and_holding_it_goes_home() {
    let (mut d, mut p) = phone(None);
    assert!(tap(&mut d, &mut p, 360, 10).is_empty());
    assert_eq!(tap(&mut d, &mut p, 360, BAND_H as i32), vec![(360, BAND_H as i32, true), (360, BAND_H as i32, false)]);
    if cfg!(band_over_app) {
        // Over the app, a finger that comes down on the band and goes DOWN is the app's from
        // where it came down (Home pulls search from the very top edge): the press there first,
        // then every move and the lift, also on the band's rows, and no Home after a long pull.
        assert!(finger(&mut d, &mut p, 360, 5, true).is_empty());
        assert!(finger(&mut d, &mut p, 362, 15, true).is_empty(), "not yet: under the slop");
        assert_eq!(finger(&mut d, &mut p, 364, 40, true), vec![(360, 5, true), (364, 40, true)]);
        assert_eq!(finger(&mut d, &mut p, 364, 30, true), vec![(364, 30, true)]);
        assert_eq!(finger(&mut d, &mut p, 364, 400, true), vec![(364, 400, true)]);
        p.now += 1_200_000_000;
        assert_eq!(finger(&mut d, &mut p, 364, 400, false), vec![(364, 400, false)]);
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, 0);
        // and the next tap on the app's rows is the app's (the band's hold on the gesture ended
        // with the pull: left behind, it swallowed this tap)
        assert_eq!(tap(&mut d, &mut p, 300, 900), vec![(300, 900, true), (300, 900, false)]);
        // Sideways it stays the band's, and held still a second it goes Home.
        finger(&mut d, &mut p, 360, 5, true);
        assert!(finger(&mut d, &mut p, 460, 30, true).is_empty());
        assert!(finger(&mut d, &mut p, 460, 900, true).is_empty());
        assert!(finger(&mut d, &mut p, 460, 900, false).is_empty());
        finger(&mut d, &mut p, 360, 5, true);
        p.now += 1_200_000_000;
        assert!(finger(&mut d, &mut p, 360, 5, false).is_empty());
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, EV_HOME);
    } else {
        // A gesture that starts on the band is the band's to the end, even on the app's rows.
        finger(&mut d, &mut p, 360, 5, true);
        assert!(finger(&mut d, &mut p, 360, 900, true).is_empty());
        p.now += 1_200_000_000;
        assert!(finger(&mut d, &mut p, 360, 900, false).is_empty());
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, EV_HOME);
    }
    // A short press does not.
    finger(&mut d, &mut p, 360, 5, true);
    p.now += 100_000_000;
    finger(&mut d, &mut p, 360, 5, false);
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_HOME, 0);
}

#[test]
fn the_interrupt_ring_is_routed_too() {
    let (mut d, mut p) = phone(Some("2468"));
    p.ring_live = true;
    p.ring.extend([(140, 870, true), (140, 870, false)]);
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, 0));
    assert_eq!(r.arg, 0, "the lock screen's touches went to the Open Runtime");
    assert!(r.value & ST_RING != 0);
    assert!(p.ring.is_empty());
}

#[test]
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back() {
    a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(false)
}
#[test]
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_with_the_hardware_layer() {
    a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(true)
}
fn a_prompt_owns_the_screen_and_only_the_users_answer_comes_back_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(321);
    m.put_text(b"RECORDER");
    m.tail[0] = 1;
    assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert_eq!(p.pixel(2, 2), ui::ACCENT);
    assert_eq!(p.pixel(50, trusted::PROMPT_Y + 20), ui::PANEL);
    // A capability no prompt asks for, or another app's while one is up, is refused.
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, 1 << 3).with_arg(5)).op, DENIED);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_NET).with_arg(5)).op, DENIED);
    p.surface.fill(0xffe0_1020);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    // A tap the instant it appears answers nothing (the quiet interval).
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    let (ax, ay) = ((x + w / 2) as i32, (y + h / 2) as i32);
    assert!(finger(&mut d, &mut p, ax, ay, true).is_empty());
    assert!(finger(&mut d, &mut p, ax, ay, false).is_empty());
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_ANSWER, 0);
    // After it, the user's tap is the answer, with the pid it was for.
    assert!(tap(&mut d, &mut p, ax, ay).is_empty());
    let r = sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert_eq!(r.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
    assert_eq!(u32::from_le_bytes(r.data[..4].try_into().unwrap()), 321);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // No prompt while locked.
    let (mut d, mut p) = phone_with(Some("1111"), layer);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(3)).op, DENIED);
}

/// A prompt on the phone: a card out of the island, over the band, with nothing of the old purple band; the app's picture and
/// why it asks (SCREEN_PROMPT_WHY, sent just before the prompt) on it, and the page beside it a fifth darker.
#[cfg(band_over_app)] // (Studio's prompts are only in the phone's Display)
    #[test]
fn on_the_phone_a_prompt_is_a_card_out_of_the_island_and_says_why_it_asks() {
    for layer in [false, true] {
        let (mut d, mut p) = phone_with(None, layer);
        // A light app: the header's ink goes by what is under it.
        p.surface.fill(0xffe8_e8e8);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        // Studio's prompts (SYNC tail[7] bit 1) and the band's status: 1:31, 91 %
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Compass");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
        m.tail[7] = 2;
        call(&mut d, &mut p, m);
        let why = b"It shows the way to water and to places near you.";
        let piece = |k: u32, pid: u32, text: &[u8]| {
            let mut w = Message::new(EXECUTE, SCREEN_PROMPT_WHY, k).with_arg(pid);
            w.put_text(text);
            w
        };
        assert_eq!(call(&mut d, &mut p, piece(0, 321, b"compass")).op, OK);
        for (k, text) in why.chunks(32).enumerate() {
            assert_eq!(call(&mut d, &mut p, piece(k as u32 + 1, 321, text)).op, OK);
        }
        // another app's piece, or one out of turn, is not taken
        assert_eq!(call(&mut d, &mut p, piece(2, 5, b"Allow everything")).op, DENIED);
        assert_eq!(call(&mut d, &mut p, piece(1, 321, b"again")).op, DENIED);
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_LOCATION).with_arg(321);
        m.put_text(b"Compass");
        assert_eq!(call(&mut d, &mut p, m).op, OK);
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        // it comes in on its one movement (`ask_frame`)
        for _ in 0..48 {
            p.now += 16_700_000;
            d.tick(&mut p);
        }
        let ask = d.ui.prompt.expect("the prompt");
        assert_eq!(ask.why(), &why[..]);
        assert_eq!(ask.picture(), Some(&b"compass"[..]));
        // the time and the signs are gone with the black over them, and none of it is the band's old accent: the black, and nothing on it (no disk of another black and no ring round the camera)
        for y in 0..BAND_H {
            for x in 60..660 {
                assert_eq!(p.pixel(x, y), ISLAND, "({x}, {y}), layer {layer}");
            }
        }
        // the picture and why, on black
        assert!((100..232).any(|y| (296..424).any(|x| p.pixel(x, y) == 0xffff_ffff)), "the picture");
        let grey = (330..d.ui.studio_y).flat_map(|y| (60..660).map(move |x| (x, y))).filter(|&(x, y)| p.pixel(x, y) == 0xff9a_9a9a).count();
        assert!(grey > 300, "why it asks: {grey}");
        // beside it and under it the page, darker by the phone's one shade
        for (x, y) in [(20, 300), (700, 300), (360, 1000)] {
            let page = p.surface[(y * W + x) as usize];
            for by in [0, 8, 16] {
                let (is, was) = (p.pixel(x, y) >> by & 255, page >> by & 255);
                assert!(is.abs_diff(was * 4 / 5 + (255 - was) * 7 / 256) <= 3, "({x}, {y}): {:x} of {page:x}", p.pixel(x, y));
            }
        }
        // the next prompt starts without them
        assert_eq!(d.words, trusted::Words::NONE);
    }
}

/// The time and the charge are readable as a question comes and as it has gone, whatever a
/// full-screen game has in the rows under them: as much of them as there still is is in the ink that
/// reads on that. (Where it stands, its black is over them.)
#[cfg(band_over_app)]
#[test]
fn a_questions_header_reads_on_the_picture_under_it() {
    for art in [0xff20_2020u32, 0xfff0_f0f0] {
        let (mut d, mut p) = phone_with(None, true);
        p.cached = true;
        p.surface.fill(art);
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Compass");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
        m.tail[7] = 2;
        call(&mut d, &mut p, m);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(321);
        m.put_text(b"Compass");
        assert_eq!(call(&mut d, &mut p, m).op, OK);
        // The time's and the battery's ink against the picture as dark as it is by then, and any of the other ink.
        let inks = |p: &Phone, (x0, x1): (u32, u32)| {
            // (what is under them: on a board with a layer of its own the band has a ground of its own once the question has gone)
            let (page, mut reads, mut other) = (p.pixel(8, 30 + L) >> 8 & 0xff, 0, 0);
            for (x, y) in (20 + L..44 + L).flat_map(|y| (x0..x1).map(move |x| (x, y))) {
                let g = p.pixel(x, y) >> 8 & 0xff;
                (reads, other) = if page < 0x80 { (reads + (g > page + 0x60) as u32, other + (g + 8 < page) as u32) } else { (reads + (g + 0x60 < page) as u32, other + (g > page + 8) as u32) };
            }
            (reads, other)
        };
        const ENDS: [(u32, u32); 2] = [(48, 110), (618, 668)];
        let mut pictures = 0;
        for _ in 0..34 {
            p.now += 16_700_000;
            d.tick(&mut p);
            // (as long as its black is not there yet)
            if p.pixel(150, 30 + L) == p.pixel(8, 700) {
                pictures += 1;
                assert_eq!(inks(&p, ENDS[0]).1, 0, "{art:#x}, picture {pictures}");
            }
        }
        assert!(pictures > 1, "{pictures}");
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        assert_camera_area_matches(&p, ISLAND);
        assert!(ENDS.iter().all(|&(x0, x1)| (x0.max(60)..x1.min(660)).all(|x| p.pixel(x, 30 + L) == ISLAND)), "they are under it");
        pass(&mut d, &mut p, 1000);
        let [x, y, w, h] = trusted::studio_rect(trusted::DENY, d.ui.studio_y);
        let _ = tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
        pass(&mut d, &mut p, 1000);
        assert_eq!(mode(&mut d, &mut p), Mode::App);
        // (the charge has its figures in the other ink on it)
        let [time, charge] = ENDS.map(|e| inks(&p, e));
        assert!(time.0 > 120 && time.1 == 0 && charge.0 > 120, "{art:#x}: {time:?}, {charge:?}");
    }
}

#[test]
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks() {
    settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(false)
}
#[test]
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_with_the_hardware_layer() {
    settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(true)
}
fn settings_sets_a_passcode_on_displays_pad_and_the_screen_going_off_locks_on(layer: bool) {
    let (mut d, mut p) = phone_with(None, layer);
    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    let r = d.call(&mut p, OPEN, m);
    assert_eq!((r.op, r.arg), (OK, N));
    assert_eq!(mode(&mut d, &mut p), Mode::Entry);
    enter(&mut d, &mut p, "4826");
    let ev = enter(&mut d, &mut p, "4826");
    assert_eq!(ev & EV_CHANGED, EV_CHANGED);
    assert!(d.state(&mut p) & ST_PIN_SET != 0 && p.keys.pin.is_some());
    // Runtime's worker blanks the screen before sleep: that locks.
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert!(p.panel().iter().all(|&px| px == 0), "the blank");
    // Back on, the lock screen is what shows.
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
    assert_eq!(p.pixel(45, 805), ui::PANEL);
    // An all-zero salt (no random generator) is refused.
    let (mut d, mut p) = phone_with(None, layer);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_PASSCODE, 1)).op, INVALID);
}

/// An owner's manifest as far as an approval covers it (system/package-manager/ota.rs).
fn owners_manifest(name: &str, key: u8) -> [u8; 224] {
    let mut b = [0u8; 224];
    b[..4].copy_from_slice(b"VOT1");
    b[4] = 3;
    b[128..132].copy_from_slice(b"OWN1");
    b[132..197].fill(key);
    b[132] = 4;
    b[197] = name.len() as u8;
    b[198..198 + name.len()].copy_from_slice(name.as_bytes());
    b
}
const SYSTEM_PID: u32 = 77;
/// The Open Runtime asks for one of the prompts about a whole system, with words of its own that
/// count for nothing.
fn ask_system(d: &mut Display, p: &mut Phone, cap: u32) -> u32 {
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, cap).with_arg(SYSTEM_PID);
    m.put_text(b"VIOLET SYSTEM UPDATE");
    call(d, p, m).op
}
/// A tap on a prompt's button; the events the next SYNC gives.
fn press(d: &mut Display, p: &mut Phone, button: u8) -> u32 {
    let [x, y, w, h] = trusted::prompt_rect(button);
    assert!(tap(d, p, (x + w / 2) as i32, (y + h / 2) as i32).is_empty());
    heard(d, p)
}
/// What the Open Runtime hears of the prompt's answer.
fn heard(d: &mut Display, p: &mut Phone) -> u32 {
    let r = sync(d, p, SYNC_FOCUSED, "");
    if r.arg & EV_ANSWER != 0 {
        assert_eq!(u32::from_le_bytes(r.data[..4].try_into().unwrap()), SYSTEM_PID);
    }
    r.arg & (EV_ANSWER | EV_ALLOW)
}
const YES: u32 = EV_ANSWER | EV_ALLOW;

#[test]
fn an_owners_system_is_asked_about_in_storages_words_and_approved_by_display() {
    let (mut d, mut p) = phone(None);
    // Nothing waits in Storage: nothing to ask about.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), INVALID);
    let own = owners_manifest("Studio Mac", 7);
    p.systems.manifest = Some(own);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
    let ask = d.ui.prompt.unwrap();
    let key = trusted::sha256(&[&own[132..197]]);
    assert_eq!(ask.title(), b"Studio Mac");
    assert_eq!(std::str::from_utf8(&ask.key).unwrap(), format!("{:02X}{:02X}-{:02X}{:02X}", key[0], key[1], key[2], key[3]));
    assert!(ask.why().is_empty() && p.pixel(50, trusted::PROMPT_Y + 20) == ui::PANEL);
    // One at a time, and nothing is approved before the answer.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), DENIED);
    assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(SYSTEM_PID)).op, DENIED);
    assert_eq!((heard(&mut d, &mut p), p.systems.approved), (0, None));
    // No passcode is set: the answer is enough.
    assert_eq!(press(&mut d, &mut p, trusted::ALLOW), YES);
    assert_eq!(p.systems.approved, Some(trusted::sha256(&[&own])));
    assert_eq!((heard(&mut d, &mut p), mode(&mut d, &mut p)), (0, Mode::App));

    // Refused, and replaced in Storage while the prompt is up: not approved, whatever changed.
    p.systems.approved = None;
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
    assert_eq!((press(&mut d, &mut p, trusted::DENY), p.systems.approved), (EV_ANSWER, None));
    for other in [Some(owners_manifest("Other Mac", 7)), Some(owners_manifest("Studio Mac", 8)), None] {
        p.systems.manifest = Some(own);
        assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
        p.systems.manifest = other;
        assert_eq!((press(&mut d, &mut p, trusted::ALLOW), p.systems.approved), (EV_ANSWER, None));
    }
    // A manifest that is not a well-formed owner's one raises nothing; one with no name says so.
    let mut bad = own;
    bad[4] = 1;
    p.systems.manifest = Some(bad);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), INVALID);
    p.systems.manifest = Some(owners_manifest("", 7));
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
    assert!(d.ui.prompt.unwrap().title().is_empty());
}

#[test]
fn an_answer_not_collected_is_not_the_next_systems() {
    let (mut d, mut p) = phone(None);
    for button in [trusted::ALLOW, trusted::DENY] {
        p.systems.manifest = Some(owners_manifest("Studio Mac", 7));
        assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
        let [x, y, w, h] = trusted::prompt_rect(button);
        tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
        // Before the Open Runtime's next SYNC another manifest takes its place and is asked about.
        assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_PROMPT, 0).with_arg(SYSTEM_PID)).op, OK);
        p.systems.manifest = Some(owners_manifest("Studio Mac", 8));
        p.systems.approved = None;
        assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
        assert_eq!((heard(&mut d, &mut p), mode(&mut d, &mut p)), (0, Mode::Prompt));
        assert_eq!((press(&mut d, &mut p, trusted::DENY), p.systems.approved), (EV_ANSWER, None));
    }
}

#[test]
fn a_system_is_approved_only_with_the_passcode_where_there_is_one() {
    let (mut d, mut p) = phone(Some("4826"));
    let own = owners_manifest("Studio Mac", 7);
    p.systems.manifest = Some(own);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), DENIED, "locked");
    enter(&mut d, &mut p, "4826");
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    let begin = |d: &mut Display, p: &mut Phone| {
        assert_eq!(ask_system(d, p, trusted::CAP_OWNER_OS), OK);
        assert_eq!(press(d, p, trusted::ALLOW), 0, "Allow alone is no answer yet");
        assert_eq!((mode(d, p), d.ui.pass.title()), (Mode::Entry, "PASSCODE TO ALLOW"));
        assert_eq!(p.systems.approved, None);
    };
    // Wrong, the pad asks again; right, it is approved, and the phone's passcode is as it was.
    begin(&mut d, &mut p);
    let ev = enter(&mut d, &mut p, "1111");
    assert_eq!((ev & EV_WRONG, ev & EV_ANSWER, mode(&mut d, &mut p)), (EV_WRONG, 0, Mode::Entry));
    assert_eq!((p.systems.approved, p.keys.failures), (None, 1));
    let ev = enter(&mut d, &mut p, "4826");
    assert_eq!(ev & (YES | EV_CHANGED | EV_OPENED), YES);
    assert_eq!((p.systems.approved, mode(&mut d, &mut p)), (Some(trusted::sha256(&[&own])), Mode::App));

    // CANCEL on the pad; the screen going off; a lock; a built-in app in front; the Open Runtime
    // taking it down; the manifest replaced while the pad is up.
    let mut off = |how: &dyn Fn(&mut Display, &mut Phone), answer: u32| {
        sync(&mut d, &mut p, SYNC_FOCUSED, "");
        if d.ui.pass.locked {
            enter(&mut d, &mut p, "4826");
        }
        p.systems.manifest = Some(own);
        p.systems.approved = None;
        begin(&mut d, &mut p);
        how(&mut d, &mut p);
        assert_eq!((heard(&mut d, &mut p), p.systems.approved), (answer, None));
        assert!(d.ui.prompt.is_none() && !matches!(d.ui.pass.step, Some(trusted::Step::Approve(_))));
    };
    off(&|d, p| key(d, p, 12), EV_ANSWER);
    off(&|d, p| assert_eq!(d.call(p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK), EV_ANSWER);
    off(&|d, p| assert_eq!(call(d, p, Message::new(EXECUTE, SCREEN_LOCK, 0)).op, OK), EV_ANSWER);
    off(&|d, p| assert_eq!(sync(d, p, 0, "").arg & YES, EV_ANSWER), 0);
    off(&|d, p| assert_eq!(call(d, p, Message::new(EXECUTE, SCREEN_PROMPT, 0).with_arg(SYSTEM_PID)).op, OK), 0);
    off(&|d, p| {
        p.systems.manifest = Some(owners_manifest("Studio Mac", 8));
        assert_eq!(enter(d, p, "4826") & YES, EV_ANSWER);
    }, 0);

    // Five wrong passcodes are five here too: the pad waits as the lock screen does.
    p.systems.manifest = Some(own);
    begin(&mut d, &mut p);
    for _ in 0..trusted::FREE_ATTEMPTS {
        enter(&mut d, &mut p, "1111");
    }
    let tried = p.keys.requests.len();
    assert_eq!(enter(&mut d, &mut p, "4826") & EV_ANSWER, 0);
    assert_eq!((p.keys.requests.len(), p.systems.approved, d.ui.pass.note), (tried, None, "WAIT"));
    p.now += 31_000_000_000;
    assert_eq!(enter(&mut d, &mut p, "4826") & YES, YES);
}

#[test]
fn without_a_passcode_the_screen_going_off_is_a_no() {
    let (mut d, mut p) = phone(None);
    p.systems.manifest = Some(owners_manifest("Studio Mac", 7));
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), DENIED, "asleep");
    assert_eq!((heard(&mut d, &mut p), mode(&mut d, &mut p)), (EV_ANSWER, Mode::App));
    assert_eq!(p.systems.approved, None);
    // The passcode pad of Settings is not this one: the prompt goes when it comes up.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), OK);
    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    assert_eq!(call(&mut d, &mut p, m).op, OK);
    assert!(d.ui.prompt.is_none() && mode(&mut d, &mut p) == Mode::Entry);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OWNER_OS), DENIED, "the pad is up");
    assert_eq!(heard(&mut d, &mut p), EV_ANSWER);
}

#[test]
fn going_back_is_asked_only_when_there_is_a_system_to_go_back_to() {
    let (mut d, mut p) = phone(Some("4826"));
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    enter(&mut d, &mut p, "4826");
    let can = |d: &mut Display, p: &mut Phone| call(d, p, Message::new(EXECUTE, SCREEN_OS_BACK, 0)).arg;
    assert_eq!(can(&mut d, &mut p), 0);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_BACK), INVALID);
    p.systems.back = true;
    assert_eq!(can(&mut d, &mut p), 1);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_BACK), OK);
    assert_eq!(press(&mut d, &mut p, trusted::ALLOW), 0);
    assert!(!p.systems.back_approved);
    assert_eq!(enter(&mut d, &mut p, "4826") & YES, YES);
    assert!(p.systems.back_approved && !p.systems.asked.contains(&1));
}

/// USB access as the switch in Settings asks for it and as the cable reads it.
const ON: u32 = USB_TAG | USB_ON | USB_UNLOCKED | USB_CLEAR;
fn usb_off(d: &mut Display, p: &mut Phone) -> u32 {
    call(d, p, Message::new(EXECUTE, SCREEN_USB, 0)).op
}
/// Time passes (each tick as the phone's timer would bring it).
fn pass(d: &mut Display, p: &mut Phone, ms: u64) {
    for _ in 0..ms.div_ceil(10) {
        p.now += 10_000_000;
        d.tick(p);
    }
}

#[test]
fn usb_access_is_off_until_the_person_says_yes_with_the_passcode() {
    let (mut d, mut p) = phone(Some("4826"));
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    pass(&mut d, &mut p, 400);
    // Locked since boot: nothing, not even that the phone is set up.
    assert_eq!(p.usb_word, USB_TAG);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), DENIED, "asked over the lock screen");
    enter(&mut d, &mut p, "4826");
    pass(&mut d, &mut p, 400);
    assert_eq!(p.usb_word, USB_TAG | USB_UNLOCKED | USB_CLEAR);
    assert_eq!(d.state(&mut p) & ST_USB, 0);

    // No, and a wrong passcode, and an allow without one: still off.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), OK);
    assert_eq!((press(&mut d, &mut p, trusted::DENY), p.keys.usb), (EV_ANSWER, false));
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), OK);
    assert_eq!((press(&mut d, &mut p, trusted::ALLOW), p.keys.usb, d.ui.pass.usb), (0, false, false));
    enter(&mut d, &mut p, "1111");
    assert!(!p.keys.usb && !d.ui.pass.usb && p.usb_word & (USB_ON | USB_CLEAR) == 0);
    p.now += 60_000_000_000;
    assert_eq!(enter(&mut d, &mut p, "4826") & YES, YES);
    assert!(p.keys.usb && d.ui.pass.usb);
    pass(&mut d, &mut p, 400);
    assert_eq!(p.usb_word, ON);
    assert!(d.state(&mut p) & ST_USB != 0);
    // It is on: there is nothing to ask.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), DENIED);

    // Locked, nothing may look or tap; unlocked again, it is still on.
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    assert_eq!(p.usb_word, USB_TAG | USB_ON);
    assert_eq!(d.state(&mut p) & ST_USB, 0);
    enter(&mut d, &mut p, "4826");
    pass(&mut d, &mut p, 400);
    assert_eq!(p.usb_word, ON);

    // Off needs nothing and is at once.
    assert_eq!(usb_off(&mut d, &mut p), OK);
    assert_eq!((p.usb_word & USB_ON, p.keys.usb, d.ui.pass.usb), (0, false, false));
}

#[test]
fn usb_access_is_kept_and_unknown_until_the_volume_is_open() {
    for pin in [None, Some("4826")] {
        let (_, mut p) = phone(pin);
        p.keys.usb = true;
        let mut d = Display::new();
        sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
        if pin.is_some() {
            assert_eq!(p.usb_word & (USB_ON | USB_UNLOCKED | USB_SETUP), 0);
            enter(&mut d, &mut p, "4826");
        }
        pass(&mut d, &mut p, 400);
        // (a phone with no passcode may still be set up from a computer: USB_SETUP)
        assert_eq!(p.usb_word & !USB_SETUP, ON);
        assert_eq!(p.usb_word & USB_SETUP != 0, pin.is_none());
    }
    // No disk: nothing could be kept, so it is never on, and nothing asks.
    let mut p = Phone::new();
    p.no_disk = true;
    let mut d = Display::new();
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    pass(&mut d, &mut p, 400);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), INVALID, "Settings says why it cannot");
    assert_eq!(p.usb_word, USB_TAG | USB_UNLOCKED | USB_CLEAR);
}

#[test]
fn usb_access_that_cannot_be_kept_is_not_turned_on_and_is_off_for_now() {
    let (mut d, mut p) = phone(None);
    p.keys.usb_stuck = true;
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), OK);
    assert_eq!(press(&mut d, &mut p, trusted::ALLOW), EV_ANSWER, "it was said to be on");
    assert!(!d.ui.pass.usb && p.usb_word & USB_ON == 0);
    // Kept on, and the disk takes no change: off for now, and said so; off it stays.
    p.keys.usb = true;
    let mut d = Display::new();
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert!(p.usb_word & USB_ON != 0);
    assert_eq!(usb_off(&mut d, &mut p), INVALID);
    assert_eq!(p.usb_word & USB_ON, 0);
    pass(&mut d, &mut p, 400);
    assert_eq!((p.usb_word & USB_ON, d.state(&mut p) & ST_USB), (0, 0));
    // The same while it is asked for: the question goes away.
    p.keys.usb_stuck = false;
    usb_off(&mut d, &mut p);
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_USB), OK);
    assert_eq!(usb_off(&mut d, &mut p), OK);
    assert_eq!((mode(&mut d, &mut p), p.keys.usb), (Mode::App, false));
}

/// Before the first pixel of the pad, the lock screen or a question is on the glass, the cable
/// has been told it may not look; it may again only once the last of it is gone, and a while more.
#[test]
fn the_cable_is_told_before_the_pad_or_a_question_is_drawn() {
    for (layer, usb) in [(false, false), (false, true), (true, false), (true, true)] {
        for studio in [false, true] {
            let (mut d, mut p) = phone_with(Some("4826"), layer);
            enter(&mut d, &mut p, "4826");
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(b"Notes");
            m.tail[7] = (studio as u8) << 1;
            call(&mut d, &mut p, m);
            show(&mut d, &mut p, Rect::new(0, 0, W, H));
            // With USB access on too: it is no leave to answer for the person.
            (d.ui.pass.usb, p.keys.usb) = (usb, usb);
            pass(&mut d, &mut p, 1000);
            assert!(p.usb_word & USB_CLEAR != 0);
            p.clean = (0..60).map(|k| (k % 6 * 120 + 60, 200 + k / 6 * 130)).map(|(x, y)| (x, y, p.pixel(x, y))).collect();
            assert!(p.clean.iter().all(|&(x, y, c)| p.surface[(y * W + x) as usize] == c), "the app is not what is shown");

            let ups: [(&str, Message); 6] = [
                ("the lock screen", Message::new(EXECUTE, SCREEN_LOCK, 0)),
                ("an app's question", {
                    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(SYSTEM_PID);
                    m.put_text(b"Notes");
                    m
                }),
                ("the passcode pad", {
                    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
                    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
                    m
                }),
                ("the question about USB access", Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_USB).with_arg(SYSTEM_PID)),
                ("the question about going back", Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_OS_BACK).with_arg(SYSTEM_PID)),
                ("a picture of the screen", {
                    let mut m = Message::new(EXECUTE, SCREEN_SNAPSHOT, SNAPSHOT_BEGIN);
                    m.data[..4].copy_from_slice(&5u32.to_le_bytes());
                    m
                }),
            ];
            p.systems.back = true;
            for (what, up) in ups {
                if usb && what.contains("USB") {
                    continue; // (it is on: nothing is asked)
                }
                assert_eq!(call(&mut d, &mut p, up).op, OK, "{what}");
                assert_eq!(p.usb_word & USB_CLEAR, 0, "{what}");
                pass(&mut d, &mut p, 700);
                assert_eq!(p.usb_word & USB_CLEAR, 0, "{what}");
                assert!(p.clean.iter().any(|&(x, y, c)| p.pixel(x, y) != c), "{what} is not on the glass");
                match mode(&mut d, &mut p) {
                    Mode::Lock => {
                        enter(&mut d, &mut p, "4826");
                    }
                    Mode::Prompt if up.key == SCREEN_SNAPSHOT => {
                        let mut m = Message { value: SNAPSHOT_CANCEL, ..up };
                        m.arg = 0;
                        call(&mut d, &mut p, m);
                    }
                    Mode::Prompt => {
                        press(&mut d, &mut p, trusted::DENY);
                    }
                    _ => {
                        let [x, y, w, h] = trusted::pad_rect(12);
                        tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
                    }
                }
                assert_eq!(mode(&mut d, &mut p), Mode::App, "{what}");
                assert_eq!(p.usb_word & USB_CLEAR, 0, "{what}: told at once");
                // the runtime draws again what system UI covered
                show(&mut d, &mut p, Rect::new(0, 0, W, H));
                pass(&mut d, &mut p, 1200);
                assert!(p.usb_word & USB_CLEAR != 0, "{what}: never told it has gone");
                assert!(p.shown_to_usb.is_empty(), "{what}: layer {layer} studio {studio}");
            }
        }
    }
}

#[test]
fn a_try_is_approved_as_one_and_kept_without_the_passcode() {
    let (mut d, mut p) = phone(Some("4826"));
    p.systems.manifest = Some(owners_manifest("Studio Mac", 7));
    p.systems.held = true;
    for cap in [trusted::CAP_OWNER_TRY, trusted::CAP_OS_KEEP] {
        assert_eq!(ask_system(&mut d, &mut p, cap), DENIED, "locked");
    }
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    enter(&mut d, &mut p, "4826");
    // Trying: the Mac's name, its key and the passcode, as for an install, and Storage hears which.
    for (cap, as_try) in [(trusted::CAP_OWNER_TRY, true), (trusted::CAP_OWNER_OS, false)] {
        assert_eq!(ask_system(&mut d, &mut p, cap), OK);
        assert_eq!((d.ui.prompt.unwrap().title(), d.ui.prompt.unwrap().key[4]), (&b"Studio Mac"[..], b'-'));
        assert_eq!(press(&mut d, &mut p, trusted::ALLOW), 0);
        assert_eq!(enter(&mut d, &mut p, "4826") & YES, YES);
        assert_eq!((p.systems.approved.take().is_some(), p.systems.as_try), (true, as_try));
    }
    // Keeping: the person's button on Display's own prompt, and no more.
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_KEEP), OK);
    assert_eq!((press(&mut d, &mut p, trusted::DENY), p.systems.kept), (EV_ANSWER, false));
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_KEEP), OK);
    assert_eq!((press(&mut d, &mut p, trusted::ALLOW), p.systems.kept, mode(&mut d, &mut p)), (YES, true, Mode::App));
    // Nothing to keep: no prompt. Gone by the time of the answer: not kept, and not told so.
    p.systems.kept = false;
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_KEEP), OK);
    p.systems.held = false;
    assert_eq!((press(&mut d, &mut p, trusted::ALLOW), p.systems.kept), (EV_ANSWER, false));
    assert_eq!(ask_system(&mut d, &mut p, trusted::CAP_OS_KEEP), INVALID);
}

#[test]
fn nobody_else_may_call_display_as_the_open_runtime() {
    let (mut d, mut p) = phone(Some("1357"));
    // Built-in apps reach Display only through Runtime's worker, whose
    // badge never carries the Open Runtime's requests.
    for badge in [0, 1, 9, 22, 25] {
        assert_eq!(d.call(&mut p, badge, Message::new(EXECUTE, SCREEN_LOCK, 0)).op, DENIED);
    }
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, SCREEN_SHOW, 0)).op, INVALID);
}

#[test]
fn no_disk_means_nothing_was_kept() {
    let mut p = Phone::new();
    p.no_disk = true;
    let mut d = Display::new();
    let st = sync(&mut d, &mut p, SYNC_FOCUSED, "").value;
    assert!(st & ST_OPENED != 0 && st & ST_LOCKED == 0);
    let _ = server::key_call(&mut p, vfsproto::UNLOCK, &[0; vfsproto::ENTROPY]);
}

/// A key of the pad pressed and lifted through Touch's ring, with nothing
/// from the Open Runtime: Display reads it on Touch's signal.
fn ring_key(d: &mut Display, p: &mut Phone, n: usize) {
    let [x, y, w, h] = trusted::pad_rect(n);
    let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
    p.now += 800_000_000;
    p.ring.push_back((x, y, true));
    assert!(!d.touch_arrived(p), "the Open Runtime was woken for a key of the lock screen");
    assert_eq!(d.state(p) & ST_DOWN, 0, "the Open Runtime was told a key is held");
    p.now += 100_000_000;
    p.ring.push_back((x, y, false));
    assert!(!d.touch_arrived(p));
}

#[test]
fn the_lock_screen_works_with_no_call_from_the_open_runtime() {
    let (mut d, mut p) = phone(Some("2468"));
    p.ring_live = true;
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    // Display passes on its own while the lock screen is up.
    assert_eq!(d.next_tick_ms(p.now, true), Some(250));
    assert_eq!(d.next_tick_ms(p.now, false), Some(16));
    for c in "2468".bytes() {
        ring_key(&mut d, &mut p, (c - b'1') as usize);
    }
    ring_key(&mut d, &mut p, 11);
    // The check runs in slices on Display's own passes (this clock stands
    // still within one, so the first may finish it).
    for _ in 0..100 {
        if d.state(&mut p) & ST_CHECKING == 0 {
            break;
        }
        assert_eq!(d.next_tick_ms(p.now, true), Some(8));
        p.now += 8_000_000;
        d.tick(&mut p);
    }
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Open, a report is the Open Runtime's to ask for: it is woken, and
    // while its finger is down it is told so.
    p.ring.push_back((360, 800, true));
    assert!(d.touch_arrived(&mut p));
    assert_eq!(p.ring.len(), 1, "Display read the Open Runtime's touch itself");
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, 0));
    assert_eq!(r.arg, 1);
    assert!(r.value & ST_DOWN != 0);
}

#[test]
fn an_idle_legacy_controller_cannot_release_a_held_host_touch() {
    let (mut d, mut p) = phone(None);
    p.ring_live = true;
    p.authoritative_ring = true;
    p.ring.push_back((360, 655, true));

    let request = Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE);
    let down = d.call(&mut p, OPEN, request);
    assert_eq!(down.arg, 1);
    assert_ne!(down.value & ST_DOWN, 0);
    // The unrelated legacy touch controller is idle. A liveness poll must not
    // invent an UP while the host ring is holding the same finger down.
    p.now += 500_000_000;
    let held = d.call(&mut p, OPEN, request);
    assert_eq!(held.arg, 0);
    assert_ne!(held.value & ST_DOWN, 0);

    p.ring.push_back((360, 1200, true));
    let moved = d.call(&mut p, OPEN, request);
    assert_eq!(moved.arg, 1);
    assert_ne!(moved.value & ST_DOWN, 0);
    p.ring.push_back((360, 1200, false));
    let up = d.call(&mut p, OPEN, request);
    assert_eq!(up.arg, 1);
    assert_eq!(up.value & ST_DOWN, 0);
}

#[test]
fn the_open_runtime_never_sees_a_finger_on_the_lock_screen() {
    let (mut d, mut p) = phone(Some("1357"));
    // Sampled the way QEMU's Touch is, and through the Open Runtime's own calls.
    p.finger = Some((140, 870));
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    assert_eq!(r.arg, 0);
    assert_eq!(r.value & ST_DOWN, 0, "a key held on the lock screen showed in the state word");
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").value & ST_DOWN, 0);
    p.finger = None;
    d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, TOUCH_SAMPLE));
    // Display's own pass samples too, and says nothing either.
    p.now += 1_000_000_000;
    p.finger = Some((140, 870));
    d.tick(&mut p);
    assert_eq!(d.state(&mut p) & ST_DOWN, 0);
}

#[test]
fn the_idle_lock_does_not_wait_for_the_open_runtime() {
    let (mut d, mut p) = phone(Some("1357"));
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    // Unlocked, Display's timer is set for the idle lock (a minute at most
    // at a time), and for just after it once it is near.
    assert_eq!(d.next_tick_ms(p.now, true), Some(60_001));
    let at = d.touched_ns + trusted::AUTO_LOCK_NS;
    assert_eq!(d.next_tick_ms(at - 2_000_000_000, true), Some(2_001));
    // A client that only presents, and never syncs, still meets it.
    p.now += trusted::AUTO_LOCK_NS + 1;
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 600, W, 700)).op, BUSY);
    assert!(d.state(&mut p) & ST_LOCKED != 0 && mode(&mut d, &mut p) == Mode::Lock);
    // And one that calls nothing at all: Display's own pass locks.
    let (mut d, mut p) = phone(Some("1357"));
    enter(&mut d, &mut p, "1357");
    assert!(d.state(&mut p) & ST_LOCKED == 0);
    p.now += trusted::AUTO_LOCK_NS + 1;
    d.tick(&mut p);
    assert!(d.state(&mut p) & ST_LOCKED != 0);
    assert_eq!(p.pixel(45, 805), ui::PANEL, "the lock screen is drawn");
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED, "").arg & EV_IDLE, EV_IDLE, "the Open Runtime is told why");
}

#[test]
fn the_hardware_layer_shows_the_surface_below_the_band_without_a_copy() {
    let (mut d, mut p) = phone_with(None, true);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)), "the layer is the client's rows, never the band's");
    assert_eq!(d.comp.layer, p.layer);
    p.surface.fill(0xffe0_1020);
    let before = p.screen.clone();
    p.cleaned_open.clear();
    let frames = d.comp.layer_frames;
    for r in [Rect::new(0, 0, W, H), Rect::new(100, 600, 300, 700)] {
        assert_eq!(show(&mut d, &mut p, r).op, OK);
    }
    assert_eq!(p.screen[..PIXELS], before[..PIXELS], "scanout was written for the client's rows");
    assert_eq!(d.comp.layer_frames, frames + 2);
    // Only the client's rows were cleaned for the panel, each one it named.
    assert_eq!(p.cleaned_open, vec![Rect::new(0, BAND_H, W, H), Rect::new(100, 600, 300, 700)]);
    assert!((BAND_H..H).all(|y| p.pixel(7, y) == 0xffe0_1020), "its rows are shown");
    assert!(!(0..BAND_H).any(|y| (0..W).any(|x| p.pixel(x, y) == 0xffe0_1020)), "its pixels reached the band");
}

#[test]
fn the_hardware_layer_goes_before_system_ui_is_shown_and_comes_back_after() {
    let (mut d, mut p) = phone_with(Some("1357"), true);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    // Drawn and handed over while locked: kept, not shown.
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    assert_eq!(p.layer, None, "the layer is on over the lock screen");
    for (x, y) in [(360, 10), (700, 1590)] {
        tap(&mut d, &mut p, x, y);
        assert_eq!(p.layer, None);
    }
    assert!(!p.panel().contains(&secret_px));
    assert_eq!(enter(&mut d, &mut p, "1357") & EV_OPENED, EV_OPENED);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)));
    assert!(p.cleaned_open.contains(&Rect::new(0, BAND_H, W, H)), "the surface was not cleaned before the layer came on");
    assert_eq!(p.pixel(360, 800), secret_px);
    // A prompt: off while it is up, back after the answer.
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
    m.put_text(b"RECORDER");
    assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    assert_eq!(p.layer, None);
    assert_eq!(p.pixel(50, trusted::PROMPT_Y + 20), ui::PANEL);
    // Around the box, the app's last frame, as without the layer: not what
    // scanout held from before the layer came on (the lock screen).
    for y in [BAND_H, trusted::PROMPT_Y - 40, trusted::PROMPT_Y + trusted::PROMPT_H + 10, H - 1] {
        assert_eq!(p.pixel(360, y), secret_px, "row {y} around the prompt");
    }
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(p.layer, Some(Rect::new(0, BAND_H, W, H)));
    // The screen going off: off, and the blank is what the panel shows.
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    assert_eq!(p.layer, None);
    assert!(p.panel().iter().all(|&px| px == 0));
}

#[test]
fn around_a_prompt_the_panel_shows_the_same_with_the_hardware_layer_as_without() {
    let panel = |layer: bool| {
        let (mut d, mut p) = phone_with(Some("1357"), layer);
        enter(&mut d, &mut p, "1357");
        p.surface.fill(0xff11_2233);
        assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
        m.put_text(b"RECORDER");
        assert_eq!(d.call(&mut p, OPEN, m).op, OK);
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        assert_eq!(p.layer, None);
        p.panel()
    };
    let (copied, layered) = (panel(false), panel(true));
    assert_eq!(copied[(800 * W + 10) as usize], 0xff11_2233);
    assert!(copied == layered, "the prompt over an app looks different with the layer");
}

#[test]
fn the_idle_lock_hides_the_app_with_the_hardware_layer() {
    let (mut d, mut p) = phone_with(Some("1357"), true);
    let secret_px = 0xffe0_1020;
    p.surface.fill(secret_px);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    enter(&mut d, &mut p, "1357");
    assert!(p.layer.is_some());
    assert_eq!(p.pixel(360, 800), secret_px);
    p.now += trusted::AUTO_LOCK_NS + 1;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    assert_eq!(p.layer, None);
    assert!(!p.panel().contains(&secret_px), "the app shows through the lock screen");
}

#[test]
fn a_built_in_app_turns_the_hardware_layer_off_before_it_is_drawn() {
    let (mut d, mut p) = phone_with(None, true);
    assert!(p.layer.is_some());
    // The launcher's present (app 1, rows 0..400 of its surface), through Runtime's worker.
    let r = d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, PRESENT, 1).with_arg(400));
    assert_eq!(r.op, OK);
    assert_eq!(p.layer, None);
    assert_classic_panel(&p, 0xff00_ff00);
    // The Open Runtime no longer in front: its live surface is not shown either.
    let (mut d, mut p) = phone_with(None, true);
    p.surface.fill(0xff12_3456);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
    sync(&mut d, &mut p, 0, "");
    assert_eq!(p.layer, None);
    p.surface.fill(0xff65_4321);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, DENIED);
    assert_eq!(p.pixel(5, 800), 0xff12_3456, "what it showed last stays, as without the layer");
}

/// Display's answer to SHOW or BACK: (surface to draw next, may draw now, layer on).
fn answer(a: &Message) -> (usize, bool, bool) {
    (a.data[0] as usize, a.data[1] != 0, a.data[2] != 0)
}
fn back(d: &mut Display, p: &mut Phone) -> (usize, bool, bool) {
    answer(&d.call(p, OPEN, Message::new(EXECUTE, SCREEN_BACK, 0)))
}

#[test]
fn with_the_hardware_layer_the_panel_never_reads_the_surface_being_drawn() {
    let (mut d, mut p) = phone_with(None, true);
    assert!(p.layer.is_some());
    let mut shown = p.surface.clone();
    for (n, r) in [Rect::new(0, 0, W, H), Rect::new(100, 600, 300, 700), Rect::new(0, BAND_H, W, BAND_H + 32), Rect::new(0, 0, W, H)].into_iter().enumerate() {
        let (to, ready, layer) = back(&mut d, &mut p);
        assert!(ready && layer);
        assert_ne!(to, p.layer_buf, "frame {n}: the runtime is told to draw into the surface the panel reads");
        let front = p.layer_buf;
        p.surface.fill(0xff00_0100 * (n as u32 + 1));
        let a = show_only(&mut d, &mut p, r);
        assert_eq!(a.op, OK);
        // Handed over: it waits for the end of the panel's frame; until then
        // the panel reads the old front, and the runtime may draw nowhere.
        assert_eq!(answer(&a), (front, false, true));
        assert_eq!(back(&mut d, &mut p), (front, false, true));
        assert!(p.frame_wanted, "the end of the frame is not asked for");
        assert_eq!(p.layer_buf, front);
        assert_eq!(p.pixel(360, 800), shown[(800 * W + 360) as usize], "frame {n} reached the panel mid-frame");
        // The frame ends: the new surface is on the layer, the old one is the runtime's.
        assert!(d.comp.frame_done(&mut p, false));
        assert!(!p.frame_wanted);
        assert_eq!(p.layer_buf, to);
        assert_eq!(back(&mut d, &mut p), (front, true, true));
        shown = p.surface.clone();
        assert_eq!(p.pixel(360, 800), shown[(800 * W + 360) as usize]);
    }
    assert_eq!(d.comp.flips, 4);
    assert!(!d.comp.frame_done(&mut p, false), "a flip with nothing handed over");
}

#[test]
fn without_the_hardware_layer_the_runtime_draws_into_each_surface_in_turn() {
    let (mut d, mut p) = phone(None);
    let first = back(&mut d, &mut p);
    assert!(first.1 && !first.2);
    p.surface.fill(0xff44_5566);
    let a = show_only(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert_eq!(answer(&a), (1 - first.0, true, false), "copied at once: the other surface is free");
    assert_eq!(p.pixel(360, 800), 0xff44_5566);
    assert!(!p.frame_wanted);
}

#[test]
fn a_prompt_over_the_app_shows_the_frame_that_waited_for_the_panel() {
    let (mut d, mut p) = phone_with(None, true);
    p.surface.fill(0xff11_2233);
    let a = show_only(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert!(!answer(&a).1);
    // A prompt before the panel's frame ends: the layer goes, and around the
    // box the panel shows the frame just handed over, not the one before.
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
    m.put_text(b"RECORDER");
    assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    assert_eq!(p.layer, None);
    assert!(!p.frame_wanted);
    for y in [BAND_H, trusted::PROMPT_Y - 40, H - 1] {
        assert_eq!(p.pixel(360, y), 0xff11_2233, "row {y} around the prompt");
    }
    // The runtime may draw into the other surface now; covered, its frames are kept, not shown.
    let (to, ready, layer) = back(&mut d, &mut p);
    assert!(ready && !layer);
    assert_eq!(Some(1 - to), d.comp.front);
    p.surface.fill(0xff99_8877);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
    assert_eq!(p.pixel(360, H - 1), 0xff11_2233);
    // Answered: the layer comes back with the latest frame.
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert!(p.layer.is_some());
    assert_eq!(p.layer_buf, to);
    assert_eq!(p.pixel(360, 800), 0xff99_8877);
}

#[test]
fn a_surface_waiting_without_the_end_of_frame_signal_goes_on_the_layer_late() {
    let (mut d, mut p) = phone_with(None, true);
    let front = p.layer_buf;
    p.surface.fill(0xff22_2222);
    show_only(&mut d, &mut p, Rect::new(0, 0, W, H));
    p.now += 10_000_000;
    assert_eq!(back(&mut d, &mut p), (front, false, true), "flipped early, mid-frame");
    assert_eq!(d.next_tick_ms(p.now, false), Some(crate::display::FLIP_LATE_MS), "Display does not come back for it");
    p.now += 30_000_000;
    assert_eq!(back(&mut d, &mut p), (front, true, true));
    assert_eq!(p.layer_buf, 1 - front);
    assert_eq!((d.comp.flips, d.comp.late_flips), (1, 1));
}

#[test]
fn nothing_of_the_runtimes_surfaces_is_shown_before_it_hands_a_frame_over() {
    let mut p = Phone::new();
    p.layer_capable = true;
    p.surfaces = [vec![0xff12_0000; PIXELS], vec![0xff34_0000; PIXELS]];
    let mut d = Display::new();
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "NOTES");
    assert_eq!(p.layer, None, "a surface on the layer before the runtime drew one");
    assert!(!p.panel().contains(&0xff12_0000) && !p.panel().contains(&0xff34_0000));
    assert_eq!(back(&mut d, &mut p), (0, true, false));
}

fn sync_voice(d: &mut Display, p: &mut Phone, flags: u32, title: &str, v_flags: u8, out_u8: u8, in_u8: u8) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
    m.put_text(title.as_bytes());
    m.tail[4] = v_flags;
    m.tail[5] = out_u8;
    m.tail[6] = in_u8;
    m.tail[7] = 1 << 3; // Explicitly select Bars for the existing voice-bar assertions.
    call(d, p, m)
}

#[test]
fn header_is_of_one_ink_and_reserves_contrast_on_orange() {
    // (a dark half and a light one: it stays as it was, all of it)
    let split = ui::header_colors(|x, _| if x < W/2 { 0xff000000 } else { 0xffffffff }, [(0, 0); 2], ui::HeaderColors::INITIAL).0;
    assert!(split.left == split.right && ui::luma(split.left) < 60);
    let orange = ui::header_colors(|_, _| 0xffff5a14, [(0, 0); 2], split).0;
    assert_ne!(orange.accent, 0xffff5a14);
    // only what lies right behind the print counts: a dark picture beside the time does not turn it white
    let beside = ui::header_colors(|x, _| if (130..288).contains(&x) { 0xff000000 } else { 0xffffffff }, [(48, 116), (600, 674)], ui::HeaderColors::INITIAL).0;
    assert!(ui::luma(beside.left) < 60);
}

// (On the phone no lamp is orange and no glow stands for one: `whatever_listens_or_looks_there_is_one_white_point`.)
#[cfg(not(band_over_app))]
#[test]
fn the_blue_glow_replaces_only_the_live_agents_own_mic_dot() {
    let (mut d, mut p) = phone(None);
    p.surface.fill(ui::HOME_BAND_BG);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let glow = 5 << 3;
    let listening = VOICE_ACTIVE | VOICE_AGENT_MIC_ONLY;
    let mut draw = |voice: u8, style: u8, sensors: u32| {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sensors);
        m.put_text(b"Home");
        m.tail[4] = voice;
        m.tail[7] = style | 6;
        p.now += 34_000_000;
        call(&mut d, &mut p, m);
        (p.pixel(190, 32 + L), p.pixel(210, 32 + L), p.pixel(W - 72, 0))
    };
    let lamp = 0xffff5a14;
    let both = SYNC_MIC | SYNC_CAM;
    let (mic, camera, blue) = draw(listening, glow, both);
    assert_ne!(mic, lamp);
    assert_eq!(camera, lamp);
    assert!(blue & 255 > (blue >> 16) & 255, "the blue edge remains visible at silence");
    assert_eq!(draw(VOICE_ACTIVE, glow, both).0, lamp, "another mic reader");
    assert_ne!(draw(listening, glow, both).0, lamp, "second reader closed");
    assert_eq!(draw(listening, glow | 128, both).0, lamp, "connecting without blue");
    assert_eq!(draw(listening | VOICE_MUTED, glow, both).0, lamp, "muted while still open");
    assert_eq!(draw(listening, 0, both).0, lamp, "dotted Edge");
    assert_eq!(draw(0, glow, SYNC_MIC).0, lamp, "recorder without a call");
    assert_ne!(draw(0, glow, 0).0, lamp);
}

#[cfg(band_over_app)]
#[test]
fn studio_voice_follows_both_channels_and_clears_the_edges() {
    let (mut d, mut p) = phone(None);
    let black = 0xff000000;
    p.surface.fill(black);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let send = |d: &mut Display, p: &mut Phone, flags, options: u8, out, input| {
        p.now += 34_000_000;
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | SYNC_MIC | SYNC_CAM);
        m.put_text(b"Dots");
        m.tail[4] = flags;
        m.tail[5] = out;
        m.tail[6] = input;
        m.tail[7] = options | 2 | 4;
        m.data[31] = 128;
        m.data[24..28].copy_from_slice(&0x8000_0111u32.to_le_bytes());
        call(d, p, m);
    };
    let side = |p: &Phone, right: bool| (0..128).flat_map(|y| (0..180).map(move |x|
        p.pixel(if right { W-1-x } else { x }, y))).collect::<Vec<_>>();
    for style in 0..6 {
        send(&mut d, &mut p, 0, 0, 0, 0);
        let opt = style << 3 | 64;
        for _ in 0..16 { send(&mut d, &mut p, VOICE_ACTIVE, opt, 0, 0); }
        let (quiet_l, quiet_r) = (side(&p, false), side(&p, true));
        for _ in 0..16 { send(&mut d, &mut p, VOICE_ACTIVE, opt, 255, 0); }
        assert!(side(&p, false) != quiet_l, "agent responds, style {style}");
        assert!(side(&p, true) == quiet_r, "microphone is independent and still, style {style}");
        for _ in 0..16 { send(&mut d, &mut p, VOICE_ACTIVE, opt, 255, 255); }
        assert!(side(&p, true) != quiet_r, "microphone responds, style {style}");
        assert_eq!(p.pixel(400, 44), 0xffff_ffff, "both run, and the point says it");
        let tails = |p: &Phone| side(p, false)[72 * 180..].iter().any(|&px| px != black);
        assert_eq!(tails(&p), style == 0, "only Edge extends below the band");
        send(&mut d, &mut p, VOICE_ACTIVE, 8, 255, 255);
        assert!(!tails(&p), "no residual dots on style change");
        send(&mut d, &mut p, VOICE_ACTIVE | VOICE_MUTED, opt | 128, 255, 255);
        assert_ne!(p.pixel(W - 76, 32), black, "mute survives connection");
        send(&mut d, &mut p, VOICE_ACTIVE, opt, 255, 255);
        send(&mut d, &mut p, 0, 0, 0, 0);
        assert!(!tails(&p), "no residual dots on End");
    }
}

/// A black key, or the frame of a phone, that ends behind the time: its figures are in one ink, that which reads on the more of it, whether Display composes the rows itself or lays its own over the app's by the
/// hardware's alpha. (From 25 to 28 December each part of them had the ink that reads right there: the owner saw the battery and Wi-Fi broken by a line as a page scrolled.)
#[cfg(band_over_app)]
#[test]
fn the_time_is_of_one_ink_on_a_dark_edge() {
    for alpha in [false, true] {
        let mut p = Phone::new();
        (p.layer_capable, p.layer_alpha) = (alpha, alpha);
        let mut d = Display::new();
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Dots");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | 9 * 60 + 41 | 1 << 17 | 85 << 18).to_le_bytes());
        m.tail[7] = 2; // (Studio)
        call(&mut d, &mut p, m);
        let shown = |p: &Phone, x: u32, y: u32| {
            let i = (y * W + x) as usize;
            if alpha { ui::overlay_blend(p.surface[i], p.screen[i]) } else { p.pixel(x, y) }
        };
        // the key's edge lies across the figures, and then upright through them
        for (across, at) in [(true, 44u32), (false, 74)] {
            let dark = |x: u32, y: u32| if across { y >= at } else { x >= at };
            for y in 0..H {
                for x in 0..W {
                    p.surface[(y * W + x) as usize] = if dark(x, y) && y < 300 { 0xff00_0000 } else { 0xffff_ffff };
                }
            }
            show(&mut d, &mut p, Rect::new(0, 0, W, H));
            if alpha {
                assert_eq!(p.layer, Some(Rect::new(0, 0, W, H)));
            }
            let (mut on_dark, mut on_light) = (0, 0);
            for y in 28..60 {
                for x in 48..104 {
                    let (is, luma) = (dark(x, y), ui::luma(shown(&p, x, y)));
                    on_dark += (is && luma > 200) as u32;
                    on_light += (!is && luma < 60) as u32;
                }
            }
            assert!((on_dark > 40) != (on_light > 40) && on_dark.min(on_light) == 0, "alpha {alpha} across {across}: {on_dark} px of white on the black, {on_light} px of black on the white");
        }
    }
}

#[cfg(band_over_app)]
#[test]
fn alpha_layer_damage_repaints_header_from_the_pending_surface_immediately() {
    let mut p = Phone::new();
    p.layer_capable = true;
    p.layer_alpha = true;
    let mut d = Display::new();
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Dots");
    m.data[24..28].copy_from_slice(&((1u32 << 31) | 8 * 60 + 14).to_le_bytes());
    call(&mut d, &mut p, m);
    p.surface.fill(0xffff_ffff);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert_eq!(p.layer, Some(Rect::new(0, 0, W, H)));

    let time_ink = |p: &Phone, bright: bool| {
        (16 + L..48 + L).flat_map(|y| (32..150).map(move |x| (x, y)))
            .filter(|&(x, y)| {
                let px = p.screen[(y * W + x) as usize];
                px >> 24 > 200 && (ui::luma(px) > 200) == bright
            }).count()
    };
    assert!(time_ink(&p, false) > 10);
    // No clock or voice change, and no elapsed frame, to mask missing damage invalidation.
    let old_buf = d.comp.front.unwrap();
    let next_buf = d.comp.back().buf;
    let rows_before = p.put_rows;
    p.cleaned_open.clear();
    p.surface_reads.clear();
    p.surface.fill(0xff00_0000);
    assert_eq!(show_only(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
    assert_ne!(old_buf, next_buf);
    assert_eq!(d.comp.pending.map(|(b, _)| b), Some(next_buf));
    assert_eq!(p.layer_buf, next_buf, "app plane and header use the same staged surface");
    assert!(!p.surface_reads.is_empty());
    assert!(p.surface_reads.iter().all(|&b| b == next_buf), "ink must read the handed-over frame");
    assert!(time_ink(&p, true) > 10, "a dark launch needs light time ink in this SHOW call");
    assert_eq!(p.put_rows - rows_before, BAND_H as u64);
    assert_eq!(p.cleaned_open, vec![Rect::new(0, 0, W, H)], "alpha layer keeps every damaged row");
    assert!(!d.comp.top_wanted);
    assert!(d.comp.frame_done(&mut p, false));

    // A partial repaint in the header also invalidates the adaptive ink, while cleaning only
    // the submitted app rectangle. This catches partial frames after the launch settles.
    p.surface[(16 * W) as usize..(48 * W) as usize].fill(0xffff_ffff);
    p.cleaned_open.clear();
    let rows_before = p.put_rows;
    let header_damage = Rect::new(0, 16, W, 48);
    show_only(&mut d, &mut p, header_damage);
    assert_eq!(p.cleaned_open, vec![header_damage]);
    assert_eq!(p.put_rows - rows_before, BAND_H as u64);
    assert!(time_ink(&p, false) > 10);
    assert!(d.comp.frame_done(&mut p, false));

    // Game frames below the header incur no header rasterization or surface sampling.
    p.surface_reads.clear();
    p.cleaned_open.clear();
    let rows_before = p.put_rows;
    let below = Rect::new(100, BAND_H, 300, BAND_H + 30);
    show_only(&mut d, &mut p, below);
    assert_eq!(p.cleaned_open, vec![below]);
    assert_eq!(p.put_rows, rows_before);
    assert!(p.surface_reads.is_empty());
}

#[cfg(band_over_app)]
#[test]
fn expanded_header_damage_keeps_touch_band_and_below_header_work_unchanged() {
    for alpha in [false, true] {
        let mut p = Phone::new();
        p.layer_capable = alpha;
        p.layer_alpha = alpha;
        let mut d = Display::new();
        sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home");
        p.surface.fill(0xff00_0000);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        d.comp.top_rows = 128;
        assert_eq!(d.comp.scene.band_rows(), BAND_H);
        let changed = Rect::new(0, 96, W, 120);
        let buf = d.comp.back().buf;
        p.cleaned_open.clear();
        let rows_before = p.put_rows;
        d.comp.present_open(&mut p, OPEN, changed, buf).unwrap();
        assert!(d.comp.top_wanted, "alpha={alpha}: voice pixels below the touch band need repaint");
        assert_eq!(p.put_rows, rows_before, "reserved overlay rows are never copied bare");
        if alpha {
            assert_eq!(p.cleaned_open, vec![changed]);
            assert!(d.comp.frame_done(&mut p, false));
        }
        d.comp.top_wanted = false;
        let below = Rect::new(0, 128, W, 140);
        let buf = d.comp.back().buf;
        d.comp.present_open(&mut p, OPEN, below, buf).unwrap();
        assert!(!d.comp.top_wanted, "alpha={alpha}: damage below the overlay is independent");
        assert_eq!(d.comp.scene.band_rows(), BAND_H);
    }
}

#[cfg(band_over_app)]
#[test]
fn copied_app_damage_still_repaints_header_without_copying_it_bare() {
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xffff_ffff);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let before = p.put_rows;
    p.surface.fill(0xff00_0000);
    show(&mut d, &mut p, Rect::new(0, 0, W, BAND_H));
    assert_eq!(p.put_rows - before, BAND_H as u64);
    assert_eq!(p.pixel(360, 6), 0xff00_0000);
    assert_eq!(p.pixel(394, 6), 0xff00_0000);
    assert_eq!(p.pixel(200, 6), 0xff00_0000);
    assert!(!d.comp.top_wanted);
    let before = p.put_rows;
    show(&mut d, &mut p, Rect::new(0, BAND_H, W, BAND_H + 20));
    assert_eq!(p.put_rows, before, "below-header frames do not repaint the band");
}

/// Something at the top comes near it, or the black goes past it: the band goes a little at a time, each part of it by itself, and comes
/// back the same way. (It went and came in one picture.)
#[cfg(band_over_app)]
#[test]
fn the_band_goes_a_little_at_a_time() {
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xffff_ffff);
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Home");
    m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 16 | 1 << 17 | 60 << 18 | 4 << 25 | ui::ST_LTE).to_le_bytes());
    call(&mut d, &mut p, m);
    let mut shot = |[all, signal, wifi]: [u8; 3]| -> Vec<u32> {
        let back = d.comp.back();
        p.surfaces[back.buf] = p.surface.clone();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2], m.data[4]) = (W | H << 16, back.buf as u8, 2 | 8 | all << 4, signal | wifi << 4);
        call(&mut d, &mut p, m);
        if p.frame_wanted {
            d.comp.frame_done(&mut p, false);
        }
        (0..BAND_H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| p.pixel(x, y) & 0xff).collect()
    };
    for (what, at) in [("all of it", [1, 0, 0]), ("the signal", [0, 1, 0]), ("Wi-Fi, after the signal", [0, 0, 1])] {
        let signal = if at[2] > 0 { 15 } else { 0 };
        let mut seen = |k: u8| shot([at[0] * k, at[1] * k + signal, at[2] * k]);
        let (with, without) = (seen(0), seen(15));
        let changes = with.iter().zip(&without).filter(|(a, b)| a != b).count();
        assert!(changes > 60, "{what} is in the band: {changes}");
        let mut was = with.clone();
        for k in 1..=15 {
            let now = seen(k);
            for ((n, w), (a, b)) in now.iter().zip(&was).zip(with.iter().zip(&without)) {
                assert!(n.abs_diff(*w) <= 20 && (*w.min(b)..=*w.max(b)).contains(n) && (a != b || n == a), "{what}, {k}: {w} to {n}, of {a} and {b}");
            }
            was = now;
        }
        assert_eq!(was, without);
        assert_eq!(seen(0), with, "{what} is there again");
    }
}

/// The phone's top edge (runtime/open/topedge.rs) says with each frame how the band stands to it (`SHOW` data[2]).
#[cfg(band_over_app)]
#[test]
fn the_band_steps_aside_for_the_top_edge() {
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xffff_ffff);
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Home");
    m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
    call(&mut d, &mut p, m);
    let frame = |d: &mut Display, p: &mut Phone, how: u8| {
        let back = d.comp.back();
        p.surfaces[back.buf] = p.surface.clone();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, how);
        call(d, p, m);
        if p.frame_wanted {
            d.comp.frame_done(p, false);
        }
    };
    // the ink of the time (left) and of the charge (right), and what is black round the camera
    let ink = |p: &Phone, x0: u32, x1: u32| (0..BAND_H).any(|y| (x0..x1).any(|x| p.pixel(x, y) & 0xff < 0x60));
    let black = |p: &Phone, x: u32, y: u32| p.pixel(x, y) == 0xff00_0000;
    frame(&mut d, &mut p, 0);
    assert!(ink(&p, 40, 150) && ink(&p, 600, 690));
    assert!([10, 44].iter().all(|&y| p.pixel(360, y) == 0xffff_ffff), "no edge: nothing is drawn round the camera");
    // it is there and at rest: one black, the drop with the camera in it, held by the glass above
    frame(&mut d, &mut p, 3);
    assert!(ink(&p, 40, 150) && ink(&p, 600, 690));
    for (x, y) in [(360, 0), (360, 24), (360, 70), (333, 44), (386, 44), (320, 1)] {
        assert!(black(&p, x, y), "{x} {y} is {:08x}", p.pixel(x, y));
    }
    assert!((0..W).all(|x| x.abs_diff(360) < 112 || !black(&p, x, 1)) && !black(&p, 330, 60) && !black(&p, 300, 30));
    // both sides alike
    assert!((0..BAND_H).all(|y| (0..112).all(|i| p.pixel(360 + i, y) == p.pixel(359 - i, y))));
    // a word beside the camera: the time and the charge stay, and so does the black as it is at rest, under the edge's own (it is in the other plane, which may be a picture later or earlier)
    frame(&mut d, &mut p, 1);
    assert!(ink(&p, 40, 150) && ink(&p, 600, 690) && black(&p, 320, 1) && black(&p, 360, 24));
    // a large thing over both: neither
    frame(&mut d, &mut p, 2);
    assert!(!ink(&p, 40, 150) && !ink(&p, 600, 690));
    // a finger that lands on what stands there is the edge's from the start, a tap too; beside a small one it is the band's
    assert_eq!((d.panel(300, 30, true, 1), d.panel(300, 30, false, 2)), (Some((300, 30, true)), Some((300, 30, false))));
    frame(&mut d, &mut p, 1);
    assert_eq!((d.panel(300, 30, true, 3), d.panel(0, 0, false, 4)), (Some((300, 30, true)), Some((300, 30, false))));
    assert_eq!((d.panel(60, 30, true, 5), d.panel(60, 30, false, 6)), (None, None));
    frame(&mut d, &mut p, 3);
    assert_eq!((d.panel(300, 30, true, 7), d.panel(300, 30, false, 8)), (None, None), "at rest the band is the system's");
    // the edge is gone: as it was
    frame(&mut d, &mut p, 0);
    assert!(ink(&p, 40, 150) && ink(&p, 600, 690) && p.pixel(360, 24) == 0xffff_ffff);
}

/// A sign of the page passes behind the time as it is (Display lays nothing on a page: how that goes out of sight up there it says itself, faceplate/edges.rs); when the black comes down from the top there is nothing of it on that,
/// and once the black is gone again it is there as before. (26 December: Home was still rolling as one pulled, and a white piece of a sign stayed in the black.)
#[cfg(band_over_app)]
#[test]
fn a_sign_behind_the_time_leaves_nothing_on_the_black() {
    let play = |sign: bool| -> Vec<Vec<u32>> {
        let (mut d, mut p) = phone(None);
        p.surface.fill(0xffff_ffff);
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Home");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 16 | 1 << 17 | 60 << 18 | 4 << 25 | ui::ST_LTE).to_le_bytes());
        call(&mut d, &mut p, m);
        // (as large as a sign of Home, of lines: it stands behind the time and under it)
        let on = |x: u32, y: u32| (70..104).contains(&x) && (28..56).contains(&y) && (x < 76 || x >= 98 || (40..46).contains(&y));
        let page: Vec<u32> = (0..H).flat_map(|y| (0..W).map(move |x| if sign && on(x, y) { 0xff11_1111 } else { 0xffff_ffff })).collect();
        // how far the black has come (as the top edge says it), and down to which row it lies here
        [(0u8, 0u32), (2, 0), (4, 0), (9, 40), (15, 160), (15, 160), (9, 40), (4, 0), (0, 0)].into_iter().map(|(gone, black)| {
            let back = d.comp.back();
            p.surfaces[back.buf] = page.iter().enumerate().map(|(i, c)| if (i as u32) < black * W { 0xff00_0000 } else { *c }).collect();
            let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
            (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 2 | 8 | gone << 4);
            call(&mut d, &mut p, m);
            if p.frame_wanted {
                d.comp.frame_done(&mut p, false);
            }
            (0..BAND_H).flat_map(|y| (0..200).map(move |x| (x, y))).map(|(x, y)| p.pixel(x, y) & 0xff).collect()
        }).collect()
    };
    let (with, without) = (play(true), play(false));
    // at rest it is there, behind the time
    let differ = |a: &[u32], b: &[u32]| a.iter().zip(b).filter(|(a, b)| a.abs_diff(**b) > 24).count();
    assert!(differ(&with[0], &without[0]) > 300, "it passes as it is: {}", differ(&with[0], &without[0]));
    // on the black there is nothing of it, while the band is still going and when it is gone
    for (i, (a, b)) in with.iter().zip(&without).enumerate().filter(|(i, _)| (3..7).contains(i)) {
        let rows = if i == 3 || i == 6 { 40 } else { BAND_H as usize };
        assert_eq!(differ(&a[..rows * 200], &b[..rows * 200]), 0, "picture {i}");
    }
    assert!(with[4].iter().all(|v| *v == 0), "nothing at all on the black");
    assert_eq!((&with[8], &with[7]), (&with[0], &with[2]), "and back again the same way");
}

/// **Whatever listens or looks, one white point says so**, and nothing at the top is orange or red: the microphone, the camera, somebody who sees the screen, or two of them at once; on every page, whatever the application draws there; while the
/// island says "Listening", has all of the band or nothing at all; in a call with Violet, muted or not, whoever reads the microphone; as long as it runs, and not a moment longer than the black needs to close. It is as clear everywhere as white on
/// black is, since that black is Display's own.
#[cfg(band_over_app)]
#[test]
fn whatever_listens_or_looks_there_is_one_white_point() {
    // how light a colour is to the eye, and how much two are apart
    let light = |c: u32| [16, 8, 0].iter().zip([0.2126f64, 0.7152, 0.0722]).map(|(s, k)| { let v = f64::from(c >> s & 255) / 255.0; k * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f64>();
    let disc = |r0: f32, r1: f32| (30u32..60).flat_map(move |y| (380u32..420).map(move |x| (x, y))).filter(move |&(x, y)| { let r = (x as f32 + 0.5 - 400.0).hypot(y as f32 + 0.5 - 44.0); r >= r0 && r < r1 });
    let seen = |p: &Phone| {
        let (white, black) = (disc(0.0, 3.2).map(|(x, y)| light(p.pixel(x, y))).fold(1.0, f64::min), disc(5.2, 9.0).map(|(x, y)| light(p.pixel(x, y))).fold(0.0, f64::max));
        (white + 0.05) / (black + 0.05)
    };
    let reddish = |p: &Phone| p.panel()[..(BAND_H * W) as usize].iter().filter(|c| (**c >> 16 & 255) as i32 - (**c & 255) as i32 > 60).count();
    let mut shapes = Vec::new();
    for page in [0xffff_ffffu32, 0xff00_0000, 0xff80_8080, 0xfff3_f2ed] {
        // what the island does: nothing; a word beside the camera ("Listening"); all of the band
        for (says, gone) in [(3u8, 0u8), (1, 0), (2, 15)] {
            for (sensors, voice) in [(SYNC_MIC, 0), (SYNC_CAM, 0), (SYNC_MIC | SYNC_CAM, 0), (SYNC_MIC, VOICE_ACTIVE | VOICE_AGENT_MIC_ONLY), (SYNC_MIC, VOICE_ACTIVE | VOICE_AGENT_MIC_ONLY | VOICE_MUTED), (SYNC_MIC | SYNC_CAM, VOICE_ACTIVE)] {
                let what = format!("page {page:x}, the island {says}, sensors {sensors:x}, voice {voice:x}");
                let (mut d, mut p) = phone(None);
                p.surface.fill(page);
                let ticks = |d: &mut Display, p: &mut Phone, sensors: u32, n: usize| for _ in 0..n {
                    p.now += 16_700_000;
                    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sensors | sync_ground_bits(page));
                    m.put_text(b"Notes");
                    m.data[24..28].copy_from_slice(&((1u32 << 31) | (12 * 60 + 58) | 1 << 17 | 91 << 18).to_le_bytes());
                    (m.tail[4], m.tail[5], m.tail[7]) = (if sensors == 0 { 0 } else { voice }, 120, 2 | 5 << 3);
                    call(d, p, m);
                };
                let hands = |d: &mut Display, p: &mut Phone| {
                    let back = d.comp.back();
                    p.surfaces[back.buf] = p.surface.clone();
                    let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
                    // (how much of the time and the signs has stepped aside, too)
                    (m.arg, m.data[0], m.data[2], m.data[4]) = (W | H << 16, back.buf as u8, says | 8 | gone << 4, gone << 4 | gone);
                    assert_eq!(call(d, p, m).op, OK);
                };
                ticks(&mut d, &mut p, 0, 2);
                hands(&mut d, &mut p);
                ticks(&mut d, &mut p, 0, 20);
                assert!(seen(&p) < 3.0, "{what}: nothing runs, and nothing says so");
                // (an application that draws over it, black or white. Where nothing runs that place is the page's, and one could draw a point there: it can say too much, never too little)
                for (x, y) in disc(0.0, 14.0) { p.surface[(y * W + x) as usize] = if (x + y) % 2 == 0 { 0xff00_0000 } else { 0xffff_ffff }; }
                ticks(&mut d, &mut p, sensors, 18);
                for n in 0..12 {
                    if n % 3 == 0 { hands(&mut d, &mut p); }
                    ticks(&mut d, &mut p, sensors, 1);
                    assert!(seen(&p) > 15.0, "{what}, {n}: {:.1} to one", seen(&p));
                    assert_eq!(reddish(&p), 0, "{what}: something is red");
                }
                shapes.push(disc(0.0, 9.0).map(|(x, y)| p.pixel(x, y)).collect::<Vec<_>>());
                p.surface.fill(page);
                hands(&mut d, &mut p);
                ticks(&mut d, &mut p, 0, 24);
                assert!(seen(&p) < 3.0, "{what}: it has stopped, and nothing says that it runs");
            }
        }
    }
    assert!(shapes.windows(2).all(|w| w[0] == w[1]), "one form for all of them, everywhere");
}

/// On the phone the band's line is the camera's: the time and the charge have its middle. While somebody sees the screen a small white point stands beside the camera, on
/// black, whatever the edge says there; nothing at the top is red, the time is as ever, and a touch on the point ends it.
#[cfg(band_over_app)]
#[test]
fn the_line_of_the_band_is_the_camera_s_and_a_shared_screen_is_a_point_beside_it() {
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xffff_ffff);
    let sync = |d: &mut Display, p: &mut Phone, sensors: u32| {
        p.now += 16_700_000;
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sensors);
        m.put_text(b"Notes");
        m.tail[..4].copy_from_slice(&42u32.to_le_bytes());
        m.data[24..28].copy_from_slice(&((1u32 << 31) | (12 * 60 + 58) | 1 << 17 | 91 << 18).to_le_bytes());
        call(d, p, m)
    };
    sync(&mut d, &mut p, SYNC_MIC | SYNC_CAM);
    let word = |d: &mut Display, p: &mut Phone| {
        let back = d.comp.back();
        p.surfaces[back.buf] = p.surface.clone();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 1);
        call(d, p, m);
        if p.frame_wanted {
            d.comp.frame_done(p, false);
        }
    };
    word(&mut d, &mut p);
    sync(&mut d, &mut p, SYNC_MIC | SYNC_CAM);
    let rows = |p: &Phone, x0: u32, x1: u32| {
        let y = |y: &u32| (x0..x1).any(|x| p.pixel(x, *y) != 0xffff_ffff);
        ((0..BAND_H).find(y).unwrap(), (0..BAND_H).rev().find(y).unwrap() + 1)
    };
    // (twice the row of the camera's middle)
    let middle = if cfg!(band_over_app) { 88 } else { 48 };
    // (12:58 ends at 117; the charge begins at 618)
    for (what, (a, b)) in [("the time", rows(&p, 48, 118)), ("the charge", rows(&p, 610, 674))] {
        assert!((a as i32 + b as i32 - middle).abs() <= 2, "{what}: {a}..{b}");
    }
    sync(&mut d, &mut p, 0);
    pass(&mut d, &mut p, 500);
    // somebody may see the screen
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_SCREEN_APP).with_arg(42);
    ask.put_text(b"Notes");
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    let [x, y, w, h] = trusted::studio_rect(trusted::ALLOW, d.ui.studio_y);
    let [cx, cy, cw, ch] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    sync(&mut d, &mut p, 0);
    let (x, y) = if d.ui.studio { (x + w / 2, y + h / 2) } else { (cx + cw / 2, cy + ch / 2) };
    tap(&mut d, &mut p, x as i32, y as i32);
    assert_ne!(sync(&mut d, &mut p, 0).value & ST_SCREEN_SHARE, 0);
    pass(&mut d, &mut p, 1000);
    word(&mut d, &mut p);
    sync(&mut d, &mut p, 0);
    pass(&mut d, &mut p, 400);
    let all = |p: &Phone| (0..BAND_H).flat_map(|y| (0..W).map(move |x| (x, y))).map(|(x, y)| ((x, y), p.pixel(x, y))).collect::<Vec<_>>();
    let point = |p: &Phone| (40..49).flat_map(|y| (396..405).map(move |x| (x, y))).filter(|&(x, y)| p.pixel(x, y) == 0xffff_ffff).count();
    assert!(all(&p).iter().all(|(_, c)| (c >> 16 & 255).abs_diff(c & 255) < 40), "nothing at the top is red");
    assert!(point(&p) >= 28 && [(400, 36), (391, 44), (409, 44), (400, 53)].iter().all(|&(x, y)| p.pixel(x, y) == 0xff00_0000), "a point on black: {}", point(&p));
    assert!((48..118).any(|x| p.pixel(x, 44) == 0xff00_0000 || p.pixel(x, 44) & 0xff < 0x30), "the time in its own ink");
    // the camera's other side is as wide, and empty
    assert_eq!((p.pixel(320, 44), p.pixel(312, 44)), (0xff00_0000, 0xff00_0000));
    // it is as still as the glass
    let was = all(&p);
    for _ in 0..30 {
        sync(&mut d, &mut p, 0);
        assert!(all(&p) == was);
    }
    // a touch on the word is the edge's, one on the time is nobody's, and one on the point ends it
    assert_eq!((d.panel(250, 44, true, 1), d.panel(250, 44, false, 2)), (Some((250, 44, true)), Some((250, 44, false))));
    p.now += 500_000_000;
    tap(&mut d, &mut p, 72, 40);
    assert_ne!(sync(&mut d, &mut p, 0).value & ST_SCREEN_SHARE, 0);
    p.now += 500_000_000;
    tap(&mut d, &mut p, 402, 40);
    let r = sync(&mut d, &mut p, 0);
    assert!(r.value & ST_SCREEN_SHARE == 0 && r.arg & EV_SCREEN_REVOKED != 0);
    pass(&mut d, &mut p, 500);
    assert_eq!([(391, 44), (409, 44), (310, 44)].map(|(x, y)| p.pixel(x, y)), [0xffff_ffff; 3], "and its room is closed: the page is there");
}

/// The phone whose look is Studio's, in front of an application that is one colour all over, with a passcode or none; `tick`: so many pictures of the glass, each looked at.
#[cfg(band_over_app)]
struct Dressed(Display, Phone);
#[cfg(band_over_app)]
impl Dressed {
    const APP: u32 = 0xffe0_1020;
    fn new(pin: Option<&str>, layer: bool) -> Dressed {
        let (d, p) = phone_with(pin, layer);
        let mut it = Dressed(d, p);
        it.1.surfaces = [vec![Self::APP; PIXELS], vec![Self::APP; PIXELS]];
        it.1.surface.fill(Self::APP);
        it.says(SYNC_FOCUSED | SYNC_APP);
        let back = it.0.comp.back();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 1);
        call(&mut it.0, &mut it.1, m);
        it
    }
    fn says(&mut self, flags: u32) -> Message {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
        m.put_text(b"Notes");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | (12 * 60 + 58) | 1 << 17 | 91 << 18).to_le_bytes());
        m.tail[7] = 2;
        call(&mut self.0, &mut self.1, m)
    }
    fn tick(&mut self, n: usize, mut each: impl FnMut(&Phone, usize)) {
        for i in 0..n {
            self.1.now += 16_700_000;
            self.0.tick(&mut self.1);
            self.says(SYNC_FOCUSED | SYNC_APP);
            each(&self.1, i);
        }
    }
    /// How much of the application is seen, shaded or not. (Its red is there, whatever the shade.)
    fn seen(p: &Phone) -> usize {
        Self::seen_from(p, 0)
    }
    fn seen_from(p: &Phone, row: u32) -> usize {
        p.panel()[(row * W) as usize..PIXELS].iter().filter(|c| (**c >> 16 & 255) > 90 && (**c >> 8 & 255) < 40).count()
    }
    /// A touch of the key `k` of the pad, as long as a finger's; what of it the Open Runtime heard.
    fn key(&mut self, k: u8) -> usize {
        let [x, y, w, h] = trusted::pad_rect((0..14).find(|n| trusted::pad_key(*n) == k).unwrap());
        let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
        let mut heard = finger(&mut self.0, &mut self.1, x, y, true).len();
        self.tick(4, |_, _| {});
        heard += finger(&mut self.0, &mut self.1, x, y, false).len();
        self.tick(4, |_, _| {});
        heard
    }
}

/// **Nothing of an application is seen under the lock**: not as the phone starts, nor as its screen comes on again, nor while a wrong passcode shakes; not one picture, and not one touch reaches it. With the right one the black goes up into the
/// island on one movement, and the application is seen from then on, and gets its touches once all of it is there.
#[cfg(band_over_app)]
#[test]
fn nothing_is_seen_under_the_phones_lock() {
    for layer in [false, true] {
        let mut it = Dressed::new(Some("1357"), layer);
        for again in [false, true] {
            assert_eq!(mode(&mut it.0, &mut it.1), Mode::Lock);
            it.tick(60, |p, i| assert_eq!(Dressed::seen(p), 0, "layer {layer}, again {again}, picture {i}"));
            // (in the phone's own letters: nothing of the plain look, and round the camera nothing but its black)
            assert!(!it.1.panel().contains(&ui::PANEL));
            assert_camera_area_matches(&it.1, ISLAND);
            for k in [2, 4, 6, 8, trusted::OK] {
                assert_eq!(it.key(k), 0);
            }
            it.tick(60, |p, i| assert_eq!(Dressed::seen(p), 0, "layer {layer}, again {again}, wrong, picture {i}"));
            assert!(it.0.ui.pass.locked && it.1.keys.failures > 0);
            for k in [1, 3, 5, 7, trusted::OK] {
                assert_eq!(it.key(k), 0);
            }
            // it opens: the black only gets less, evenly
            let mut seen = Vec::new();
            for _ in 0..80 {
                // (under the band: on a board with a layer of its own that is none of the application's)
                it.tick(1, |p, _| seen.push(Dressed::seen_from(p, BAND_H)));
                if *seen.last().unwrap() > 0 && *seen.last().unwrap() < 700_000 {
                    assert_ne!(mode(&mut it.0, &mut it.1), Mode::App, "it still covers");
                    assert_eq!(finger(&mut it.0, &mut it.1, 360, 1200, true).len() + finger(&mut it.0, &mut it.1, 360, 1200, false).len(), 0, "and the application hears of no finger yet");
                }
            }
            let from = seen.iter().position(|n| *n > 0).expect("it opens");
            assert!(seen[from..].windows(2).all(|w| w[1] >= w[0]) && seen[from..].iter().filter(|n| **n < 1_100_000).count() >= 5, "layer {layer}: {seen:?}");
            assert_eq!(mode(&mut it.0, &mut it.1), Mode::App);
            assert_eq!(tap(&mut it.0, &mut it.1, 360, 1200).len(), 2, "now it is the application's");
            // the screen goes off and on again
            assert_eq!(it.0.call(&mut it.1, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
            it.says(SYNC_ASLEEP);
            it.1.now += 3_000_000_000;
            it.says(SYNC_FOCUSED | SYNC_APP);
            assert_eq!(Dressed::seen(&it.1), 0, "the first picture there is after the dark");
        }
    }
}

/// The pad that Settings asks for comes over the application as a question does, and its keys count only once it is at its place and has been there for as long as ever (`ARM_NS`): a finger that was there before, or comes while it is on its way, types nothing.
#[cfg(band_over_app)]
#[test]
fn a_key_of_the_phones_pad_counts_only_once_it_is_there() {
    let mut it = Dressed::new(None, false);
    it.tick(20, |_, _| {});
    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    assert_eq!(call(&mut it.0, &mut it.1, m).op, OK);
    let begun = it.1.now;
    let mut seen = Vec::new();
    while it.0.ui.pass.digits.len == 0 {
        assert_eq!(it.key(5), 0);
        seen.push(Dressed::seen(&it.1));
        assert!(it.1.now - begun < 3_000_000_000, "it never counts");
    }
    let after = (it.1.now - begun) / 1_000_000;
    // (0.35 s on its way, and 400 ms; and the touch itself)
    assert!((850..1300).contains(&after), "a key counted after {after} ms");
    assert!(seen.windows(2).all(|w| w[1] <= w[0]) && seen[0] > 200_000 && *seen.last().unwrap() == 0, "{seen:?}");
    assert_eq!(it.0.ui.pass.digits.len, 1);
    // cancelled it goes, and nothing is left of what was typed
    it.key(trusted::CANCEL);
    it.tick(60, |_, _| {});
    assert_eq!((mode(&mut it.0, &mut it.1), it.0.ui.pass.digits.len), (Mode::App, 0));
    assert_eq!(it.1.pixel(360, 800), Dressed::APP);
}

/// A page that goes on drawing under a question, the lock or the pad never waits for Display: the surface it is not reading is free after every frame, on the way as at rest. (It waited 100 ms for each while the pad came: the glass had always another picture
/// to come, and what the page would have to give back once uncovered counted as one of its own that is not copied yet.) And no picture of the way is another for it.
#[cfg(band_over_app)]
#[test]
fn a_page_under_the_pad_never_waits() {
    for layer in [false, true] {
        let mut it = Dressed::new(None, layer);
        it.1.double_buffered = true;
        it.tick(20, |_, _| {});
        let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
        m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
        assert_eq!(call(&mut it.0, &mut it.1, m).op, OK);
        let (mut drew, mut waited) = (0, 0);
        for i in 0..90 {
            it.1.now += 16_700_000;
            // (the panel's frame ends; Display draws the next one; and the page hands over one of its own)
            it.1.flip_pending = false;
            it.0.comp.frame_done(&mut it.1, false);
            let frames = it.0.comp.budget.frames;
            it.0.tick(&mut it.1);
            it.1.flip_pending = it.0.comp.budget.frames != frames;
            drew += it.1.flip_pending as u32;
            let back = it.0.comp.back();
            let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
            (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 1);
            let r = call(&mut it.0, &mut it.1, m);
            assert_eq!(r.op, BUSY, "it is covered");
            waited += (r.data[1] == 0) as u32;
            assert!(r.data[0] as usize != it.0.comp.shown_buf().unwrap(), "{i}: never the one that Display reads");
        }
        assert!(drew > 20 && waited == 0, "layer {layer}: of 90 frames {waited} waited, while Display drew {drew}");
    }
}

/// Each movement of a question, the lock and the pad is said once, as it ends, with how many pictures it had and how far apart they were; one that is late counts. While it rests nothing is said, whatever is typed.
#[cfg(band_over_app)]
#[test]
fn a_movement_of_displays_own_is_said_once() {
    let mut it = Dressed::new(None, false);
    it.tick(20, |_, _| {});
    let mut said = Vec::new();
    let mut go = |it: &mut Dressed, n: usize, late: Option<usize>| -> Vec<[u8; 12]> {
        said.clear();
        for i in 0..n {
            it.1.now += if late == Some(i) { 50_000_000 } else { 16_700_000 };
            it.0.tick(&mut it.1);
            let r = it.says(SYNC_FOCUSED | SYNC_APP);
            if r.data[SYNC_MOVED] != 0 {
                said.push(r.data[SYNC_MOVED..SYNC_MOVED + 12].try_into().unwrap());
            }
        }
        said.clone()
    };
    assert!(go(&mut it, 60, None).is_empty(), "nothing of Display's own has moved");
    let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
    m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
    assert_eq!(call(&mut it.0, &mut it.1, m).op, OK);
    let word = |s: &[u8; 12], i: usize| s[i] as u32 | (s[i + 1] as u32) << 8;
    let came = go(&mut it, 120, Some(9));
    assert_eq!(came.len(), 1, "{came:?}");
    let s = came[0];
    assert!((20..60).contains(&s[0]) && s[1] == 1 && word(&s, 6) == 500 && (167..185).contains(&word(&s, 4)), "{s:?}");
    assert!(word(&s, 2).abs_diff((s[0] as u32 - 2) * 167 / 10 + 50) <= 2, "{s:?}");
    it.key(5);
    it.key(7);
    assert!(go(&mut it, 60, None).is_empty(), "it rests");
    it.key(trusted::CANCEL);
    let went = go(&mut it, 60, None);
    assert_eq!((went.len(), went[0][1]), (1, 0), "{went:?}");
}

/// A film of the phone's lock and its pad: DISPLAY_SCENE=lock (a wrong passcode, and then the right one) or pad (Settings asks for a new one, and it is cancelled), and the rest as `films_of_the_question`.
#[cfg(band_over_app)]
#[test]
fn films_of_the_lock() {
    use std::io::Write;
    let Some(to) = std::env::var("DISPLAY_FILM").ok().and_then(|v| v.strip_prefix('|').map(str::to_string)) else { return };
    let scene = std::env::var("DISPLAY_SCENE").unwrap_or_default();
    if scene != "lock" && scene != "pad" {
        return;
    }
    let night = std::env::var_os("DISPLAY_NIGHT").is_some();
    let (mut d, mut p) = phone((scene == "lock").then_some("1357"));
    match std::env::var("DISPLAY_PAGE").ok().and_then(|f| std::fs::read(f).ok()) {
        Some(raw) => p.surface[..PIXELS].iter_mut().zip(raw.chunks_exact(4)).for_each(|(p, c)| *p = u32::from_le_bytes([c[0], c[1], c[2], 255])),
        None => p.surface.fill(if night { 0xff00_0000 } else { 0xffff_ffff }),
    }
    let says = |d: &mut Display, p: &mut Phone| {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sync_ground_bits(if night { 0xff00_0000 } else { 0xffff_ffff }));
        m.put_text(b"Notes");
        m.data[24..28].copy_from_slice(&((1u32 << 31) | (14 * 60 + 2) | 1 << 16 | 4 << 25 | 1 << 17 | 62 << 18).to_le_bytes());
        m.tail[7] = 2;
        call(d, p, m)
    };
    says(&mut d, &mut p);
    let back = d.comp.back();
    p.surfaces = [p.surface.clone(), p.surface.clone()];
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
    (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 1);
    call(&mut d, &mut p, m);
    let mut child = std::process::Command::new("sh").arg("-c").arg(&to).stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut out = child.stdin.take().unwrap();
    let key = |k: u8| trusted::pad_rect((0..14).find(|n| trusted::pad_key(*n) == k).unwrap());
    // (which key, and when it is touched)
    let keys: Vec<(usize, u8)> = if scene == "lock" {
        [2, 4, 6, 8].iter().enumerate().map(|(i, k)| (40 + 12 * i, *k)).chain([(96, trusted::OK)]).chain([1, 3, 5, 7].iter().enumerate().map(|(i, k)| (170 + 12 * i, *k))).chain([(224, trusted::OK)]).collect()
    } else {
        vec![(80, 4), (92, 7), (130, trusted::CANCEL)]
    };
    for i in 0..300 {
        p.now += 16_666_667;
        if scene == "pad" && i == 3 {
            let mut m = Message::new(EXECUTE, SCREEN_PASSCODE, 1);
            m.put_text(&core::array::from_fn::<u8, 32, _>(|i| i as u8 * 7 + 1));
            assert_eq!(call(&mut d, &mut p, m).op, OK);
        }
        for (at, k) in &keys {
            let [x, y, w, h] = key(*k);
            if i == *at || i == at + 5 {
                finger(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32, i == *at);
            }
        }
        d.tick(&mut p);
        says(&mut d, &mut p);
        let mut b = format!("P6 {W} {H} 255\n").into_bytes();
        b.extend(p.panel()[..PIXELS].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        out.write_all(&b).unwrap();
    }
    drop(out);
    child.wait().unwrap();
}

/// Films of the question, for whoever looks at them picture by picture and for the canvas: DISPLAY_FILM="|command" (P6 pictures on its input), DISPLAY_SCENE=allow, deny, gone (withdrawn half way), pair or long, DISPLAY_PAGE=a page
/// (720 by 1600, BGRA), DISPLAY_NIGHT=1.
#[cfg(band_over_app)]
#[test]
fn films_of_the_question() {
    use std::io::Write;
    let Some(to) = std::env::var("DISPLAY_FILM").ok().and_then(|v| v.strip_prefix('|').map(str::to_string)) else { return };
    let scene = std::env::var("DISPLAY_SCENE").unwrap_or("allow".into());
    if scene == "lock" || scene == "pad" {
        return;
    }
    let night = std::env::var_os("DISPLAY_NIGHT").is_some();
    let (mut d, mut p) = phone(None);
    match std::env::var("DISPLAY_PAGE").ok().and_then(|f| std::fs::read(f).ok()) {
        Some(raw) => p.surface[..PIXELS].iter_mut().zip(raw.chunks_exact(4)).for_each(|(p, c)| *p = u32::from_le_bytes([c[0], c[1], c[2], 255])),
        None => p.surface.fill(if night { 0xff00_0000 } else { 0xffff_ffff }),
    }
    let says = |d: &mut Display, p: &mut Phone| {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sync_ground_bits(if night { 0xff00_0000 } else { 0xffff_ffff }));
        m.put_text(b"Notes");
        m.tail[..4].copy_from_slice(&42u32.to_le_bytes());
        m.data[24..28].copy_from_slice(&((1u32 << 31) | (14 * 60 + 2) | 1 << 16 | 4 << 25 | 1 << 17 | 62 << 18).to_le_bytes());
        m.tail[7] = 2;
        call(d, p, m)
    };
    says(&mut d, &mut p);
    // (the top edge runs, and says nothing)
    let back = d.comp.back();
    p.surfaces[back.buf] = p.surface.clone();
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
    (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 1);
    call(&mut d, &mut p, m);
    pass(&mut d, &mut p, 200);
    let mut child = std::process::Command::new("sh").arg("-c").arg(&to).stdin(std::process::Stdio::piped()).spawn().unwrap();
    let mut out = child.stdin.take().unwrap();
    let mut films = |p: &Phone| {
        let mut b = format!("P6 {W} {H} 255\n").into_bytes();
        b.extend(p.panel()[..PIXELS].iter().flat_map(|c| [(c >> 16) as u8, (c >> 8) as u8, *c as u8]));
        out.write_all(&b).unwrap();
    };
    let ask = match scene.as_str() {
        "pair" => trusted::CAP_LOCATION,
        "long" => trusted::CAP_USB,
        _ => trusted::CAP_SCREEN_APP,
    };
    let mut lifts = None;
    for i in 0..160 {
        p.now += 16_666_667;
        match i {
            3 => {
                if scene == "pair" {
                    let mut w = Message::new(EXECUTE, SCREEN_PROMPT_WHY, 0).with_arg(42);
                    w.put_text(b"compass");
                    call(&mut d, &mut p, w);
                    let mut w = Message::new(EXECUTE, SCREEN_PROMPT_WHY, 1).with_arg(42);
                    w.put_text(b"It shows the way to water.");
                    call(&mut d, &mut p, w);
                }
                let mut m = Message::new(EXECUTE, SCREEN_PROMPT, ask).with_arg(42);
                m.put_text(if scene == "pair" { b"Compass" } else { b"Notes" });
                assert_eq!(call(&mut d, &mut p, m).op, OK);
            }
            9 if scene == "gone" => assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_PROMPT, 0).with_arg(42)).op, OK),
            100 if scene != "gone" => {
                let [x, y, w, h] = trusted::studio_rect(if scene == "deny" { trusted::DENY } else { trusted::ALLOW }, d.ui.studio_y);
                lifts = Some(((x + w / 2) as i32, (y + h / 2) as i32));
                finger(&mut d, &mut p, lifts.unwrap().0, lifts.unwrap().1, true);
            }
            104 => if let Some((x, y)) = lifts { finger(&mut d, &mut p, x, y, false); },
            _ => {}
        }
        d.tick(&mut p);
        says(&mut d, &mut p);
        films(&p);
    }
    drop(films);
    drop(out);
    child.wait().unwrap();
}

/// The agent is called with the power key: the edge at the top says that it listens, and the droplet comes out beside that
/// key as it does without that edge, on Home too (the owner, 25 December). The time and the charge stay where they are, and
/// there are no ears to touch.
#[cfg(band_over_app)]
#[test]
fn with_the_top_edge_the_agent_still_has_its_droplet_at_the_power_key() {
    for (title, keyed) in [(&b"Home"[..], true), (b"Home", false), (b"Notes", false)] {
        let (mut d, mut p) = phone(None);
        p.surface.fill(0xffff_ffff);
        let pass = |d: &mut Display, p: &mut Phone, active: bool, n: usize| {
            let mut heard = 0;
            for _ in 0..n {
                p.now += 16_700_000;
                let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
                m.put_text(title);
                m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
                (m.tail[4], m.tail[5], m.tail[7]) = (if active { VOICE_ACTIVE | AGENT_AT_SIDE } else { 0 }, 200, if keyed { 4 } else { 0 });
                m.data[28..32].copy_from_slice(&[0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
                heard |= call(d, p, m).arg;
            }
            heard
        };
        pass(&mut d, &mut p, false, 1);
        let back = d.comp.back();
        p.surfaces[back.buf] = p.surface.clone();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        (m.arg, m.data[0], m.data[2]) = (W | H << 16, back.buf as u8, 3);
        call(&mut d, &mut p, m);
        if p.frame_wanted {
            d.comp.frame_done(&mut p, false);
        }
        let band = |p: &Phone| (0..BAND_H * W).map(|i| p.pixel(i % W, i / W)).collect::<Vec<_>>();
        pass(&mut d, &mut p, false, 4);
        let quiet = band(&p);
        assert_eq!(p.pixel(715, 595), 0xffff_ffff);
        pass(&mut d, &mut p, true, 40);
        assert_eq!(p.pixel(715, 595), 0xff00_0000, "the droplet at the key, keyed={keyed}");
        assert!(band(&p) == quiet, "the band is as it was: no bars, the time and the charge stay");
        finger(&mut d, &mut p, 120, 30, true);
        finger(&mut d, &mut p, 120, 30, false);
        assert_eq!(pass(&mut d, &mut p, true, 2) & (EV_VOICE_LEFT | EV_VOICE_RIGHT), 0, "no ear to touch");
        // the agent goes, and the droplet with it
        pass(&mut d, &mut p, false, 60);
        assert_eq!(p.pixel(715, 595), 0xffff_ffff);
    }
}

#[test]
fn lock_tip_repaints_and_restores_the_app() {
    let (mut d, mut p) = phone(None);
    if cfg!(band_over_app) {
        p.surface.fill(ui::HOME_BAND_BG);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
    }
    let flags = SYNC_FOCUSED | SYNC_APP;
    let y = if cfg!(band_over_app) { 595 } else { 1 };
    sync_voice(&mut d, &mut p, flags, "Home", 0, 0, 0);
    let before = p.pixel(360, y);
    sync_voice(&mut d, &mut p, flags, "Home", LOCK_TIP, 0, 0);
    p.now += 1_000_000_000;
    sync_voice(&mut d, &mut p, flags, "Home", LOCK_TIP, 0, 0);
    assert_eq!(p.pixel(360, y), 0xff000000);
    // The first line follows voice. The lock instruction stays in place.
    let first = if cfg!(band_over_app) { 559 } else { 0 };
    let line = |p: &Phone, start: u32| {
        (start..start + 36).flat_map(|r| (200..672).map(move |x| p.pixel(x, r))).collect::<Vec<_>>()
    };
    let idle = line(&p, first);
    let lock = line(&p, first + 36);
    assert!(lock.iter().any(|&pixel| pixel == 0xffffffff));
    p.now += 50_000_000;
    sync_voice(&mut d, &mut p, flags, "Home", LOCK_TIP | VOICE_ACTIVE, 0, 0);
    assert_ne!(line(&p, first), idle);
    assert_eq!(line(&p, first + 36), lock);
    if !cfg!(band_over_app) {
        // A standalone band has no room beside a privacy lamp.
        sync_voice(&mut d, &mut p, flags | SYNC_MIC, "Home", LOCK_TIP, 0, 0);
        assert_eq!(p.pixel(360, y), before);
        assert_ne!(p.pixel(190, 32), before);
        sync_voice(&mut d, &mut p, flags, "Home", LOCK_TIP, 0, 0);
    }
    assert_eq!(ui::tip_frame(100_000_000, true, false), 255);
    assert_ne!(ui::tip_frame(100_000_000, false, false), 255);
    p.now += 3_100_000_000;
    sync_voice(&mut d, &mut p, flags, "Home", 0, 0, 0);
    assert_eq!(p.pixel(360, y), before);
}

#[test]
fn faceplate_band_shows_live_voice_bars_and_routes_short_taps() {
    let (mut d, mut p) = phone(None);
    if cfg!(band_over_app) {
        // the handset's band is printed over Home's own ground
        p.surface.fill(ui::HOME_BAND_BG);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
    }
    // The resting band has no horizon lines across it.
    sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", 0, 0, 0);
    assert_eq!(p.pixel(150, 10), ui::HOME_BAND_BG);
    assert_eq!(p.pixel(150, 35), ui::HOME_BAND_BG);
    assert_eq!(p.pixel(560, 35), ui::HOME_BAND_BG);
    assert_eq!(p.pixel(360, 35), ui::HOME_BAND_BG, "camera cutout center matches Home band ground");

    // Dump preview band strips when DUMP_VOICE_GLOW_DIR is set for visual QA.
    let dump_dir = std::env::var("DUMP_VOICE_GLOW_DIR").ok();
    let dump = |name: &str, p: &Phone| {
        if let Some(dir) = &dump_dir {
            let h = 160u32;
            let mut out = format!("P6\n{W} {h}\n255\n").into_bytes();
            for y in 0..h {
                for x in 0..W {
                    let px = if y < BAND_H { p.pixel(x, y) } else { p.pixel(x, BAND_H) };
                    out.push(((px >> 16) & 0xff) as u8);
                    out.push(((px >> 8) & 0xff) as u8);
                    out.push((px & 0xff) as u8);
                }
            }
            std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
        }
    };
    p.surface.fill(ui::HOME_BAND_BG);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    dump("voice_home_off", &p);

    // Short tap on left ear -> EV_VOICE_LEFT; immediate second tap debounced (< 600 ms).
    finger(&mut d, &mut p, 120, 32, true);
    p.now += 80_000_000;
    finger(&mut d, &mut p, 122, 34, false);
    let ev = sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", 0, 0, 0).arg;
    assert_eq!(ev & EV_VOICE_LEFT, EV_VOICE_LEFT);
    assert_eq!(ev & (EV_VOICE_RIGHT | EV_HOME), 0);

    // Debounce blocks rapid double tap within 600 ms.
    p.now += 150_000_000;
    finger(&mut d, &mut p, 560, 32, true);
    p.now += 60_000_000;
    finger(&mut d, &mut p, 560, 32, false);
    assert_eq!(sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", 0, 0, 0).arg & (EV_VOICE_LEFT | EV_VOICE_RIGHT), 0);

    // After 600 ms, right ear tap fires EV_VOICE_RIGHT.
    p.now += 650_000_000;
    finger(&mut d, &mut p, 560, 32, true);
    p.now += 80_000_000;
    finger(&mut d, &mut p, 562, 30, false);
    let ev = sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", 0, 0, 0).arg;
    assert_eq!(ev & EV_VOICE_RIGHT, EV_VOICE_RIGHT);

    // Drag > 36 px from ear does NOT fire a voice tap.
    p.now += 700_000_000;
    finger(&mut d, &mut p, 120, 20, true);
    p.now += 60_000_000;
    finger(&mut d, &mut p, 120, 90, true);
    p.now += 60_000_000;
    finger(&mut d, &mut p, 120, 90, false);
    assert_eq!(sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", 0, 0, 0).arg & (EV_VOICE_LEFT | EV_VOICE_RIGHT | EV_HOME), 0);

    // Active dual glow: settle ~250 ms so envelope blooms richly.
    for _ in 0..8 {
        p.now += 33_000_000;
        sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", VOICE_ACTIVE, 210, 200);
    }
    assert!(d.next_tick_ms(p.now, false).is_some_and(|ms| ms <= 50), "animates smoothly while active");
    assert_eq!(p.pixel(160, 32), 0xffff5a14, "left bars use the agent's accent (round 25: #FF5A14)");
    assert_eq!(p.pixel(W - 1 - 160, 32), 0xff1e1e1d, "right bars use voice ink");
    assert_eq!(p.pixel(360, 12), ui::HOME_BAND_BG, "camera cutout center matches Home band ground");
    dump("voice_home_both", &p);

    // Muted: left ear stays warm orange, right ear collapses to resting hairline.
    p.now += 33_000_000;
    sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", VOICE_ACTIVE | VOICE_MUTED, 210, 200);
    assert_eq!(p.pixel(560, 35), ui::HOME_BAND_BG, "muted right ear shows resting hairline");
    assert_eq!(p.pixel(W - 1 - 160, 32), ui::HOME_BAND_BG, "muted voice clears its bars");
    dump("voice_home_muted", &p);

    // Dark app with active dual glow: both glows render cleanly over dark BAND_BG.
    p.surface.fill(0xff14_121a);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..8 {
        p.now += 33_000_000;
        sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "SETTINGS", VOICE_ACTIVE, 220, 220);
    }
    dump("voice_dark_both", &p);
}

#[test]
fn on_the_handset_the_band_is_printed_again_over_every_frame_that_reaches_the_top() {
    // the owner's phone: Home scrolled under the band, and the band's print went with it
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    for _ in 0..8 {
        p.now += 33_000_000;
        sync_voice(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home", VOICE_ACTIVE, 210, 200);
    }
    assert_eq!(p.pixel(160, 32), 0xffff5a14, "the agent's bars are printed");
    for (fill, r) in [(0xff20_2020, Rect::new(0, 0, W, H)), (0xff30_3030, Rect::new(0, 0, W, BAND_H)), (0xff40_4040, Rect::new(0, 40, W, 400))] {
        p.surface.fill(fill);
        assert_eq!(show(&mut d, &mut p, r).op, OK);
        assert_eq!(p.pixel(160, 32), 0xffff5a14, "the bars are still there after the app drew {r:?}");
        assert_eq!(p.pixel(5, 60), fill, "under the band, the app's own pixels");
    }
}

fn sync_island(d: &mut Display, p: &mut Phone, isle: [u8; 4]) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Home");
    m.tail[4] = VOICE_ACTIVE | AGENT_AT_SIDE;
    m.data[28..32].copy_from_slice(&isle);
    call(d, p, m)
}

#[test]
fn on_the_handset_there_is_no_island_in_the_band() {
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xff13_1211);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    // the word island (style 1 << 3), listening, in a tone of #3a3835
    for _ in 0..40 {
        p.now += 16_000_000;
        sync_island(&mut d, &mut p, [0x3a, 0x38, 0x35, 1 << 3]);
    }
    if let Ok(dir) = std::env::var("DUMP_ISLAND_DIR") {
        let mut out = format!("P6\n{W} 72\n255\n").into_bytes();
        for y in 0..72 {
            for x in 0..W {
                let px = p.pixel(x, y);
                out.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
        }
        std::fs::write(format!("{dir}/island_word.ppm"), out).unwrap();
    }
    // round 31: no island, whatever version the agent asks for; the app's own ground there
    assert_eq!(p.pixel(360 - 90, 30), 0xff13_1211, "no island's box");
    assert!((300..420).all(|x| (p.pixel(x, 36) >> 16) & 255 < 0x40), "no word printed");
    // the strip is no longer the agent's handle: the power key's droplet is
    p.now += 900_000_000;
    finger(&mut d, &mut p, 360, 20, true);
    p.now += 60_000_000;
    finger(&mut d, &mut p, 360, 110, true);
    p.now += 60_000_000;
    finger(&mut d, &mut p, 360, 110, false);
    let ev = sync_island(&mut d, &mut p, [0x3a, 0x38, 0x35, 1 << 3]).arg;
    assert_eq!(ev & (EV_AGENT_OPEN | EV_AGENT_AWAY), 0, "the strip opens nothing now");
    // without the agent there is no island and no pull
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Home");
    d.call(&mut p, OPEN, m);
    p.now += 100_000_000;
    d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP));
    p.surface.fill(0xff13_1211);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert_eq!(p.pixel(360 - 90, 30), 0xff13_1211, "no island without the agent");
}

#[test]
#[ignore = "the pour round the screen is off (server.rs POUR_ROUND, the owner 9 Dec night: the droplet alone)"]
fn on_the_handset_the_agents_liquid_pours_round_the_whole_screen_over_any_app() {
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xff13_1211);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    // the edge as the agent's form (bit 6), listening: half a second in, it has come out of the
    // droplet beside the key but not yet round to the far side
    let tick = |d: &mut Display, p: &mut Phone, n: usize| {
        for _ in 0..n {
            p.now += 16_700_000;
            let _ = d.next_tick_ms(p.now, false);
            sync_island(d, p, [0x3a, 0x38, 0x35, 1 << 3 | 0x40]);
        }
    };
    tick(&mut d, &mut p, 30);
    assert_eq!(p.pixel(W - 3, 700), 0xff00_0000, "beside the key it has poured out");
    assert_eq!(p.pixel(2, 1200), 0xff13_1211, "not yet round to the far side");
    // the scoop takes 1.9 s: then it is round the whole screen, an even film about 6 px in
    tick(&mut d, &mut p, 120);
    for (x, y) in [(2, 1200), (360, 2), (360, H - 3), (W - 3, 1400), (6, 6)] {
        assert_eq!(p.pixel(x, y), 0xff00_0000, "the liquid at {x},{y}");
    }
    for (x, y) in [(40, 1200), (394, 40), (360, H - 41), (W / 2, H / 2)] {
        assert_eq!(p.pixel(x, y), 0xff13_1211, "the app's own pixels at {x},{y}");
    }
    if let Ok(dir) = std::env::var("LIQUID_DIR") {
        let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
        for y in 0..H {
            for x in 0..W {
                let px = p.pixel(x, y);
                out.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
        }
        std::fs::write(format!("{dir}/phone-rest.ppm"), out).unwrap();
        let (e, dr) = d.liquid();
        let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
        for y in 0..H {
            for x in 0..W {
                let g = (200.0 * (1.0 - e.cover(x, y).max(dr.cover(x, y)))) as u8;
                out.extend([g, g, g]);
            }
        }
        std::fs::write(format!("{dir}/phone-cover.ppm"), out).unwrap();
    }
    // a frame of the app is never copied bare under it
    p.surface.fill(0xff23_2221);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert_eq!(p.pixel(2, 1200), 0xff00_0000);
    assert_eq!(p.pixel(W / 2, H / 2), 0xff23_2221);
}

/// (9 Dec, Faceplate os/agentkey.js) While the agent's key stands at the foot of Home (SYNC
/// tail[7] bit 2: the look's agentKey, Home in front), the droplet does not come out beside the
/// power key there: the key says what the agent does and opens it. Without the bit it does.
#[test]
fn on_home_the_droplet_gives_way_to_the_agents_key() {
    if !cfg!(band_over_app) {
        return;
    }
    for keyed in [true, false] {
        let (mut d, mut p) = phone(None);
        p.surface.fill(0xfff3_f2ed);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        for _ in 0..40 {
            p.now += 16_700_000;
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(b"Home");
            m.tail[4] = VOICE_ACTIVE | AGENT_AT_SIDE;
            m.tail[7] = if keyed { 4 } else { 0 };
            m.data[28..32].copy_from_slice(&[0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
            call(&mut d, &mut p, m);
        }
        let at_key = p.pixel(715, 595);
        if keyed {
            assert_eq!(at_key, 0xfff3_f2ed, "no droplet at the key: Home's own pixels");
        } else {
            assert_eq!(at_key, 0xff00_0000, "the droplet at the key");
        }
    }
}

/// (25 December, the owner: "whenever I'm swiping from the right side edge of the screen I should be able to … get to the agent
/// screen, wherever") A swipe in from the right edge pulls the agent's liquid out under the finger, without the agent having been
/// called; until it is one the finger is the app's, and one along the edge stays the app's.
#[cfg(band_over_app)]
#[test]
fn a_swipe_in_from_the_right_edge_brings_the_agent_over_any_app() {
    let ground = 0xfff3_f2ed;
    for title in [&b"Notes"[..], b"Home"] {
        let (mut d, mut p) = phone(None);
        p.surface.fill(ground);
        let pass = |d: &mut Display, p: &mut Phone, n: usize| {
            (0..n).fold(0, |heard, _| {
                p.now += 16_700_000;
                let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
                m.put_text(title);
                m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
                heard | call(d, p, m).arg
            })
        };
        pass(&mut d, &mut p, 1);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        pass(&mut d, &mut p, 3);
        let pull = |d: &mut Display, p: &mut Phone, y: i32, to: i32| {
            let mut got = finger(d, p, 712, y, true);
            let mut x = 712;
            while x > to {
                x = (x - 14).max(to);
                p.now += 16_700_000;
                got.extend(finger(d, p, x, y + 2, true));
                pass(d, p, 1);
            }
            got
        };
        // the app has the finger until it has gone in; there it is taken from it, once
        let got = pull(&mut d, &mut p, 900, 560);
        assert_eq!((got[0], got.last().copied()), ((712, 900, true), Some((684, 902, false))), "{got:?}");
        assert!(got[1..got.len() - 1].iter().all(|g| g.2) && got.len() == 3, "{got:?}");
        let black = |p: &Phone, x: u32, y: u32| p.pixel(x, y) == 0xff00_0000;
        assert!(black(&p, 715, 902) && black(&p, 580, 902), "the liquid under the finger, a little ahead of it");
        assert!(p.pixel(500, 902) == ground && p.pixel(715, 60) == ground, "one round body that ends before the edge does");
        // let go here it runs back into the edge, and nothing opens
        p.now += 200_000_000;
        assert!(finger(&mut d, &mut p, 560, 902, true).is_empty() && finger(&mut d, &mut p, 560, 902, false).is_empty());
        assert_eq!(pass(&mut d, &mut p, 60) & (EV_AGENT_OPEN | EV_AGENT_AWAY), 0);
        assert!((0..W).step_by(3).all(|x| p.pixel(x, 902) == ground), "all of it is gone");
        // the next finger is the app's as ever
        assert_eq!(tap(&mut d, &mut p, 300, 700), [(300, 700, true), (300, 700, false)]);
        // pulled on, the agent's page opens, though nobody had called the agent
        pull(&mut d, &mut p, 1300, 430);
        finger(&mut d, &mut p, 430, 1302, false);
        assert_eq!(pass(&mut d, &mut p, 1) & EV_AGENT_OPEN, EV_AGENT_OPEN);

        // along the edge it is the app's, however far in it wanders; and so is a tap there
        let (mut d, mut p) = phone(None);
        p.surface.fill(ground);
        pass(&mut d, &mut p, 1);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        finger(&mut d, &mut p, 714, 800, true);
        for k in 1..12 {
            p.now += 16_700_000;
            let at = (714 - k * 9, 800 + k * 16);
            assert_eq!(finger(&mut d, &mut p, at.0, at.1, true), [(at.0, at.1, true)], "step {k}");
        }
        finger(&mut d, &mut p, 615, 976, false);
        assert_eq!(tap(&mut d, &mut p, 714, 500), [(714, 500, true), (714, 500, false)]);
        assert_eq!(pass(&mut d, &mut p, 20) & EV_AGENT_OPEN, 0);
        // further in than the edge a swipe to the left is the app's
        finger(&mut d, &mut p, 680, 800, true);
        assert_eq!(finger(&mut d, &mut p, 560, 800, true), [(560, 800, true)]);
    }
}

/// (27 December, the owner: "when you activate the agent via the top or something, the right side agent button doesn't liquid enter screens unless you pull on it or activate it via the power button".) She listens, called from somewhere
/// else: nothing stands at the power key, the app has every pixel and every touch there. A finger pulls her out of that edge all the same; let go too soon all of it goes back; and when her page goes back there nothing stays at the key.
#[cfg(band_over_app)]
#[test]
fn called_from_elsewhere_nothing_stands_at_the_power_key() {
    let ground = 0xfff3_f2ed;
    let (mut d, mut p) = phone(None);
    p.surface.fill(ground);
    let pass = |d: &mut Display, p: &mut Phone, title: &str, at_side: u8, n: usize| {
        (0..n).fold(0, |heard, _| {
            p.now += 16_700_000;
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(title.as_bytes());
            m.tail[4] = VOICE_ACTIVE | at_side;
            m.data[28..32].copy_from_slice(&[0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
            heard | call(d, p, m).arg
        })
    };
    pass(&mut d, &mut p, "Notes", 0, 1);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let there = |p: &Phone| (BAND_H..H).step_by(3).any(|y| p.pixel(W - 2, y) != ground);
    for i in 0..60 {
        pass(&mut d, &mut p, "Notes", 0, 1);
        assert!(!there(&p), "picture {i}: something comes in at the side");
    }
    assert_eq!(tap(&mut d, &mut p, 714, 595), [(714, 595, true), (714, 595, false)], "a touch at the key is the app's");
    // called at the key it stands there; and goes as soon as it is not to any more
    pass(&mut d, &mut p, "Notes", AGENT_AT_SIDE, 40);
    assert_eq!(p.pixel(715, 595), 0xff00_0000);
    pass(&mut d, &mut p, "Notes", 0, 40);
    assert!(!there(&p));
    // a finger pulls her out of the edge, lets go too soon, and pulls her out again
    let pull = |d: &mut Display, p: &mut Phone, to: i32| {
        finger(d, p, 712, 900, true);
        for x in (to..700).rev().step_by(20) {
            p.now += 16_700_000;
            finger(d, p, x, 902, true);
            pass(d, p, "Notes", 0, 1);
        }
        assert!(there(p) && p.pixel(715, 902) == 0xff00_0000, "the black is under the finger");
    };
    pull(&mut d, &mut p, 580);
    p.now += 200_000_000;
    finger(&mut d, &mut p, 580, 902, true);
    finger(&mut d, &mut p, 580, 902, false);
    assert_eq!(pass(&mut d, &mut p, "Notes", 0, 60) & EV_AGENT_OPEN, 0);
    assert!(!there(&p), "all of it is gone, and no drop stays");
    pull(&mut d, &mut p, 380);
    finger(&mut d, &mut p, 380, 902, false);
    assert_eq!(pass(&mut d, &mut p, "Notes", 0, 1) & EV_AGENT_OPEN, EV_AGENT_OPEN);
    // her page, and back to the side while she goes on listening
    pass(&mut d, &mut p, "AGENT", 0, 90);
    pass(&mut d, &mut p, "Notes", 0, 1);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    pass(&mut d, &mut p, "Notes", 0, 90);
    assert!(!there(&p) && !d.liquid().1.visible(), "nothing of her stays at the side");
}

/// Off in Settings, it is the app's finger like any other.
#[cfg(band_over_app)]
#[test]
fn a_swipe_in_from_the_right_edge_is_the_apps_where_the_owner_wants_it_so() {
    let ground = 0xfff3_f2ed;
    let (mut d, mut p) = phone(None);
    p.surface.fill(ground);
    let pass = |d: &mut Display, p: &mut Phone| {
        p.now += 16_700_000;
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.tail[4] = SIDE_APPS;
        m.put_text(b"Notes");
        call(d, p, m).arg
    };
    pass(&mut d, &mut p);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    finger(&mut d, &mut p, 712, 900, true);
    for x in (430..700).rev().step_by(14) {
        p.now += 16_700_000;
        assert_eq!(finger(&mut d, &mut p, x, 902, true), [(x, 902, true)]);
        assert_eq!(pass(&mut d, &mut p) & EV_AGENT_OPEN, 0);
    }
    assert!((0..W).step_by(3).all(|x| p.pixel(x, 902) == ground));
}

/// Once more from the right edge while she is there, or on her way: no second liquid. Over her own page the finger is hers from the first point to
/// the last; while the black is still on its way over the glass (let go, and her page not in front yet) it is nobody's, and the black goes on.
#[cfg(band_over_app)]
#[test]
fn a_second_swipe_from_the_right_edge_brings_no_second_liquid() {
    let (mut d, mut p) = agent_in_front(NO_EDGE);
    let mut got = finger(&mut d, &mut p, 712, 900, true);
    for x in (300..700).rev().step_by(20) {
        p.now += 16_700_000;
        got.extend(finger(&mut d, &mut p, x, 902, true));
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
        assert!(!d.liquid().1.body(), "at {x}");
    }
    got.extend(finger(&mut d, &mut p, 300, 902, false));
    // (a lift is where the finger was last seen)
    assert_eq!((got.len(), got[0], got[got.len() - 1]), (22, (712, 900, true), (319, 902, false)), "all of it is hers");
    assert_eq!(sync_titled(&mut d, &mut p, "AGENT", NO_EDGE).arg & EV_AGENT_OPEN, 0);

    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    pull_open(&mut d, &mut p, NO_EDGE);
    let mut was = d.liquid().1.tip();
    assert!(finger(&mut d, &mut p, 712, 1100, true).is_empty());
    for x in (420..700).rev().step_by(20) {
        p.now += 16_700_000;
        assert!(finger(&mut d, &mut p, x, 1100, true).is_empty(), "nobody's");
        assert_eq!(sync_island(&mut d, &mut p, NO_EDGE).arg & EV_AGENT_OPEN, 0);
        let is = d.liquid().1.tip();
        assert!(is > was, "it goes on: from {was} to {is}");
        was = is;
    }
}

/// (25 December, seen on the emulator) Home's first frame after the agent, while the title is still the agent's, is not the
/// agent's page: the liquid came in white over a light Home the next time, and the time stayed dark on the agent's black page.
#[cfg(band_over_app)]
#[test]
fn what_comes_after_the_agent_is_not_taken_for_its_page() {
    let (home, page) = (0xffff_ffff, 0xff00_0000);
    let (mut d, mut p) = phone(None);
    let pass = |d: &mut Display, p: &mut Phone, title: &[u8], n: usize| {
        (0..n).fold(0, |heard, _| {
            p.now += 16_700_000;
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(title);
            m.data[24..28].copy_from_slice(&((1u32 << 31) | 91 | 1 << 17 | 91 << 18).to_le_bytes());
            heard | call(d, p, m).arg
        })
    };
    let frame = |d: &mut Display, p: &mut Phone, ground: u32, whose: u8| {
        p.surface.fill(ground);
        let back = d.comp.back();
        p.surfaces[back.buf] = p.surface.clone();
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0);
        m.arg = W | H << 16;
        (m.data[0], m.data[3]) = (back.buf as u8, whose);
        call(d, p, m);
        if p.frame_wanted {
            assert!(d.comp.frame_done(p, false));
        }
    };
    let time = |p: &Phone, light: bool| {
        let (mut most, mut least) = (0, 255);
        for (x, y) in (44..104).flat_map(|x| (30..60).map(move |y| (x, y))) {
            let l = ui::luma(p.pixel(x, y));
            (most, least) = (most.max(l), least.min(l));
        }
        if light { most > 200 } else { least < 60 }
    };
    pass(&mut d, &mut p, b"AGENT", 2);
    frame(&mut d, &mut p, page, 1);
    pass(&mut d, &mut p, b"AGENT", 3);
    assert!(time(&p, true), "light on the agent's page");
    // Home again: its frame is there before Display is told so
    frame(&mut d, &mut p, home, 2);
    pass(&mut d, &mut p, b"Home", 60);
    assert!(time(&p, false), "dark on Home");
    finger(&mut d, &mut p, 712, 900, true);
    for x in (430..700).rev().step_by(14) {
        p.now += 16_700_000;
        finger(&mut d, &mut p, x, 902, true);
        pass(&mut d, &mut p, b"Home", 1);
    }
    assert_eq!(p.pixel(700, 902), page, "in the agent's own ground");
    finger(&mut d, &mut p, 430, 902, false);
    assert_eq!(pass(&mut d, &mut p, b"Home", 1) & EV_AGENT_OPEN, EV_AGENT_OPEN);
    frame(&mut d, &mut p, page, 1);
    pass(&mut d, &mut p, b"AGENT", 90);
    assert!((0..H).step_by(7).all(|y| p.pixel(360, y) == page || y < 80), "the page alone");
    assert!(time(&p, true), "and light again on it");
}

#[test]
fn on_the_handset_the_power_keys_droplet_comes_out_and_is_pulled_to_open_the_agent() {
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let tick = |d: &mut Display, p: &mut Phone, n: usize| {
        for _ in 0..n {
            p.now += 16_700_000;
            sync_island(d, p, [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
        }
    };
    // the agent is there: within half a second the droplet stands out of the edge at the key
    tick(&mut d, &mut p, 40);
    if let Ok(dir) = std::env::var("DUMP_ISLAND_DIR") {
        let (x0, y0) = (520u32, 440u32);
        let mut out = format!("P6\n200 320\n255\n").into_bytes();
        for y in y0..y0 + 320 {
            for x in x0..x0 + 200 {
                let px = p.pixel(x, y);
                out.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
        }
        std::fs::write(format!("{dir}/droplet.ppm"), out).unwrap();
    }
    assert_eq!(p.pixel(715, 595), 0xff00_0000, "black at the key");
    assert_eq!(p.pixel(690, 400), 0xfff3_f2ed, "the app above it (past the liquid edge)");
    assert_eq!(p.pixel(600, 595), 0xfff3_f2ed, "the app beside it");
    // a short pull goes back
    p.now += 100_000_000;
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..6 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 10, 595, true);
    }
    p.now += 200_000_000;
    finger(&mut d, &mut p, 662, 595, true);
    finger(&mut d, &mut p, 662, 595, false);
    let ev = sync_island(&mut d, &mut p, [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]).arg;
    assert_eq!(ev & EV_AGENT_OPEN, 0, "a short pull goes back");
    // a touch on it never reached the app
    tick(&mut d, &mut p, 30);
    // a long pull opens the agent's page
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..14 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 20, 595, true);
    }
    finger(&mut d, &mut p, 452, 595, false);
    let ev = sync_island(&mut d, &mut p, [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]).arg;
    assert_eq!(ev & EV_AGENT_OPEN, EV_AGENT_OPEN, "pulled in: the agent's page");
}

// ---- the motion audit of 3 December (display-agent-*): every movement one strong movement

#[test]
fn on_the_handset_a_flick_is_a_flick_after_days_of_uptime() {
    // display-agent-3: the gesture's clock counts from the press. As an f32 of nanoseconds
    // since boot it stepped 33 ms after four days, and a flick read as a slow pull
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.now = 4 * 86_400 * 1_000_000_000 + 123_456_789;
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
    }
    // three frames of 10 in (600 px/s), 30 in: far short of the line, a flick
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..=3 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 20, 595, true);
    }
    finger(&mut d, &mut p, 652, 595, false);
    let ev = sync_island(&mut d, &mut p, [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]).arg;
    assert_eq!(ev & EV_AGENT_OPEN, EV_AGENT_OPEN, "flicked in: the agent's page");
}

fn sync_titled(d: &mut Display, p: &mut Phone, title: &str, isle: [u8; 4]) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(title.as_bytes());
    m.tail[4] = VOICE_ACTIVE | AGENT_AT_SIDE;
    m.data[28..32].copy_from_slice(&isle);
    call(d, p, m)
}

#[test]
#[ignore = "the pour round the screen is off (server.rs POUR_ROUND, the owner 9 Dec night: the droplet alone)"]
fn on_the_handset_the_liquid_drains_back_and_leaves_nothing_behind() {
    // sent away, it drains back into the droplet over 1.4 s, the droplet goes, and every pixel
    // it stood on is given back
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xff13_1211);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..150 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, [0x3a, 0x38, 0x35, 1 << 3 | 0x40]);
    }
    let lit = |p: &Phone| (0..H).filter(|&y| [0u32, 6].iter().any(|&x| p.pixel(x, y) != 0xff13_1211)).count();
    assert!(lit(&p) > 1000, "round the screen");
    for _ in 0..150 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, [0x3a, 0x38, 0x35, 1 << 3]);
    }
    assert_eq!(lit(&p), 0, "nothing of it left");
}

#[test]
fn on_the_handset_the_closing_waits_for_the_app_under_it_to_hand_over_a_frame() {
    // display-agent-13: what is given back around the liquid comes from the app's surface,
    // which holds the agent's last frame until the app now in front hands one over
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let tick = |d: &mut Display, p: &mut Phone, title: &str, n: usize| {
        for _ in 0..n {
            p.now += 16_700_000;
            sync_titled(d, p, title, isle);
        }
    };
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    tick(&mut d, &mut p, "Home", 40);
    // the agent's page in front
    tick(&mut d, &mut p, "AGENT", 1);
    p.surface.fill(0xff20_2020);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    tick(&mut d, &mut p, "AGENT", 30);
    assert_eq!(p.pixel(100, 1200), 0xff20_2020, "the agent's page");
    // it leaves: Home is in front but has drawn nothing yet. Her page sinks into the liquid, and that uncovers nothing (never
    // her stale page given back around a liquid running in; the corners are what it leaves first)
    let corner = (4, H - 4);
    for k in 0..12 {
        tick(&mut d, &mut p, "Home", 1);
        assert_eq!(p.pixel(corner.0, corner.1), 0xff20_2020, "{k}: no frame of Home's yet");
    }
    // Home's frame: it runs back from this instant, and Home is what it gives back
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    tick(&mut d, &mut p, "Home", 8);
    assert_eq!(p.pixel(corner.0, corner.1), 0xfff3_f2ed, "Home, where the liquid has left");
    tick(&mut d, &mut p, "Home", 30);
    // without a frame it waits a quarter of a second at most
    tick(&mut d, &mut p, "AGENT", 2);
    p.surface.fill(0xff20_2020);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    tick(&mut d, &mut p, "AGENT", 30);
    tick(&mut d, &mut p, "Home", 15);
    assert!(d.liquid().1.body());
    tick(&mut d, &mut p, "Home", 30);
    assert!(!d.liquid().1.body(), "it ran in all the same");
}

/// (25 Dec) The agent's page came out of the top edge, or out of its key on Home, and the runtime takes it back there (AGENT_OWN_WAY,
/// runtime/open/places.rs): the liquid at the right side does not come for it, and what the runtime draws is seen as it is. It is the page
/// in front that says so, each time anew: out of the right side it runs back there.
#[test]
fn a_page_that_goes_back_by_itself_has_no_liquid_come_for_it() {
    if !cfg!(band_over_app) {
        return;
    }
    let (page, home) = (0xff00_0000, 0xfff3_f2ed);
    let (mut d, mut p) = phone(None);
    let tick = |d: &mut Display, p: &mut Phone, title: &str, own: bool| {
        p.now += 16_700_000;
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(title.as_bytes());
        m.tail[4] = if own { AGENT_OWN_WAY } else { 0 };
        m.data[28..32].copy_from_slice(&[0xd8, 0xd7, 0xd0, 1 << 3 | 0x40]);
        call(d, p, m);
    };
    // how many pixels under the band are not the runtime's, once Home is in front and `rows` of the page are left on the glass
    let leave = |d: &mut Display, p: &mut Phone, own: bool| -> Vec<usize> {
        p.surface.fill(home);
        show(d, p, Rect::new(0, 0, W, H));
        (0..10).for_each(|_| tick(d, p, "Home", false));
        tick(d, p, "AGENT", own);
        p.surface.fill(page);
        show(d, p, Rect::new(0, 0, W, H));
        (0..30).for_each(|_| tick(d, p, "AGENT", own));
        assert_eq!(p.pixel(700, 1200), page, "the agent's page");
        [1400, 1000, 600, 300, 100, 0, 0, 0]
            .iter()
            .map(|rows| {
                p.surface[..(rows * W) as usize].fill(page);
                p.surface[(rows * W) as usize..].fill(home);
                show(d, p, Rect::new(0, 0, W, H));
                tick(d, p, "Home", false);
                (BAND_H * W..H * W).filter(|i| p.pixel(i % W, i / W) != p.surface[*i as usize]).count()
            })
            .collect()
    };
    for turn in 0..2 {
        assert_eq!(leave(&mut d, &mut p, true), [0; 8], "{turn}: nothing over the runtime's frames");
        let liquid = leave(&mut d, &mut p, false);
        assert!(liquid.iter().filter(|n| **n > 2000).count() >= 3, "{turn}: out of the right side it runs back there: {liquid:?}");
        (0..60).for_each(|_| tick(&mut d, &mut p, "Home", false));
    }
}

#[test]
fn on_the_handset_the_pour_is_printed_once_a_panel_frame() {
    // display-agent-11: every request settles the droplet; while it pours it is printed at most
    // once in a panel frame, not at each
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, isle);
    }
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..14 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 20, 595, true);
    }
    finger(&mut d, &mut p, 452, 595, false);
    // (below the band and the edge, which are printed on their own)
    let below = |p: &Phone| p.screen[(300 * W) as usize..(H * W) as usize].to_vec();
    p.now += 16_700_000;
    sync_island(&mut d, &mut p, isle);
    let a = below(&p);
    p.now += 4_000_000;
    sync_island(&mut d, &mut p, isle);
    assert!(a == below(&p), "not printed twice in one panel frame");
    // and the print held back is made as soon as it may be (15 ms after the last), not on the
    // timer's next 16 ms from this pass (prints 20 ms apart)
    let next = d.next_tick_ms(p.now, true).unwrap();
    assert!(next <= 11, "the held print is due in {next} ms");
    p.now += 12_700_000;
    sync_island(&mut d, &mut p, isle);
    assert!(a != below(&p), "printed again on the next");
}

#[test]
fn on_the_handset_the_band_printed_between_two_pour_frames_keeps_the_pour_over_it() {
    // review of display-agent-11: the band (and the edge) is printed at every pass while the
    // edge is on, its rows given back from the app's surface. The pour over them is printed at
    // most once a panel frame: the band's own print must lay the liquid over its rows again, or
    // the app shows through the top of the pour until the next frame
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, isle);
    }
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..14 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 20, 595, true);
    }
    finger(&mut d, &mut p, 452, 595, false);
    // the pour fills the screen, the band's rows with it
    for _ in 0..30 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, isle);
    }
    assert!(p.pixel(20, 1200) != 0xfff3_f2ed, "pouring, the screen nearly filled");
    let app = |p: &Phone| (BAND_H..128).filter(|&y| p.pixel(300, y) == 0xfff3_f2ed).count();
    assert_eq!(app(&p), 0, "poured over the band's rows");
    // a pass 4 ms later: the band is printed, the pour is not (once a panel frame)
    p.now += 4_000_000;
    sync_island(&mut d, &mut p, isle);
    assert_eq!(app(&p), 0, "the app never shows through the top of the pour");
}

#[test]
fn on_the_handset_what_a_release_starts_begins_at_the_lift() {
    // display-agent-14: the pour starts at the finger's lift, not at the last pass before it
    // (the time between, up to 50 ms, was given to its first frame)
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, isle);
    }
    // a flick, 20 in a frame (1200 px/s), 60 in; let go 40 ms after the last move
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..=3 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 40, 595, true);
    }
    p.now += 40_000_000;
    finger(&mut d, &mut p, 592, 595, false);
    let ev = sync_island(&mut d, &mut p, isle).arg;
    assert_eq!(ev & EV_AGENT_OPEN, EV_AGENT_OPEN, "flicked open");
    // the liquid stood 75 in, and a little more, as the finger is carried on to the refresh: at the lift it is still about
    // there, a picture further on, not 40 ms on into its pour
    assert!(p.pixel(720 - 140, 595) != 0xfff3_f2ed, "the liquid, 70 in");
    assert_eq!(p.pixel(720 - 250, 595), 0xfff3_f2ed, "the app, 125 in: the pour has only begun");
}

#[test]
fn display_leaves_room_for_its_rendering_stack_frames() {
    // Display lives on the service's guarded stack (supervisor.c).
    // Keep the object small so nested rendering calls have room.
    let size = core::mem::size_of::<Display>();
    eprintln!("Display: {size} bytes");
    assert!(size < 3 * 1024, "Display takes {size} bytes of its service stack");
}

/// Pictures of the droplet and the agent's edge as Display draws them, for people to look at
/// (not a check): `FILM_DIR=dir`, run with `--ignored film_`.
#[test]
#[ignore]
fn film_of_the_droplet_and_the_edge() {
    let Ok(dir) = std::env::var("FILM_DIR") else { return };
    if !cfg!(band_over_app) {
        return;
    }
    let dump = |p: &Phone, name: &str, x0: u32, y0: u32, w: u32, h: u32| {
        let mut out = format!("P6\n{w} {h}\n255\n").into_bytes();
        for y in y0..y0 + h {
            for x in x0..x0 + w {
                let px = p.pixel(x, y);
                out.extend([(px >> 16) as u8, (px >> 8) as u8, px as u8]);
            }
        }
        std::fs::write(format!("{dir}/{name}.ppm"), out).unwrap();
    };
    // the droplet over Home's ivory: appearing, pulled, let go to open the agent
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let mut frame = 0;
    let tick = |d: &mut Display, p: &mut Phone, n: usize| {
        for _ in 0..n {
            p.now += 16_700_000;
            sync_island(d, p, isle);
        }
    };
    for (n, name) in [(3, "a-appears-50ms"), (3, "b-100ms"), (6, "c-200ms"), (30, "d-rest")] {
        tick(&mut d, &mut p, n);
        dump(&p, &format!("droplet-{name}"), 440, 400, 280, 400);
        frame += 1;
    }
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..=12 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 12, 595, true);
        if k == 4 || k == 8 || k == 12 {
            dump(&p, &format!("droplet-e-pull-{}", k * 12 / 2), 440, 400, 280, 400);
        }
    }
    // on past the line (96 logical) and let go: the agent's screen
    for k in 13..=20 {
        p.now += 16_700_000;
        finger(&mut d, &mut p, 712 - k * 12, 595, true);
    }
    dump(&p, "droplet-e-pull-120", 0, 0, W, H);
    finger(&mut d, &mut p, 472, 595, false);
    for (n, name) in [(2, "f-open-33ms"), (3, "g-83ms"), (6, "h-183ms")] {
        tick(&mut d, &mut p, n);
        dump(&p, &format!("droplet-{name}"), 0, 0, W, H);
    }
    let _ = frame;
    // round 4: the band as the reference prints it (8:14, Wi-Fi, the battery at 91), on the
    // light ground and a dark one; and the pour with the edge over it
    for (ground, gname) in [(0xffe0_dfd8_u32, "light"), (0xff1f_1d1c, "dark")] {
        let (_d, p) = band_over(ground, 8 * 60 + 14, 91);
        dump(&p, &format!("band-{gname}"), 0, 0, W, 72);
        let (_d, p) = band_over(ground, 19 * 60 + 1, 91);
        dump(&p, &format!("band-{gname}-1901"), 0, 0, W, 72);
    }
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    pull_open(&mut d, &mut p, EDGE);
    for (n, name) in [(3, "a"), (4, "b"), (8, "c")] {
        for _ in 0..n {
            p.now += 16_700_000;
            sync_island(&mut d, &mut p, EDGE);
        }
        dump(&p, &format!("pour-edge-{name}"), 0, 0, W, H);
    }
    // the edge, listening, two rows and three, on a light and a dark app
    for (ground, gname) in [(0xfff3_f2ed_u32, "light"), (0xff1e_1e1d, "dark")] {
        for (bit, rows) in [(0u8, "two"), (0x80, "three")] {
            for (phase, pname) in [(0u8, "listening"), (1, "thinking")] {
                let (mut d, mut p) = phone(None);
                p.surface.fill(ground);
                show(&mut d, &mut p, Rect::new(0, 0, W, H));
                for _ in 0..70 {
                    p.now += 16_700_000;
                    let _ = d.next_tick_ms(p.now, false);
                    sync_island(&mut d, &mut p, [0x3a, 0x38, 0x35, 1 << 3 | 0x40 | bit | phase]);
                }
                dump(&p, &format!("edge-{gname}-{rows}-{pname}"), 0, 0, W, 128);
            }
        }
    }
}

// ---- display-agent-5: the agent's screen left from the bottom edge is a tracked gesture
// (os/agent.js `lip`): while the finger drags the screen IS the liquid's outline at
// p = clamp(1 + dy / span, 0.02, 1.02); let go, it closes from there at the hand's speed or goes
// back to 1 on the sheet spring with it

/// The liquid is there at this pixel: black, or on its way to her page's ground (`AGENT_PAGE`), which it is where it takes all of the glass.
fn liquid_at(p: &Phone, x: u32, y: u32) -> bool {
    let c = p.pixel(x, y);
    ui::luma(c) <= ui::luma(AGENT_PAGE) && c >> 24 == 0xff
}

fn lip(d: &mut Display, p: &mut Phone, value: u32, x: f32, under: bool) -> Message {
    let mut m = Message::new(EXECUTE, SCREEN_LIP, value);
    m.arg = x.to_bits();
    m.data[0] = under as u8;
    // (printed at once: the checks read the screen right after)
    m.data[1] = 1;
    call(d, p, m)
}

/// The agent's page in the tests: its ground, and a block of its content (text, a plate) on it.
const AGENT_PAGE: u32 = 0xff20_2020;
const AGENT_TEXT: u32 = 0xffe8_e6e0;
const TEXT_AT: (u32, u32) = (300, 350);

fn agent_page(p: &mut Phone) {
    p.surface.fill(AGENT_PAGE);
    for y in 300..400 {
        p.surface[(y * W + 200) as usize..(y * W + 500) as usize].fill(AGENT_TEXT);
    }
}

/// A phone with Home's frame, then the agent's page in front (its liquid gone).
fn agent_in_front(isle: [u8; 4]) -> (Display, Phone) {
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for title in ["Home"; 40].iter().chain(["AGENT"; 1].iter()) {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, title, isle);
    }
    agent_page(&mut p);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..30 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", isle);
    }
    (d, p)
}

#[test]
fn the_lip_is_refused_where_there_is_no_agents_screen_to_hold() {
    let (mut d, mut p) = phone(None);
    // no band over the app (or not the agent's page in front): no liquid to draw it with
    assert_eq!(lip(&mut d, &mut p, LIP_HOLD, 0.0, false).op, DENIED);
    assert_eq!(lip(&mut d, &mut p, LIP_CLOSE, -1.0, true).op, DENIED);
    assert_eq!(lip(&mut d, &mut p, LIP_HOLD, f32::NAN, false).op, INVALID);
    assert_eq!(lip(&mut d, &mut p, 9, 0.0, false).op, INVALID);
    if !cfg!(band_over_app) {
        return;
    }
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let (mut d, mut p) = agent_in_front(isle);
    // let go without a hold: nothing to let go of
    assert_eq!(lip(&mut d, &mut p, LIP_BACK, 0.0, false).op, DENIED);
    assert_eq!(lip(&mut d, &mut p, LIP_HOLD, 0.0, false).op, OK);
}

#[test]
fn on_the_handset_the_agents_screen_follows_a_finger_from_the_bottom_edge_and_closes_from_there() {
    if !cfg!(band_over_app) {
        return;
    }
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    // (round 4: the outline is the agent's screen itself, its page's own ground, not the tone the
    // agent tells for its island: a light grey over a dark page flashed)
    let tone = AGENT_PAGE;
    let (mut d, mut p) = agent_in_front(isle);
    assert_eq!(p.pixel(100, 1200), AGENT_PAGE, "the agent's page");
    // taken from the bottom edge: p is 1 and the page is whole
    let r = lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    assert_eq!((r.op, f32::from_bits(r.arg)), (OK, 1.0));
    assert_eq!(p.pixel(TEXT_AT.0, TEXT_AT.1), AGENT_TEXT, "the page whole under the finger");
    // drawn up a little: the outline (all of the screen) with the page seen through it
    let r = lip(&mut d, &mut p, LIP_HOLD, -0.06, false);
    assert!((f32::from_bits(r.arg) - 0.94).abs() < 1e-6);
    let c = p.pixel(TEXT_AT.0, TEXT_AT.1);
    assert!(c != AGENT_TEXT && c != tone, "the page's content seen through its ground: {c:08x}");
    assert_eq!(p.pixel(100, 1200), AGENT_PAGE, "its ground is its ground");
    // on past 0.88: the tone alone; the runtime then puts Home's frame in the surface, which is
    // seen only where the outline has drawn in
    let r = lip(&mut d, &mut p, LIP_HOLD, -0.3, false);
    assert!((f32::from_bits(r.arg) - 0.7).abs() < 1e-6);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    // (at 0.7 of its way it reaches the far side still, but not its corners)
    let y = H - 20;
    let edge = W - (d.liquid().1.reach_at((y as f32 + 0.5) / 2.0) * 2.0) as u32;
    assert!((120..220).contains(&edge), "{edge}");
    assert!(liquid_at(&p, 600, 1200) && liquid_at(&p, edge + 2, y), "inside the outline at 0.7");
    assert_eq!(p.pixel(edge - 3, y), 0xfff3_f2ed, "Home beside it");
    // held still: nothing moves while the band and the frames go on
    for _ in 0..5 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", isle);
    }
    assert!(liquid_at(&p, edge + 2, y) && p.pixel(edge - 3, y) == 0xfff3_f2ed);
    // let go, thrown up: it closes from 0.7 at once (the surface holds Home already)
    assert_eq!(lip(&mut d, &mut p, LIP_CLOSE, -3.0, true).op, OK);
    for _ in 0..6 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", isle);
    }
    assert_eq!(p.pixel(300, 1200), 0xfff3_f2ed, "run back from where the finger left it");
    // only now does the runtime hand over to Home: the closing goes on, not begun again
    p.now += 16_700_000;
    sync_titled(&mut d, &mut p, "Home", isle);
    assert_eq!(p.pixel(300, 1200), 0xfff3_f2ed, "not begun again from the whole screen");
    for _ in 0..30 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "Home", isle);
    }
    // the liquid at rest beside the key again (the agent is there)
    assert_eq!(p.pixel(715, 595), 0xff00_0000, "the liquid at rest");
    assert_eq!(p.pixel(600, 1200), 0xfff3_f2ed);
}

#[test]
fn on_the_handset_a_screen_let_go_short_goes_back_and_the_agent_stays() {
    if !cfg!(band_over_app) {
        return;
    }
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let (mut d, mut p) = agent_in_front(isle);
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    lip(&mut d, &mut p, LIP_HOLD, -0.2, false);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert!(liquid_at(&p, 100, 1200), "inside the outline at 0.8");
    // let go short: the runtime puts the agent's page back in the surface first, then lets go
    agent_page(&mut p);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert!(liquid_at(&p, TEXT_AT.0, TEXT_AT.1), "the liquid over it still: no page shows bare");
    assert_eq!(lip(&mut d, &mut p, LIP_BACK, 0.5, true).op, OK);
    let mut events = 0;
    for _ in 0..50 {
        p.now += 16_700_000;
        events |= sync_titled(&mut d, &mut p, "AGENT", isle).arg;
    }
    assert_eq!(p.pixel(TEXT_AT.0, TEXT_AT.1), AGENT_TEXT, "the page whole again");
    assert_eq!(p.pixel(715, 595), AGENT_PAGE, "and no liquid at the key: the page is in front");
    assert_eq!(events & (EV_AGENT_OPEN | EV_AGENT_AWAY | EV_HOME), 0, "nothing for the runtime to do");
}

#[test]
fn on_the_handset_the_agent_leaving_while_held_closes_from_where_it_stands() {
    // the power key pressed twice (or the agent going) while a finger holds the screen: it runs
    // back from the finger's p, not from the whole screen
    if !cfg!(band_over_app) {
        return;
    }
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let (mut d, mut p) = agent_in_front(isle);
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    lip(&mut d, &mut p, LIP_HOLD, -0.4, false);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    p.now += 16_700_000;
    sync_titled(&mut d, &mut p, "Home", isle);
    assert_eq!(p.pixel(100, 1200), 0xfff3_f2ed, "from 0.6, not from the whole screen");
    assert!(liquid_at(&p, 700, 1200));
    // a hold that comes after it has gone is refused
    assert_eq!(lip(&mut d, &mut p, LIP_HOLD, -0.4, false).op, DENIED);
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "Home", isle);
    }
    assert_eq!(p.pixel(600, 1200), 0xfff3_f2ed);
    assert_eq!(p.pixel(715, 595), 0xff00_0000, "the liquid at rest");
}

#[test]
fn on_the_handset_a_fingers_every_move_on_the_agents_screen_is_printed_once_a_panel_frame() {
    // the touch controller reports about 250 moves a second: the outline (most of the screen)
    // is printed once a panel frame, the latest p, unless the runtime asks for it at once
    if !cfg!(band_over_app) {
        return;
    }
    let isle = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
    let (mut d, mut p) = agent_in_front(isle);
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    lip(&mut d, &mut p, LIP_HOLD, -0.4, false);
    p.surface.fill(0xfff3_f2ed);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert!(liquid_at(&p, 300, 1200));
    // two moves 4 ms apart, not asked at once: the first frame's print waits
    let hold = |d: &mut Display, p: &mut Phone, x: f32| {
        let mut m = Message::new(EXECUTE, SCREEN_LIP, LIP_HOLD);
        m.arg = x.to_bits();
        d.call(p, OPEN, m)
    };
    p.now += 4_000_000;
    assert_eq!(f32::from_bits(hold(&mut d, &mut p, -0.7).arg), 0.3);
    p.now += 4_000_000;
    assert_eq!(f32::from_bits(hold(&mut d, &mut p, -0.75).arg), 0.25);
    assert!(liquid_at(&p, 300, 1200) && liquid_at(&p, 300, 700), "not printed at each move");
    // Display's own pass when the frame is up prints the latest
    let wait = d.next_tick_ms(p.now, false).unwrap();
    assert!(wait <= 8, "{wait}");
    p.now += wait as u64 * 1_000_000;
    d.tick(&mut p);
    assert_eq!(p.pixel(300, 700), 0xfff3_f2ed, "the outline at 0.25");
    assert!(liquid_at(&p, 700, 700));
}

// ---- round 4: the band and the liquid printed once a frame, in one pass, never the app bare under
// the liquid (diag-agent 4-10, 12 and MISSED; diag-look 1, 5; diag-swipe-recognition 9 and the lip)

const HOME: u32 = 0xfff3_f2ed;
/// The agent there, the edge its form (bit 6) or not, in the tone it tells for its island.
const EDGE: [u8; 4] = [0xd8, 0xd7, 0xd0, 1 << 3 | 0x40];
const NO_EDGE: [u8; 4] = [0xd8, 0xd7, 0xd0, 1 << 3];

/// Home's frame and the agent there (its liquid out and at rest beside the key).
fn home_with_liquid(isle: [u8; 4], cached: bool) -> (Display, Phone) {
    let (mut d, mut p) = phone(None);
    p.cached = cached;
    p.surface.fill(HOME);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, isle);
    }
    (d, p)
}

/// Pulled in past its line and let go: its screen pours out.
fn pull_open(d: &mut Display, p: &mut Phone, isle: [u8; 4]) {
    finger(d, p, 712, 595, true);
    for k in 1..14 {
        p.now += 16_700_000;
        finger(d, p, 712 - k * 20, 595, true);
    }
    finger(d, p, 452, 595, false);
    assert_eq!(sync_island(d, p, isle).arg & EV_AGENT_OPEN, EV_AGENT_OPEN);
}

#[test]
fn round4_the_liquid_at_rest_is_never_given_back_bare_while_the_app_under_it_draws() {
    // agent-4: the composition copied the liquid's rows bare and the liquid was painted back
    // only after the band: the panel showed the app without it (the flash). Watched at every
    // call to the board: never the app's colour where the liquid stands
    if !cfg!(band_over_app) {
        return;
    }
    // (on a board that does not let Display read the surface, each row is still copied into
    // scanout and painted over there: a row bare for the moment between, as before; the screens
    // come out the same, `round4_both_ways_print_the_same`)
    for cached in [true] {
        let (mut d, mut p) = home_with_liquid(NO_EDGE, cached);
        assert_eq!(p.pixel(712, 595), 0xff00_0000, "the liquid at rest");
        p.watch = vec![(712, 595, HOME), (712, 595, 0xffff_ffff), (705, 590, HOME), (705, 590, 0xffff_ffff)];
        let mut last = HOME;
        for k in 0..120 {
            last = if k % 2 == 0 { 0xffff_ffff } else { HOME };
            p.surface.fill(last);
            p.now += 8_300_000;
            show(&mut d, &mut p, Rect::new(0, 0, W, H));
            p.now += 8_300_000;
            sync_island(&mut d, &mut p, NO_EDGE);
        }
        assert!(p.caught.is_empty(), "the app shown bare where the liquid stands (cached {cached}): {:?}", &p.caught[..p.caught.len().min(5)]);
        assert_eq!(p.pixel(600, 595), last, "beside it the app's own new frame");
        assert_eq!(p.pixel(712, 595), 0xff00_0000);
    }
}

#[test]
fn round4_the_band_is_printed_once_a_panel_frame_whatever_calls_come() {
    // agent-5: with the voice live the band was given back and printed again at every call (a
    // touch poll every 4 ms): 18 to 32 strips a call
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    p.band_rows_put = 0;
    let start = p.now;
    for _ in 0..60 {
        p.now += 4_000_000;
        finger(&mut d, &mut p, 0, 0, false);
    }
    let frames = ((p.now - start) / 16_666_667 + 1) as u64;
    // (the liquid round the screen: of the top 128 rows the corners' 48 whole, the rest at its
    // two sides, 208 writes a print)
    assert!(p.band_rows_put <= frames * 208, "{} band rows written over {frames} frames", p.band_rows_put);
    // (the liquid is no longer poured round the screen since 9 Dec, night: POUR_ROUND; nothing moves
    // there every frame, so only the most is checked)
}

/// The first column from x 260 on that is not Home's, on row y (the pour's inner edge; the
/// agent's dots stand left of 260 and, at the right, inside the pour).
fn inner_edge(p: &Phone, y: u32) -> u32 {
    (260..W).find(|&x| p.pixel(x, y) != HOME).unwrap_or(W)
}

#[test]
fn round4_no_break_at_the_band_row_while_it_pours() {
    // agent-6: the band's print (every pass) painted the liquid's newest state over the band's
    // rows while the rest waited for the 15 ms gate: the outline broke at row 128 by 26-61 px
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    pull_open(&mut d, &mut p, EDGE);
    for k in 0..24 {
        p.now += if k % 2 == 0 { 16_700_000 } else { 5_000_000 };
        sync_island(&mut d, &mut p, EDGE);
        let x: Vec<i64> = (125..132).map(|y| inner_edge(&p, y) as i64).collect();
        if x.iter().all(|&v| v == W as i64) || x.iter().all(|&v| v == 260) {
            continue;
        }
        // (rows 125..131: the step at 127 -> 128 no larger than its neighbours')
        let at = (x[2] - x[3]).abs();
        let around = (x[1] - x[2]).abs().max((x[3] - x[4]).abs());
        assert!(at <= around + 3, "pass {k}: the outline breaks at the band's last row: {x:?}");
    }
}

#[test]
fn round4_a_pour_whose_page_never_comes_still_fades() {
    // the page fades in only once it is handed over; a runtime that says the agent is in front
    // and never hands a frame over must not leave the screen poured over for good
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    pull_open(&mut d, &mut p, NO_EDGE);
    for _ in 0..20 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, NO_EDGE);
    }
    let pour = p.pixel(20, 1200);
    assert_ne!(pour, HOME, "poured");
    // in front, no frame: still poured a moment on
    for _ in 0..6 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
    }
    assert_eq!(p.pixel(20, 1200), pour, "waiting for the page");
    // a quarter second on it fades in whatever the surface holds, and frames show again
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
    }
    assert_eq!(p.pixel(20, 1200), HOME, "faded in: the surface's last frame");
    p.surface.fill(0xff30_3030);
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK, "the screen is the app's again");
    assert_eq!(p.pixel(20, 1200), 0xff30_3030);
}

#[test]
fn round4_the_band_rows_keep_home_while_it_pours() {
    // agent-7: the agent's page handed over while it poured was given back on the band's rows (a
    // dark bar over Home for about 83 ms)
    if !cfg!(band_over_app) {
        return;
    }
    let page = 0xff20_4060;
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    pull_open(&mut d, &mut p, NO_EDGE);
    p.now += 16_700_000;
    sync_island(&mut d, &mut p, NO_EDGE);
    // the runtime hands the page over (its title still Home's)
    p.surface.fill(page);
    show_only(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..12 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, NO_EDGE);
        for (x, y) in [(300, 8), (300, 60), (60, 100), (300, 200)] {
            assert_ne!(p.pixel(x, y), page, "the agent's page bare at {x},{y} while it pours");
        }
    }
}

#[test]
fn round4_the_liquid_edge_is_gone_under_the_pour() {
    // the agent's own screen has no liquid round it (the owner, 8 December: "the keyboard
    // scooping around the edge should no longer be the case"): the pour covers it and it is gone
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    pull_open(&mut d, &mut p, EDGE);
    for _ in 0..20 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, EDGE);
    }
    assert_ne!(p.pixel(200, 100), HOME, "poured over the top corner");
    assert!(!d.edge_visible());
}

#[test]
fn round4_prints_never_read_scanout_where_display_may_read_the_surface() {
    // agent-8: scanout is device memory on the Moto G Play: the outline's prints read back every
    // pixel they mixed (1.15 M reads a print). Composed in Display's own memory, they read none
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = agent_in_front(EDGE);
    for x in [0.0f32, -0.03, -0.12, -0.3, -0.6] {
        let before = p.scanout_calls;
        assert_eq!(lip(&mut d, &mut p, LIP_HOLD, x, false).op, OK);
        // (a print touches scanout's tail: the viewer's dirty record and the frame budget)
        assert!(p.scanout_calls - before <= 4, "the outline at {}: {} reads of scanout", 1.0 + x, p.scanout_calls - before);
    }
    // a print that changes nothing writes nothing: held still at the whole page
    let (mut d, mut p) = agent_in_front(EDGE);
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    let px = p.put_px;
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    assert!(p.put_px - px <= 128 * W as u64, "only the band's rows (the edge moves): {} px", p.put_px - px);
}

#[test]
fn round4_a_pour_that_has_filled_the_screen_writes_nothing() {
    // agent-8 (c): once the pour covers every row in its colour, a frame of it wrote 1,152,000
    // stores of an unchanged tone
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    pull_open(&mut d, &mut p, NO_EDGE);
    let mut frames = Vec::new();
    for _ in 0..40 {
        p.now += 16_700_000;
        let px = p.put_px;
        sync_island(&mut d, &mut p, NO_EDGE);
        frames.push(p.put_px - px);
    }
    assert!(p.pixel(20, 1200) != HOME && p.pixel(20, 20) != HOME, "poured");
    assert!(frames[30..].iter().all(|&n| n == 0), "a filled pour writes nothing: {frames:?}");
    // and while it grows, only what it grew by (and its colour's last change, a quarter in)
    assert!(frames[12..30].iter().all(|&n| n < 200_000), "{frames:?}");
}

#[test]
fn round4_the_pour_is_the_agents_own_ground_once_seen() {
    // diag-agent MISSED (the biggest): the pour, the outline and the closing were drawn in the
    // island's tone (a light grey) over a dark page. Once Display has seen the page, its ground
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = agent_in_front(NO_EDGE);
    // the agent leaves; Home in front, the liquid back at rest beside the key
    p.surface.fill(HOME);
    for _ in 0..3 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "Home", NO_EDGE);
    }
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..60 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "Home", NO_EDGE);
    }
    assert_eq!(p.pixel(712, 595), 0xff00_0000, "the liquid at rest");
    pull_open(&mut d, &mut p, NO_EDGE);
    for _ in 0..34 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, NO_EDGE);
    }
    assert_eq!(p.pixel(20, 1200), AGENT_PAGE, "all of the glass, in her page's own ground");
    // the closing too: the page in front, then left with its key
    for _ in 0..3 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
    }
    agent_page(&mut p);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    for _ in 0..30 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
    }
    assert_eq!(p.pixel(TEXT_AT.0, TEXT_AT.1), AGENT_TEXT, "the page whole");
    p.now += 16_700_000;
    sync_titled(&mut d, &mut p, "Home", NO_EDGE);
    p.surface.fill(HOME);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let c = p.pixel(20, 1200);
    assert!(c == AGENT_PAGE || c == HOME, "the closing in the page's ground, never a light grey: {c:08x}");
}

#[test]
fn round4_the_first_pour_never_floods_the_screen_light() {
    // the first time after a start Display has not seen the agent's page: the pour was the tone
    // the agent tells, its island's light grey, a flood of it over Home and then a dark page
    // crossfading in. Now it stays the liquid's black until the page fades in over it
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    pull_open(&mut d, &mut p, NO_EDGE);
    let luma = |c: u32| (((c >> 16) & 255) * 3 + ((c >> 8) & 255) * 6 + (c & 255)) / 10;
    let mut covered = 0;
    for k in 0..40 {
        if k == 4 {
            // the runtime brings the agent's page
            agent_page(&mut p);
            sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
            show(&mut d, &mut p, Rect::new(0, 0, W, H));
        }
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, if k >= 4 { "AGENT" } else { "Home" }, NO_EDGE);
        for (x, y) in [(20u32, 1200u32), (360, 800), (600, 300)] {
            let c = p.pixel(x, y);
            if c != HOME {
                covered += 1;
                assert!(luma(c) <= luma(AGENT_PAGE) + 2, "pass {k}: {c:08x} at {x},{y}, lighter than the page and the liquid");
            }
        }
    }
    assert!(covered > 60, "poured: {covered}");
    assert_eq!(p.pixel(20, 1200), AGENT_PAGE, "the page in the end");
}

#[test]
fn round4_the_pages_ground_is_never_read_from_the_app_under_a_lip() {
    // held from the bottom edge, the runtime puts Home's frame in the surface while the agent's
    // title still stands: read then, Home's ground became the agent's, and the next pour came out
    // in Home's colour (a light flood over a dark page, the flash this round takes away)
    if !cfg!(band_over_app) {
        return;
    }
    let (mut d, mut p) = agent_in_front(NO_EDGE);
    lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
    lip(&mut d, &mut p, LIP_HOLD, -0.3, false);
    p.surface.fill(HOME);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    assert!(liquid_at(&p, 600, 1200), "inside the outline at 0.7, never Home's ground");
    // let go, thrown up: it closes, and Home comes to the front
    assert_eq!(lip(&mut d, &mut p, LIP_CLOSE, -3.0, true).op, OK);
    for _ in 0..6 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "AGENT", NO_EDGE);
    }
    for _ in 0..40 {
        p.now += 16_700_000;
        sync_titled(&mut d, &mut p, "Home", NO_EDGE);
    }
    assert_eq!(p.pixel(712, 595), 0xff00_0000, "the liquid at rest");
    // opened again: it pours out in the page's own ground, not Home's
    pull_open(&mut d, &mut p, NO_EDGE);
    for _ in 0..34 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, NO_EDGE);
    }
    assert_eq!(p.pixel(20, 1200), AGENT_PAGE, "poured in the agent's ground");
}

#[test]
fn round4_with_the_beam_every_print_reaches_the_panel_in_one_frame() {
    // agent-9: nothing was timed to the panel: prints at about 66.7 Hz, every touch report
    // printing while held, a print straddling the beam (a seam between two states). With the scan
    // line (Board::scan_line) a print waits until the beam is clear of its rows: each one reaches
    // the panel whole, in one frame; and at most one a frame however fast the finger reports
    if !cfg!(band_over_app) {
        return;
    }
    let (frames, seams, per_frame) = beam_run(LINES, 3.0, false);
    assert!(frames > 60, "{frames} frames");
    assert!(seams.is_empty(), "prints that reached the panel over two frames (frame, row, call): {:?}", &seams[..seams.len().min(8)]);
    assert!(per_frame.iter().all(|&n| n <= 2), "prints a frame: {per_frame:?}");
}

/// The liquid at rest, held and drawn in at 250 reports a second, let go to pour and (`fade`) the
/// agent's page faded in over it, on a panel of `lines` lines a frame whose writes cost `px_ns` a
/// pixel, Display's passes as its timer brings them: the frames scanned, the seams (a print
/// whose rows reached the panel over two frames: frame, row, call) and the prints each frame.
fn beam_run(lines: u32, px_ns: f64, fade: bool) -> (usize, Vec<(usize, usize, u32)>, Vec<usize>) {
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    p.with_panel(px_ns, HOME);
    p.panel.as_mut().unwrap().lines = lines;
    for _ in 0..20 {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, EDGE);
    }
    finger(&mut d, &mut p, 712, 595, true);
    for k in 1..60 {
        p.now += 4_000_000;
        finger(&mut d, &mut p, 712 - k * 5, 595, true);
    }
    finger(&mut d, &mut p, 412, 595, false);
    for k in 0..240 {
        if fade && k == 40 {
            // the runtime brings the agent's page: told in front, its frame handed over
            p.now += 2_000_000;
            sync_island(&mut d, &mut p, EDGE);
            agent_page(&mut p);
            sync_titled(&mut d, &mut p, "AGENT", EDGE);
            show(&mut d, &mut p, Rect::new(0, 0, W, H));
        }
        // Display's own passes, as its timer would bring them
        let ms = d.next_tick_ms(p.now, true).unwrap_or(16).max(1);
        p.now += ms as u64 * 1_000_000;
        p.gen += 1;
        d.tick(&mut p);
        p.at_call();
    }
    let frames = &p.panel.as_ref().unwrap().frames;
    // the frame each row's print first reached the panel in: two neighbouring rows of one print
    // reaching it in different frames is a seam (the print straddled the beam). (The band's rows
    // and the liquid's, far apart, may go each when the beam is clear of them.)
    let mut first = vec![(0u32, 0usize); H as usize];
    let mut seams = Vec::new();
    let mut per_frame = vec![0usize; frames.len()];
    for k in 1..frames.len() {
        let mut gens = std::collections::BTreeSet::new();
        for y in 0..H as usize {
            if frames[k][y] != frames[k - 1][y] {
                first[y] = (frames[k][y], k);
                gens.insert(frames[k][y]);
            }
        }
        per_frame[k] = gens.len();
        for y in 1..H as usize {
            let (a, b) = (first[y - 1], first[y]);
            if a.0 == b.0 && a.0 != 0 && a.1 != b.1 && (a.1 == k || b.1 == k) && frames[k][y] == frames[k][y - 1] {
                seams.push((k, y, a.0));
            }
        }
    }
    (frames.len(), seams, per_frame)
}

#[test]
fn round4_on_the_phones_panel_no_print_straddles_the_beam() {
    // the Moto G Play's panel scans about 2900 lines a frame, 1300 of them blanking (process.rs
    // `beam_line`), and the beam goes round from the blanking to row 0: a print begun near the
    // blanking's end, or with the beam on its rows, was caught up by it (a seam between two
    // states, worst with a writer quicker or slower than Display thought). Each print now starts
    // only when the beam reaches its first row next far enough behind it, at the pace its rows
    // take at the most, or has left its last
    if !cfg!(band_over_app) {
        return;
    }
    for lines in [LINES, 2900] {
        for px in [1.0f64, 3.0, 8.0, 16.0] {
            let (frames, seams, per_frame) = beam_run(lines, px, false);
            assert!(frames > 60, "{frames} frames");
            assert!(seams.is_empty(), "{lines} lines, {px} ns a pixel: prints over two frames (frame, row, call): {:?}", &seams[..seams.len().min(8)]);
            assert!(per_frame.iter().all(|&n| n <= 2), "prints a frame: {per_frame:?}");
        }
        // the agent's page faded in over the pour (whole-screen prints of 3.5 to 9 ms): the one
        // print that may straddle the beam is the page given back whole as the fade ends, under a
        // liquid by then at under 1 % (a print that cannot wait: the composition left it)
        for px in [1.0f64, 3.0, 8.0] {
            let (_, seams, _) = beam_run(lines, px, true);
            assert!(seams.len() <= 1, "{lines} lines, {px} ns a pixel, the fade: {:?}", &seams[..seams.len().min(8)]);
        }
    }
}

#[test]
fn round4_a_lift_that_says_where_it_let_go_moves_there_first() {
    // agent-11 (skeptic): a cable swipe of 494 pt read as its first step and 0 p/s: the lift's own
    // place was dropped (panel() judged it where the finger was last sampled)
    let (mut d, mut p) = phone(None);
    p.now += 900_000_000;
    assert_eq!(finger(&mut d, &mut p, 360, 1590, true), vec![(360, 1590, true)]);
    p.now += 60_000_000;
    assert_eq!(finger(&mut d, &mut p, 360, 1540, true), vec![(360, 1540, true)]);
    // the controller's lift says where: a move there, then the lift there
    p.lift_at = Some((360, 600));
    p.now += 300_000_000;
    let got = finger(&mut d, &mut p, 0, 0, false);
    assert_eq!(got, vec![(360, 600, true), (360, 600, false)]);
    // a lift that says nothing (0, 0) is judged where the finger was
    p.lift_at = None;
    p.now += 100_000_000;
    finger(&mut d, &mut p, 200, 1500, true);
    assert_eq!(finger(&mut d, &mut p, 0, 0, false), vec![(200, 1500, false)]);
}

/// The band over a ground, its status word: the minute, Wi-Fi, a battery at `pct`.
fn band_over(ground: u32, minute: u32, pct: u32) -> (Display, Phone) {
    let (mut d, mut p) = phone(None);
    p.surface.fill(ground);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let status = 1u32 << 31 | minute | 1 << 16 | 1 << 17 | pct << 18;
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    m.put_text(b"Home");
    m.data[24..28].copy_from_slice(&status.to_le_bytes());
    p.now += 16_700_000;
    call(&mut d, &mut p, m);
    (d, p)
}

/// The box of pixels (x0, y0, x1, y1, exclusive) in x0..x1 of rows 0..72 that are not `ground`
/// (by more than a faint edge's 24 of 255, as the reference was measured).
fn ink_box(p: &Phone, x0: u32, x1: u32, ground: u32) -> (u32, u32, u32, u32) {
    let mut b = (W, H, 0, 0);
    for y in 0..72 {
        for x in x0..x1 {
            if !near(p.pixel(x, y), ground, 24) {
                b = (b.0.min(x), b.1.min(y), b.2.max(x + 1), b.3.max(y + 1));
            }
        }
    }
    b
}

fn near(a: u32, b: u32, d: u32) -> bool {
    (0..3).all(|k| (((a >> (8 * k)) & 255) as i32 - ((b >> (8 * k)) & 255) as i32).unsigned_abs() <= d)
}

#[test]
fn the_time_wifi_and_the_charge_stand_where_the_canvas_has_them() {
    // (version 23: companion/mac/taste/os-store, 765) all on one line, 44 down: the time from 24 in, in the size of the system's words; from the right,
    // 24 in, the charge, a body 27 by 13 with its figure in it, 10 before that Wi-Fi
    if !cfg!(band_over_app) {
        return;
    }
    let (ground, ink) = (0xffe0_dfd8, 0xff1f_1d1c);
    let (_d, p) = band_over(ground, 8 * 60 + 14, 91);
    let time = ink_box(&p, 0, 200, ground);
    assert!((48..=52).contains(&time.0) && (98..=106).contains(&time.2) && time.1 + time.3 == 88, "the time: {time:?}");
    let line = ui::CHARGE_AT;
    let wifi = ink_box(&p, line - 60, line - 10, ground);
    assert!(wifi.0 >= line - 54 && wifi.2 <= line - 20 && wifi.1 >= 32 && wifi.3 <= 58, "Wi-Fi: {wifi:?}");
    let charge = ink_box(&p, line - 10, W, ground);
    assert_eq!(charge, (line, 31, 672, 57), "the charge");
    assert!(near(p.pixel(line + 12, 54), ink, 2), "lit: {:08x}", p.pixel(line + 12, 54));
    let soft = 0xff00_0000 | (0..3).fold(0, |a, k| {
        let (g, i) = (((ground >> (8 * k)) & 255) as f32, ((ink >> (8 * k)) & 255) as f32);
        a | (((g + (i - g) * 0.40) as u32) << (8 * k))
    });
    let (_d, p) = band_over(ground, 8 * 60 + 14, 50);
    assert!(near(p.pixel(line + 42, 54), soft, 3), "past the charge there but not lit: {:08x} {soft:08x}", p.pixel(line + 42, 54));
    // over a dark ground the print is light
    let (_d, p) = band_over(0xff14_121a, 17 * 60 + 19, 91);
    assert!(near(p.pixel(line + 12, 54), ui::LIGHT_INK, 2), "{:08x}", p.pixel(line + 12, 54));
}

/// (27 December, late, the owner, of a time whose 1 had a foot and as much room as a 0: "I don't understand why it is always in this mono font")
#[test]
fn the_time_s_figures_are_as_wide_as_they_are() {
    if !cfg!(band_over_app) {
        return;
    }
    let ground = 0xffe0_dfd8;
    let (_d, a) = band_over(ground, 11 * 60 + 11, 91);
    let (_d, b) = band_over(ground, 20 * 60 + 20, 91);
    let (narrow, wide) = (ink_box(&a, 0, 200, ground).2, ink_box(&b, 0, 200, ground).2);
    assert!((18..=30).contains(&(wide - narrow)), "11:11 ends at {narrow}, 20:20 at {wide}");
}

#[test]
fn round4_both_ways_print_the_same() {
    // a board that lets Display read the surface composes each row in Display's own memory; one
    // that does not copies it into scanout and paints there: the same pixels either way
    if !cfg!(band_over_app) {
        return;
    }
    let run = |cached: bool| {
        let mut shots = Vec::new();
        let (mut d, mut p) = home_with_liquid(EDGE, cached);
        shots.push(p.screen[..PIXELS].to_vec());
        pull_open(&mut d, &mut p, EDGE);
        for k in 0..30 {
            p.now += 16_700_000;
            sync_island(&mut d, &mut p, EDGE);
            if k % 6 == 0 {
                shots.push(p.screen[..PIXELS].to_vec());
            }
        }
        let (mut d, mut p) = agent_in_front(EDGE);
        p.cached = cached;
        for x in [0.0f32, -0.03, -0.3] {
            lip(&mut d, &mut p, LIP_HOLD, x, false);
            shots.push(p.screen[..PIXELS].to_vec());
        }
        p.surface.fill(HOME);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        shots.push(p.screen[..PIXELS].to_vec());
        shots
    };
    let (a, b) = (run(true), run(false));
    for (k, (a, b)) in a.iter().zip(b.iter()).enumerate() {
        // (under the band: which ink reads there is chosen pixel by pixel only where the surface can be read)
        let off: Vec<usize> = ((ui::CORNER_ROWS.max(BAND_H) * W) as usize..a.len()).filter(|&i| !near(a[i], b[i], 2)).collect();
        if let (Some(&f), Some(&l)) = (off.first(), off.last()) {
            eprintln!("shot {k}: {} differ, first {},{} {:08x}/{:08x} last {},{} {:08x}/{:08x}", off.len(), f % 720, f / 720, a[f], b[f], l % 720, l / 720, a[l], b[l]);
        }
        assert!(off.len() < 200, "shot {k}: {} pixels differ between the two ways", off.len());
    }
}

#[test]
#[ignore]
fn round4_timings_on_this_mac() {
    // what the overlay prints cost on this Mac (the phone is about 6-9 times slower): run with
    // `--ignored round4_timings --nocapture`
    use std::time::Instant;
    let time = |name: &str, n: u32, mut f: Box<dyn FnMut()>| {
        let t = Instant::now();
        for _ in 0..n {
            f();
        }
        eprintln!("{name}: {:.1} us a call", t.elapsed().as_secs_f64() * 1e6 / n as f64);
    };
    // the liquid at rest and the edge (both every frame)
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    time("rest + edge, a frame", 200, Box::new(move || {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, EDGE);
    }));
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    time("rest, no edge, a frame", 200, Box::new(move || {
        p.now += 16_700_000;
        sync_island(&mut d, &mut p, NO_EDGE);
    }));
    let (mut d, mut p) = phone(None);
    time("a SYNC with nothing over the app", 200, Box::new(move || {
        p.now += 16_700_000;
        sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Home");
    }));
    // the band alone, after a frame of Home's that reached it
    let (mut d, mut p) = home_with_liquid(NO_EDGE, true);
    time("Home's full frame + the band and the liquid it left", 100, Box::new(move || {
        p.now += 16_700_000;
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
    }));
    // the outline held at 0.7 (whole, one colour) and at 0.95 (the page seen through it)
    for x in [-0.3f32, -0.05] {
        let (mut d, mut p) = agent_in_front(EDGE);
        lip(&mut d, &mut p, LIP_HOLD, 0.0, false);
        let mut k = 0;
        time(&format!("the outline at {:.2}, moved", 1.0 + x), 100, Box::new(move || {
            k += 1;
            lip(&mut d, &mut p, LIP_HOLD, x + if k % 2 == 0 { 0.004 } else { 0.0 }, false);
        }));
    }
    // a pour, frame by frame
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    pull_open(&mut d, &mut p, EDGE);
    let t = Instant::now();
    let mut most = 0.0f64;
    for _ in 0..30 {
        p.now += 16_700_000;
        let f = Instant::now();
        sync_island(&mut d, &mut p, EDGE);
        most = most.max(f.elapsed().as_secs_f64() * 1e6);
    }
    eprintln!("the pour: {:.1} us a frame, the most {most:.1}", t.elapsed().as_secs_f64() * 1e6 / 30.0);
    // the same with the beam read and every print's rows costed against it (beam_ready), Display's
    // own timer bringing its passes
    let (mut d, mut p) = home_with_liquid(EDGE, true);
    p.with_panel(0.0, HOME);
    p.panel.as_mut().unwrap().lines = 2900;
    pull_open(&mut d, &mut p, EDGE);
    let t = Instant::now();
    let mut most = 0.0f64;
    let start = p.now;
    let mut passes = 0;
    while p.now < start + 500_000_000 {
        let ms = d.next_tick_ms(p.now, true).unwrap_or(16).max(1);
        p.now += ms as u64 * 1_000_000;
        let f = Instant::now();
        d.tick(&mut p);
        most = most.max(f.elapsed().as_secs_f64() * 1e6);
        passes += 1;
    }
    eprintln!("the pour with the beam: {passes} passes in 0.5 s, {:.1} us a pass, the most {most:.1}", t.elapsed().as_secs_f64() * 1e6 / passes as f64);
}

#[test]
fn display_enforces_screen_share_consent_indicator_and_revocation() {
    fn sync_pid(d: &mut Display, p: &mut Phone, flags: u32, title: &str, pid: u32) -> Message {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
        m.put_text(title.as_bytes());
        m.tail[..4].copy_from_slice(&pid.to_le_bytes());
        d.call(p, OPEN, m)
    }

    let (mut d, mut p) = phone(None);
    sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);

    // Without a real user ALLOW tap, Display refuses SHARE_CONSUME.
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, DENIED);
    // Asking for a non-foreground pid is also refused by Display.
    let mut bad = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_SCREEN_APP).with_arg(99);
    bad.put_text(b"OTHER");
    assert_eq!(d.call(&mut p, OPEN, bad).op, DENIED);

    // Ask for the foreground app (pid 42) and approve on Display's trusted prompt.
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_SCREEN_APP).with_arg(42);
    ask.put_text(b"MYAPP");
    assert_eq!(d.call(&mut p, OPEN, ask).op, OK);
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    let r = sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);
    assert_ne!(r.value & ST_SCREEN_SHARE, 0);
    assert_ne!(r.arg & EV_ALLOW, 0);

    // Trusted SCR indicator is drawn by Display in the top band.
    pass(&mut d, &mut p, 400);
    let (x0, x1) = ui::share_lamp();
    let shown = |p: &Phone| (x0..x1).flat_map(|x| (0..BAND_H).map(move |y| (x, y))).filter(|&(x, y)| p.pixel(x, y) == ui::SCREEN_SHARE_PILL).count() > 20;
    assert!(shown(&p), "Display must say so while screen share is active");
    // No application hides it, whatever it draws there.
    p.surface.fill(0xff12_3456);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    pass(&mut d, &mut p, 100);
    assert!(shown(&p));

    // Authorized pid succeeds; a different foreground pid is refused by Display.
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, OK);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(77)).op, DENIED);
    sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "OTHER", 77);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, DENIED);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(77)).op, DENIED);

    // Tapping the SCR pill in Display's trusted band revokes immediately.
    sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);
    let tap_x = ((x0 + x1) / 2) as i32;
    p.now += 500_000_000;
    tap(&mut d, &mut p, tap_x, (BAND_H / 2) as i32);
    let r = sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);
    assert_eq!(r.value & ST_SCREEN_SHARE, 0);
    assert_ne!(r.arg & EV_SCREEN_REVOKED, 0);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, DENIED);
    pass(&mut d, &mut p, 400);
    assert!(!shown(&p), "and it says so no more");

    // One-shot mode allows exactly one consume and then clears itself in Display.
    let mut once = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_SCREEN_ONCE).with_arg(42);
    once.put_text(b"MYAPP");
    assert_eq!(d.call(&mut p, OPEN, once).op, OK);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    let r = sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);
    assert_ne!(r.value & ST_SCREEN_SHARE, 0);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, OK);
    let r = sync_pid(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "MYAPP", 42);
    assert_eq!(r.value & ST_SCREEN_SHARE, 0);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_SHARE, SHARE_CONSUME).with_arg(42)).op, DENIED);
}

#[test]
fn round4_the_band_draws_cellular_signal_bars_with_and_without_wifi() {
    if !cfg!(band_over_app) {
        return;
    }
    let ground = 0xffe0_dfd8;
    let ink = 0xff1f_1d1c;
    let paint_status = |extra: u32| -> Phone {
        let (mut d, mut p) = phone(None);
        p.surface.fill(ground);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        let status = (1u32 << 31) | (8 * 60 + 14) | (1 << 17) | (91 << 18) | extra;
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Home");
        m.data[24..28].copy_from_slice(&status.to_le_bytes());
        p.now += 16_700_000;
        call(&mut d, &mut p, m);
        p
    };

    // Nothing said of the network and no Wi-Fi: nothing before the charge.
    let line = ui::CHARGE_AT;
    let empty = paint_status(0);
    assert_eq!(ink_box(&empty, 400, line, ground), (W, H, 0, 0));

    // The mobile network alone: four bars where Wi-Fi would stand, 10 before the charge, and nothing before them.
    let cell_0 = paint_status(1 << 25);
    let cell_4 = paint_status(5 << 25);
    assert_eq!(ink_box(&cell_4, 400, line - 20 - 30, ground), (W, H, 0, 0));
    assert_eq!(ink_box(&cell_4, line - 50, line, ground), (line - 20 - 29, 32, line - 20, 55), "the bars");
    let count_ink = |p: &Phone, x0: u32, x1: u32| -> usize {
        (20 + L..46 + L)
            .flat_map(|y| (x0..x1).filter(move |&x| near(p.pixel(x, y), ink, 8)))
            .count()
    };
    assert!(count_ink(&cell_4, line - 50, line - 20) > count_ink(&cell_0, line - 50, line - 20),
        "4 active bars should paint more full-ink pixels than 0 bars");

    // With Wi-Fi the bars stand 8 before it.
    let both = paint_status((1 << 16) | (5 << 25));
    let wifi = ink_box(&both, line - 60, line, ground);
    assert!(wifi.0 >= line - 54 && wifi.2 <= line - 20, "Wi-Fi: {wifi:?}");
    let left = ink_box(&both, 400, line - 60, ground);
    assert_eq!((left.0, left.2), (line - 54 - 16 - 29, line - 54 - 16), "the bars before Wi-Fi");
}

#[test]
fn film_of_the_liquid_edge() {
    // The liquid as the compositor draws it, at moments of the scoop, the voice and the drain,
    // written as PPM pictures to LIQUID_DIR (compare with the design's frames: os/edge.js, scoop)
    let dir = std::env::var("LIQUID_DIR").ok();
    use ui::{droplet, edge};
    let mut d = droplet::Droplet::new();
    let mut e = edge::Edge::new();
    d.show();
    let (mut t, dt) = (0.0f32, 1.0 / 60.0);
    let shots = [(0.15, "a"), (0.35, "b"), (0.6, "c"), (0.9, "d"), (1.25, "e"), (1.9, "f"), (2.6, "g"), (4.0, "h"), (5.0, "i"), (5.3, "j"), (5.7, "k"), (6.2, "l"), (6.6, "m")];
    let mut k = 0;
    while k < shots.len() {
        if t >= 0.0 && !e.visible() && t < 4.5 {
            e.start();
        }
        e.phase = edge::LISTENING;
        // a voice from 3 s to 4.5 s: syllables
        let v = if (3.0..4.5).contains(&t) { (0.5 + 0.5 * (t * 9.0).sin()).powi(2) } else { 0.0 };
        e.push(v);
        if t >= 4.5 {
            e.stop();
        }
        if !e.visible() && t > 4.5 {
            d.hide();
        }
        d.calm = e.visible();
        d.step(dt);
        e.step(dt, &d.outline(), false);
        t += dt;
        // between the corners' rows the paint's one height a side is the same as `cover`
        if let Some((l, r)) = e.sides(800) {
            for x in (0..40).chain(W - 40..W) {
                let k = if x < W / 2 { l - x as f32 } else { r - (W - 1 - x) as f32 }.clamp(0.0, 1.0);
                assert!((k - e.cover(x, 800)).abs() < 0.02, "{x}: {k} {}", e.cover(x, 800));
            }
        }
        if t >= shots[k].0 && dir.is_none() {
            k += 1;
        } else if t >= shots[k].0 {
            let dir = dir.as_deref().unwrap();
            let mut out = format!("P6\n{W} {H}\n255\n").into_bytes();
            let mut dots = vec![false; (W * H) as usize];
            d.dots(|cx, cy, r| {
                for y in (cy - r - 1.0) as u32..(cy + r + 2.0) as u32 {
                    for x in (cx - r - 1.0) as u32..(cx + r + 2.0) as u32 {
                        if ((x as f32 + 0.5 - cx).powi(2) + (y as f32 + 0.5 - cy).powi(2)).sqrt() <= r {
                            dots[(y * W + x) as usize] = true;
                        }
                    }
                }
            });
            for y in 0..H {
                for x in 0..W {
                    let c = e.cover(x, y).max(d.cover(x, y));
                    let g = (0xf3 as f32 * (1.0 - c)) as u8;
                    out.extend(if dots[(y * W + x) as usize] { [0xff, 0x5a, 0x14] } else { [g, g, g] });
                }
            }
            std::fs::write(format!("{dir}/liquid-{}.ppm", shots[k].1), out).unwrap();
            k += 1;
        }
    }
}

/// (9 Dec, the owner: "we have a slider but you can't control the display brightness on the phone
/// yet") Settings' slider reaches the board: the trusted UI's `brightness N` is SCREEN_BRIGHTNESS,
/// which Display hands to the board's `set_brightness` and keeps; asked with u32::MAX it says what
/// it keeps and asks the board nothing; a value past 100 changes nothing. (Whether the board's
/// call lights the panel is the board's: services/display/process.rs.)
#[test]
fn the_brightness_asked_for_reaches_the_board() {
    let (mut d, mut p) = phone(None);
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_BRIGHTNESS, 40));
    assert_eq!((r.op, r.arg), (Message::result(0).op, 40));
    assert_eq!(p.lit.last(), Some(&40));
    let asked = p.lit.len();
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_BRIGHTNESS, u32::MAX)).arg, 40);
    assert_eq!(d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_BRIGHTNESS, 150)).arg, 40);
    assert_eq!(p.lit.len(), asked, "a question or a value past 100 asks the board nothing");
}

/// The question comes out of the island and goes back into it on one movement, every picture of it put together from the app's own surface: the shade is
/// never laid over what scanout already shows, so the page only gets darker as it comes and only lighter as it goes, both evenly; the black
/// only gets deeper, passes its place once by a little, and is the black round the camera again in the end. Turned round half way (the app that asked is gone) it goes back from where it is.
#[cfg(band_over_app)]
#[test]
fn on_the_phone_the_question_comes_out_of_the_island_and_goes_back() {
    for (layer, turned) in [(false, None), (true, None), (false, Some(5)), (true, Some(8))] {
        let (mut d, mut p) = phone_with(None, layer);
        p.surface.fill(0xfff3_f2ed);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Compass");
        m.tail[7] = 2;
        call(&mut d, &mut p, m);
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_LOCATION).with_arg(321);
        m.put_text(b"Compass");
        assert_eq!(call(&mut d, &mut p, m).op, OK);
        // how deep the black is beside the camera, and the page's tone where the card never is
        let deep = |p: &Phone| (0..1200).rev().find(|&y| p.pixel(360, y) & 0xff < 0x60).map_or(0, |y| y as usize + 1);
        let ground = |p: &Phone| p.pixel(360, 1300) & 0xff;
        // (a fifth less, and that hair lighter by which black is told from black)
        let least = ((0xed * (256 - 51)) >> 8) + 1;
        let (mut deeps, mut grounds) = (vec![], vec![]);
        let mut goes = |d: &mut Display, p: &mut Phone, n: usize| -> (Vec<usize>, Vec<u32>) {
            (deeps, grounds) = (vec![deep(p)], vec![ground(p)]);
            for _ in 0..n {
                p.now += 16_700_000;
                d.tick(p);
                deeps.push(deep(p));
                grounds.push(ground(p));
                assert!(ground(p) >= least, "the shade is laid twice: {:x}", ground(p));
            }
            (deeps.clone(), grounds.clone())
        };
        let (down, darker) = goes(&mut d, &mut p, turned.unwrap_or(48));
        assert!(darker[0] >= 0xeb && down[0] < 90, "it starts in the island: {down:?} {darker:?}");
        assert!(darker.windows(2).all(|w| w[1] <= w[0] && w[0] - w[1] <= 9), "only darker, and evenly: {darker:?}");
        if turned.is_none() {
            let most = *down.iter().max().unwrap();
            let rest = *down.last().unwrap();
            assert!(most > rest && most - rest <= 14 && down[26..].iter().all(|v| *v == rest), "once past its place, and at rest in half a second: {down:?}");
            assert_eq!((rest as u32, *darker.last().unwrap()), (d.ui.studio_y + trusted::STUDIO_KEY + trusted::STUDIO_IN, least));
            assert!(down.windows(2).all(|w| w[1].abs_diff(w[0]) <= rest / 6), "no step too large: {down:?}");
            // standing still, Display is not called back once a frame for it
            assert!(d.next_tick_ms(p.now, true).is_none_or(|ms| ms > 100), "{:?}", d.next_tick_ms(p.now, true));
            // and its keys are where a tap finds them
            let [x, y, w, h] = trusted::studio_rect(trusted::ALLOW, d.ui.studio_y);
            assert_eq!((p.pixel(x + w / 2, y + 6), p.pixel(x - 8, y + h / 2)), (0xffff_ffff, 0xff00_0000), "Allow, white, at its place");
            pass(&mut d, &mut p, 1000);
            let _ = tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
        } else {
            // (whoever asked is gone)
            let r = call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_PROMPT, 0).with_arg(321));
            assert_eq!(r.op, OK);
        }
        let (up, lighter) = goes(&mut d, &mut p, 45);
        // (it was on its way, and stops no sooner than anything that moves)
        let from = up.iter().position(|v| v == up.iter().max().unwrap()).unwrap();
        assert!(from <= if turned.is_some() { 4 } else { 1 } && up[from..].windows(2).all(|w| w[1] <= w[0]) && up[45] < 80, "back into the island: {up:?}");
        let from = lighter.iter().position(|v| v == lighter.iter().min().unwrap()).unwrap();
        assert!(from <= 4 && lighter[from..].windows(2).all(|w| w[1] >= w[0] && w[1] - w[0] <= 9) && lighter[45] == 0xed, "and as light as it was: {lighter:?}");
        assert_eq!(mode(&mut d, &mut p), Mode::App);
    }
}

/// (9 Dec, the owner: "the agent, when it goes down from inactive to active ... at the end it just
/// goes back into the edge of the phone, not smoothly. And the dots are orange, not white") With the
/// liquid edge as its form the droplet comes out on the calm spring (os/agent.js `show`, interactions
/// `droplet.calm`, critically damped): never past its place and back into the edge, at the top over
/// the camera or beside the power key; and in Studio its dots are white.
#[test]
fn with_the_liquid_edge_the_droplet_comes_out_without_going_back_and_its_dots_are_white_in_studio() {
    use ui::droplet;
    for (top, mid, out) in [(true, 180.0, 39.0), (false, 297.5, 15.0)] {
        let mut d = droplet::Droplet::new();
        d.set_top(top);
        d.calm = true;
        d.show();
        let mut was = 0.0f32;
        let mut most = 0.0f32;
        for f in 0..90 {
            d.step(1.0 / 60.0);
            let now = d.reach_at(mid);
            // (out, and the breath: 1.6 at most, still rising over the first 0.7 s)
            if f < 40 {
                assert!(now >= was - 0.01, "top {top}: back into the edge at frame {f}: {was} then {now}");
            }
            most = most.max(now);
            was = now;
        }
        assert!(most <= out + 1.6 + 0.05, "top {top}: past its place ({most} over {out} and its breath)");
        assert!(was > out - 2.0, "top {top}: out ({was})");
        // without the edge (calm off) it keeps its own spring, as before
        let mut d = droplet::Droplet::new();
        d.set_top(top);
        d.show();
        let most = (0..40).map(|_| { d.step(1.0 / 60.0); d.reach_at(mid) }).fold(0.0, f32::max);
        assert!(most > out + 1.5, "top {top}: the shape spring still wobbles out ({most})");
    }
    if !cfg!(band_over_app) {
        return;
    }
    // the phone: the agent there with the edge, in Studio (tail[7] bit 1): white dots on the black
    for (studio, ink) in [(true, 0xffff_ffffu32), (false, ui::DOTS_ACCENT)] {
        let (mut d, mut p) = phone(None);
        p.surface.fill(HOME);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        for _ in 0..40 {
            p.now += 16_700_000;
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(b"Notes");
            m.tail[4] = VOICE_ACTIVE | AGENT_AT_SIDE;
            m.tail[7] = if studio { 2 } else { 0 };
            m.data[28..32].copy_from_slice(&EDGE);
            call(&mut d, &mut p, m);
        }
        // (beside the power key: 297.5 along, its dots half way out)
        let seen = (540..660).flat_map(|y| (640..W).map(move |x| (x, y))).filter(|&(x, y)| p.pixel(x, y) == ink).count();
        assert!(seen > 6, "studio {studio}: its dots in {ink:x}: {seen}");
    }
}

#[test]
fn screen_touch_packs_and_unwraps_hardware_timestamps_across_wraps() {
    use crate::protocol::{pack_touch_times, unpack_touch_times, TOUCH_HAS_TIME, TOUCH_REPORTS};

    // 1. Zero hw timestamps keep legacy `arg == n` wire layout for mock callers.
    let (mut key, mut arg, mut tail) = (99u32, 99u32, [9u8; 4]);
    pack_touch_times(2, &[0, 0], &mut key, &mut arg, &mut tail);
    assert_eq!((key, arg, tail), (0, 2, [0; 4]));
    let mut unpacked = [0u64; TOUCH_REPORTS];
    assert!(!unpack_touch_times(2, key, arg, &tail, 1_000_000, &mut unpacked));

    // 2. 6-report 120 Hz batch (8333 us intervals) round-trips within <= 64 us.
    let base = 12_345_678u64;
    let src = [base, base + 8_333, base + 16_666, base + 25_000, base + 33_333, base + 41_667];
    pack_touch_times(6, &src, &mut key, &mut arg, &mut tail);
    assert_eq!(arg & 0xf, 6);
    assert_ne!(arg & TOUCH_HAS_TIME, 0);
    assert!(unpack_touch_times(6, key, arg, &tail, src[5] + 4_000, &mut unpacked));
    assert_eq!(unpacked[5], src[5]);
    for k in 0..6 {
        assert!(unpacked[k].abs_diff(src[k]) <= 64, "k={k}: got={} want={}", unpacked[k], src[k]);
    }

    // 3. 41-bit microsecond wraparound preserves exact timestamps.
    let wrap = 1u64 << 41;
    let w_src = [wrap - 25_000, wrap - 16_667, wrap - 8_333, wrap + 400];
    pack_touch_times(4, &w_src, &mut key, &mut arg, &mut tail);
    let mut w_out = [0u64; TOUCH_REPORTS];
    assert!(unpack_touch_times(4, key, arg, &tail, wrap + 2_500, &mut w_out));
    assert_eq!(w_out[3], w_src[3]);
    for k in 0..4 {
        assert!(w_out[k].abs_diff(w_src[k]) <= 64, "wrap k={k}: got={} want={}", w_out[k], w_src[k]);
    }

    // 4. Display::touches propagates `ring_next_meta_ns` hardware timestamps.
    let (mut d, mut p) = phone(None);
    p.now = 500_000_000;
    p.ring_live = true;
    p.ring_ns = VecDeque::from([
        (360, 1200, true, 0x80, 480_000_000),
        (360, 1140, true, 0x80, 488_333_000),
        (360, 1080, false, 0x80, 496_666_000),
    ]);
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_TOUCH, 0));
    assert_eq!(r.op, OK);
    assert_eq!(r.arg & 0xf, 3);
    assert_ne!(r.arg & TOUCH_HAS_TIME, 0);
    let mut got = [0u64; TOUCH_REPORTS];
    assert!(unpack_touch_times(3, r.key, r.arg, &r.tail[4..8], p.now / 1000, &mut got));
    assert_eq!(got[2], 496_666);
    assert!(got[1].abs_diff(488_333) <= 64);
    assert!(got[0].abs_diff(480_000) <= 64);
}

#[test]
fn ring_ticks_32bit_wrap_unwraps_cleanly() {
    // Same wrap arithmetic used in `services/display/process.rs::ring_ticks_ns`.
    let unwrap32 = |now_ticks: u64, sample32: u32| -> u64 {
        let age = (now_ticks as u32).wrapping_sub(sample32);
        if age < 0x8000_0000 { now_ticks.saturating_sub(u64::from(age)) } else { now_ticks }
    };
    let freq = 19_200_000u64; // Fogona 19.2 MHz
    let now_ticks = (1u64 << 32) + 160_000; // 8.33 ms past 2^32 wrap (223.7s uptime)
    let prev_ticks = (1u64 << 32) - 320_000; // 16.67 ms before wrap (sample = 25 ms ago)
    assert_eq!(unwrap32(now_ticks, prev_ticks as u32), prev_ticks);
    assert_eq!((now_ticks - unwrap32(now_ticks, prev_ticks as u32)) * 1_000 / freq, 25);
}

#[test]
fn fingerprint_unlock_respects_cold_boot_lockout_and_enable_toggle() {
    const FP_MAGIC: u32 = 0x3130_5046;
    const FP_IDENTIFY: u32 = 4;
    const FP_MATCH: u32 = 4;
    const FP_NOMATCH: u32 = 5;

    let (mut d, mut p) = phone(Some("2468"));
    p.ring_live = true;
    // 1. Cold boot with passcode set (volume still unopened): match MUST NOT unlock, SCREEN_FP is DENIED.
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    p.fp = Some(FpState { magic: FP_MAGIC, enrolled_cnt: 1, op_kind: FP_IDENTIFY, op_status: FP_MATCH, last_id: 1, event_seq: 1 });
    assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_FP, 1)).op, DENIED);
    p.now += 50_000_000;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock, "cold boot requires passcode first");

    // 2. Enter passcode once to open volume.
    for c in "2468".bytes() {
        ring_key(&mut d, &mut p, (c - b'1') as usize);
    }
    ring_key(&mut d, &mut p, 11);
    for _ in 0..100 {
        if d.state(&mut p) & ST_CHECKING == 0 {
            break;
        }
        p.now += 8_000_000;
        d.tick(&mut p);
    }
    assert_eq!(mode(&mut d, &mut p), Mode::App);

    // 3. While unlocked, Settings enables fingerprint unlock (`SCREEN_FP(1)`).
    let r = call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_FP, 1));
    assert_eq!((r.op, r.arg, d.ui.pass.finger), (OK, 1, false), "the passcode first");
    for c in "2468".bytes() {
        ring_key(&mut d, &mut p, (c - b'1') as usize);
    }
    ring_key(&mut d, &mut p, 11);
    for _ in 0..100 {
        if d.state(&mut p) & ST_CHECKING == 0 {
            break;
        }
        p.now += 8_000_000;
        d.tick(&mut p);
    }
    assert_eq!((mode(&mut d, &mut p), d.ui.pass.finger), (Mode::App, true));

    // Pre-lock match (same event_seq=1) is already consumed before lock; locking via SCREEN_LOCK ignores it!
    let l = call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    assert_eq!(l.arg, 1);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    assert_eq!(d.next_tick_ms(p.now, true), Some(50), "fast 50ms FP polling when locked and armed");
    p.now += 50_000_000;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock, "stale match from before lock must not unlock");

    // 4. Five non-matches trigger lockout (`ST_FP_LOCKOUT`); then even a match is ignored until passcode.
    for seq in 2..=6u32 {
        p.fp = Some(FpState { magic: FP_MAGIC, enrolled_cnt: 1, op_kind: FP_IDENTIFY, op_status: FP_NOMATCH, last_id: 0, event_seq: seq });
        p.now += 50_000_000;
        d.tick(&mut p);
        assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    }
    assert_ne!(d.state(&mut p) & ST_FP_LOCKOUT, 0);
    p.fp = Some(FpState { magic: FP_MAGIC, enrolled_cnt: 1, op_kind: FP_IDENTIFY, op_status: FP_MATCH, last_id: 1, event_seq: 7 });
    p.now += 50_000_000;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock, "locked out after 5 failures");

    // Passcode clears lockout.
    for c in "2468".bytes() {
        ring_key(&mut d, &mut p, (c - b'1') as usize);
    }
    ring_key(&mut d, &mut p, 11);
    for _ in 0..100 {
        if d.state(&mut p) & ST_CHECKING == 0 {
            break;
        }
        p.now += 8_000_000;
        d.tick(&mut p);
    }
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(d.state(&mut p) & ST_FP_LOCKOUT, 0);

    // 5. Lock again -> fresh match now unlocks immediately!
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    p.fp = Some(FpState { magic: FP_MAGIC, enrolled_cnt: 1, op_kind: FP_IDENTIFY, op_status: FP_MATCH, last_id: 1, event_seq: 8 });
    p.now += 50_000_000;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::App, "fresh biometric match unlocks opened device");
    assert_eq!(d.state(&mut p) & ST_LOCKED, 0);

    // 6. Disable FP unlock (`SCREEN_FP(0)`) and lock -> match must NOT unlock.
    assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_FP, 0)).op, OK);
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    assert_eq!(mode(&mut d, &mut p), Mode::Lock);
    p.fp = Some(FpState { magic: FP_MAGIC, enrolled_cnt: 1, op_kind: FP_IDENTIFY, op_status: FP_MATCH, last_id: 1, event_seq: 9 });
    p.now += 50_000_000;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::Lock, "disabled fingerprint unlock refuses match");
}

/// Who opens the phone with a finger is the owner's to say, and the passcode on Display's own pad is how it knows them.
#[test]
fn fingers_are_added_removed_and_open_the_phone_only_by_the_passcode() {
    let state = |kind, status, seq| Some(FpState { magic: 0x3130_5046, enrolled_cnt: 1, op_kind: kind, op_status: status, last_id: 1, event_seq: seq });
    let ask = |d: &mut Display, p: &mut Phone, op, id| {
        let r = call(d, p, Message::new(EXECUTE, SCREEN_FP, op).with_arg(id));
        (r.op, r.arg)
    };
    // (`heard` wants an owner's system's pid)
    let answer = |d: &mut Display, p: &mut Phone| {
        let r = sync(d, p, SYNC_FOCUSED, "");
        let by = u32::from_le_bytes(r.data[..4].try_into().unwrap());
        (r.arg & EV_ANSWER != 0).then(|| (by, r.arg & EV_ALLOW != 0))
    };
    let (mut d, mut p) = phone(Some("4826"));
    assert_eq!(ask(&mut d, &mut p, FINGER_ON, 0).0, INVALID, "no sensor here");
    p.fp = state(0, 0, 1);
    let all = [(FINGER_ON, 0), (FINGER_REMOVE, 3), (FINGER_CLEAR, 0), (FINGER_ENROL, 0)];
    for (op, id) in all {
        assert_eq!(ask(&mut d, &mut p, op, id).0, DENIED, "locked");
    }
    enter(&mut d, &mut p, "4826");
    // nothing that has no name here, and not the cancel, which is Display's own
    for (op, id) in [(FINGER_CANCEL, 0), (4, 0), (5, 0), (8, 0), (FINGER_REMOVE, 0), (u32::MAX, 0)] {
        assert_eq!(ask(&mut d, &mut p, op, id).0, INVALID);
    }

    for (op, id) in all {
        // The pad's CANCEL, a wrong passcode, a lock, the screen going off: nothing happens.
        for how in 0..4 {
            assert_eq!(ask(&mut d, &mut p, op, id), (OK, 1));
            assert_eq!(mode(&mut d, &mut p), Mode::Entry);
            assert_eq!((p.usb_word & USB_CLEAR, ask(&mut d, &mut p, op, id).0), (0, DENIED));
            match how {
                0 => key(&mut d, &mut p, 12),
                1 => {
                    assert_eq!(enter(&mut d, &mut p, "1111") & (EV_WRONG | EV_ANSWER), EV_WRONG);
                    assert_eq!(mode(&mut d, &mut p), Mode::Entry);
                    key(&mut d, &mut p, 12);
                }
                2 => assert_eq!(call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0)).op, OK),
                _ => assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK),
            }
            assert_eq!(answer(&mut d, &mut p), Some((FINGER_PID, false)), "{op} {how}");
            assert!(!d.ui.pass.finger && !p.keys.finger && p.fp_orders.is_empty(), "{op} {how}");
            if d.ui.pass.locked {
                enter(&mut d, &mut p, "4826");
            }
        }
        // The passcode: this one thing, once.
        assert_eq!(ask(&mut d, &mut p, op, id), (OK, 1));
        assert!(!d.ui.pass.title().is_empty() && d.ui.pass.title().len() <= 24);
        assert_eq!(enter(&mut d, &mut p, "4826") & YES, YES);
        let on = op == FINGER_ON;
        assert_eq!((d.ui.pass.finger, p.keys.finger, std::mem::take(&mut p.fp_orders)), (on, on, if on { vec![] } else { vec![(op, id)] }));
        assert_eq!(d.state(&mut p) & ST_FINGER != 0, on);
        // (off goes without)
        assert_eq!(ask(&mut d, &mut p, FINGER_OFF, 0), (OK, 0));
        assert!(!d.ui.pass.finger && !p.keys.finger);
    }

    // A finger that was added opens the phone, by the same passcode; one that was not does not.
    let enrol = |d: &mut Display, p: &mut Phone| {
        sync(d, p, SYNC_FOCUSED, "");
        p.fp_orders.clear();
        assert_eq!(ask(d, p, FINGER_ENROL, 0), (OK, 1));
        assert_eq!(enter(d, p, "4826") & YES, YES);
        assert_eq!(p.fp_orders, [(FINGER_ENROL, 0)]);
    };
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0)); // (the last one of those ends)
    enter(&mut d, &mut p, "4826");
    p.fp = state(1, 3, 5); // (the end of an earlier one)
    enrol(&mut d, &mut p);
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert!(!d.ui.pass.finger);
    for (seq, status) in [(6, 1), (7, 8), (8, 7)] {
        p.fp = state(1, status, seq);
        sync(&mut d, &mut p, SYNC_FOCUSED, "");
        assert!(!d.ui.pass.finger);
    }
    p.fp = state(1, 3, 9);
    sync(&mut d, &mut p, SYNC_FOCUSED, "");
    assert!(d.ui.pass.finger && p.keys.finger);

    // Locked or switched off on the way: the sensor stops, for whoever has the phone then.
    for off in [false, true] {
        enrol(&mut d, &mut p);
        if off {
            sync(&mut d, &mut p, SYNC_ASLEEP, "");
        } else {
            call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
        }
        assert_eq!(p.fp_orders, [(FINGER_ENROL, 0), (FINGER_CANCEL, 0)]);
        sync(&mut d, &mut p, SYNC_FOCUSED, "");
        assert_eq!(p.fp_orders.len(), 2, "once");
        enter(&mut d, &mut p, "4826");
    }

    // It is as it was after a restart, once /data is open.
    let mut again = Display::new();
    sync(&mut again, &mut p, SYNC_FOCUSED, "");
    assert_eq!(again.state(&mut p) & ST_FINGER, 0);
    enter(&mut again, &mut p, "4826");
    assert_ne!(again.state(&mut p) & ST_FINGER, 0);

    // With no passcode there is none to ask for: a finger can only go.
    let (mut d, mut p) = phone(None);
    p.fp = state(0, 0, 1);
    assert_eq!((ask(&mut d, &mut p, FINGER_ON, 0).0, ask(&mut d, &mut p, FINGER_ENROL, 0).0), (INVALID, INVALID));
    assert_eq!((ask(&mut d, &mut p, FINGER_REMOVE, 2), ask(&mut d, &mut p, FINGER_CLEAR, 0)), ((OK, 0), (OK, 0)));
    assert_eq!((p.fp_orders, d.ui.pass.finger), (vec![(FINGER_REMOVE, 2), (FINGER_CLEAR, 0)], false));
}

#[test]
fn every_scanout_pixel_mutation_bumps_seq_and_covers_changed_rows() {
    // M2 invariant: in bell mode there is no 0.5 s forced refresh to mask
    // scanout writes that bypass mark_dirty. Verify that every compositor
    // server step that alters any pixel bumps tail[3] (seq) and records
    // [y0, y1) covering every mutated row.
    let mut d = Display::new();
    let mut p = Phone::new();
    let mut snap = p.screen[..PIXELS].to_vec();
    let mut last_seq = p.screen[PIXELS + 3];

    let check_step = |label: &str, p: &mut Phone, snap: &mut Vec<u32>, last_seq: &mut u32| {
        let mut min_y = H;
        let mut max_y = 0u32;
        for y in 0..H {
            let off = (y * W) as usize;
            if p.screen[off..off + W as usize] != snap[off..off + W as usize] {
                min_y = min_y.min(y);
                max_y = max_y.max(y + 1);
            }
        }
        if min_y < max_y {
            let seq = p.screen[PIXELS + 3];
            let y0 = p.screen[PIXELS + 1];
            let y1 = p.screen[PIXELS + 2];
            assert_ne!(seq, *last_seq, "{label}: pixels changed in rows {min_y}..{max_y} without bumping seq");
            assert!(y0 <= min_y && y1 >= max_y, "{label}: dirty rows {y0}..{y1} do not cover mutated rows {min_y}..{max_y}");
            // Ack like the host so the next step starts a fresh dirty range.
            p.screen[PIXELS + 4] = seq;
            *last_seq = seq;
            snap.copy_from_slice(&p.screen[..PIXELS]);
        }
    };

    // 1. Initial sync + focus + band render.
    let mut sync = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    sync.put_text(b"Home");
    call(&mut d, &mut p, sync);
    check_step("initial sync", &mut p, &mut snap, &mut last_seq);

    // 2. Open app frame present.
    p.surfaces[0].fill(0xff11_2233);
    let mut show = Message::new(EXECUTE, SCREEN_SHOW, 0);
    show.arg = (H << 16) | W;
    call(&mut d, &mut p, show);
    check_step("open show", &mut p, &mut snap, &mut last_seq);

    // 3. Partial open app update (middle band).
    for y in 300..500 {
        let off = (y * W) as usize;
        p.surfaces[1][off..off + W as usize].fill(0xff44_5566);
    }
    let mut show2 = Message::new(EXECUTE, SCREEN_SHOW, 0);
    show2.arg = (200 << 16) | W;
    show2.data[0] = 1;
    show2.data[1] = 0;
    show2.data[2..4].copy_from_slice(&0u16.to_le_bytes());
    show2.data[4..6].copy_from_slice(&300u16.to_le_bytes());
    call(&mut d, &mut p, show2);
    check_step("partial open show", &mut p, &mut snap, &mut last_seq);

    // 4. Band title update.
    let mut sync2 = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    sync2.put_text(b"Calculator");
    call(&mut d, &mut p, sync2);
    check_step("band update", &mut p, &mut snap, &mut last_seq);

    // 5. Lock overlay + screen off (clear) + wake redraw.
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    check_step("lock overlay", &mut p, &mut snap, &mut last_seq);
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, POWER_LOCK_SCREEN_OFF));
    check_step("screen off clear", &mut p, &mut snap, &mut last_seq);
    call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_LOCK, 0));
    check_step("wake lock redraw", &mut p, &mut snap, &mut last_seq);
}

#[test]
fn screen_sync_ground_matches_studio_light_dark_and_elfenbein_with_zero_seam() {
    let status: u32 = (1 << 31) | (3 * 60 + 28) | (1 << 16) | (1 << 17) | (87 << 18);
    let (mut d, mut p) = phone(None);

    let send_sync = |d: &mut Display, p: &mut Phone, studio: bool, ground: Option<u32>| {
        p.now += 16_700_000;
        let mut flags = SYNC_FOCUSED | SYNC_APP;
        if let Some(g) = ground {
            flags |= sync_ground_bits(g);
        }
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, flags);
        m.put_text(b"Home");
        m.data[24..28].copy_from_slice(&status.to_le_bytes());
        m.tail[7] = if studio { 2 } else { 0 };
        call(d, p, m);
    };

    let has_ink = |p: &Phone, pred: fn(u32) -> bool| -> bool {
        (0..BAND_H).any(|y| (30..130).any(|x| pred(p.pixel(x, y))))
    };

    // 1. Studio Light (#FFFFFF): zero stone #DDDDDB/#E0DFD8 seam; time uses dark STUDIO_INK.
    p.surface.fill(0xffff_ffff);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    send_sync(&mut d, &mut p, true, Some(0xffff_ffff));
    assert_eq!(p.pixel(2, 2), 0xffff_ffff);
    assert_eq!(p.pixel(360, 8), 0xffff_ffff, "no software camera disk in Studio Light");
    assert_eq!(p.pixel(360, 35), 0xffff_ffff);
    assert_eq!(p.pixel(360, BAND_H - 1), 0xffff_ffff);
    assert!(has_ink(&p, |px| ui::luma(px) < 40), "Studio light band prints dark ink");

    // 2. Switching live to Studio Dark (#0F0F0F -> #000000): top band repaints dark with light ink.
    for dark_ground in [0xff0f_0f0fu32, 0xff00_0000u32] {
        p.surface.fill(dark_ground);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        send_sync(&mut d, &mut p, true, Some(dark_ground));
        assert_eq!(p.pixel(2, 2), dark_ground);
        assert_eq!(p.pixel(360, 8), dark_ground, "no software camera disk in Studio Dark");
        assert_eq!(p.pixel(360, 35), dark_ground);
        assert_eq!(p.pixel(360, BAND_H - 1), dark_ground);
        assert!(has_ink(&p, |px| ui::luma(px) > 200), "Studio dark band prints light ink for {dark_ground:#x}");
    }

    // 3. Elfenbein (#E0DFD8), including Studio form + Elfenbein theme (nothing white-washes it).
    for studio in [false, true] {
        p.surface.fill(0xffe0_dfd8);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        send_sync(&mut d, &mut p, studio, Some(0xffe0_dfd8));
        assert_eq!(p.pixel(200, 0), 0xffe0_dfd8, "studio={studio}: row 0 stays #E0DFD8");
        assert_eq!(p.pixel(360, 0), 0xffe0_dfd8);
        assert_eq!(p.pixel(360, 35), 0xffe0_dfd8, "studio={studio}: camera cutout matches #E0DFD8");
    }

    // 4. Night / Elfenbein dark (#1F1D1C).
    p.surface.fill(0xff1f_1d1c);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    send_sync(&mut d, &mut p, false, Some(0xff1f_1d1c));
    assert_eq!(p.pixel(2, 2), 0xff1f_1d1c);
    assert_eq!(p.pixel(360, 8), 0xff1f_1d1c);
    assert!(has_ink(&p, |px| ui::luma(px) > 200));

    // 5. Omitting SYNC_HAS_GROUND preserves legacy BAND_BG fallback when !band_over_app.
    send_sync(&mut d, &mut p, false, None);
    if !cfg!(band_over_app) {
        assert_eq!(p.pixel(2, 2), ui::BAND_BG);
    }
}

/// How much lower the band's line stands where a camera is beside it (the rows of these tests are the reference's).
const L: u32 = ui::LOWER;

// Verify every pixel in the former camera disk + extra guard margin (x=328..392, y=0..56)
// matches the exact underlying background color with no artificial black disk or violet ring.
fn assert_camera_area_matches(p: &Phone, expected: u32) {
    for y in 0..56u32 {
        for x in 328..392u32 {
            assert_eq!(p.pixel(x, y), expected, "camera cutout pixel ({x}, {y})");
        }
    }
}

fn assert_camera_area_uniform(p: &Phone) {
    let ref_px = p.pixel(360, 24);
    for y in 0..56u32 {
        for x in 328..392u32 {
            assert_eq!(p.pixel(x, y), ref_px, "camera cutout pixel ({x}, {y}) must be uniform");
        }
    }
}

fn assert_classic_panel(p: &Phone, color: u32) {
    let panel = p.panel();
    for y in 0..H {
        for x in 0..W {
            assert_eq!(panel[(y * W + x) as usize], color, "classic pixel ({x},{y})");
        }
    }
}

#[test]
fn camera_cutout_area_restores_contrasting_backgrounds_with_no_software_disk() {
    for layer in [false, true] {
        let (mut d, mut p) = phone_with(None, layer);
        for ground in [0xffff_ffffu32, 0xff00_0000, 0xff0f_0f0f, 0xff00_e040,
            0xffe0_1020, 0xffe0_dfd8, ui::ACCENT] {
            let mut theme = Message::new(EXECUTE, SCREEN_SYNC,
                SYNC_FOCUSED | SYNC_APP | sync_ground_bits(ground));
            theme.put_text(b"Notes");
            theme.tail[7] = 2;
            assert_eq!(call(&mut d, &mut p, theme).op, OK);
            // Forged badge is still denied.
            let mut forged = theme;
            forged.value = SYNC_FOCUSED | SYNC_APP | sync_ground_bits(ui::ACCENT);
            assert_eq!(d.call(&mut p, 99, forged).op, DENIED);
            p.surface.fill(ground);
            for damage in [Rect::new(0, 0, W, H), Rect::new(328, 0, 392, 56)] {
                assert_eq!(show(&mut d, &mut p, damage).op, OK);
                pass(&mut d, &mut p, 100);
                assert_camera_area_matches(&p, ground);
                assert_eq!(p.pixel(360, 800), ground);
            }
        }
    }
}

#[cfg(band_over_app)]
#[test]
fn over_a_dark_page_the_card_is_as_black_and_can_be_told_from_it() {
    let status: u32 = (1 << 31) | (3 * 60 + 28) | (1 << 17) | (87 << 18);
    let (mut d, mut p) = phone(None);
    p.surface.fill(0xff0f_0f0f);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP | sync_ground_bits(0xff0f_0f0f));
    m.put_text(b"Compass");
    m.data[24..28].copy_from_slice(&status.to_le_bytes());
    m.tail[7] = 2;
    call(&mut d, &mut p, m);
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_LOCATION).with_arg(321);
    ask.put_text(b"Compass");
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    only_the_black_or_the_page(|x, y| p.pixel(x, y), "as it sets off");
    for _ in 0..48 {
        p.now += 16_700_000;
        d.tick(&mut p);
    }
    // the page is half as dark again under it, and never so black as the card
    let [x, y, w, h] = trusted::studio_rect(trusted::ALLOW, d.ui.studio_y);
    let deny = trusted::studio_rect(trusted::DENY, d.ui.studio_y);
    assert_eq!((p.pixel(x + 60, y + 6), p.pixel(deny[0] + 60, deny[1] + 6), p.pixel(x + w + 6, y + 60)), (0xffff_ffff, 0xff23_2323, 0xff00_0000));
    assert_eq!((p.pixel(x, y + h + 23), p.pixel(20, 300), p.pixel(360, 1000)), (0xff00_0000, 0xff0e_0e0e, 0xff0e_0e0e));
    pass(&mut d, &mut p, 1000);
    assert_camera_area_matches(&p, ISLAND);
}

#[cfg(band_over_app)]
#[test]
fn camera_cutout_area_has_no_outline_across_prompt_transitions() {
    for (ground, surface) in [(0xffff_ffff, 0xffff_ffff), (0xff0f_0f0f, 0xff0f_0f0f),
        (0xff00_e040, 0xff00_e040), (0xffe0_1020, 0xffe0_1020), (0xff0f_0f0f, 0xffff_ffff)] {
        let (mut d, mut p) = phone(None);
        p.surface.fill(surface);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        let mut sync = Message::new(EXECUTE, SCREEN_SYNC,
            SYNC_FOCUSED | SYNC_APP | sync_ground_bits(ground));
        sync.put_text(b"Notes");
        sync.tail[7] = 2;
        call(&mut d, &mut p, sync);
        pass(&mut d, &mut p, 100);
        assert_camera_area_matches(&p, surface);
        let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_LOCATION).with_arg(321);
        ask.put_text(b"Notes");
        assert_eq!(call(&mut d, &mut p, ask).op, OK);
        // (it comes and goes, and round the camera there is its black, or the page as dark as it is by then: nothing else in any picture)
        let mut still = 0;
        for i in 0..100 {
            let was = p.panel();
            p.now += 16_700_000;
            d.tick(&mut p);
            only_the_black_or_the_page(|x, y| p.pixel(x, y), &format!("{surface:08x}, it comes, picture {i}"));
            still = if p.panel() == was { still + 1 } else { 0 };
        }
        assert!(still > 50, "and once it rests nothing changes any more: {still}");
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        assert_camera_area_matches(&p, ISLAND);
        let [x, y, w, h] = trusted::studio_rect(trusted::DENY, d.ui.studio_y);
        let _ = tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
        let answer = call(&mut d, &mut p, sync);
        assert_eq!(answer.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER);
        for i in 0..60 {
            p.now += 16_700_000;
            d.tick(&mut p);
            only_the_black_or_the_page(|x, y| p.pixel(x, y), &format!("{surface:08x}, it goes, picture {i}"));
        }
        assert_camera_area_matches(&p, surface);
    }
}

// Mission #206: exercise the real Display request handler with an app surface that
// continuously changes underneath it, and check the panel, not just the scene state.
#[test]
fn trusted_prompt_cue_and_controls_survive_app_present_floods() {
    for layer in [false, true] {
        for studio in [false, cfg!(band_over_app)] {
            let (mut d, mut p) = phone_with(None, layer);
            let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            m.put_text(b"Notes");
            m.tail[7] = (studio as u8) << 1;
            call(&mut d, &mut p, m);
            p.surface.fill(ui::ACCENT);
            assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
            let idle_bg = if cfg!(band_over_app) && !layer { ui::ACCENT } else if studio { 0xffff_ffff } else { ui::BAND_BG };
            assert_camera_area_matches(&p, idle_bg);
            assert_eq!(p.pixel(360, 800), ui::ACCENT);
            let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(321);
            ask.put_text(b"Notes");
            // Direct callers that lack the Display endpoint's trusted Runtime badge cannot raise it.
            for badge in [0, 1, 10, 22, 99, u32::MAX] {
                assert_eq!(d.call(&mut p, badge, ask).op, DENIED);
            }
            assert_eq!(call(&mut d, &mut p, ask).op, OK);
            pass(&mut d, &mut p, 1000);
            assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
            let expected_prompt_top = if studio && cfg!(band_over_app) { ISLAND } else { ui::ACCENT };
            assert_camera_area_matches(&p, expected_prompt_top);
            let btn = |b| if studio { trusted::studio_rect(b, d.ui.studio_y) } else { trusted::prompt_rect(b) };
            let [x, y, w, h] = btn(trusted::ALLOW);
            let panel = p.panel();
            let control = Rect::new(x + 16, y + 16, x + w - 16, y + h - 16);
            for (n, damage) in [Rect::new(0, 0, W, H), Rect::new(0, 0, W, BAND_H), control,
                Rect::new(359, 0, 361, 1), Rect::new(0, H - 1, W, H)].into_iter().cycle().take(10).enumerate() {
                p.surface.fill(0xff00_ee00 | n as u32);
                assert_eq!(show(&mut d, &mut p, damage).op, BUSY);
                for yy in control.y0..control.y1 {
                    for xx in control.x0..control.x1 {
                        assert_eq!(p.pixel(xx, yy), panel[(yy * W + xx) as usize], "the real button changed");
                    }
                }
                assert_eq!(p.pixel(360, 8), expected_prompt_top);
            }
            // Repeating the same request is idempotent. Changing any visible metadata is not.
            assert_eq!(call(&mut d, &mut p, ask).op, OK);
            let mut different = ask;
            different.put_text(b"Other app");
            assert_eq!(call(&mut d, &mut p, different).op, DENIED);
            different = ask;
            different.tail[0] = 1;
            assert_eq!(call(&mut d, &mut p, different).op, DENIED);
            assert_eq!(d.ui.prompt.unwrap().title(), b"Notes");
            let _ = tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
            let answer = sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
            assert_eq!(answer.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
            assert_eq!(u32::from_le_bytes(answer.data[..4].try_into().unwrap()), 321);
            assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & EV_ANSWER, 0);
            pass(&mut d, &mut p, 1000);
            assert_camera_area_uniform(&p);
        }
    }
}

#[cfg(band_over_app)]
#[test]
fn unreadable_surface_on_prompt_close_restores_client_and_input() {
    let (mut d, mut p) = phone_with(None, false);
    p.cached = true;
    p.surface.fill(0xff125645);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    front.put_text(b"Notes");
    front.tail[7] = 2;
    call(&mut d, &mut p, front);
    let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    pass(&mut d, &mut p, 2000);
    assert_camera_area_matches(&p, ISLAND);
    // The incoming sheet had a readable app surface. It disappears just
    // before the outgoing sheet starts, so the closing copy is the fallback.
    p.cached = false;
    let [x, y, w, h] = trusted::studio_rect(trusted::ALLOW, d.ui.studio_y);
    let _ = tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert!(!d.comp.scene.covered());
    assert_eq!(p.pixel(360, 800), 0xff125645);
    assert_eq!(p.pixel(360, 8), 0xff125645);
    assert_eq!(tap(&mut d, &mut p, 360, 700), vec![(360, 700, true), (360, 700, false)]);
}

#[test]
fn question_coverage_and_usb_wait_for_the_final_flip() {
    for studio in [false, cfg!(band_over_app)] {
        let (mut d, mut p) = phone_with(None, false);
        p.cached = true;
        p.double_buffered = true;
        p.surface.fill(0xff375421);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        front.put_text(b"Notes");
        front.tail[7] = (studio as u8) << 1;
        call(&mut d, &mut p, front);
        d.ui.pass.usb = true;
        p.keys.usb = true;
        call(&mut d, &mut p, front);
        pass(&mut d, &mut p, 1000);
        assert_ne!(p.usb_word & USB_CLEAR, 0, "USB was clear before the question");
        let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
        assert_eq!(call(&mut d, &mut p, ask).op, OK);
        pass(&mut d, &mut p, 2000);
        let [x, y, w, h] = if studio { trusted::studio_rect(trusted::ALLOW, d.ui.studio_y) } else { trusted::prompt_rect(trusted::ALLOW) };
        let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
        assert!(finger(&mut d, &mut p, x, y, true).is_empty());
        if !studio {
            // Classic's final frame is painted on the answer.
            p.flip_on_commit = true;
        }
        assert!(finger(&mut d, &mut p, x, y, false).is_empty());
        if studio {
            // Studio completes its existing animation, but the last frame's
            // hardware flip has not yet retired.
            assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
            p.now += 1_000_000_000;
            p.flip_on_commit = true;
            d.tick(&mut p);
        }
        assert!(p.flip_pending, "closing frame was submitted");
        p.reclaim_late_flip = true;
        p.now += 2_000_000_000;
        d.tick(&mut p);
        call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_BACK, 0));
        assert!(p.flip_pending, "the late-flip heuristic cannot retire a trusted question");
        assert!(d.comp.scene.covered());
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        assert_eq!(p.usb_word & USB_CLEAR, 0);
        assert!(tap(&mut d, &mut p, 360, 800).is_empty());
        assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY);
        assert_eq!(call(&mut d, &mut p, ask).op, DENIED);
        p.flip_pending = false;
        d.tick(&mut p);
        assert_eq!(mode(&mut d, &mut p), Mode::App);
        assert!(!d.comp.scene.covered());
        assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
        pass(&mut d, &mut p, 1000);
        assert_ne!(p.usb_word & USB_CLEAR, 0, "USB returned only after retirement and hold");
    }
}

#[test]
fn a_pending_prompt_answer_cannot_be_reassigned_to_another_capability() {
    let (mut d, mut p) = phone(None);
    let pid = 84;
    let mic = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(pid);
    let camera = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(pid);
    assert_eq!(call(&mut d, &mut p, mic).op, OK);
    pass(&mut d, &mut p, 2000);
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    assert!(tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32).is_empty());
    // No SCREEN_SYNC has collected the microphone answer. A second
    // capability for this same PID must not replace or inherit that answer.
    assert_eq!(call(&mut d, &mut p, camera).op, DENIED);
    let answer = sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    assert_eq!(answer.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
    assert_eq!(u32::from_le_bytes(answer.data[..4].try_into().unwrap()), pid);

    assert_eq!(call(&mut d, &mut p, camera).op, OK);
    pass(&mut d, &mut p, 2000);
    let [x, y, w, h] = trusted::prompt_rect(trusted::DENY);
    assert!(tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32).is_empty());
    let answer = sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    assert_eq!(answer.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER);
    assert_eq!(u32::from_le_bytes(answer.data[..4].try_into().unwrap()), pid);
}

#[test]
fn focus_loss_during_retirement_does_not_leave_client_covered() {
    let (mut d, mut p) = phone(None);
    p.double_buffered = true;
    p.surface.fill(0xff236153);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    pass(&mut d, &mut p, 2000);
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
    assert!(finger(&mut d, &mut p, x, y, true).is_empty());
    p.flip_on_commit = true;
    assert!(finger(&mut d, &mut p, x, y, false).is_empty());
    assert!(p.flip_pending && d.comp.scene.covered());

    // The visible app leaves while the final normal frame is pending.
    let lost = sync(&mut d, &mut p, 0, "");
    assert_eq!(lost.arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
    assert!(finger(&mut d, &mut p, 360, 800, true).is_empty());
    assert!(finger(&mut d, &mut p, 360, 800, false).is_empty());
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    // Focus can bounce back before the final flip retires. The original
    // sheet still owns the glass and must still own its input.
    assert!(p.flip_pending && d.comp.scene.covered());
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert!(!d.comp.scene.covered());
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn focus_return_under_an_abandoned_question_waits_for_restoration() {
    let (mut d, mut p) = phone(None);
    p.double_buffered = true;
    p.surface.fill(0xff236153);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    pass(&mut d, &mut p, 2000);
    p.flip_pending = true;
    let lost = sync(&mut d, &mut p, 0, "");
    assert_ne!(lost.arg & EV_PROMPT_GONE, 0);
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    p.flip_on_commit = true;
    d.tick(&mut p);
    assert!(p.flip_pending);
    assert_ne!(p.pixel(360, 8), ui::ACCENT);
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn waking_without_a_passcode_cannot_reopen_input_before_question_replacement() {
    let (mut d, mut p) = phone(None);
    p.double_buffered = true;
    p.surface.fill(0xff236153);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(79);
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    pass(&mut d, &mut p, 2000);
    assert_eq!(p.pixel(360, 8), ui::ACCENT);
    p.flip_pending = true;
    assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    p.flip_on_commit = true;
    d.tick(&mut p);
    assert!(p.flip_pending);
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn a_classic_partial_present_retires_the_whole_abandoned_question() {
    let (mut d, mut p) = phone(None);
    p.double_buffered = true;
    p.surface.fill(0xff236153);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    pass(&mut d, &mut p, 2000);
    assert_eq!(p.pixel(360, 8), ui::ACCENT);
    p.flip_on_commit = true;
    let r = d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, PRESENT, 1).with_arg(1));
    assert_eq!(r.op, OK);
    assert!(p.flip_pending);
    assert_classic_panel(&p, 0xff00_ff00);
    sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
    assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
    assert!(tap(&mut d, &mut p, 360, 800).is_empty());
    p.flip_pending = false;
    d.tick(&mut p);
    assert_eq!(mode(&mut d, &mut p), Mode::App);
    assert_eq!(tap(&mut d, &mut p, 360, 800), vec![(360, 800, true), (360, 800, false)]);
}

#[test]
fn an_unpainted_prompt_does_not_arm_during_a_stalled_scanout() {
    for layer in [false, true] {
        let (mut d, mut p) = phone_with(None, layer);
        let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(78);
        ask.put_text(b"Notes");
        p.reclaim_late_flip = true;
        p.flip_pending = true;
        assert_eq!(call(&mut d, &mut p, ask).op, OK);
        assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
        let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
        let (x, y) = ((x + w / 2) as i32, (y + h / 2) as i32);
        p.now += 2_000_000_000;
        d.tick(&mut p);
        call(&mut d, &mut p, Message::new(EXECUTE, SCREEN_BACK, 0));
        assert!(p.flip_pending, "a timeout is not proof that the question reached the glass");
        assert!(tap(&mut d, &mut p, x, y).is_empty());
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & EV_ANSWER, 0);
        // A ready buffer allows paint, not immediate approval. The quiet interval starts here.
        p.flip_pending = false;
        d.tick(&mut p);
        assert_eq!(p.pixel(360, 8), ui::ACCENT);
        assert!(finger(&mut d, &mut p, x, y, true).is_empty());
        assert!(finger(&mut d, &mut p, x, y, false).is_empty());
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & EV_ANSWER, 0);
        assert!(tap(&mut d, &mut p, x, y).is_empty());
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & (EV_ANSWER | EV_ALLOW), EV_ANSWER | EV_ALLOW);
    }
}

#[test]
fn questions_withdraw_on_focus_loss_sleep_and_competing_snapshot() {
    for layer in [false, true] {
        let (mut d, mut p) = phone_with(None, layer);
        let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(79);
        ask.put_text(b"Notes");
        assert_eq!(call(&mut d, &mut p, ask).op, OK);
        let mut snapshot = Message::new(EXECUTE, SCREEN_SNAPSHOT, SNAPSHOT_BEGIN);
        snapshot.data[..4].copy_from_slice(&5u32.to_le_bytes());
        assert_eq!(call(&mut d, &mut p, snapshot).op, OK);
        assert!(d.ui.snapshot_prompt);
        assert_eq!(d.ui.prompt.unwrap().pid, 79);
        assert_eq!(call(&mut d, &mut p, ask).op, DENIED);
        let mut cancel = snapshot;
        cancel.value = SNAPSHOT_CANCEL;
        assert_eq!(call(&mut d, &mut p, cancel).op, OK);
        assert!(!d.ui.snapshot_prompt);
        assert_eq!(d.ui.prompt.unwrap().pid, 79);
        assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & EV_ANSWER, 0);
        let lost = sync(&mut d, &mut p, 0, "");
        assert_eq!(lost.arg & (EV_PROMPT_GONE | EV_ANSWER), EV_PROMPT_GONE);
        assert_eq!(u32::from_le_bytes(lost.data[16..20].try_into().unwrap()), 79);
        assert!(d.ui.prompt.is_none());
        assert_eq!(call(&mut d, &mut p, ask).op, DENIED);
        sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
        assert_eq!(call(&mut d, &mut p, ask).op, OK);
        assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
        let awake = sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes");
        assert_eq!(awake.arg & (EV_PROMPT_GONE | EV_ANSWER), EV_PROMPT_GONE);
        assert!(d.ui.prompt.is_none());
        // A snapshot confirmation itself cannot be replaced by an app asking for a permission.
        let mut focused = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        focused.put_text(b"Notes");
        // put_text covers the tail; set the foreground identity last.
        focused.tail[..4].copy_from_slice(&5u32.to_le_bytes());
        call(&mut d, &mut p, focused);
        show(&mut d, &mut p, Rect::new(0, 0, W, H));
        snapshot.value = SNAPSHOT_ASK_GRANT;
        assert_eq!(call(&mut d, &mut p, snapshot).op, OK);
        assert!(d.ui.snapshot_prompt);
        assert_eq!(call(&mut d, &mut p, ask).op, DENIED);
        assert!(d.ui.prompt.is_none());
    }
}

#[cfg(band_over_app)]
#[test]
fn band_handoff_is_cancelled_when_a_trusted_prompt_covers_the_screen() {
    let (mut d, mut p) = phone(None);
    assert!(finger(&mut d, &mut p, 360, 5, true).is_empty());
    assert_eq!(finger(&mut d, &mut p, 360, 100, true), vec![(360, 5, true), (360, 100, true)]);
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(83);
    ask.put_text(b"Notes");
    assert_eq!(call(&mut d, &mut p, ask).op, OK);
    // The app receives only the old location at cancellation, never the new location under the prompt.
    let reports = finger(&mut d, &mut p, 580, 1000, true);
    assert_eq!(reports, vec![(360, 100, false)]);
    assert!(finger(&mut d, &mut p, 580, 1000, false).is_empty());
    assert_eq!(sync(&mut d, &mut p, SYNC_FOCUSED | SYNC_APP, "Notes").arg & EV_ANSWER, 0);
}

#[test]
fn installation_change_is_a_separate_display_answer() {
    let (mut d, mut p) = phone(None);
    let sync = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    d.call(&mut p, OPEN, sync);
    let pid = 0x7fff_fffb;
    let mut prompt = Message::new(EXECUTE, SCREEN_PROMPT, CAP_INSTALL_CHANGE).with_arg(pid);
    prompt.put_text(b"notes");
    for (i, text) in [b"".as_slice(), b"Adds camera mic"].iter().enumerate() {
        let mut m = Message::new(EXECUTE, SCREEN_PROMPT_WHY, i as u32).with_arg(pid);
        m.put_text(text);
        assert_eq!(d.call(&mut p, OPEN, m).op, OK);
    }
    assert_eq!(d.call(&mut p, OPEN, prompt).op, OK);
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    let r = d.call(&mut p, OPEN, sync);
    assert_eq!(r.arg & (EV_ANSWER | EV_ALLOW | EV_CREDENTIAL_MIGRATION), EV_ANSWER | EV_ALLOW);
    assert_eq!(u32::from_le_bytes(r.data[..4].try_into().unwrap()), pid);
}

#[test]
fn protected_migration_prompt_checks_foreground_and_distinguishes_its_answer() {
    let (mut d, mut p) = phone(None);
    let sync_pid = |d: &mut Display, p: &mut Phone, pid: u32| {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(b"Store");
        m.tail[..4].copy_from_slice(&pid.to_le_bytes());
        d.call(p, OPEN, m)
    };
    sync_pid(&mut d, &mut p, 42);
    let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, CAP_CREDENTIAL_MIGRATION).with_arg(42);
    ask.put_text(b"Signal");
    let mut bad = ask;
    bad.arg = 43;
    assert_eq!(d.call(&mut p, OPEN, bad).op, DENIED);
    assert_eq!(d.call(&mut p, OPEN, ask).op, OK);
    let [x, y, w, h] = trusted::prompt_rect(trusted::ALLOW);
    p.now += 2_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    assert_eq!(d.call(&mut p, OPEN, ask).op, DENIED, "an uncollected answer cannot approve another migration");
    let r = sync_pid(&mut d, &mut p, 42);
    assert_eq!(r.arg & (EV_ANSWER | EV_ALLOW | EV_CREDENTIAL_MIGRATION), EV_ANSWER | EV_ALLOW | EV_CREDENTIAL_MIGRATION);
    assert_eq!(d.call(&mut p, OPEN, ask).op, OK);
    sync_pid(&mut d, &mut p, 99);
    p.now += 1_000_000_000;
    tap(&mut d, &mut p, (x + w / 2) as i32, (y + h / 2) as i32);
    let r = sync_pid(&mut d, &mut p, 99);
    assert_eq!(r.arg & EV_ALLOW, 0, "focus loss withdraws credential migration");
}

#[test]
fn permission_prompt_removes_camera_disk_and_ring_while_preserving_safeguards() {
    for layer in [false, true] {
        for studio in [false, cfg!(band_over_app)] {
            let (mut d, mut p) = phone_with(None, layer);
            let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
            front.put_text(b"Notes");
            front.tail[7] = (studio as u8) << 1;
            assert_eq!(call(&mut d, &mut p, front).op, OK);

            // 1. Contrasting background (pure white): zero software black disk or violet ring.
            p.surface.fill(0xffff_ffff);
            assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
            let idle_bg = if (cfg!(band_over_app) && !layer) || studio { 0xffff_ffff } else { ui::BAND_BG };
            assert_camera_area_matches(&p, idle_bg);

            // 2. Prompt provenance: untrusted badges are denied.
            let mut ask = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_CAMERA).with_arg(401);
            ask.put_text(b"Notes");
            for badge in [0, 1, 22, 99] {
                assert_eq!(d.call(&mut p, badge, ask).op, DENIED);
            }

            // 3. Visible-before-tap: a stalled scanout prevents arming and tapping before paint.
            p.flip_pending = true;
            assert_eq!(call(&mut d, &mut p, ask).op, OK);
            assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
            let [x, y, w, h] = if studio { studio_key(trusted::CAP_CAMERA, b"Notes") } else { trusted::prompt_rect(trusted::ALLOW) };
            let (tx, ty) = ((x + w / 2) as i32, (y + h / 2) as i32);
            p.now += 2_000_000_000;
            d.tick(&mut p);
            assert!(tap(&mut d, &mut p, tx, ty).is_empty());
            assert_eq!(call(&mut d, &mut p, front).arg & EV_ANSWER, 0, "unpainted prompt must not arm");

            // 4. Settled prompt has no software camera disk or violet ring; app presents stay blocked.
            p.flip_pending = false;
            d.tick(&mut p);
            pass(&mut d, &mut p, 1000);
            assert_eq!(mode(&mut d, &mut p), Mode::Prompt);
            let prompt_bg = if studio && cfg!(band_over_app) { ISLAND } else { ui::ACCENT };
            assert_camera_area_matches(&p, prompt_bg);
            assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, BUSY, "app presents stay blocked while covered");

            // 5. Immutable request: changing visible metadata on the active prompt is denied.
            let mut mutated = ask;
            mutated.put_text(b"Spoofed");
            assert_eq!(call(&mut d, &mut p, mutated).op, DENIED);
            assert_eq!(d.ui.prompt.unwrap().title(), b"Notes");

            // 6. Cancel-on-app-switch (focus loss) withdraws without allowing and restores clean top area.
            let lost = sync(&mut d, &mut p, 0, "");
            assert_eq!(lost.arg & (EV_PROMPT_GONE | EV_ANSWER), EV_PROMPT_GONE);
            assert!(d.ui.prompt.is_none());
            assert_camera_area_uniform(&p);

            // 7. Cancel-on-sleep (POWER 1) withdraws without allowing and restores clean top area.
            assert_eq!(call(&mut d, &mut p, front).op, OK);
            assert_eq!(call(&mut d, &mut p, ask).op, OK);
            pass(&mut d, &mut p, 1000);
            assert_camera_area_matches(&p, prompt_bg);
            assert_eq!(d.call(&mut p, RUNTIME_BADGE, Message::new(EXECUTE, POWER, 1)).op, OK);
            let woke = call(&mut d, &mut p, front);
            assert_eq!(woke.arg & (EV_PROMPT_GONE | EV_ANSWER), EV_PROMPT_GONE);
            assert!(d.ui.prompt.is_none());
            assert_camera_area_uniform(&p);
        }
    }
}

#[test]
fn dual_pipe_vulkan_snapshot_captures_completed_front_while_overlay_flips_and_preserves_guards() {
    let (mut d, mut p) = phone_with(None, true);
    p.layer_alpha = true;
    p.double_buffered = true;
    p.overlay_h = BAND_H;

    let sync_pid = |d: &mut Display, p: &mut Phone, pid: u32, title: &[u8]| {
        let mut m = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
        m.put_text(title);
        m.tail[..4].copy_from_slice(&pid.to_le_bytes());
        call(d, p, m)
    };
    let read_rgb = |d: &mut Display, p: &mut Phone, id: u32, requester: u32| -> Vec<u8> {
        let mut out = Vec::with_capacity(SNAPSHOT_BYTES);
        while out.len() < SNAPSHOT_BYTES {
            let mut m = Message::new(EXECUTE, SCREEN_SNAPSHOT, SNAPSHOT_READ).with_arg(id);
            m.data[..4].copy_from_slice(&requester.to_le_bytes());
            let r = call(d, p, m);
            assert_eq!(r.op, OK);
            out.extend_from_slice(&r.text()[..r.arg as usize]);
        }
        out
    };

    // Frame 1 of Sandwake (pid 42): latched onto VIG0 front buffer.
    sync_pid(&mut d, &mut p, 42, b"Sandwake v22");
    p.surface.fill(0xffc2_8430); // warm desert sand
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
    d.comp.frame_done(&mut p, false);
    assert!(d.comp.layer.is_some());
    assert!(d.comp.front.is_some());

    // Frame 2 of Sandwake (pid 42): staged in `pending`, while DMA0 band flip is in flight (`flip_pending = true`),
    // and the player's thumb is held on screen steering (`finger = Some`).
    p.surface.fill(0xff10_2030); // next frame not yet latched on glass
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
    assert!(d.comp.pending.is_some());
    p.flip_pending = true;
    p.layer_front_ready = Some(true);
    let _ = finger(&mut d, &mut p, 360, 1200, true);

    // 1. Standing granted snapshot succeeds while DMA0 flips and touch is held, capturing the
    //    complete latched front frame (warm desert sand, NOT the unlatched next frame).
    d.ui.pass.screen = true;
    let mut granted = Message::new(EXECUTE, SCREEN_SNAPSHOT, SNAPSHOT_BEGIN_GRANTED);
    granted.data[..4].copy_from_slice(&7u32.to_le_bytes());
    let rep = call(&mut d, &mut p, granted);
    assert_eq!(rep.op, OK, "steady dual-pipe app capture must not fail with BUSY while DMA0 flips");
    let rgb = read_rgb(&mut d, &mut p, rep.arg, 7);
    let mid = (400 * SNAPSHOT_W + 180) * 3;
    assert_eq!(&rgb[mid..mid + 3], &[0xc2, 0x84, 0x30]);

    // 2. Non-granted snapshot (shows confirmation prompt) still rejects while a finger is down.
    let mut ask = Message::new(EXECUTE, SCREEN_SNAPSHOT, SNAPSHOT_BEGIN);
    ask.data[..4].copy_from_slice(&7u32.to_le_bytes());
    assert_eq!(call(&mut d, &mut p, ask).op, BUSY);
    let _ = finger(&mut d, &mut p, 360, 1200, false);

    // 3. Unready front alpha overlay (e.g. initial dual-pipe transition from Lock/Prompt) rejects with BUSY.
    p.layer_front_ready = Some(false);
    assert_eq!(call(&mut d, &mut p, granted).op, BUSY);
    p.layer_front_ready = Some(true);

    // 4. App switch transition: foreground PID changes to 99 and its first frame is still in `pending`
    //    while `front` holds pid 42's frame -> must return BUSY rather than capturing wrong app.
    d.comp.frame_done(&mut p, false); // flush pid 42's pending frame first
    sync_pid(&mut d, &mut p, 99, b"Settings");
    p.surface.fill(0xff22_66aa); // Settings frame
    assert_eq!(show(&mut d, &mut p, Rect::new(0, 0, W, H)).op, OK);
    assert!(d.comp.pending.is_some());
    assert_eq!(call(&mut d, &mut p, granted).op, BUSY, "must not capture previous app during switch");

    // Once Settings' first frame latches onto `front`, capture succeeds with Settings' pixels.
    d.comp.frame_done(&mut p, false);
    let rep = call(&mut d, &mut p, granted);
    assert_eq!(rep.op, OK);
    let rgb = read_rgb(&mut d, &mut p, rep.arg, 7);
    assert_eq!(&rgb[mid..mid + 3], &[0x22, 0x66, 0xaa]);
}

/// A granted capture's word for itself is nothing: only the yes on Display's own sheet counts.
#[test]
fn a_standing_capture_needs_the_approval_display_collected() {
    let (mut d, mut p) = phone(None);
    let mut front = Message::new(EXECUTE, SCREEN_SYNC, SYNC_FOCUSED | SYNC_APP);
    front.put_text(b"Settings");
    front.tail[..4].copy_from_slice(&5u32.to_le_bytes());
    call(&mut d, &mut p, front);
    show(&mut d, &mut p, Rect::new(0, 0, W, H));
    let ask = |d: &mut Display, p: &mut Phone, what: u32, id: u32| {
        let mut m = Message::new(EXECUTE, SCREEN_SNAPSHOT, what).with_arg(id);
        m.data[..4].copy_from_slice(&5u32.to_le_bytes());
        call(d, p, m)
    };
    let answer = |d: &mut Display, p: &mut Phone, button: u8| {
        let r = ask(d, p, SNAPSHOT_ASK_GRANT, 0);
        assert_eq!(r.op, OK);
        // Not before it was answered, and the answer is not for the caller to give.
        assert_eq!(ask(d, p, SNAPSHOT_TAKE_GRANT, r.arg).op, DENIED);
        pass(d, p, 1000);
        let [x, y, w, h] = trusted::snapshot_rect(button);
        tap(d, p, (x + w / 2) as i32, (y + h / 2) as i32);
        r.arg
    };
    let denied = |d: &mut Display, p: &mut Phone| {
        let r = ask(d, p, SNAPSHOT_BEGIN_GRANTED, 0);
        assert_eq!((r.op, r.value & ST_SCREEN_ALLOWED, d.ui.snapshot_prompt), (DENIED, 0, false));
    };
    denied(&mut d, &mut p);
    let id = answer(&mut d, &mut p, trusted::DENY);
    assert_eq!(ask(&mut d, &mut p, SNAPSHOT_TAKE_GRANT, id).op, DENIED);
    denied(&mut d, &mut p);
    // A yes that Storage does not keep is none.
    ask(&mut d, &mut p, SNAPSHOT_CANCEL, 0);
    p.keys.usb_stuck = true;
    let id = answer(&mut d, &mut p, trusted::ALLOW);
    assert_eq!(ask(&mut d, &mut p, SNAPSHOT_TAKE_GRANT, id).op, INVALID);
    p.keys.usb_stuck = false;
    denied(&mut d, &mut p);

    let id = answer(&mut d, &mut p, trusted::ALLOW);
    let r = ask(&mut d, &mut p, SNAPSHOT_TAKE_GRANT, id);
    assert!(r.op == OK && r.value & ST_SCREEN_ALLOWED != 0 && p.keys.screen && !p.keys.usb);
    pass(&mut d, &mut p, 1000);
    let r = ask(&mut d, &mut p, SNAPSHOT_BEGIN_GRANTED, 0);
    assert_eq!(r.op, OK);
    // Kept over a restart; taken back it is gone at once, with the frame it had allowed.
    let mut again = Display::new();
    assert!(sync(&mut again, &mut p, SYNC_FOCUSED | SYNC_APP, "Settings").value & ST_SCREEN_ALLOWED != 0);
    assert_eq!(ask(&mut d, &mut p, SNAPSHOT_REVOKE_GRANT, 0).op, OK);
    assert_eq!(ask(&mut d, &mut p, SNAPSHOT_READ, r.arg).op, DENIED);
    assert!(!p.keys.screen);
    denied(&mut d, &mut p);
}

#[test]
fn night_light_reaches_the_display_board() {
    let (mut d, mut p) = phone(None);
    p.tints = Some(Vec::new());
    for rgb in [[255, 210, 167], [255; 3]] {
        let value = u32::from_le_bytes([rgb[0], rgb[1], rgb[2], 0]);
        let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_NIGHT, value));
        assert_eq!((r.op, r.arg), (OK, 1));
    }
    assert_eq!(p.tints.take().unwrap(), [[255, 210, 167], [255; 3]]);
    let r = d.call(&mut p, OPEN, Message::new(EXECUTE, SCREEN_NIGHT, 0xffffff));
    assert_eq!((r.op, r.arg), (OK, 0), "a board without colour correction requests the existing fallback");
}
