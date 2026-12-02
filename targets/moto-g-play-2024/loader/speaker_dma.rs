//! SMMU DMA mappings for Fogona audio (SID 0x1c1), camera TFE0 (0x400), and FastRPC (0x1c3..0x1c7).
//! Loader runs MMU/cache off. Runtime DMA uses board-reserved pages.
#[cfg(not(daily_audio))]
#[path = "../speaker_tone.rs"]
mod tone;
#[cfg(not(daily_audio))]
use core::ptr::addr_of_mut;
use core::ptr::{addr_of, read_volatile, write_volatile};

const SMMU: usize = 0x0c60_0000;
const IOVA: usize = 0x1000_0000;
const CAL_L3_SLOT: usize = 32;
#[cfg(daily_audio)]
const CAL_SCRATCH: usize = 0xc691_0000;
#[cfg(daily_audio)]
const CAL_MAX_PAGES: usize = 48; // 0xc691_0000..0xc693_ffff (clear of 0xc694_0000 FastRPC DMA)

extern "C" {
    static speaker_calibration: [u8; 0];
    static speaker_calibration_end: [u8; 0];
}
#[cfg(not(daily_audio))]
#[repr(C, align(4096))]
struct Table([u64; 512]);
#[cfg(not(daily_audio))]
#[repr(C, align(4096))]
struct Pcm([i16; 32768]);
#[cfg(not(daily_audio))]
static mut L1: Table = Table([0; 512]);
#[cfg(not(daily_audio))]
static mut L2: Table = Table([0; 512]);
#[cfg(not(daily_audio))]
static mut L3: Table = Table([0; 512]);
#[cfg(not(daily_audio))]
static mut PCM: Pcm = Pcm([0; 32768]);

#[derive(Clone, Copy)]
struct Route {
    slot: usize,
    cb: usize,
    previous: u32,
    l3: usize,
    cal_pages: usize,
}

static mut ROUTE: Option<Route> = None;

fn read(reg: usize) -> u32 {
    unsafe { read_volatile(reg as *const u32) }
}
fn write(reg: usize, value: u32) {
    unsafe {
        write_volatile(reg as *mut u32, value);
        core::arch::asm!("dsb sy")
    }
}

fn tlb_invalidate_cb(cb: usize) {
    write(cb + 0x610, (0x100 + (cb - SMMU - 0x40000) / 4096) as u32);
    write(cb + 0x7f0, 0);
    for _ in 0..10000 {
        if read(cb + 0x7f4) & 1 == 0 {
            break;
        }
    }
}

#[no_mangle]
pub extern "C" fn fogona_pcm_map() -> u32 {
    let cal_start = addr_of!(speaker_calibration) as usize;
    let cal_end = addr_of!(speaker_calibration_end) as usize;
    let cal_pages = cal_end.saturating_sub(cal_start) / 4096;
    if cal_pages == 0
        || cal_start & 4095 != 0
        || (cal_end - cal_start) & 4095 != 0
        || CAL_L3_SLOT + cal_pages > 512
    {
        return 0;
    }
    #[cfg(daily_audio)]
    if cal_pages > CAL_MAX_PAGES {
        return 0;
    }
    let mut slots = [0usize; 1];
    let Some(bank) = smmu_find_cb_and_slots(&[0x1c1], &mut slots) else {
        return 0;
    };
    let slot = slots[0];
    let cb = SMMU + 0x40000 + bank * 4096;
    unsafe {
        #[cfg(daily_audio)]
        let pcm = 0xc5210000usize;
        #[cfg(not(daily_audio))]
        let pcm = addr_of!(PCM) as usize;
        #[cfg(not(daily_audio))]
        {
            let samples = addr_of_mut!(PCM).cast::<i16>();
            for i in 0..tone::FRAMES {
                let v = tone::sample(i);
                samples.add(2 * i).write_volatile(v);
                samples.add(2 * i + 1).write_volatile(v);
            }
        }
        #[cfg(daily_audio)]
        let tables = [0xc6900000usize, 0xc6901000, 0xc6902000];
        #[cfg(not(daily_audio))]
        let tables = [
            addr_of!(L1) as usize,
            addr_of!(L2) as usize,
            addr_of!(L3) as usize,
        ];
        for base in tables {
            for i in 0..512 {
                ((base as *mut u64).add(i)).write_volatile(0);
            }
        }
        (tables[0] as *mut u64).write_volatile(tables[1] as u64 | 3);
        (tables[1] as *mut u64)
            .add((IOVA >> 21) & 511)
            .write_volatile(tables[2] as u64 | 3);
        for i in 0..16 {
            // Execute-never, inner-shareable and read-only for the audio stream.
            (tables[2] as *mut u64)
                .add(i)
                .write_volatile((pcm + 4096 * i) as u64 | (3u64 << 53) | 0x7c3);
        }
        #[cfg(daily_audio)]
        {
            // The read endpoint may write this capture page. Render pages stay read-only.
            (tables[2] as *mut u64).add(16).write_volatile(0xc5221000 | (3u64 << 53) | 0x743);
        }
        #[cfg(daily_audio)]
        let cal_pa = {
            let src = cal_start as *const u64;
            let dst = CAL_SCRATCH as *mut u64;
            for w in 0..(cal_pages * 512) {
                dst.add(w).write_volatile(src.add(w).read());
            }
            core::arch::asm!("dsb sy");
            CAL_SCRATCH
        };
        #[cfg(not(daily_audio))]
        let cal_pa = cal_start;
        // Hexagon APM writes error_code words back into OOB SET_CFG shmem and flushes cache to DRAM.
        for i in 0..cal_pages {
            (tables[2] as *mut u64)
                .add(CAL_L3_SLOT + i)
                .write_volatile((cal_pa + 4096 * i) as u64 | (3u64 << 53) | 0x743);
        }
        if !smmu_program_cb(bank, tables[0]) {
            return 0;
        }
        ROUTE = Some(Route {
            slot,
            cb,
            previous: read(SMMU + 0xc00 + 4 * slot),
            l3: tables[2],
            cal_pages,
        });
        write(SMMU + 0xc00 + 4 * slot, bank as u32);
        write(SMMU + 0x800 + 4 * slot, 0x800001c1);
        if read(SMMU + 0x800 + 4 * slot) != 0x800001c1 {
            fogona_pcm_unmap();
            return 0;
        }
    }
    1
}

#[no_mangle]
pub extern "C" fn fogona_cal_unmap() {
    unsafe {
        if let Some(ref mut r) = ROUTE {
            if r.cal_pages == 0 {
                return;
            }
            for i in 0..r.cal_pages {
                (r.l3 as *mut u64).add(CAL_L3_SLOT + i).write_volatile(0);
            }
            core::arch::asm!("dsb sy");
            tlb_invalidate_cb(r.cb);
            r.cal_pages = 0;
        }
    }
}

#[no_mangle]
pub extern "C" fn fogona_pcm_unmap() {
    unsafe {
        if let Some(r) = ROUTE {
            write(SMMU + 0x800 + 4 * r.slot, 0);
            write(SMMU + 0xc00 + 4 * r.slot, r.previous);
            tlb_invalidate_cb(r.cb);
            write(r.cb, 0);
            ROUTE = None;
        }
    }
}

fn smmu_ready() -> bool {
    read(SMMU + 0x20) == 0x4c017e32
        && read(SMMU + 0x24) == 0x50000030
        && read(SMMU) & 0x409 == 0x400
}

fn smmu_find_cb_and_slots(sids: &[u32], slots_out: &mut [usize]) -> Option<usize> {
    if !smmu_ready() || sids.len() > slots_out.len() {
        return None;
    }
    let mut used = 0u64;
    let mut free_found = 0usize;
    for slot in 0..50 {
        let entry = read(SMMU + 0x800 + 4 * slot);
        let route = read(SMMU + 0xc00 + 4 * slot);
        if entry >> 31 == 0 {
            if free_found < sids.len() {
                slots_out[free_found] = slot;
                free_found += 1;
            }
            continue;
        }
        for &sid in sids {
            if ((entry ^ sid) & !(entry >> 16) & 0x7fff) == 0 {
                return None;
            }
        }
        if route >> 16 & 3 == 0 && route & 255 < 48 {
            used |= 1 << (route & 255)
        }
    }
    if free_found < sids.len() {
        return None;
    }
    (1..48)
        .rev()
        .find(|b| used & (1 << b) == 0 && read(SMMU + 0x40000 + b * 4096) & 1 == 0)
}

unsafe fn smmu_program_cb(bank: usize, l1: usize) -> bool {
    let cb = SMMU + 0x40000 + bank * 4096;
    core::arch::asm!("dsb sy");
    write(SMMU + 0x1800 + 4 * bank, 1);
    write(SMMU + 0x1000 + 4 * bank, 0x1f300);
    write(cb + 0x10, 0x38010);
    write(cb + 0x30, 0x803020);
    let ttbr = ((0x100 + bank as u64) << 48) | l1 as u64;
    write_volatile((cb + 0x20) as *mut u64, ttbr);
    write_volatile((cb + 0x28) as *mut u64, 0);
    write(cb + 0x38, 0x44);
    write(cb + 0x3c, 0);
    write(cb, 0x1027);
    if read(cb) & 1 == 0 || read_volatile((cb + 0x20) as *const u64) != ttbr {
        write(cb, 0);
        return false;
    }
    true
}

/// Map 4 MiB camera DMA buffer (0xf0400000..0xf07fffff) at IOVA 0x20000000 for TFE0 (SMMU SID 0x400).
#[cfg(daily_audio)]
#[no_mangle]
pub extern "C" fn fogona_camera_map() -> u32 {
    let mut slots = [0usize; 1];
    let Some(bank) = smmu_find_cb_and_slots(&[0x400], &mut slots) else {
        return 0;
    };
    let slot = slots[0];
    let cb = SMMU + 0x40000 + bank * 4096;
    let tables = [0xc690_4000usize, 0xc690_5000];
    unsafe {
        for base in tables {
            for i in 0..512 {
                (base as *mut u64).add(i).write_volatile(0);
            }
        }
        // L1[0] -> L2 table; L2[0x100..0x105] = 6 x 2 MiB blocks (12 MiB) at IOVA 0x2000_0000 -> PA 0xf040_0000..0xf0ff_ffff (RW, XN, uncached).
        (tables[0] as *mut u64).write_volatile(tables[1] as u64 | 3);
        let iova_l2 = (0x2000_0000usize >> 21) & 511; // 256
        for b in 0..6usize {
            let pa = 0xf040_0000u64 + (b as u64) * 0x0020_0000;
            // Level-2 2 MiB block descriptor (bits [1:0] = 0b01), AF=1, SH=3, AP=01 (RW), XN=3, AttrIdx=0 (MAIR 0x44 non-cacheable).
            (tables[1] as *mut u64)
                .add(iova_l2 + b)
                .write_volatile(pa | (3u64 << 53) | 0x741);
        }
        if !smmu_program_cb(bank, tables[0]) {
            return 0;
        }
        write(SMMU + 0xc00 + 4 * slot, bank as u32);
        write(SMMU + 0x800 + 4 * slot, 0x80000400);
        if read(SMMU + 0x800 + 4 * slot) != 0x80000400 {
            write(SMMU + 0x800 + 4 * slot, 0);
            write(cb, 0);
            return 0;
        }
    }
    1
}

/// Map 256 KiB FastRPC DMA window (0xc694_0000..0xc697_ffff) at IOVA 0x8000_0000 for adsprpc-smd SIDs 0x1c3..0x1c7.
#[cfg(daily_audio)]
#[no_mangle]
pub extern "C" fn fogona_fastrpc_map() -> u32 {
    const SIDS: [u32; 5] = [0x1c3, 0x1c4, 0x1c5, 0x1c6, 0x1c7];
    let mut slots = [0usize; 5];
    let Some(bank) = smmu_find_cb_and_slots(&SIDS, &mut slots) else {
        return 0;
    };
    let cb = SMMU + 0x40000 + bank * 4096;
    let tables = [0xc690_6000usize, 0xc690_7000, 0xc690_8000];
    unsafe {
        for base in tables {
            for i in 0..512 {
                (base as *mut u64).add(i).write_volatile(0);
            }
        }
        // IOVA 0x8000_0000: L1[2] -> L2, L2[0] -> L3, L3[0..64] -> PA 0xc694_0000..0xc697_ffff (RW, XN, uncached).
        (tables[0] as *mut u64).add(2).write_volatile(tables[1] as u64 | 3);
        (tables[1] as *mut u64).write_volatile(tables[2] as u64 | 3);
        for p in 0..64usize {
            let pa = 0xc694_0000u64 + (p as u64) * 4096;
            (tables[2] as *mut u64)
                .add(p)
                .write_volatile(pa | (3u64 << 53) | 0x743);
        }
        if !smmu_program_cb(bank, tables[0]) {
            return 0;
        }
        for (idx, &sid) in SIDS.iter().enumerate() {
            let slot = slots[idx];
            write(SMMU + 0xc00 + 4 * slot, bank as u32);
            write(SMMU + 0x800 + 4 * slot, 0x8000_0000 | sid);
            if read(SMMU + 0x800 + 4 * slot) != 0x8000_0000 | sid {
                for j in 0..=idx {
                    write(SMMU + 0x800 + 4 * slots[j], 0);
                }
                write(cb, 0);
                return 0;
            }
        }
    }
    1
}
