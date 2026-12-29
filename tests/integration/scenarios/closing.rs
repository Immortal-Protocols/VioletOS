//! An application swiped home, or opened from its tile, frame by frame, composed as the phone
//! composes it: the runtime's movement (runtime/open/app_motion.rs) read into a plan as device.rs
//! `render_motion` reads it, and drawn by runtime/open/motion_draw.rs over Home's frame. The
//! owner, 8 and 9 December: closing Settings showed its name twice, offset, its gear twice at two
//! sizes, and Home's tiles half drawn at the window's edges, "a clone of the other app"; an
//! opening drew the same twice. Every frame must be one picture at a time in the window (the
//! tile's face, its plain box, or the app) over Home at rest, with the tile's place Home's ground
//! while the window is away; closing ends as the tile itself, opening as the app itself.
use crate::open::app_motion::{card_face, home_face, shape_way, Motion, Tile};
use crate::open::motion_draw::{behind_row, draw, Plan, Rect, H, W};

/// Home's ground: blue 0x11. Home's tiles: blue 0x55. The app: blue 0xAA. A pixel mixed from
/// the app's alone keeps its blue; one with Home or a tile in it does not.
const GROUND: u32 = 0xff20_2011;
const APP_BLUE: u32 = 0xaa;

/// The tiles of Studio's Home (owner-home-native: Missions across, Music and Recorder halves,
/// Settings a row at the foot) and a classic quarter, each closed into in turn.
const TILES: [Tile; 4] = [
    Tile { x: 24, y: 80, w: 672, h: 330 },
    Tile { x: 24, y: 420, w: 332, h: 330 },
    Tile { x: 24, y: 1270, w: 332, h: 160 },
    Tile { x: 368, y: 1100, w: 160, h: 160 },
];

/// Studio's tiles are 23 round (46 device px), and Home says so in its list (land.rs `list`).
const CORNER: i32 = 46;

fn home() -> Vec<u32> {
    let mut px = vec![GROUND; W * H];
    for (n, t) in TILES.iter().enumerate() {
        for y in t.y.max(0)..(t.y + t.h).min(H as i32) {
            for x in t.x..t.x + t.w {
                // (round corners: the ground outside them)
                let (dx, dy) = ((x - t.x).min(t.x + t.w - 1 - x), (y - t.y).min(t.y + t.h - 1 - y));
                if dx < CORNER && dy < CORNER && (CORNER - dx).pow(2) + (CORNER - dy).pow(2) > CORNER * CORNER {
                    continue;
                }
                // every tile its own pattern (its name, its picture)
                let v = ((x * 7 + y * 13 + n as i32 * 61) & 0xff) as u32;
                px[y as usize * W + x as usize] = 0xff00_0000 | (v << 16) | ((n as u32 * 40) << 8) | 0x55;
            }
        }
    }
    px
}

/// The app: its foot (the last tenth of its rows) all red 0xFF, every other row's red under 0x80.
fn app() -> Vec<u32> {
    (0..W * H)
        .map(|i| {
            let red = if i / W >= H * 9 / 10 { 0xff } else { ((i * 31) & 0x7f) as u32 };
            0xff00_0000 | red << 16 | (((i / W * 3) & 0xff) as u32) << 8 | APP_BLUE
        })
        .collect()
}

/// One frame as render_motion draws it (Display's band rows are its own: none here).
fn compose(dst: &mut [u32], m: &Motion, app: &[u32], home: &[u32]) -> Plan {
    compose_with(dst, m, Some(app), home)
}

/// `compose`, the app's frame there or not yet (a cold app).
fn compose_with(dst: &mut [u32], m: &Motion, app: Option<&[u32]>, home: &[u32]) -> Plan {
    // (the tile's corner as device.rs reads it from Home's list)
    let look = m.look(m.corner.unwrap_or(16));
    let rect = |t: Tile| Rect { x: t.x, y: t.y, w: t.w, h: t.h };
    let plan = Plan {
        rect: rect(look.rect),
        tile: rect(m.tile),
        corner: look.corner,
        cover: look.cover,
        plain: look.plain,
        keep: look.keep,
        hole: look.hole.zip(m.ground).map(|(t, g)| (rect(t), g)),
        in_place: !m.at_home,
        over: false,
        band: 0,
        small: look.small,
        zoom: look.zoom,
        ground: m.ground.unwrap_or(0xff00_0000),
    };
    draw(dst, &plan, app, home, None, |y| m.tile.face_row(look.rect, y));
    plan
}

/// Home as a closing shows it round the window (darkened and made a little smaller behind a
/// held window, closeToTile.behind; whole as it lands), the tile's place the ground while the
/// window is away from it.
fn behind(home: &[u32], plan: &Plan) -> Vec<u32> {
    let mut out = vec![0u32; W * H];
    for y in 0..H {
        behind_row(home, plan, y, &mut out[y * W..(y + 1) * W]);
    }
    out
}

/// Every pixel of one frame checked: what is round the window is Home at rest; what is in it,
/// while no face lies over it, is the app's alone; the tile is never seen beside the window.
fn check(dst: &[u32], plan: &Plan, home: &[u32], tile: Tile, what: &str) {
    let r = plan.rect;
    let c = plan.corner.max(0);
    let round = behind(home, plan);
    for (i, &px) in dst.iter().enumerate() {
        let (x, y) = ((i % W) as i32, (i / W) as i32);
        let inside = x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h;
        let rest = round[i];
        if !inside {
            assert_eq!(px, rest, "{what}: Home at rest round the window at {x},{y} (window {r:?})");
            continue;
        }
        // (the window's rounded corners show Home there)
        let in_corner = (x < r.x + c || x >= r.x + r.w - c) && (y < r.y + c || y >= r.y + r.h - c);
        let from_app = px & 0xff == APP_BLUE;
        if plan.cover == 0 && plan.plain == 0 {
            assert!(from_app || (in_corner && px == rest), "{what}: only the app in its window at {x},{y}: {px:08x} (window {r:?})");
        }
        // the face whole (with what is left of the box): nothing of the app in it, the tile's alone
        if plan.cover > 0 && plan.cover + plan.plain == 256 && !in_corner {
            assert_eq!(px & 0xff, 0x55, "{what}: the face and the app over each other at {x},{y}: {px:08x} ({} {})", plan.cover, plain_of(plan));
        }
    }
    // the whole app shown (the window the glass's shape): its foot at the window's foot, every row
    // of it there, none held at another (9 December: rows were held at the frame's width, a grey
    // box with two lines down the window's lower half on the phone)
    if plan.cover == 0 && plan.plain == 0 && (r.h * W as i32 - r.w * H as i32).abs() <= 2 * W as i32 && r.h >= 60 {
        let row = (r.y + r.h - 3).clamp(0, H as i32 - 1) as usize;
        let mid = (r.x + r.w / 2).clamp(0, W as i32 - 1) as usize;
        assert!((dst[row * W + mid] >> 16) & 0xff >= 0xe0, "{what}: the app's foot at the window's foot: {:08x} (window {r:?})", dst[row * W + mid]);
        let above = (r.y + r.h * 8 / 10).clamp(0, H as i32 - 1) as usize;
        assert!((dst[above * W + mid] >> 16) & 0xff < 0xa0, "{what}: the app's rows above its foot: {:08x} (window {r:?})", dst[above * W + mid]);
    }
    // the app under the face only while the face comes (closeToTile.face: the app whole under it
    // until it is 0.9 there, gone with it), never the face under the app
    let app_share = 256 - plan.cover - plan.plain;
    assert!(plan.cover < 230 || app_share <= 26, "{what}: the app over a face nearly whole: {} {}", plan.cover, plan.plain);
    // the tile's own pixels are nowhere beside the window
    if plan.rect != (Rect { x: tile.x, y: tile.y, w: tile.w, h: tile.h }) {
        assert!(plan.hole.is_some(), "{what}: the tile's place is the ground while the window is away");
    }
}

fn plain_of(plan: &Plan) -> u32 {
    plan.plain
}

fn swipe(tile: Tile, steps: u64, stride: i32, what: &str) -> usize {
    let (home, app) = (home(), app());
    let mut m = Motion::opened(1, tile, 0);
    m.at_home = true;
    m.ground = Some(GROUND);
    m.corner = Some(CORNER);
    let frame = 16_666_667u64;
    m.grab(360, 1590, 0);
    let mut dst = vec![0u32; W * H];
    let mut frames = 0;
    for k in 1..=steps {
        m.moved(360, 1590 - k as i32 * stride, k * frame);
        // (as device.rs motion_tick: the window drawn where the finger is at the refresh)
        m.advance(k * frame);
        let plan = compose(&mut dst, &m, &app, &home);
        check(&dst, &plan, &home, tile, &format!("{what}: held, frame {k}"));
        frames += 1;
    }
    let at = steps * frame + 2_000_000;
    m.release(at);
    let mut corners = Vec::new();
    assert_eq!(m.goal, 0.0, "{what}: let go home");
    let mut t = at;
    for n in 1..=120 {
        t += frame;
        let done = m.advance(t);
        let plan = compose(&mut dst, &m, &app, &home);
        check(&dst, &plan, &home, tile, &format!("{what}: let go, frame {n}"));
        corners.push(plan.corner);
        let look = m.look(16);
        if !done {
            // the face by how far the window's shape has turned into the tile's
            let way = shape_way(tile, look.rect);
            assert_eq!((plan.cover, plan.plain), card_face(way), "{what}: the face by the shape, at {way}");
            assert!(plan.cover == 0 || way >= 0.4, "{what}: no face before the shape is 0.4 of the way: {way}");
        }
        frames += 1;
        if done {
            // the corner goes from the glass's to the tile's own with the size, never at once
            assert!(corners.windows(2).all(|w| (w[1] - w[0]).abs() <= 2), "{what}: corners {corners:?}");
            assert_eq!(plan.corner, CORNER, "{what}: in its tile, the tile's own corner");
            // the last frame is the tile itself: Home at rest, all of it
            assert_eq!(plan.rect, Rect { x: tile.x, y: tile.y, w: tile.w, h: tile.h }, "{what}");
            assert_eq!(plan.cover, 256, "{what}");
            assert!(dst == home, "{what}: the last frame is Home at rest, the tile in its place");
            return frames;
        }
    }
    panic!("{what}: never landed");
}

#[test]
fn a_window_swiped_home_is_one_picture_of_the_app_over_home_at_rest() {
    for (n, tile) in TILES.iter().enumerate() {
        // a slow drag and a flick, each into every tile
        let slow = swipe(*tile, 24, 30, &format!("tile {n}, slow"));
        let flick = swipe(*tile, 6, 70, &format!("tile {n}, flick"));
        assert!(slow > 24 && flick > 6);
    }
}

#[test]
fn a_window_sent_home_without_a_finger_is_the_app_alone_until_it_lands() {
    // the band held for a second: os/shell.js close(), from rest
    let (home, app) = (home(), app());
    for (n, tile) in TILES.iter().enumerate() {
        let mut m = Motion::closing(1, *tile, 0);
        m.at_home = true;
        m.ground = Some(GROUND);
        m.corner = Some(CORNER);
        let mut dst = vec![0u32; W * H];
        let mut t = 0;
        for f in 1..=120 {
            t += 16_666_667;
            let done = m.advance(t);
            let plan = compose(&mut dst, &m, &app, &home);
            check(&dst, &plan, &home, *tile, &format!("tile {n}, sent home, frame {f}"));
            if done {
                assert!(dst == home, "tile {n}: lands as the tile itself");
                break;
            }
            assert!(f < 120);
        }
    }
}

/// A tap's opening: `cold` frames before the app has drawn its first. Each frame checked as a
/// close's; the shares go face, box, app and never back; the app comes out of the box, never at
/// once, however late it drew; the last frame is the app itself.
fn tap_open(tile: Tile, cold: u64, what: &str) {
    let (home, app) = (home(), app());
    let mut m = Motion::opening(1, tile, 0);
    m.at_home = true;
    m.ground = Some(GROUND);
    m.corner = Some(CORNER);
    let mut dst = vec![0u32; W * H];
    let (mut t, mut last) = (0u64, (256u32, 0u32, 0u32));
    let mut corner = CORNER;
    for f in 1..=120u64 {
        t += 16_666_667;
        let ready = f > cold;
        // (as device.rs motion_tick: whether the app has a frame, then the movement on)
        m.surface(ready);
        let done = m.advance(t);
        let plan = compose_with(&mut dst, &m, ready.then_some(&app[..]), &home);
        let what = format!("{what}, frame {f}");
        check(&dst, &plan, &home, tile, &what);
        let shares = (plan.cover, plan.plain, 256 - plan.cover - plan.plain);
        // the corner from the tile's own to the glass's with the size, never at once (none at
        // full size: the app at rest is not cut, and the glass rounds it as much)
        if f == 1 {
            assert!(plan.corner >= CORNER && plan.corner <= CORNER + 2, "{what}: from the tile's own corner: {}", plan.corner);
        } else if !done {
            assert!((plan.corner - corner).abs() <= 2, "{what}: corner {corner} then {}", plan.corner);
        } else {
            assert_eq!(plan.corner, 0);
        }
        corner = plan.corner;
        if !ready {
            assert_eq!(shares.2, 0, "{what}: no app before it has drawn: {shares:?}");
        }
        assert!(shares.0 <= last.0 && shares.2 >= last.2, "{what}: face, box, app, never back: {last:?} then {shares:?}");
        assert!(shares.2 <= last.2 + 192, "{what}: the app comes out of the box, never at once: {last:?} then {shares:?}");
        last = shares;
        if done {
            assert_eq!(shares, (0, 0, 256), "{what}");
            assert!(dst == app, "{what}: the last frame is the app itself");
            return;
        }
    }
    panic!("{what}: never opened");
}

#[test]
fn a_tap_opens_out_of_the_tile_one_picture_at_a_time() {
    for (n, tile) in TILES.iter().enumerate() {
        tap_open(*tile, 0, &format!("tile {n}, warm"));
        // a cold app: its first frame after two frames, and after the window has grown far
        tap_open(*tile, 2, &format!("tile {n}, first frame late"));
        tap_open(*tile, 14, &format!("tile {n}, first frame very late"));
    }
}

/// The frames of a close as pictures, for the eye: with CLOSE_FRAMES set to a folder, and
/// CLOSE_HOME and CLOSE_APP to raw 720 x 1600 0xAARRGGBB frames (little-endian), each frame of
/// a swipe into the tile CLOSE_TILE ("x y w h") is written there as a PPM.
#[test]
#[ignore]
fn close_frames_for_the_eye() {
    let read = |var: &str| -> Option<Vec<u32>> {
        let bytes = std::fs::read(std::env::var(var).ok()?).ok()?;
        Some(bytes.chunks_exact(4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]])).collect())
    };
    let (Ok(out), Some(home), Some(app)) = (std::env::var("CLOSE_FRAMES"), read("CLOSE_HOME"), read("CLOSE_APP")) else { return };
    let t: Vec<i32> = std::env::var("CLOSE_TILE").unwrap_or_default().split_whitespace().filter_map(|w| w.parse().ok()).collect();
    let tile = Tile { x: t[0], y: t[1], w: t[2], h: t[3] };
    let ground = home[(tile.y as usize - 4) * W + tile.x as usize + tile.w as usize / 2];
    let mut m = Motion::opened(1, tile, 0);
    m.at_home = true;
    m.ground = Some(ground);
    let frame = 16_666_667u64;
    m.grab(360, 1590, 0);
    let mut dst = vec![0u32; W * H];
    let mut n = 0;
    let mut write = |dst: &[u32], n: usize| {
        let mut ppm = format!("P6 {W} {H} 255\n").into_bytes();
        for p in dst {
            ppm.extend_from_slice(&[(p >> 16) as u8, (p >> 8) as u8, *p as u8]);
        }
        std::fs::write(format!("{out}/close-{n:03}.ppm"), ppm).unwrap();
    };
    let say = |m: &Motion, n: usize| {
        let l = m.look(16);
        std::eprintln!("frame {n}: p {:.3} window {:?} cover {} plain {} hole {}", m.p, l.rect, l.cover, l.plain, l.hole.is_some());
    };
    // (CLOSE_OPEN set: a tap's opening out of the tile instead)
    if std::env::var("CLOSE_OPEN").is_ok() {
        let mut m = Motion::opening(1, tile, 0);
        m.at_home = true;
        m.ground = Some(ground);
        let mut t = 0;
        loop {
            t += frame;
            m.surface(true);
            let done = m.advance(t);
            compose(&mut dst, &m, &app, &home);
            n += 1;
            say(&m, n);
            write(&dst, n);
            if done || n > 60 {
                return;
            }
        }
    }
    for k in 1..=12u64 {
        m.moved(360, 1590 - k as i32 * 45, k * frame);
        m.advance(k * frame);
        compose(&mut dst, &m, &app, &home);
        n += 1;
        say(&m, n);
        write(&dst, n);
    }
    let mut t = 12 * frame + 2_000_000;
    m.release(t);
    loop {
        t += frame;
        let done = m.advance(t);
        compose(&mut dst, &m, &app, &home);
        n += 1;
        say(&m, n);
        write(&dst, n);
        if done || n > 80 {
            break;
        }
    }
}

/// On a phone, 24 December: Arrakis exits as it is swiped home. Home, in front since the finger let go,
/// stood small and dim under two of its own pictures for a minute: the movement was dropped with
/// its app and nobody showed Home again.
#[test]
fn an_app_gone_on_its_way_home_leaves_home_whole() {
    let (home, app) = (home(), app());
    let frame = 16_666_667u64;
    let mut m = Motion::opened(1, TILES[1], 0);
    m.at_home = true;
    m.ground = Some(GROUND);
    assert!(!m.leaves_home_undrawn(true) && !m.leaves_home_undrawn(false), "an app standing whole");
    m.grab(360, 1590, 0);
    for k in 1..=6 {
        m.moved(360, 1590 - k as i32 * 70, k * frame);
        m.advance(k * frame);
    }
    m.release(6 * frame + 2_000_000);
    let mut dst = vec![0u32; W * H];
    let mut t = 6 * frame + 2_000_000;
    let mut dim = 0;
    loop {
        t += frame;
        if m.advance(t) {
            break;
        }
        compose(&mut dst, &m, &app, &home);
        dim += u32::from(dst != home);
        assert!(m.leaves_home_undrawn(true), "its last drawing is not Home");
        assert!(!m.leaves_home_undrawn(false), "another app in front shows itself");
    }
    assert!(dim > 3, "{dim} frames of the way were not Home at rest");
    // device.rs is not built for the host: its way out for a movement whose app is gone.
    let shipped = include_str!("../../../runtime/open/device.rs");
    let out = shipped.split("|| !alive || !in_place {").nth(1).and_then(|s| s.split("\n            return;").next()).unwrap();
    let (cleared, shown) = (out.find("self.shell.motion = None;").unwrap(), out.find("self.refresh(h);").expect("Home is shown again"));
    assert!(cleared < shown && out.contains("leaves_home_undrawn("), "present() shows nothing while a movement is on");
}


#[test]
fn paired_refresh_requires_exact_visible_safe_released_app() {
    use crate::open::replacement::Eligibility;
    let ready = Eligibility { paired_agent: true, exact_front: true, framed: true,
        focused: true, awake: true, uncovered: true, stable: true, released: true };
    assert!(ready.allowed());
    // Home/another package, no frame, untrusted installer, display focus, lock,
    // permission sheet, gestures/pending opens and held touches all veto refresh.
    for blocked in [Eligibility { paired_agent: false, ..ready },
        Eligibility { exact_front: false, ..ready }, Eligibility { framed: false, ..ready },
        Eligibility { focused: false, ..ready }, Eligibility { awake: false, ..ready },
        Eligibility { uncovered: false, ..ready }, Eligibility { stable: false, ..ready },
        Eligibility { released: false, ..ready }] {
        assert!(!blocked.allowed());
    }
}

#[test]
fn paired_refresh_holds_only_until_its_frame_or_deadline() {
    use crate::open::replacement::Replacement;
    for pid in 1..50 {
        let hold = Replacement::launched(pid, 100);
        assert!(hold.first_frame(pid));
        assert!(!hold.first_frame(pid + 1));
        assert!(!hold.expired(101, true));
        assert!(hold.expired(101, false)); // focus/lock/consent/power cancelled
        assert!(hold.expired(hold.deadline(), true));
        assert_eq!(hold.deadline(), 3_000_000_100);
    }
    assert_eq!(Replacement::launched(1, u64::MAX).deadline(), u64::MAX);
}

#[test]
fn paired_refresh_never_replays_touches_and_home_edges_remain_available() {
    use crate::open::{app_motion::{W,H}, replacement::Replacement};
    assert!(!Replacement::home_contact(W/2, H/2, true));
    assert!(!Replacement::home_contact(W/2, H-1, false));
    assert!(Replacement::home_contact(W/2, H-1, true));
    assert!(Replacement::home_contact(W/2, 1, true));
    assert!(!Replacement::home_contact(-1, H-1, true));
    assert!(!Replacement::home_contact(W, H-1, true));
}

#[test]
fn paired_refresh_legacy_duplicate_open_is_exact_and_bounded() {
    use crate::open::replacement::Receipt;
    let done = Receipt::new("/apps/counter".into(), 7, 10);
    assert!(!done.matches("/apps/counter", 7, 11, true));
    assert!(done.matches("/apps/counter", 7, 11, false));
    assert!(!done.matches("/apps/counter2", 7, 11, false));
    assert!(!done.matches("/apps/counter", 8, 11, false));
    assert!(!done.matches("/apps/counter", 7, 5_000_000_010, false));
}
