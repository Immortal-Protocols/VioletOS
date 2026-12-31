//! A service's seed from the phone's hardware random source, in a page only
//! this process and nobody else maps (system/supervisor/hwseed.h, which says
//! what is in it and why no two services get the same).
#![allow(dead_code)]
#[path = "storage/crypt/wipe.rs"]
mod wiping;
#[allow(unused_imports)]
pub use wiping::wipe;
use core::ptr::{read_volatile, write_volatile};

/// "HWS1" (hwseed.h HWSEED_MAGIC).
pub const MAGIC: u32 = 0x3153_5748;
/// Where each service has the page (supervisor.c OPEN_SEED, STORAGE_SEED, BT_SEED).
pub const OPEN: *mut u32 = 0x0912_2000 as *mut u32;
pub const STORAGE: *mut u32 = 0x0d34_1000 as *mut u32;
pub const BLUETOOTH: *mut u32 = 0x0932_1000 as *mut u32;

/// Take the seed out of the page and wipe it there: a second call finds
/// nothing. None: this phone gave no hardware random bytes this boot.
///
/// # Safety
/// `page` is one of the pages above, mapped writable (or, in a test, nine words).
pub unsafe fn take(page: *mut u32) -> Option<[u8; 32]> {
    let magic = read_volatile(page);
    let mut seed = [0u8; 32];
    for (i, b) in seed.chunks_exact_mut(4).enumerate() {
        b.copy_from_slice(&read_volatile(page.add(1 + i)).to_le_bytes());
    }
    for i in 0..9 {
        write_volatile(page.add(i), 0);
    }
    (magic == MAGIC && seed.iter().any(|&b| b != seed[0])).then_some(seed)
}
