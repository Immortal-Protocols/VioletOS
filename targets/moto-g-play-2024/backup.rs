//! Read-only RAM-boot recovery image. Only validated violetdata blocks are addressable.
#![no_std]
#![allow(dead_code)]
#[path = "../../services/storage/journal.rs"]
mod journal;
mod storage_layout;
mod ufs;
use core::cell::UnsafeCell;
struct Reader(UnsafeCell<Option<(ufs::Host, storage_layout::Allocation)>>);
// One CPU polls endpoint zero with interrupts masked.
unsafe impl Sync for Reader {}
static READER: Reader = Reader(UnsafeCell::new(None));
#[no_mangle]
pub extern "C" fn backup_open() -> i32 {
    let Ok(mut host) = ufs::Host::open() else {
        return 0;
    };
    let capacity = host.capacity();
    let Ok(map) = storage_layout::find(|s| host.sector(s), capacity) else {
        return 0;
    };
    unsafe {
        *READER.0.get() = Some((host, map));
    }
    1
}
#[no_mangle]
pub unsafe extern "C" fn backup_read(block: u32, out: *mut u8) -> i32 {
    if u64::from(block) >= storage_layout::SECTORS / 8 {
        return 0;
    }
    let Some((host, map)) = (*READER.0.get()).as_mut() else {
        return 0;
    };
    for sector in 0..8 {
        let Some(at) = map.address(block as usize * 8 + sector) else {
            return 0;
        };
        let Ok(bytes) = host.sector(at) else { return 0 };
        out.add(sector * 512)
            .copy_from_nonoverlapping(bytes.as_ptr(), 512);
    }
    1
}
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe {
        extern "C" {
            fn psci_reset();
        }
        psci_reset();
    }
    loop {
        core::hint::spin_loop()
    }
}
