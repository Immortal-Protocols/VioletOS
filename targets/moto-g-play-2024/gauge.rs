//! RT9426A on the shared GENI SE2 I²C controller.
#[path = "se2.rs"]
mod se2;
const BUS: se2::Bus = se2::Bus {
    sda: 0x0901_0000,
    scl: 0x0901_1000,
    branch: 0x0901_23a4,
    vote: 0x0901_300c,
    engine: 0x0901_4000,
};
pub fn sample() -> Option<(u16, u16)> {
    let reading = measure();
    let packed = reading.map_or(u32::MAX, |(soc, mv)| (u32::from(soc) << 16) | u32::from(mv));
    unsafe { (0x0901_5000 as *mut u32).write_volatile(packed) };
    reading
}
static mut GAUGE_ABSENT: bool = false;
fn measure() -> Option<(u16, u16)> {
    if unsafe { GAUGE_ABSENT } {
        return None;
    }
    // The board also lists other gauge vendors. Only use a responding RT9426A.
    if !BUS.configure() {
        return None;
    }
    if BUS.word(0x55, 0x0e) != Some(0x426a) {
        unsafe { GAUGE_ABSENT = true };
        return None;
    }
    let mv = BUS.word(0x55, 0x08)?;
    let soc = BUS.word(0x55, 0x2c)?;
    (soc <= 100 && (2500..=5000).contains(&mv)).then_some((soc, mv))
}

#[cfg(daily_audio)]
#[path = "amplifier.rs"]
mod amplifier;

#[cfg(daily_audio)]
pub fn speakers(enable: bool) -> bool {
    if !BUS.configure() {
        return false;
    }
    if enable && amplifier::start_output(0x35) && amplifier::start_output(0x34) {
        return true;
    }
    let mut ok = true;
    for address in [0x34, 0x35] {
        ok &= amplifier::change(address, 4, 0x4103, 0x4103);
        ok &= amplifier::change(address, 8, 1 << 6, 0);
    }
    !enable && ok
}
