//! Mapping invariants and the shipped queue against a mocked hardware edge.
//! Does not emulate GPU enforcement, translation caches or real MMIO activation.
#[path = "../../../targets/moto-g-play-2024/gpu_address_space.rs"]
mod map;
use map::*;

#[test]
fn owner_maps_only_its_pages_with_holes_faulting() {
    let mut ledger = Ledger::<4>::new();
    ledger.grant(1, POOL_START, PAGE_BYTES, Access::Write).unwrap();
    ledger.grant(2, POOL_START + PAGE_BYTES, PAGE_BYTES, Access::Execute).unwrap();
    ledger.grant(1, POOL_END - PAGE_BYTES, PAGE_BYTES, Access::Read).unwrap();
    let mut ptes = vec![u64::MAX; POOL_PAGES];
    ledger.describe(1, &mut ptes).unwrap();
    assert_eq!(ptes[0], u64::from(POOL_START) | 0x743 | (3 << 53));
    assert_eq!(ptes[1], 0);
    assert!(ptes[2..POOL_PAGES-1].iter().all(|v| *v == 0));
    assert_eq!(ptes[POOL_PAGES-1], u64::from(POOL_END-PAGE_BYTES) | 0x7c3 | (3 << 53));
    ledger.describe(2, &mut ptes).unwrap();
    assert_eq!(ptes[0], 0);
    assert_eq!(ptes[1], u64::from(POOL_START+PAGE_BYTES) | 0x7c3);
    assert!(ptes[2..].iter().all(|v| *v == 0));
    ledger.describe(3, &mut ptes).unwrap();
    assert!(ptes.iter().all(|v| *v == 0));
}

#[test]
fn invalid_grants_cannot_extend_or_alias_another_allocation() {
    let mut ledger = Ledger::<2>::new();
    assert_eq!(ledger.grant(0, POOL_START, PAGE_BYTES, Access::Write), Err(Error::InvalidOwner));
    for (start, bytes) in [(POOL_START+1,PAGE_BYTES),(POOL_START,0),(POOL_START,1)] {
        assert_eq!(ledger.grant(1,start,bytes,Access::Write),Err(Error::Alignment));
    }
    for (start, bytes) in [(0,PAGE_BYTES),(0xf1000000,PAGE_BYTES),(0x5c000000,PAGE_BYTES),(POOL_END,PAGE_BYTES),(0xfffff000,PAGE_BYTES),(POOL_START,POOL_END-POOL_START+PAGE_BYTES)] {
        assert_eq!(ledger.grant(1,start,bytes,Access::Execute),Err(Error::OutsidePool));
    }
    ledger.grant(1,POOL_START,2*PAGE_BYTES,Access::Write).unwrap();
    assert_eq!(ledger.grant(2,POOL_START+PAGE_BYTES,PAGE_BYTES,Access::Execute),Err(Error::Overlap));
    assert_eq!(ledger.grant(1,POOL_START,3*PAGE_BYTES,Access::Read),Err(Error::Overlap));
    ledger.grant(2,POOL_START+2*PAGE_BYTES,PAGE_BYTES,Access::Execute).unwrap();
    assert_eq!(ledger.grant(1,POOL_END-PAGE_BYTES,PAGE_BYTES,Access::Read),Err(Error::Full));
}

#[test]
fn failed_preparation_erases_old_descriptors() {
    let ledger = Ledger::<1>::new();
    let mut ptes = vec![u64::MAX; POOL_PAGES];
    assert_eq!(ledger.describe(0,&mut ptes),Err(Error::InvalidOwner));
    assert!(ptes.iter().all(|v| *v == 0));
    for n in [0,1,POOL_PAGES-1,POOL_PAGES+1] {
        let mut wrong=vec![u64::MAX;n];
        assert_eq!(ledger.describe(1,&mut wrong),Err(Error::OutputSize));
        assert!(wrong.iter().all(|v| *v == 0));
    }
}

#[test]
fn every_client_page_has_write_xor_execute_and_no_privileged_alias() {
    for access in [Access::Read,Access::Write,Access::Execute] {
        let mut ledger=Ledger::<1>::new();
        ledger.grant(7,POOL_START,POOL_END-POOL_START,access).unwrap();
        let mut ptes=vec![0;POOL_PAGES];
        ledger.describe(7,&mut ptes).unwrap();
        for (i,pte) in ptes.iter().copied().enumerate() {
            assert_eq!(pte & 0x0000_ffff_ffff_f000,u64::from(POOL_START)+(i as u64)*4096);
            assert_eq!(pte & 3,3);
            let writable=pte & (1<<7)==0;
            let executable=pte & (3<<53)==0;
            assert!(!(writable && executable));
            assert_eq!(writable,access==Access::Write);
            assert_eq!(executable,access==Access::Execute);
        }
    }
}

#[test]
fn retirement_timeout_keeps_live_memory_unavailable_for_reuse() {
    assert!(!retired(42,41,||false));
    assert!(retired(42,41,||true));
    assert!(retired(0,0,||panic!("unused resource must not wait")));
    assert!(retired(42,42,||panic!("completed fence must not wait")));
    assert!(retired(42,99,||panic!("completed fence must not wait")));
    let mut owner=7;
    if retired(42,41,||false) { owner=0; }
    assert_eq!(owner,7);
    if retired(42,42,||panic!()) { owner=0; }
    assert_eq!(owner,0);
}

fn walk(words: &[u64], iova: u32) -> Option<u64> {
    let mut table=0usize;
    for shift in [30,21] {
        let pte=words[table+((iova>>shift)&511) as usize];
        if pte & 3 != 3 {return None;}
        let address=pte & 0x0000_ffff_ffff_f000;
        let off=address.checked_sub(PRIVATE_ROOT_PA)? as usize;
        if off%4096!=0 || off/8>=words.len() {return None;}
        table=off/8;
    }
    let pte=words[table+((iova>>12)&511) as usize];
    if pte & 3 != 3 {return None;}
    Some((pte & 0x0000_ffff_ffff_f000)+u64::from(iova&4095))
}

#[test]
fn complete_private_tables_walk_only_to_owners_pages() {
    let mut ledger=Ledger::<3>::new();
    ledger.grant(1,POOL_START,3*PAGE_BYTES,Access::Write).unwrap();
    ledger.grant(2,POOL_START+3*PAGE_BYTES,PAGE_BYTES,Access::Write).unwrap();
    ledger.grant(1,POOL_END-PAGE_BYTES,PAGE_BYTES,Access::Read).unwrap();
    let mut words=vec![u64::MAX;PRIVATE_TABLE_WORDS];
    ledger.tables(1,&mut words).unwrap();
    for pa in (POOL_START..POOL_END).step_by(4096) {
        let expected=pa<POOL_START+3*PAGE_BYTES || pa==POOL_END-PAGE_BYTES;
        for offset in [0,1,2048,4095] {
            assert_eq!(walk(&words,pa+offset),expected.then_some(u64::from(pa+offset)));
        }
    }
    for pa in [0,0x5c000000,0xd6000000,0xf1000000,0xf1004000,0xf1010000,0xf1040000,0xf1f70000,0xf2000000,POOL_END,u32::MAX] {
        assert_eq!(walk(&words,pa),None);
    }
    ledger.tables(2,&mut words).unwrap();
    assert_eq!(walk(&words,POOL_START),None);
    assert_eq!(walk(&words,POOL_START+3*PAGE_BYTES),Some(u64::from(POOL_START+3*PAGE_BYTES)));
    assert_eq!(ledger.tables(0,&mut words),Err(Error::InvalidOwner));
    assert!(words.iter().all(|w|*w==0));
}

#[test]
fn exhausted_fences_never_look_retired_in_a_new_epoch() {
    let mut fence = 0;
    assert_eq!(reserve_fence(&mut fence), Some(1));
    fence = u32::MAX - 1;
    let final_submission = reserve_fence(&mut fence).unwrap();
    assert_eq!(final_submission, u32::MAX);
    assert!(!retired(final_submission, u32::MAX - 1, || false));
    for _ in 0..3 {
        assert_eq!(reserve_fence(&mut fence), None);
        assert_eq!(fence, u32::MAX);
    }
    assert!(retired(final_submission, u32::MAX, || panic!()));
}

#[test]
fn staging_requires_exact_loader_root_and_no_aliases() {
    let mut loader = [0u64;2048];
    let ttbr = 0x0100_0000_f100_0000;
    loader[1] = 0xf1001003;
    loader[3] = 0xf1002003;
    let nx = 3<<53;
    for (base, blocks, table) in [(0x5c000000,6,512),(0xd6000000,8,1024),
                                    (0xf1200000u64,7,1024),(0xf2c00000,10,1024)] {
        for b in 0..blocks {
            let pa = base + (b << 21);
            loader[table+((pa as usize>>21)&511)] = pa|0x741|if base == 0xf1200000 {0} else {nx};
        }
    }
    loader[1024+392] = 0xf1003003;
    for i in 16..512 {
        let flags=if i<32 || i>=64 {0x7c3} else {0x743};
        loader[1536+i] = 0xf1000000+(i as u64)*4096|flags;
    }
    // The native loader uses non-global leaves and reserves the eight MiB
    // private-client arena. Keep the fixture faithful to that shipped mode.
    #[cfg(fogona_vulkan)]
    for i in 0..512 {
        if loader[512+i] != 0 { loader[512+i] |= 0x800; }
        if (406..410).contains(&i) { loader[1024+i] = 0; }
        else if loader[1024+i] & 3 == 1 { loader[1024+i] |= 0x800; }
        if loader[1536+i] != 0 { loader[1536+i] |= 0x800; }
    }
    assert!(loader_matches(ttbr, |i| loader[i]));
    assert!(!loader_matches(PRIVATE_ROOT_PA, |_| panic!()));
    for bad in 0..2048 {
        assert!(!loader_matches(ttbr, |i| if i==bad { PRIVATE_ROOT_PA|3 } else { loader[i] }));
    }
}

struct DummyTables {
    data: Vec<u64>,
    linked: Option<Vec<u64>>,
    skip: Option<usize>,
    barriers: usize,
}
impl InactiveStore for DummyTables {
    fn read(&self, index: usize) -> u64 { self.data[index] }
    fn write(&mut self, index: usize, value: u64) {
        if Some(index)==self.skip { return; }
        if index != 3 { assert_eq!(self.data[3], 0); }
        self.data[index]=value;
        if index==3 && value!=0 {
            assert!(self.barriers>=2);
            self.linked=Some(self.data.clone());
        }
    }
    fn sync(&mut self) { self.barriers+=1; }
}

#[test]
fn staged_table_matches_reference_and_is_detached_on_return() {
    let mut ledger=Ledger::<3>::new();
    ledger.grant(1,POOL_START,PAGE_BYTES,Access::Write).unwrap();
    ledger.grant(2,POOL_START+PAGE_BYTES,2*PAGE_BYTES,Access::Write).unwrap();
    ledger.grant(1,POOL_END-PAGE_BYTES,PAGE_BYTES,Access::Write).unwrap();
    let mut store=DummyTables {data:vec![u64::MAX;PRIVATE_TABLE_WORDS],linked:None,skip:None,barriers:0};
    let mut reference=vec![0;PRIVATE_TABLE_WORDS];
    for owner in [1,2,1,3,1] {
        store.barriers=0;
        assert!(check_staging(&mut store,&ledger,owner));
        ledger.tables(owner,&mut reference).unwrap();
        assert_eq!(store.linked.take().unwrap(),reference);
        assert_eq!(store.barriers,4);
        assert_eq!(store.data[3],0);
        assert_eq!(walk(&store.data,POOL_START),None);
    }
}

#[test]
fn failed_inactive_store_never_becomes_linked() {
    let mut ledger=Ledger::<1>::new();
    ledger.grant(1,POOL_START,PAGE_BYTES,Access::Write).unwrap();
    for bad in [0,3,511,512,918,1023,1024,1025,PRIVATE_TABLE_WORDS-1] {
        let mut store=DummyTables {data:vec![u64::MAX;PRIVATE_TABLE_WORDS],linked:None,skip:Some(bad),barriers:0};
        assert!(!check_staging(&mut store,&ledger,1));
        assert!(store.linked.is_none());
        if bad==3 { assert!(store.data.iter().all(|w| *w==u64::MAX)); }
        else { assert_eq!(store.data[3],0); }
    }
}

#[path = "../../../targets/moto-g-play-2024/gpu_play_map.rs"]
mod play;

#[test]
fn neon_private_tree_allows_only_fixed_resources() {
    for q in 0..8 { for program in 0..5 { check_queue(q,program); } }
    assert_eq!(play::entry(8, 0, 3), 0);
    assert_eq!(play::entry(0, 5, 3), 0);
}

fn check_queue(q: usize, program: usize) {
    let table = (0..play::WORDS).map(|i| play::entry(q, program, i)).collect::<Vec<_>>();
    let root = play::private(q);
    assert_eq!(root >> 48, 0x101 + q as u64);
    assert_ne!(play::NORMAL >> 48, root >> 48);
    assert_eq!(root as u32, 0xf31e0000 + 16384 * q as u32);
    let mut leaves = 0;
    for index in 0..(1u64 << 20) {
        let addr = index << 12;
        let mut offset = 0;
        let mut pte = 0;
        for shift in [30, 21, 12] {
            pte = table[offset + ((addr >> shift) & 511) as usize];
            if pte == 0 { break; }
            assert_eq!(pte & 3, 3);
            if shift != 12 {
                assert_eq!(pte & 4095, 3);
                offset = ((pte & !4095) - (root as u32) as u64) as usize / 8;
                assert!(offset < table.len());
            }
        }
        let wanted = match addr {
            0xf101_0000..=0xf101_ffff | 0xf110_0000..=0xf111_ffff => 0xfc3,
            0xf102_0000..=0xf102_7fff | 0xf2c0_8000..=0xf2c0_bfff |
            0xf2ca_0000..=0xf2ca_bfff => 0xfc3 | (3 << 53),
            0xf102_8000 | 0xf2c0_0000..=0xf2c0_7fff | 0xf2c0_c000..=0xf2c9_ffff =>
                0xf43 | (3 << 53),
            _ => 0,
        };
        if wanted == 0 { assert_eq!(pte, 0, "unexpected mapping at {addr:x}"); }
        else {
            leaves += 1;
            let physical = match addr {
                0xf110_0000..=0xf111_ffff => if program == 4 { 0xf3200000 + q as u64 * 0x20000 + (addr - 0xf1100000) } else { addr + program as u64 * 0x20000 },
                0xf2c0_0000..=0xf2ca_ffff => addr + q as u64 * 0xac000,
                _ => addr,
            };
            assert_eq!(pte, physical | wanted);
        }
    }
    assert_eq!(leaves, 16 + 32 + 8 + 1 + 0xac);
    assert_eq!(play::SAMPLE + play::SIZE, 0xf2ca_0000);
    assert_eq!(play::PUSH, 0xf2ca_82a0);
}

#[test]
fn neon_submit_is_a_bounded_typed_request() {
    let mut bytes = [0u8; 65];
    bytes[..4].copy_from_slice(&192f32.to_le_bytes());
    bytes[4..8].copy_from_slice(&384f32.to_le_bytes());
    assert!(play::accepted(1, &bytes[..64]));
    for pipeline in [2, 3, 4, 5] { assert!(play::accepted(pipeline, &bytes[..64])); }
    for pipeline in [0, 6, u32::MAX] { assert!(!play::accepted(pipeline, &bytes[..64])); }
    for n in (0..64).chain([65]) { assert!(!play::accepted(1, &bytes[..n])); }
    for i in 0..16 {
        for f in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, 2e9, -2e9] {
            let mut bad = bytes;
            bad[4*i..4*i+4].copy_from_slice(&f.to_le_bytes());
            assert!(!play::accepted(1, &bad[..64]));
        }
    }
    bytes[0] = 1;
    assert!(!play::accepted(1, &bytes[..64]));
}

#[path = "gpu_play.rs"]
mod runtime_play;

// Pure read-only sampler and rejection policy, shared with the opt-in board diagnostic.
#[path = "../../../targets/moto-g-play-2024/gpu_rate.rs"]
mod rate_diagnostics;
