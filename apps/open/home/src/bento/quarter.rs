//! The quarter: half as wide as the glass and half as high as a half (version 27), how it is packed and what stands on it.
use super::*;
use crate::tile::{self, Face};
use TileSize::{Full as F, Half as H, Quarter as Q};

fn list(n: usize) -> Vec<App> {
    (0..n).map(|i| App { name: format!("app{i}"), title: format!("App {i}") }).collect()
}
fn sizes(all: &[TileSize]) -> HashMap<String, TileSize> {
    all.iter().enumerate().map(|(i, s)| (format!("app{i}"), *s)).collect()
}
/// Column, row, width and height of each.
fn packed(all: &[TileSize]) -> Vec<(usize, usize, usize, usize)> {
    pack(&list(all.len()), &sizes(all), false).into_iter().map(|c| (c.column, c.row, c.width, c.height)).collect()
}
/// The order `n` stands for, of `len` tiles.
fn order(mut n: usize, len: usize) -> Vec<TileSize> {
    (0..len).map(|_| { let s = [F, H, Q][n % 3]; n /= 3; s }).collect()
}

#[test]
fn two_quarters_stand_over_each_other_in_the_place_of_a_half() {
    let _look = fp::look::hold_worn();
    assert_eq!([Q, H, F].map(TileSize::large), [[166.0, 81.0], [166.0, 166.0], [336.0, 166.0]]);
    assert_eq!(pack(&list(5), &HashMap::new(), false).iter().map(|c| (c.column, c.row, c.width, c.height)).collect::<Vec<_>>(), packed(&[H; 5]), "a tile nobody has touched is a half");
    assert_eq!(packed(&[Q; 5]), [(0, 0, 2, 1), (0, 1, 2, 1), (2, 0, 2, 1), (2, 1, 2, 1), (0, 2, 2, 1)]);
    // the room under one that is alone stays free for the next quarter, however late that comes, and nothing larger begins there
    assert_eq!(packed(&[Q, H, H, Q]), [(0, 0, 2, 1), (2, 0, 2, 2), (0, 2, 2, 2), (0, 1, 2, 1)]);
    assert_eq!(packed(&[H, F, Q, H, Q]), [(0, 0, 2, 2), (0, 2, 4, 2), (2, 0, 2, 1), (0, 4, 2, 2), (2, 1, 2, 1)]);
}

/// Every order of up to eight tiles of the three sizes: none lies over another, none stands outside, what is two rows high begins with a pair of rows, and no room is free that one after it would have had room in. Kept in the order in
/// which one reads them, all of them stand where they stood (board.rs lays them out from that once a finger has moved one).
#[test]
fn every_order_of_them_closes_its_rows() {
    let _look = fp::look::hold_worn();
    for len in 1..=8 {
        for n in 0..3usize.pow(len as u32) {
            let all = order(n, len);
            let cells = pack(&list(len), &sizes(&all), false);
            let mut used = std::collections::HashSet::new();
            for (i, c) in cells.iter().enumerate() {
                assert!(c.column + c.width <= 4 && c.column % 2 == 0 && (c.height == 1 || c.row % 2 == 0), "{all:?}");
                // (every place it could have had before the one it has was taken when it came)
                let first = (0..=c.row / 2).flat_map(|pair| (0..=4 - c.width).step_by(2).flat_map(move |column| (0..=2 - c.height).map(move |low| (column, 2 * pair + low))));
                for (column, row) in first.take_while(|at| *at != (c.column, c.row)) {
                    assert!((row..row + c.height).any(|r| (column..column + c.width).any(|x| used.contains(&(x, r)))), "{all:?}: {i} has room at {column}, {row}");
                }
                assert!((c.row..c.row + c.height).all(|r| (c.column..c.column + c.width).all(|x| used.insert((x, r)))), "{all:?}: {i} over another");
            }
            // of all the rooms of a half that are open at the end over the last row none could take one that stands further down
            let last = cells.iter().map(|c| c.row + c.height).max().unwrap();
            for c in cells.iter().filter(|c| c.height == 1) {
                let other = c.row ^ 1;
                let alone = other < last && !used.contains(&(c.column, other));
                assert!(!alone || !cells.iter().any(|o| o.height == 1 && o.read() > c.read()), "{all:?}: a quarter stands after the free room beside {c:?}");
            }
            let mut seen: Vec<usize> = (0..len).collect();
            seen.sort_by_key(|&i| cells[i].read());
            let apps = list(len);
            let again = pack(&seen.iter().map(|&i| apps[i].clone()).collect::<Vec<_>>(), &sizes(&all), false);
            assert!(seen.iter().zip(&again).all(|(&i, c)| cells[i] == *c), "{all:?}: read in order they stand another way");
        }
    }
}

/// How far from each side of the box one sees something in it: left, top, right, bottom (device px). Its round corners are not looked at.
fn seen(cv: &Canvas, r: Rect) -> Option<[i32; 4]> {
    let plate = cv.get(cv.w as i32 / 2, 12);
    let mut at = [i32::MAX, i32::MAX, i32::MIN, i32::MIN];
    for y in r.y0..r.y1 {
        for x in r.x0..r.x1 {
            if (cv.get(x, y) & 255).abs_diff(plate & 255) > 40 {
                at = [at[0].min(x), at[1].min(y), at[2].max(x + 1), at[3].max(y + 1)];
            }
        }
    }
    (at[0] != i32::MAX).then(|| [at[0], at[1], cv.w as i32 - at[2], cv.h as i32 - at[3]])
}

/// Its sign stands at the left, as far in as every sign of Home, in the middle of its height and clear of head and foot by about as much; its name beside it on the same middle line, in whole words if it can be, and those of two that stand
/// over each other begin on one line. By day and in the dark, in every set of signs. (FLAT=DIR: a picture of all of them.)
#[test]
fn a_flat_tile_has_its_sign_and_its_name_on_one_line() {
    let _look = fp::look::hold_worn();
    let fonts = Typography::load();
    let (w, h) = (332, 162);
    let all = [("notes", "Notes"), ("settings", "Settings"), ("calculator", "Calculator"), ("compass", "Compass"), ("store", "App Store"), ("music", "Music"), ("missions", "Missions"), ("recorder", "Recorder"), ("arcade", "Arcade"), ("maps", "Maps"), ("weather", "Tide Table"), ("health", "Health"), ("x", "Neon Siege Breaker"), ("y", "Mulholland Drive"), ("z", "Donaudampfschifffahrt"), ("osstore", "OS Store")];
    for (icons, look) in ["rough"].into_iter().chain(fp::sets::NAMES).flat_map(|i| [(i, "light"), (i, "dark")]) {
        fp::look::wear(fp::look::settings_from(&[&fp::look::PHONE_BASE[..], &[("iconTheme", icons), ("appearance", look)]].concat()));
        let mut sheet = Canvas::new(2 * w + 3 * 8, all.len().div_ceil(2) * (h + 8) + 8);
        sheet.fill(sheet.bounds(), fp::g().chassis);
        let mut drawn = Vec::new();
        for (n, (picture, label)) in all.into_iter().enumerate() {
            let mut cv = Canvas::new(w, h);
            cv.fill(cv.bounds(), fp::g().chassis);
            let whole = cv.bounds();
            let face = Face { label, picture, frame: 0, live: None, pressed: false, lead: false, running: false, new_install: false, index: false, bare: false };
            tile::draw_moved(&mut cv, &fonts, whole, (2, 1), &face, whole, false);
            let (x, y) = ((n % 2 * (w + 8) + 8) as i32, (n / 2 * (h + 8) + 8) as i32);
            (0..h).for_each(|r| sheet.px[(y as usize + r) * sheet.w + x as usize..][..w].copy_from_slice(&cv.px[r * w..][..w]));
            drawn.push(cv);
        }
        if let Ok(dir) = std::env::var("FLAT") {
            let mut out = format!("P6 {} {} 255\n", sheet.w, sheet.h).into_bytes();
            out.extend(sheet.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
            std::fs::write(format!("{dir}/flat-{icons}-{look}.ppm"), out).unwrap();
        }
        for (cv, (picture, label)) in drawn.iter().zip(all) {
            let sign = seen(cv, Rect::new(8, 24, 138, h as i32 - 24)).unwrap();
            assert!((sign[0] - 48).abs() <= 2, "{icons} {look} {picture}: its sign begins {} in", sign[0]);
            assert!((sign[1] - sign[3]).abs() <= 3 && (36..=64).contains(&sign[1]), "{icons} {look} {picture}: {sign:?} from head and foot");
            let name = seen(cv, Rect::new(138, 10, w as i32 - 8, h as i32 - 10)).unwrap();
            assert!((144..=150).contains(&name[0]) && name[2] >= 24, "{look} {label}: {name:?}");
            assert!((name[1] - name[3]).abs() <= 14, "{look} {label}: in the middle, but for what hangs under its line: {name:?}");
            let lines = tile::short(&fonts, fp::t().heading.into(), label, 166.0);
            assert_eq!(lines.len(), if label.contains(' ') && !["App Store", "OS Store", "Tide Table"].contains(&label) { 2 } else { 1 }, "{label}: {lines:?}");
        }
    }
    // a finger is on the name where one reads it, and on the sign, and under both, on the tile
    let on = |x: f32, y: f32| tile::on_name(&fonts, "Compass", (2, 1), [166.0, 81.0], [x, y]);
    assert!(on(74.0, 40.0) && on(120.0, 28.0) && !on(44.0, 40.0) && !on(100.0, 76.0) && !on(160.0, 40.0));
    fp::look::wear(fp::look::Settings::default());
}

/// For the canvas (984 to 987): SIGNS=DIR writes DIR/signs.ppm, the signs of twelve applications as Home has them, each in 48 points at three dots a point, in black on white beside each other; and says where in that each is seen (points).
#[test]
fn signs_for_the_canvas() {
    let Ok(dir) = std::env::var("SIGNS") else { return };
    let _look = fp::look::hold_worn();
    fp::look::wear(fp::look::settings_from(&fp::look::PHONE_BASE));
    let all = ["missions", "music", "weather", "compass", "notes", "calculator", "store", "settings", "recorder", "osstore", "maps", "health"];
    let side = 144;
    let mut cv = Canvas::new(side * all.len(), side);
    cv.fill(cv.bounds(), 0xFFFF_FFFF);
    for (n, name) in all.into_iter().enumerate() {
        fp::picture(&mut cv, name, 0, (n * side) as f32 / fp::SCALE, 0.0, side as f32 / fp::SCALE, (fp::Hold::Centre, fp::Hold::Centre), 0xFF00_0000, None);
        println!("{name}: {:?},", fp::kit::seen_of(name, 48.0));
    }
    let mut out = format!("P6 {} {} 255\n", cv.w, cv.h).into_bytes();
    out.extend(cv.px.iter().flat_map(|p| [(p >> 16) as u8, (p >> 8) as u8, *p as u8]));
    std::fs::write(format!("{dir}/signs.ppm"), out).unwrap();
    fp::look::wear(fp::look::Settings::default());
}
