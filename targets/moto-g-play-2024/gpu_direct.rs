//! A mesh draw straight into a screen surface, without the copy after it.
//! Pure: gpu_mesh.rs writes what is worked out here.
//!
//! A signed program draws its picture tile by tile in the GPU's own memory and
//! stores each finished tile (one RB_RESOLVE event, one place in the commands)
//! into its output, which the private page table puts on the client's target.
//! For a draw into a surface two words of the installed copy change: the
//! store's base and its pitch (the target's rows are 3072 bytes apart, the
//! screen's 2880). The signed words themselves are checked first, as ever.
//!
//! `store` accepts a program only if it knows every word that names the
//! output, so that nothing else can still go to, or come from, the target.

pub const WIDTH: u32 = 720;
const LINES: u32 = 1600;
const STRIDE: u32 = WIDTH * 4;
/// A surface begins here in its first page. Row 72 then begins a page.
pub const START: u32 = 1536;
const PAGE: u32 = 4096;

/// The first row of the screen that a picture of `rows` rows covers: a whole
/// screen (the system's icons are in Display's own memory and shown over it),
/// or all below the band. Other pictures are never drawn into a surface.
pub const fn top(rows: u32) -> Option<u32> {
    match rows {
        LINES => Some(0),
        1528 => Some(72),
        _ => None,
    }
}
/// No page has rows both above and of such a picture.
const _: () = assert!((START + 72 * STRIDE) % PAGE == 0 && START < PAGE);
/// The target's rows (gpu_mesh_layout.rs: to 256 bytes).
pub const PITCH: u32 = 3072;

/// The page tables: three 4 KiB leaves for each of the three surfaces, which
/// hang in the private table only while a draw goes there.
pub const LEAVES: usize = 3;
pub const SURFACES: usize = 3;
pub const TABLE_BYTES: u32 = (SURFACES * LEAVES * 4096) as u32;

/// The tile store as Turnip writes it. OUT stands for the output's address.
/// The second one is the compression flags' address, which linear memory has not.
const OUT: u32 = u32::MAX;
const BEFORE: i32 = 8;
const STORE: [u32; 19] = [
    0x4088_d501, 0, 0x4088_d001, 0, 0x4088_e301, 0, 0x4888_d704, 0x1820, OUT, 0, PITCH >> 6, 0x4088_dc83, OUT, 0, 0,
    0x4088_d601, 0, 0x7046_0001, 0x1e,
];
/// Before it: this is the end of a tile, and all of the picture is stored.
const fn head(rows: u32) -> [u32; 5] {
    [0x70e5_0001, 0x16, 0x4888_d102, 0, (rows - 1) << 16 | (WIDTH - 1)]
}
/// Perhaps between the two: skip the store of a tile in which nothing was
/// drawn. It then keeps what the memory had, so a surface is only used if that
/// is an earlier picture of the same target (runtime/open/gpu.rs `place`).
const DRAWN_ONLY: [u32; 3] = [0x70c7_0002, 0x1000_0000, STORE.len() as u32];

fn word(p: &[u8]) -> u32 {
    u32::from_le_bytes([p[0], p[1], p[2], p[3]])
}

/// Where the store's base is among a program's `words` (address and value,
/// eight bytes each, in order, zeros left out). None: not a picture of the
/// app's part of the screen, or not a program that is known to end this way.
pub fn store(words: &[u8], out: u32, pitch: u32, width: u32, height: u32) -> Option<u32> {
    if (width, pitch) != (WIDTH, PITCH) || top(height).is_none() {
        return None;
    }
    let head = head(height);
    let pair = |i: usize| (word(&words[8 * i..]), word(&words[8 * i + 4..]));
    let n = words.len() / 8;
    // The word at `address`: near the pair `i`, so looked for from there.
    let at = |i: usize, address: u32| {
        let mut k = i;
        while k > 0 && pair(k).0 > address {
            k -= 1;
        }
        while k + 1 < n && pair(k).0 < address {
            k += 1;
        }
        if pair(k).0 == address { pair(k).1 } else { 0 }
    };
    let mut found = None;
    for i in 0..n {
        let (a, v) = pair(i);
        let near = |k: i32| at(i, a.wrapping_add((4 * k) as u32));
        // The whole screen drawn without tiles goes to memory another way.
        if v == 0x70e5_0001 && near(1) == 1 {
            return None;
        }
        if v < out || v - out >= PITCH * height {
            continue;
        }
        if v != out {
            return None;
        }
        let is = |from: i32, what: &[u32]| {
            what.iter().enumerate().all(|(k, &w)| near(k as i32 + from) == if w == OUT { out } else { w })
        };
        let known = |from: i32| {
            is(from, &STORE)
                && (is(from - 5, &head) || is(from - 3, &DRAWN_ONLY) && is(from - 8, &head))
        };
        if known(-BEFORE) {
            if found.replace(a).is_some() {
                return None;
            }
            continue;
        }
        // The rest is there but not used while tiles are drawn: the store's
        // flags, the target's address behind the tile, and the commands and
        // textures of a drawing without tiles.
        if !(known(-BEFORE - 4)
            || matches!(near(-1), 0x8825 | 0x8903 | 0x488c_2083)
            || near(-2) == 0x408c_1704 && near(-1) == 0x430
            || near(-4) == 0x4c00_6880 && near(-3) == (height << 15 | WIDTH) && near(1) == 0x2_0000)
        {
            return None;
        }
    }
    found
}

/// The two words of the store: for row `top` of the surface at `pa`, or as they were signed.
pub fn aim(store: u32, out: u32, surface: Option<(u32, u32)>) -> [(u32, u32); 2] {
    match surface {
        Some((pa, top)) => [(store, pa + top * STRIDE), (store + 8, STRIDE >> 6)],
        None => [(store, out), (store + 8, PITCH >> 6)],
    }
}

/// The private table's entry `i` of L2 for surface `n` at `pa`: its leaves.
/// (index, page of `TABLE_BYTES`)
pub fn links(n: usize, pa: u32) -> [(usize, u32); LEAVES] {
    core::array::from_fn(|k| (512 + ((pa & 0x3fff_ffff) >> 21) as usize + k, (n * LEAVES + k) as u32))
}
/// Entry `i` of a surface's leaves, which begin with the 2 MiB it begins in:
/// the pages with the rows from `top` on and no others, read and write, never executed, of this
/// address space only. The rest of the first and the last page is nobody's.
pub fn page(pa: u32, top: Option<u32>, i: usize) -> u64 {
    let page = (pa & !0x1f_ffff) + i as u32 * PAGE;
    let Some(top) = top else { return 0 };
    if page + PAGE <= pa + top * STRIDE || page >= pa + LINES * STRIDE { 0 } else { u64::from(page) | 3 << 53 | 0xf43 }
}

#[cfg(test)]
mod tests {
    use super::*;
    const OUTPUT: u32 = 0xf2c0_c000;
    const A: u32 = 0xf480_0000;
    const BOTH: [u32; 2] = [1528, 1600];

    fn stores(rows: u32, at: u32, only: bool) -> Vec<(u32, u32)> {
        let only = if only { &DRAWN_ONLY[..] } else { &[] };
        [&head(rows)[..], only, &STORE].concat().iter().enumerate().map(|(k, &w)| (at + 4 * k as u32, if w == OUT { OUTPUT } else { w })).collect()
    }
    fn program(rows: u32, extra: &[(u32, u32)]) -> Vec<u8> {
        let mut words = stores(rows, A, false);
        words.extend_from_slice(extra);
        words.retain(|w| w.1 != 0);
        words.sort();
        words.iter().flat_map(|w| [w.0.to_le_bytes(), w.1.to_le_bytes()].concat()).collect()
    }
    fn find(rows: u32, extra: &[(u32, u32)]) -> Option<u32> {
        store(&program(rows, extra), OUTPUT, PITCH, WIDTH, rows)
    }

    #[test]
    fn one_store_and_only_known_words_name_the_output() {
        for rows in BOTH {
        let at = Some(A + 4 * 13);
        assert_eq!(find(rows, &[]), at);
        let b = A + 0x1000;
        assert_eq!(find(rows, &[(b, 0x8825), (b + 4, OUTPUT), (b + 0x40, 0x8903), (b + 0x44, OUTPUT)]), at);
        assert_eq!(find(rows, &[(b, 0x4c00_6880), (b + 4, rows << 15 | WIDTH), (b + 16, OUTPUT), (b + 20, 0x2_0000)]), at);
        assert_eq!(find(rows, &[(b, 0x408c_1704), (b + 4, 0x430), (b + 8, OUTPUT)]), at);
        // Unknown, inside the output, or one more store.
        assert_eq!(find(rows, &[(b, OUTPUT)]), None);
        assert_eq!(find(rows, &[(b, 0x8825), (b + 4, OUTPUT + 64)]), None);
        assert_eq!(find(rows, &[(b, OUTPUT + PITCH * rows)]), at, "behind it");
        assert_eq!(find(rows, &stores(rows, b, false)), None);
        // A drawing without tiles.
        assert_eq!(find(rows, &[(b, 0x70e5_0001), (b + 4, 1)]), None);
        assert_eq!(find(rows, &[(b, 0x70e5_0001), (b + 4, 2)]), at);
        }
    }
    #[test]
    fn any_other_store_or_size_is_refused() {
        for (rows, only) in [(1528, false), (1528, true), (1600, false), (1600, true)] {
            let good: Vec<u8> = stores(rows, A, only).iter().filter(|w| w.1 != 0).flat_map(|w| [w.0.to_le_bytes(), w.1.to_le_bytes()].concat()).collect();
            assert_eq!(store(&good, OUTPUT, PITCH, WIDTH, rows), Some(A + 4 * if only { 16 } else { 13 }));
            for i in 0..good.len() / 8 {
                let mut p = good.clone();
                p[8 * i + 4] ^= 0x40;
                assert_eq!(store(&p, OUTPUT, PITCH, WIDTH, rows), None, "word {i}");
            }
        }
        // The other picture's size too: its tiles end elsewhere.
        for (rows, other) in [(1528, 1600), (1600, 1528)] {
            let p = program(rows, &[]);
            for (pitch, w, h) in [(2880, 720, rows), (3072, 704, rows), (3072, 720, other), (3072, 720, 1584)] {
                assert_eq!(store(&p, OUTPUT, pitch, w, h), None);
            }
            assert_eq!(store(&[], OUTPUT, PITCH, WIDTH, rows), None);
        }
    }
    #[test]
    fn the_gpu_reaches_the_pictures_rows_and_no_other_row() {
        for (n, pa) in [0xd600_0600u32, 0xd660_0600, 0xd6b0_0600].into_iter().enumerate() {
            assert_eq!(links(n, pa)[0].0, 512 + 176 + [0, 3, 5][n]);
            let base = pa & !0x1f_ffff;
            assert_eq!(links(n, pa).map(|l| l.1), [0, 1, 2].map(|k| k + 3 * n as u32));
            assert!((0..LEAVES * 512).all(|i| page(pa, top(1584), i) == 0));
            for (rows, pages) in [(1528, 1075), (1600, 1126)] {
                let first = pa + top(rows).unwrap() * STRIDE;
                let mapped: Vec<u32> = (0..LEAVES * 512).filter(|&i| page(pa, top(rows), i) != 0).map(|i| base + i as u32 * PAGE).collect();
                assert_eq!(mapped.len(), pages);
                assert!(mapped.windows(2).all(|w| w[1] == w[0] + PAGE));
                // Not a byte of the band's rows with an app's below it: where
                // the first page has more, it is what lies before the surface.
                assert_eq!(mapped[0], if rows == 1600 { pa - START } else { first });
                assert_eq!(mapped[pages - 1], (pa + 1600 * STRIDE) & !(PAGE - 1));
                assert!(mapped.iter().all(|&at| page(pa, top(rows), (at - base) as usize / 4096) & 0xffff_f000 == u64::from(at)));
            }
        }
        // The engine's and the tile store's own alignment.
        assert_eq!((START % 64, 72 * STRIDE % 64), (0, 0));
    }
}
