#![no_std]
#![no_main]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! {
    unsafe { _exit(70) }
}
extern "C" {
    fn _exit(code: i32) -> !;
    fn puts(text: *const u8) -> i32;
}
#[no_mangle]
pub extern "C" fn main() -> i32 {
    let values = [1i32, 2, 3];
    let index = core::hint::black_box(1usize);
    if values[index] != 2 {
        return 3;
    }
    unsafe {
        puts(b"NO-STD-BOUNDS-PASS\0".as_ptr());
    }
    0
}
