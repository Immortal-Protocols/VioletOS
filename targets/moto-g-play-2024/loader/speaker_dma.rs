//! Temporary read-only PCM mapping for the RETUS audio stream (SID 0x1c1).
//! Loader runs MMU/cache off. All four tables/buffers live in the loader image.
#[path = "../speaker_tone.rs"]
mod tone;
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};

const SMMU: usize = 0x0c60_0000;
const IOVA: usize = 0x1000_0000;
#[repr(C, align(4096))]
struct Table([u64; 512]);
#[repr(C, align(4096))]
struct Pcm([i16; 32768]);
static mut L1: Table = Table([0; 512]);
static mut L2: Table = Table([0; 512]);
static mut L3: Table = Table([0; 512]);
static mut PCM: Pcm = Pcm([0; 32768]);
static mut ROUTE: Option<(usize, usize, u32)> = None;

fn read(reg: usize) -> u32 {
    unsafe { read_volatile(reg as *const u32) }
}
fn write(reg: usize, value: u32) {
    unsafe {
        write_volatile(reg as *mut u32, value);
        core::arch::asm!("dsb sy")
    }
}

#[no_mangle]
pub extern "C" fn fogona_pcm_map() -> u32 {
    if read(SMMU + 0x20) != 0x4c017e32
        || read(SMMU + 0x24) != 0x50000030
        || read(SMMU) & 0x409 != 0x400
    {
        return 0;
    }
    let mut used = 0u64;
    let mut free = None;
    for slot in 0..50 {
        let entry = read(SMMU + 0x800 + 4 * slot);
        let route = read(SMMU + 0xc00 + 4 * slot);
        if entry >> 31 == 0 {
            free.get_or_insert(slot);
            continue;
        }
        if ((entry ^ 0x1c1) & !(entry >> 16) & 0x7fff) == 0 {
            return 0;
        }
        if route >> 16 & 3 == 0 && route & 255 < 48 {
            used |= 1 << (route & 255)
        }
    }
    let Some(slot) = free else { return 0 };
    let Some(bank) = (1..48)
        .rev()
        .find(|b| used & (1 << b) == 0 && read(SMMU + 0x40000 + b * 4096) & 1 == 0)
    else {
        return 0;
    };
    let cb = SMMU + 0x40000 + bank * 4096;
    unsafe {
        let pcm = addr_of!(PCM) as usize;
        let samples = addr_of_mut!(PCM).cast::<i16>();
        for i in 0..tone::FRAMES {
            let v = tone::sample(i);
            samples.add(2 * i).write_volatile(v);
            samples.add(2 * i + 1).write_volatile(v);
        }
        L1.0[0] = addr_of!(L2) as u64 | 3;
        L2.0[(IOVA >> 21) & 511] = addr_of!(L3) as u64 | 3;
        for i in 0..16 {
            // XN, access flag, inner shareable, read-only, page descriptor.
            L3.0[i] = (pcm + 4096 * i) as u64 | (3u64 << 53) | 0x7c3;
        }
        core::arch::asm!("dsb sy");
        write(SMMU + 0x1800 + 4 * bank, 1);
        write(SMMU + 0x1000 + 4 * bank, 0x1f300);
        write(cb + 0x10, 0x38010);
        write(cb + 0x30, 0x803020);
        let ttbr = ((0x100 + bank as u64) << 48) | addr_of!(L1) as u64;
        write_volatile((cb + 0x20) as *mut u64, ttbr);
        write_volatile((cb + 0x28) as *mut u64, 0);
        write(cb + 0x38, 0x44);
        write(cb + 0x3c, 0);
        write(cb, 0x1027);
        if read(cb) & 1 == 0 || read_volatile((cb + 0x20) as *const u64) != ttbr {
            write(cb, 0);
            return 0;
        }
        ROUTE = Some((slot, cb, read(SMMU + 0xc00 + 4 * slot)));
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
pub extern "C" fn fogona_pcm_unmap() {
    unsafe {
        if let Some((slot, cb, previous)) = ROUTE {
            write(SMMU + 0x800 + 4 * slot, 0);
            write(SMMU + 0xc00 + 4 * slot, previous);
            write(cb + 0x610, (0x100 + (cb - SMMU - 0x40000) / 4096) as u32);
            write(cb + 0x7f0, 0);
            for _ in 0..10000 {
                if read(cb + 0x7f4) & 1 == 0 {
                    break;
                }
            }
            write(cb, 0);
            ROUTE = None;
        }
    }
}
