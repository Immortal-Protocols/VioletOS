//! The handset's hardware layer with the Open Runtime's two surfaces: the
//! runtime's own `Flip` (runtime/open/flip.rs) drawing frames as scanout.rs
//! does, the shipped Display (system/compositor) putting each on the layer
//! only at the end of the panel's frame, over a board that has the layer;
//! and the supervisor's M4U table (system/supervisor/m4u.rs): only the pages
//! given map, every other address is a fault.
use crate::display::{self, trusted, Board};
use crate::kernel::{HEIGHT, WIDTH};
use crate::m4u;
use crate::open::flip::{Area, Flip};
use crate::open::trusted_ui;
use crate::protocol::*;
use crate::world::*;

const W: u32 = WIDTH as u32;
const H: u32 = HEIGHT as u32;

/// The Open Runtime in front, on a board with the hardware layer.
fn phone() -> World {
    let mut w = World::boot(Image::new().app("probe", ""));
    w.open_app("probe");
    display::with(|_, b| b.layer_capable = true);
    w
}

fn surface(b: &mut Board, n: usize) -> &mut Vec<u32> {
    [&mut b.surface, &mut b.surface1, &mut b.surface2][n]
}

/// Display's answer, as scanout.rs reads it.
fn answered(f: &mut Flip, r: &Message) {
    assert_eq!(r.data[3], 0x5f, "an answer that does not say where to draw");
    f.answered(crate::open::flip::Told::read(&r.data), r.data[2] != 0);
}
fn ask(f: &mut Flip) {
    answered(f, &trusted_ui::call(Message::new(EXECUTE, SCREEN_BACK, 0)));
}

/// scanout.rs `target`, the fill, `show`: `color` over `a`, drawn into the
/// back surface (what it lacked carried over from the other), handed over.
/// None: Display still shows the back surface.
fn frame(f: &mut Flip, a: Area, color: u32) -> Option<Message> {
    let buf = display::with(|_, b| {
        assert!(b.layer.is_none() || f.back != b.layer_buf || !f.ready, "told to draw into the surface on the layer");
        let buf = f.begin(a, |from, to, c| {
            for y in c.y0..c.y1 {
                let (s, e) = ((y * W + c.x0) as usize, (y * W + c.x1) as usize);
                let row = surface(b, from)[s..e].to_vec();
                surface(b, to)[s..e].copy_from_slice(&row);
            }
        })?;
        for y in a.y0..a.y1 {
            surface(b, buf)[(y * W + a.x0) as usize..(y * W + a.x1) as usize].fill(color);
        }
        Some(buf)
    })?;
    f.wrote(a);
    let (n, rows) = f.commit().unwrap();
    assert_eq!(n, buf);
    let mut m = Message::new(EXECUTE, SCREEN_SHOW, rows.x0 | rows.y0 << 16);
    m.arg = rows.x1 | rows.y1 << 16;
    m.data[0] = n as u8;
    let r = trusted_ui::call(m);
    answered(f, &r);
    Some(r)
}
/// The panel's frame ends (DISP_OVL0's interrupt, services/display/process.rs).
fn frame_ends() -> bool {
    display::with(|d, b| d.comp.frame_done(b, false))
}

#[test]
fn with_the_layer_the_runtime_never_draws_into_the_surface_the_panel_reads() {
    let _w = phone();
    let mut f = Flip::new();
    ask(&mut f);
    // The frame on screen as a whole, to compare the panel with.
    let mut want = vec![0u32; WIDTH * HEIGHT];
    let rects = [Area::new(0, 0, W, H), Area::new(100, 600, 300, 700), Area::new(0, trusted::BAND_H, W, trusted::BAND_H + 32), Area::new(0, 1500, W, H), Area::new(0, 0, W, H), Area::new(700, 1590, 720, 1600)];
    for (n, a) in rects.into_iter().enumerate() {
        let color = 0xff00_0011u32.wrapping_mul(n as u32 + 1);
        let before = display::pixel(360, 900);
        let layered = display::with(|_, b| b.layer.is_some());
        let r = frame(&mut f, a, color).expect("the back surface was not free");
        assert_eq!(r.op, OK);
        for y in a.y0..a.y1 {
            want[(y * W + a.x0) as usize..(y * W + a.x1) as usize].fill(color);
        }
        // Copied, or the first frame the layer comes on with: shown now.
        assert_eq!(f.ready, !layered, "frame {n}");
        if layered {
            // Waiting for the end of the panel's frame: the layer still reads
            // the old front, and the runtime may draw nowhere.
            assert!(!f.ready && f.layer, "frame {n}");
            assert!(frame(&mut f, Area::new(0, 40, 10, 50), 1).is_none(), "frame {n}: drew while the panel reads the back surface");
            assert_eq!(display::pixel(360, 900), before, "frame {n} reached the panel mid-frame");
            ask(&mut f);
            assert!(!f.ready);
            assert!(frame_ends());
            ask(&mut f);
            assert!(f.ready);
        }
        // The panel shows the whole latest frame below the band.
        for (x, y) in [(360, 900), (5, trusted::BAND_H as usize + 8), (200, 650), (719, 1599), (10, 1550), (500, 100)] {
            assert_eq!(display::pixel(x, y), want[y * WIDTH + x], "frame {n} at {x},{y}");
        }
    }
    assert!(display::with(|d, _| d.comp.flips) >= 4, "the layer was never used");
}

/// Three surfaces (Moto G Play 2024), Display's half as shipped: whatever it
/// says may be drawn into is neither on the layer nor waiting for it, also
/// while a frame waits, when with two there was nothing to say.
#[test]
fn with_three_surfaces_there_is_always_one_to_draw_into() {
    let _w = phone();
    display::with(|_, b| b.three = true);
    let mut f = Flip::new();
    ask(&mut f);
    let whole = Area::new(0, 0, W, H);
    let mut seed = 0x1234_5677u32;
    let mut next = |n: u32| {
        seed = seed.wrapping_mul(0x0019_660d).wrapping_add(0x3c6e_f35f);
        (seed >> 16) % n
    };
    let (mut early, mut used, mut color) = (0, [0; 3], 0xff00_0000u32);
    for step in 0..400 {
        color += 1;
        let clear = |f: &Flip| display::with(|d, b| {
            let waits = d.comp.pending.map(|p| p.0);
            assert!(waits != Some(f.back) && (b.layer.is_none() || b.layer_buf != f.back), "step {step}");
            waits
        });
        match next(8) {
            // The system: a few rows, once `ready`.
            0 => {
                if f.ready {
                    clear(&f);
                }
                let y = trusted::BAND_H + next(1000);
                frame(&mut f, Area::new(0, y, W, y + 100), color);
            }
            1 => { frame_ends(); }
            // Home and back: the layer goes and comes.
            2 => display::with(|d, b| {
                d.comp.sync_layer(b, 0);
                d.comp.sync_layer(b, 9);
            }),
            // A game: begun at once, shown when `ready`.
            _ => {
                ask(&mut f);
                if next(3) == 0 {
                    f.take_spare();
                }
                let Some(b) = f.free() else { assert!(step < 12, "step {step}: nowhere to draw"); frame_ends(); continue };
                early += usize::from(clear(&f).is_some());
                assert_eq!(f.begin_early(whole, |_, _, _| ()), Some(b));
                display::with(|_, d| surface(d, b).fill(color));
                f.wrote(whole);
                ask(&mut f);
                if !f.ready {
                    assert!(frame_ends());
                    ask(&mut f);
                }
                assert!(f.ready && f.back == b);
                clear(&f);
                let (n, _) = f.commit().unwrap();
                let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0).with_arg(W | H << 16);
                m.data[0] = n as u8;
                answered(&mut f, &trusted_ui::call(m));
                used[b] += 1;
            }
        }
    }
    assert!(early > 60 && used.iter().all(|&n| n > 40), "{early} {used:?}");
    // A number that is no surface is refused, with two and with three.
    for (three, n) in [(true, 3), (false, 2)] {
        display::with(|_, b| b.three = three);
        let mut m = Message::new(EXECUTE, SCREEN_SHOW, 0).with_arg(W | H << 16);
        m.data[0] = n;
        assert_ne!(trusted_ui::call(m).op, OK);
    }
}

#[test]
fn a_prompt_over_the_app_shows_its_last_frame_with_the_layer() {
    let _w = phone();
    let mut f = Flip::new();
    ask(&mut f);
    frame(&mut f, Area::new(0, 0, W, H), 0xff10_2030).unwrap();
    if display::with(|_, b| b.layer.is_some()) {
        frame_ends();
        ask(&mut f);
    }
    // The next frame is handed over and waits for the panel when a prompt comes up.
    frame(&mut f, Area::new(0, 0, W, H), 0xff40_5060).unwrap();
    assert!(display::with(|_, b| b.layer.is_some()) && !f.ready);
    let mut m = Message::new(EXECUTE, SCREEN_PROMPT, trusted::CAP_MIC).with_arg(9);
    m.put_text(b"RECORDER");
    assert_eq!(trusted_ui::call(m).op, OK);
    assert!(display::with(|_, b| b.layer.is_none()), "the layer stayed on under the prompt");
    for y in [trusted::BAND_H as usize, trusted::PROMPT_Y as usize - 40, HEIGHT - 1] {
        assert_eq!(display::pixel(360, y), 0xff40_5060, "row {y} around the prompt is not the app's last frame");
    }
    // And the runtime may draw again at once: nothing shows the other surface.
    ask(&mut f);
    assert!(f.ready && !f.layer);
}

/// The phone's display memory (supervisor.c display_iommu): the
/// bootloader's framebuffer and the two surfaces.
const RANGES: [(u32, u32); 3] = [(0x7945_0000, 0x00fb_0000), (0xc600_0000, 720 * 1600 * 4 + 4096), (0xc680_0000, 720 * 1600 * 4 + 4096)];
const TABLE_PA: u32 = 0x40ce_0000;

#[test]
fn the_m4u_maps_only_the_display_memory_and_every_other_address_faults() {
    let mut t = vec![0xdead_beefu32; m4u::TABLE_BYTES / 4];
    assert_eq!(m4u::build(&mut t, TABLE_PA, &RANGES), Ok(TABLE_PA));
    let mapped = |pa: u32| RANGES.iter().any(|&(s, n)| pa >= s && pa < s + n.div_ceil(4096) * 4096);
    // Every page of the 4 GiB: each one given maps to itself, no other does.
    let mut count = 0;
    for page in (0..=u32::MAX / 4096).map(|p| p * 4096) {
        match m4u::translate(&t, TABLE_PA, page + 0x123) {
            Some(pa) => {
                assert!(mapped(page), "{page:#x} maps");
                assert_eq!(pa, page + 0x123);
                count += 1;
            }
            None => assert!(!mapped(page), "{page:#x} faults"),
        }
    }
    assert_eq!(count, 0xfb0 + 2 * 1126);
    // The kernel's memory (the probe Display makes at start), the open-app
    // pool, the table itself, the page past each surface: faults.
    for pa in [0x4000_0000, TABLE_PA, 0xd000_0000, 0xc646_7000, 0xc6c6_7000, 0x7944_f000, 0x7a40_0000] {
        assert_eq!(m4u::translate(&t, TABLE_PA, pa), None, "{pa:#x}");
    }
}

#[test]
fn the_m4u_table_is_refused_rather_than_built_wrong() {
    let mut t = vec![0u32; m4u::TABLE_BYTES / 4];
    assert_eq!(m4u::build(&mut t, TABLE_PA + 0x1000, &RANGES), Err(m4u::Refused::Unaligned), "a table base the M4U cannot take");
    assert_eq!(m4u::build(&mut t, TABLE_PA, &[(0x7945_0800, 4096)]), Err(m4u::Refused::Unaligned));
    assert_eq!(m4u::build(&mut t, TABLE_PA, &[(0xffff_f000, 0x2000)]), Err(m4u::Refused::Range));
    // 49 MiB need 49 second-level tables: one more than there is room for.
    assert_eq!(m4u::build(&mut t, TABLE_PA, &[(0x8000_0000, 49 << 20)]), Err(m4u::Refused::Full));
    assert_eq!(m4u::build(&mut t, TABLE_PA, &[(0x8000_0000, 48 << 20)]), Ok(TABLE_PA));
    assert_eq!(m4u::build(&mut t[..100], TABLE_PA, &RANGES), Err(m4u::Refused::Unaligned));
}

#[derive(Default)]
struct Regs {
    values: std::collections::HashMap<usize, u32>,
    writes: Vec<(usize, u32)>,
}
impl m4u::Regs for Regs {
    fn read(&mut self, offset: usize) -> u32 {
        *self.values.get(&offset).unwrap_or(&0)
    }
    fn write(&mut self, offset: usize, value: u32) {
        self.values.insert(offset, value);
        self.writes.push((offset, value));
    }
}

#[test]
fn the_m4u_is_turned_on_before_the_display_ports_are_switched_to_it() {
    use m4u::reg::*;
    use m4u::Regs as _;
    // As the phone's read at boot: CTRL 0x400, larb0's display ports
    // physical, the MDP ports (4-7) already on the M4U.
    let mut mmu = Regs::default();
    mmu.values.insert(CTRL, 0x400 | CTRL_INT_HANG);
    let mut larb = Regs::default();
    for n in 4..8 {
        larb.values.insert(m4u::larb_port(n), 1);
    }
    assert_eq!(m4u::enable(&mut mmu, &mut larb, TABLE_PA, 0x40cf_0000), 0xf);
    let regs: Vec<usize> = mmu.writes.iter().map(|&(r, _)| r).collect();
    assert_eq!(regs, vec![IVRP, CTRL, INT_MAIN, PT_BASE, INV_SEL, INVALIDATE], "the table before its TLB is flushed, the protect page first");
    assert_eq!(mmu.values[&IVRP], 0x40cf_0000);
    assert_eq!(mmu.values[&CTRL], 0x400 | CTRL_PROTECT, "faults must go to the protect page and never stall the bus");
    assert_eq!(mmu.values[&PT_BASE], TABLE_PA);
    assert_eq!(mmu.values[&INVALIDATE], INVALIDATE_ALL);
    for n in 0..8 {
        assert_eq!(larb.read(m4u::larb_port(n)) & m4u::PORT_MMU, 1, "port {n}");
    }
    assert_eq!(larb.writes.len(), 4, "only the display's ports are written");
}

#[test]
fn before_a_rebuild_the_display_ports_go_back_to_physical_and_the_table_is_dropped() {
    use m4u::reg::*;
    use m4u::Regs as _;
    let mut mmu = Regs::default();
    let mut larb = Regs::default();
    for n in 4..8 {
        larb.values.insert(m4u::larb_port(n), 1);
    }
    assert_eq!(m4u::enable(&mut mmu, &mut larb, TABLE_PA, 0x40cf_0000), 0xf);
    (mmu.writes.clear(), larb.writes.clear());
    // The supervisor then frees the table's memory (supervisor.c dismantle):
    // the M4U must not walk it.
    assert_eq!(m4u::disable(&mut mmu, &mut larb), 0, "a display port still translates");
    assert_eq!(larb.writes.len(), 4, "only the display's ports are written");
    for n in 0..4 {
        assert_eq!(larb.read(m4u::larb_port(n)) & m4u::PORT_MMU, 0, "port {n}");
    }
    for n in 4..8 {
        assert_eq!(larb.read(m4u::larb_port(n)), 1, "port {n}, the MDP's, as the bootloader left it");
    }
    let regs: Vec<usize> = mmu.writes.iter().map(|&(r, _)| r).collect();
    assert_eq!(regs, vec![PT_BASE, INV_SEL, INVALIDATE], "the ports off the table before it goes");
    assert_eq!(mmu.values[&PT_BASE], 0);
    // The next build turns it on again.
    assert_eq!(m4u::enable(&mut mmu, &mut larb, TABLE_PA + 0x10000, 0x40cf_0000), 0xf);
}
