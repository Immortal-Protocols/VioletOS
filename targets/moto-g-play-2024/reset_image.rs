//! One-shot RAM image for an offline clean reinstall on Fogona.
#![no_std]
#![allow(dead_code)]
#[path = "../../services/storage/journal.rs"]
mod journal;
mod restart;
mod storage_layout;
mod ufs;

extern "C" {
    fn live_modem_log(label: *const u8, value: u64);
    fn live_usb_poll();
}

fn report(label: &[u8], value: u64) {
    unsafe { live_modem_log(label.as_ptr(), value) }
}

fn run() -> Result<(), &'static [u8]> {
    let mut host = ufs::Host::open()?;
    let capacity = host.capacity();
    let bytes: u64 = include!(env!("VIOLET_RESET_SIZE"));
    let layout = storage_layout::reset_layout(|s| host.sector(s), capacity, bytes)?;
    report(b"reset userdata bytes \0", bytes);
    report(b"reset format blocks \0", layout.format_blocks().count() as u64 + 1);
    #[cfg(reset_apply)]
    quick_format(&mut host, &layout)?;
    Ok(())
}

#[cfg(reset_apply)]
fn quick_format(host: &mut ufs::Host, layout: &storage_layout::ResetLayout) -> Result<(), &'static [u8]> {
    const BLOCK: usize = 4096;
    let zero = [0u8; BLOCK];
    let mut checked = [0u8; BLOCK];
    for at in layout.format_blocks() {
        host.write_blocks(at, &zero).map_err(|_| b"metadata write failed" as &[u8])?;
        unsafe { live_usb_poll(); }
    }
    host.flush().map_err(|_| b"metadata flush failed" as &[u8])?;
    for at in layout.format_blocks() {
        host.read_blocks(at, &mut checked).map_err(|_| b"metadata readback failed" as &[u8])?;
        if checked != zero { return Err(b"metadata readback differs"); }
    }
    let mut claim = [0u8; BLOCK];
    claim[..storage_layout::CLAIM.len()].copy_from_slice(storage_layout::CLAIM);
    let at = layout.userdata.start;
    host.write_blocks(at, &claim).and_then(|_| host.flush()).and_then(|_| host.read_blocks(at, &mut checked))
        .map_err(|_| b"userdata claim failed" as &[u8])?;
    if checked != claim { return Err(b"userdata claim readback differs"); }
    Ok(())
}

#[no_mangle]
pub extern "C" fn reset_open() -> i32 {
    match run() {
        Ok(()) => 1,
        Err(reason) => {
            let mut label = [0u8; 96];
            let prefix = b"reset failed: ";
            label[..prefix.len()].copy_from_slice(prefix);
            let n = reason.len().min(label.len() - prefix.len() - 2);
            label[prefix.len()..prefix.len() + n].copy_from_slice(&reason[..n]);
            label[prefix.len() + n] = b' ';
            report(&label, 0);
            0
        }
    }
}

// The same PM6125 PON channels and Motorola restart sequence used by Power.
unsafe fn reg(base: usize, word: usize) -> *mut u32 { (base as *mut u32).add(word) }
fn barrier() { unsafe { core::arch::asm!("dsb sy", options(nostack, preserves_flags)) } }
fn pon_ready(base: usize) -> bool {
    for _ in 0..2048 {
        let status = unsafe { reg(base, 2).read_volatile() } & 15;
        if status != 0 { return status == 1; }
    }
    false
}
fn pon_read(offset: u8) -> Option<u8> {
    const BASE: usize = 0x03e04700;
    unsafe { reg(BASE, 0).write_volatile((1 << 27) | (u32::from(offset) << 4)); }
    barrier();
    pon_ready(BASE).then(|| unsafe { reg(BASE, 6).read_volatile() as u8 })
}
fn pon_write(offset: u8, value: u8) -> bool {
    const BASE: usize = 0x026e0000;
    unsafe { reg(BASE, 4).write_volatile(u32::from(value)); }
    barrier();
    unsafe { reg(BASE, 0).write_volatile(u32::from(offset) << 4); }
    barrier();
    pon_ready(BASE) && pon_read(offset) == Some(value)
}
#[no_mangle]
pub extern "C" fn reset_bootloader() -> i32 {
    if !restart::prepare(pon_read, pon_write) { return 0; }
    unsafe { (0x0c12565c as *mut u32).write_volatile(0x77665500); }
    barrier();
    1
}

#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    loop { core::hint::spin_loop(); }
}
