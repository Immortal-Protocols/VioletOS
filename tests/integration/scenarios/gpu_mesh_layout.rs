//! Executes shipped metadata and scratch-lease policy. No MMIO or shader execution.
#[path = "../../../targets/moto-g-play-2024/gpu_mesh_layout.rs"]
pub(super) mod mesh;
use mesh::*;
fn put(b: &mut [u8], at: usize, n: u32) {
    b[at..at + 4].copy_from_slice(&n.to_le_bytes());
}
fn fixture(ni: usize, nu: usize) -> Vec<u8> {
    let end = 64 + 8 * (ni + nu);
    let mut b = vec![0; end + 8 * (ni + 1)];
    b[..8].copy_from_slice(b"VKM2A610");
    for (at, v) in [
        (8, 16),
        (12, 16),
        (16, 0x20000),
        (20, BASE + 0x18000),
        (24, ni as u32),
        (28, nu as u32),
    ] {
        put(&mut b, at, v);
    }
    b[32..36].copy_from_slice(&0x12345678u32.to_be_bytes());
    for i in 0..ni + nu {
        put(&mut b, 64 + 8 * i, BASE + 0x1000 + 0x100 * i as u32);
        put(&mut b, 68 + 8 * i, 0x80);
    }
    put(&mut b, end, 0xf1100000);
    put(&mut b, end + 4, 1);
    for i in 0..ni {
        put(&mut b, end + 8 + 8 * i, BASE + 0x1000 + 0x100 * i as u32);
        put(&mut b, end + 12 + 8 * i, 1);
    }
    b
}
fn valid(b: &[u8]) -> bool {
    Layout::decode(b, 16, 16).is_some()
}
#[test]
fn every_supported_range_count_decodes_with_exact_mutable_boundaries() {
    for ni in 1..=MAX_IB {
        for nu in 1..=MAX_RANGES {
            let b = fixture(ni, nu);
            let (m, patches) = Layout::decode(&b, 16, 16).unwrap();
            assert_eq!(m.tag, 0x12345678);
            assert_eq!(patches.len(), (ni + 1) * 8);
            assert_eq!(m.ib.iter().filter(|s| s.len > 0).count(), ni);
            assert_eq!(m.uploads.iter().filter(|s| s.len > 0).count(), nu);
            for s in m.uploads.iter().filter(|s| s.len > 0) {
                assert!(m.writable(s.start, s.len));
                assert!(m.writable(s.start + 4, s.len - 4));
                assert!(!m.writable(s.start - 4, 8));
                assert!(!m.writable(s.start + s.len - 4, 8));
                assert!(!m.writable(s.start, 0));
                assert!(!m.writable(s.start + 1, 4));
                assert!(!m.writable(s.start, 3));
            }
            assert!(!m.writable(m.out, 4));
            for s in m.ib.iter().filter(|s| s.len > 0) {
                assert!(!m.writable(s.start, 4));
            }
        }
    }
}
#[test]
fn header_and_dimension_limits_are_enforced() {
    let good = fixture(1, 1);
    assert!(valid(&good));
    for n in 0..good.len() {
        assert!(!valid(&good[..n]), "truncated at {n}");
    }
    for (at, values) in [
        (8, vec![0, 15, 17, 722, u32::MAX]),
        (12, vec![0, 15, 1601, u32::MAX]),
        (16, vec![0, 1, MAX + 4096, u32::MAX]),
        (20, vec![BASE - 8, BASE + 1, BASE + 0x20000 - 8, u32::MAX]),
        (24, vec![0, 9, u32::MAX]),
        (28, vec![0, 17, u32::MAX]),
    ] {
        for v in values {
            let mut b = good.clone();
            put(&mut b, at, v);
            assert!(!valid(&b), "header {at} accepted {v:x}");
        }
    }
    let mut b = good.clone();
    b[0] = 0;
    assert!(!valid(&b));
    for (w, h, yes) in [
        (16, 16, true),
        (720, 1600, true),
        (18, 17, false),
        (32, 17, true),
        (14, 16, false),
        (16, 15, false),
        (721, 1600, false),
        (720, 1601, false),
    ] {
        let mut b = good.clone();
        put(&mut b, 8, w);
        put(&mut b, 12, h);
        put(&mut b, 16, MAX);
        put(&mut b, 20, BASE + 0x10000);
        assert_eq!(Layout::decode(&b, w, h).is_some(), yes, "{w}x{h}");
    }
}
#[test]
fn overlapping_immutable_mutable_and_output_spans_are_rejected() {
    let good = fixture(2, 2);
    for index in 0..4 {
        for (start, len) in [
            (BASE - 4, 4),
            (BASE + 0x1fffc, 8),
            (BASE + 0x18000, 4),
            (BASE + 0x18004, 8),
            (BASE + 0x18ffc, 4),
            (BASE + 0x1001, 4),
            (BASE + 0x1000, 0),
            (BASE + 0x1000, 3),
            (u32::MAX - 3, 8),
        ] {
            let mut b = good.clone();
            put(&mut b, 64 + index * 8, start);
            put(&mut b, 68 + index * 8, len);
            assert!(!valid(&b), "span{index} {start:x}+{len}");
        }
    }
    for first in 0..4 {
        for second in 0..4 {
            if first == second {
                continue;
            }
            for delta in [0, 4, 0x7c] {
                let mut b = good.clone();
                let start = BASE + 0x1000 + first as u32 * 0x100 + delta;
                put(&mut b, 64 + second * 8, start);
                assert!(!valid(&b));
            }
        }
    }
    // Adjacent ranges share no bytes and remain valid.
    let mut b = fixture(1, 1);
    put(&mut b, 72, BASE + 0x1080);
    assert!(valid(&b));
}
#[test]
fn patch_words_require_ordered_aligned_immutable_locations_and_every_ib() {
    let good = fixture(2, 1);
    let end = 64 + 3 * 8;
    for (at, val) in [
        (end, 0xf10ffffc),
        (end, 0xf1120000),
        (end, 0xf1100001),
        (end + 4, 0),
        (end + 8, BASE + 0x1200),
        (end + 8, BASE + 0x18000),
        (end + 8, BASE + 0x20000),
        (end + 8, BASE + 0x1100),
        (end + 16, BASE + 0x1000),
    ] {
        let mut b = good.clone();
        put(&mut b, at, val);
        assert!(!valid(&b), "patch at{at} val{val:x}");
    }
    // Immutable data patch outside declared IB is permitted; all IB starts still present.
    let mut b = good.clone();
    b.extend_from_slice(&(BASE + 0x1500).to_le_bytes());
    b.extend_from_slice(&1u32.to_le_bytes());
    assert!(valid(&b));
    let mut b = good.clone();
    put(&mut b, end, BASE + 0x800);
    assert!(!valid(&b)); // no executable
}
#[test]
fn span_contains_checks_zero_wraparound_and_exact_ends() {
    for s in [
        Span { start: 0, len: 16 },
        Span {
            start: BASE,
            len: 0x2000,
        },
        Span {
            start: u32::MAX - 15,
            len: 15,
        },
        Span::ZERO,
    ] {
        assert!(!s.contains(s.start, 0));
        if s.len > 0 {
            assert!(s.contains(s.start, s.len));
            assert!(s.contains(s.start + s.len - 1, 1));
            assert!(!s.contains(s.start + s.len, 1));
            assert!(!s.contains(s.start, u32::MAX));
        }
        if s.start > 0 {
            assert!(!s.contains(s.start - 1, 1));
        }
    }
}
#[test]
fn every_live_slot_mask_excludes_live_scratch_and_preserves_translation() {
    const POOL: u32 = 0xe0000000;
    for mask in 0u32..256 {
        let live = core::array::from_fn(|i| {
            if mask & (1 << i) == 0 {
                0
            } else {
                100 + i as u32
            }
        });
        let free_slots = 8 - mask.count_ones();
        for pages in [
            1,
            2,
            STRIDE / 4096 - 1,
            STRIDE / 4096,
            STRIDE / 4096 + 1,
            1024,
            MAX / 4096,
        ] {
            let size = pages * 4096;
            for avail in [0, 4096, size / 2 & !4095, size, size + 4096] {
                let plan = Lease::plan(size, &live, avail);
                assert_eq!(plan.is_some(), size <= free_slots * STRIDE + avail);
                if let Some(l) = plan {
                    assert_eq!(l.slots & mask, 0);
                    assert_eq!(l.borrowed + l.pool, size);
                    assert!(l.pool <= avail);
                    assert_eq!(l.slots.count_ones(), (l.borrowed + STRIDE - 1) / STRIDE);
                    if size <= avail {
                        assert_eq!(l.slots, 0);
                    }
                    for offset in (0..size).step_by(4096) {
                        let (pa, n) = l.translate(offset, POOL);
                        assert!(n >= 4096);
                        assert_eq!(pa & 4095, 0);
                        if offset < l.borrowed {
                            let slot = (pa - BASE) / STRIDE;
                            assert!(slot < 8);
                            assert_ne!(l.slots & (1 << slot), 0);
                            assert_eq!(live[slot as usize], 0);
                            assert!(pa + 4096 <= BASE + (slot + 1) * STRIDE);
                        } else {
                            assert_eq!(pa, POOL + offset - l.borrowed);
                            assert_eq!(n, size - offset);
                        }
                    }
                }
            }
        }
    }
}
#[test]
fn lease_exhaustion_return_and_replan_are_deterministic() {
    for size in [0, 1, 4095, MAX + 4096, u32::MAX] {
        assert!(Lease::plan(size, &[0; 8], MAX).is_none());
    }
    assert!(Lease::plan(4096, &[1; 8], 0).is_none());
    let mut live = [0; 8];
    live[0] = 11;
    live[3] = 22;
    let first = Lease::plan(3 * STRIDE, &live, 0).unwrap();
    assert_eq!(first.slots, 0b10110);
    let again = Lease::plan(3 * STRIDE, &live, 0).unwrap();
    assert_eq!(first.slots, again.slots);
    // Removing a retired client's live mark makes only that scratch newly available.
    live[0] = 0;
    let returned = Lease::plan(3 * STRIDE, &live, 0).unwrap();
    assert_eq!(returned.slots, 0b111);
    assert_eq!(returned.slots & (1 << 3), 0);
    // Occupying one of those scratch slots excludes it from a subsequent plan.
    live[1] = 33;
    let occupied = Lease::plan(3 * STRIDE, &live, 0).unwrap();
    assert_eq!(occupied.slots, 0b10101);
}

#[test]
fn target_mapping_uses_only_the_owners_actual_allocation_and_skips_the_hole() {
    let b = fixture(1, 1);
    let (layout, _) = Layout::decode(&b, 16, 16).unwrap();
    let dst = Span {
        start: 0xf3f0_0000,
        len: 4096,
    };
    let pool = 0xf340_0000;
    for live in [[0; 8], [1; 8]] {
        let lease = Lease::plan(
            layout.size - dst.len,
            &live,
            if live[0] == 0 { 0 } else { layout.size },
        )
        .unwrap();
        for off in (0..layout.size).step_by(4) {
            let addr = BASE + off;
            let (pa, n) = layout.backing(addr, dst, lease, pool);
            assert!(n >= 4);
            if addr < layout.out {
                assert_eq!(pa, lease.translate(off, pool).0);
                assert!(n <= layout.out - addr);
            } else if addr < layout.out + dst.len {
                assert_eq!(pa, dst.start + addr.wrapping_sub(layout.out));
                assert_eq!(n, layout.out + dst.len - addr);
            } else {
                assert_eq!(pa, lease.translate(off - dst.len, pool).0);
            }
        }
    }
}

#[test]
fn indirect_draws_validate_each_count_origin_and_complete_record() {
    let mut bytes = fixture(1, 8);
    bytes[3] = b'3';
    assert!(!valid(&bytes));
    put(&mut bytes, 64 + 8 * 8 + 4, 48);
    let (m, _) = Layout::decode(&bytes, 16, 16).unwrap();
    let base = m.uploads[7].start;
    let mut draws = [0; 48];
    for i in 0..3 {
        put(&mut draws, i * 16, 6);
        put(&mut draws, i * 16 + 4, 1);
    }
    assert!(m.accepts(base, &draws));
    assert!(m.accepts(m.uploads[0].start, &draws));
    for i in 0..3 {
        for (off, n) in [(0, 7), (0, 9), (0, u32::MAX), (4, 2), (8, 1), (12, 1)] {
            let mut bad = draws;
            put(&mut bad, i * 16 + off, n);
            assert!(!m.accepts(base, &bad));
        }
    }
    for i in 1..=12 {
        assert!(!m.accepts(base + i * 4, &draws[(i * 4) as usize..]));
    }
    assert!(!m.accepts(base, &draws[..44]));
}

#[test]
fn scratch_borrower_excludes_exactly_the_intersected_slots() {
    for off in (0..8 * STRIDE).step_by(4096) {
        for len in [
            4096,
            2 * 4096,
            STRIDE - 4096,
            STRIDE,
            STRIDE + 4096,
            8 * STRIDE - off,
        ] {
            if len > 8 * STRIDE - off {
                continue;
            }
            let mask = slot_mask(BASE + off, len);
            for slot in 0..8 {
                let expected = off < (slot + 1) * STRIDE && off + len > slot * STRIDE;
                assert_eq!(mask & (1 << slot) != 0, expected);
            }
        }
    }
    for (start, len) in [
        (BASE - 1, 1),
        (BASE, 0),
        (BASE, 8 * STRIDE + 1),
        (BASE + 8 * STRIDE, 1),
        (BASE, u32::MAX),
    ] {
        assert_eq!(slot_mask(start, len), 0xff);
    }
}

#[test]
fn linear_target_reserves_padded_rows() {
    let mut b = fixture(1, 8);
    b[3] = b'4';
    put(&mut b, 64 + 8 * 8 + 4, 48);
    put(&mut b, 8, 720);
    put(&mut b, 12, 1528);
    put(&mut b, 16, 0x18000 + 3072 * 1528);
    let (m, _) = Layout::decode(&b, 720, 1528).unwrap();
    assert_eq!(m.pitch, 3072);
    put(&mut b, 16, 0x18000 + 3072 * 1528 - 4096);
    assert!(Layout::decode(&b, 720, 1528).is_none());
}

pub(super) fn world_fixture() -> Vec<u8> {
    let sizes = [1048576,196608,32768,928,262144,960];
    let mut b=vec![0;64+7*8+16];b[..8].copy_from_slice(b"VKM5A610");
    for (at,n) in [(8,720),(12,1528),(16,16<<20),(20,BASE+0x900000),(24,1),(28,6)] {put(&mut b,at,n);}
    put(&mut b,64,BASE);put(&mut b,68,4096);
    let mut at=BASE+4096;
    for (i,n) in sizes.iter().enumerate(){put(&mut b,72+i*8,at);put(&mut b,76+i*8,*n);at+=(*n+4095)&!4095;}
    let end=120;put(&mut b,end,0xf1100000);put(&mut b,end+4,1);put(&mut b,end+8,BASE);put(&mut b,end+12,1);b
}
#[test]
fn world_indexed_profile_exact_six_typed_ranges_and_immutable_commands(){
    let b=world_fixture();let(m,_)=Layout::decode(&b,720,1528).unwrap();
    for (i,stride) in [(0,32),(1,4),(2,128),(3,928),(4,4),(5,960)]{
        assert!(m.accepts(m.uploads[i].start,&vec![0;stride]));
        assert!(!m.accepts(m.uploads[i].start+m.uploads[i].len-4,&[0;8]));
    }
    assert!(!m.accepts(BASE,&[0;32]));assert!(!m.accepts(m.out,&[0;32]));assert!(!m.accepts(0xf1100000,&[0;32]));
    for i in 0..6{let mut bad=b.clone();put(&mut bad,76+i*8,m.uploads[i].len+4);assert!(Layout::decode(&bad,720,1528).is_none());}
    let mut bad=b.clone();put(&mut bad,28,7);assert!(Layout::decode(&bad,720,1528).is_none());
}
#[test]
fn world_dynamic_values_and_indexed_work_are_checked_before_acceptance(){
    let(m,_)=Layout::decode(&world_fixture(),720,1528).unwrap();
    let mut v=[0;32];put(&mut v,0,f32::NAN.to_bits());assert!(!m.accepts(m.uploads[0].start,&v));
    v=[0;32];put(&mut v,28,16);assert!(!m.accepts(m.uploads[0].start,&v));
    assert!(!m.accepts(m.uploads[1].start,&[0,128,0,0]));
    let mut d=[0;960];put(&mut d,0,36);put(&mut d,4,80);assert!(m.accepts(m.uploads[5].start,&d));
    for (at,n) in [(0,98307),(0,4),(4,257),(8,u32::MAX),(12,u32::MAX),(16,256)]{let mut bad=d;put(&mut bad,at,n);assert!(!m.accepts(m.uploads[5].start,&bad));}
    put(&mut d,0,98304);put(&mut d,4,256);assert!(!m.accepts(m.uploads[5].start,&d));
    assert!(!m.accepts(m.uploads[5].start+4,&d[..956]));
}

#[test]
fn expanded_world_arena_and_exact_signed_atlas_sizes() {
    for dimension in [256u32, 512, 1024, 2048] {
        let mut b = world_fixture();
        put(&mut b, 16, MAX_WORLD);
        put(&mut b, 20, BASE + MAX_WORLD - 0x500000);
        let atlas_len = dimension * dimension * 4;
        put(&mut b, 76 + 4 * 8, atlas_len);
        // Keep draws separate from a larger atlas.
        put(&mut b, 72 + 5 * 8, BASE + 0x2000000);
        let (m, _) = Layout::decode(&b, 720, 1528).unwrap();
        assert!(m.is_world());
        let atlas = m.uploads[4];
        assert!(m.accepts(atlas.start, &[0;4]));
        assert!(m.accepts(atlas.start + atlas.len - 4, &[0;4]));
        assert!(!m.accepts(atlas.start + atlas.len - 4, &[0;8]));
        assert!(!m.accepts(atlas.start + atlas.len, &[0;4]));
        assert!(!m.accepts(atlas.start + 1, &[0;4]));
        for bad_len in [0, atlas_len-4, atlas_len+4, 3*1024*1024, u32::MAX] {
            let mut bad = b.clone(); put(&mut bad,76+4*8,bad_len);
            assert!(Layout::decode(&bad,720,1528).is_none());
        }
        put(&mut b, 16, MAX_WORLD + 4096);
        assert!(Layout::decode(&b,720,1528).is_none());
    }
    for magic in [b'2',b'3',b'4'] {
        let mut b=fixture(1,1); b[3]=magic; put(&mut b,16,MAX+4096);
        assert!(Layout::decode(&b,16,16).is_none());
    }
    assert!(Lease::plan(MAX+4096,&[0;8],MAX_WORLD).is_none());
    assert_eq!(BASE + MAX_WORLD, 0xfcc00000);
}
