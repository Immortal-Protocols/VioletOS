//! Read-only RT9426A over GENI I2C SE2. Power serializes bus transactions.
const GPIO6: usize = 0x0901_0000;
const GPIO7: usize = 0x0901_1000;
const BRANCH: usize = 0x0901_23a4;
const VOTE: usize = 0x0901_300c;
const SE: usize = 0x0901_4000;
const ERRORS: u32 = 0x3e | 0x3e00;
fn read(addr: usize) -> u32 {
    unsafe { (addr as *const u32).read_volatile() }
}
fn write(addr: usize, val: u32) {
    unsafe {
        (addr as *mut u32).write_volatile(val);
        core::arch::asm!("dsb sy", options(nostack, preserves_flags));
    }
}
fn ticks() -> u64 {
    let t;
    unsafe {
        core::arch::asm!("mrs {}, cntvct_el0",out(reg)t,options(nostack,preserves_flags));
    }
    t
}
fn wait(reg: usize, mask: u32, value: u32) -> bool {
    let start = ticks();
    while ticks().wrapping_sub(start) < 192_000 {
        if read(reg) & mask == value {
            return true;
        }
    }
    false
}
fn configure() -> bool {
    write(VOTE, read(VOTE) | 0x13c0);
    if !wait(BRANCH, 1 << 31, 0) || (read(SE + 0x68) >> 8) & 255 != 3 || read(SE + 0x40) & 1 != 0 {
        return false;
    }
    // GPIOs 6 and 7 are SE2 SDA/SCL. Preserve drive strength and pull configuration.
    for gpio in [GPIO6, GPIO7] {
        write(gpio, (read(gpio) & !0x3c) | 4);
    }
    write(BRANCH + 8, 0);
    write(BRANCH + 4, 1);
    if !wait(BRANCH + 4, 1, 0) {
        return false;
    }
    write(SE + 0x28, read(SE + 0x28) | 0x7f);
    for (reg, val) in [
        (0x24, 0x7f),
        (0x20, 1),
        (0x258, 0),
        (0x7c, 0),
        (0x48, 0x71),
        (0x278, 10 << 20 | 11 << 10 | 26),
        (0x254, 0),
        (0x260, 0xfe | 0x1fe << 10),
        (0x264, 0x2fe | 0x3ff << 10),
        (0x284, 0xfe | 0x1fe << 10),
        (0x288, 0x2fe | 0x3ff << 10),
    ] {
        write(SE + reg, val);
    }
    true
}
fn word(reg: u8) -> Option<u16> {
    write(SE + 0x618, u32::MAX);
    write(SE + 0x26c, 1);
    write(SE + 0x270, 2);
    write(SE + 0x600, 3 << 27 | 0x55 << 9); // register pointer, repeated START, two-byte read
    write(SE + 0x700, u32::from(reg));
    let start = ticks();
    while ticks().wrapping_sub(start) < 960_000 {
        let irq = read(SE + 0x610);
        if irq & ERRORS != 0 {
            break;
        }
        if irq & 1 != 0 && read(SE + 0x804) & 0x1ff_ffff == 1 {
            return Some(read(SE + 0x780) as u16);
        }
    }
    write(SE + 0x604, 2); // abort before the next measurement
    None
}
pub fn sample() -> Option<(u16, u16)> {
    let reading = measure();
    let packed = reading.map_or(u32::MAX, |(soc, mv)| (u32::from(soc) << 16) | u32::from(mv));
    unsafe { (0x0901_5000 as *mut u32).write_volatile(packed) };
    reading
}
fn measure() -> Option<(u16, u16)> {
    // The board also lists other gauge vendors. Only use a responding RT9426A.
    if !configure() || word(0x0e)? != 0x426a {
        return None;
    }
    let mv = word(0x08)?;
    let soc = word(0x2c)?;
    (soc <= 100 && (2500..=5000).contains(&mv)).then_some((soc, mv))
}
