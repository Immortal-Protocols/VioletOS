//! Panel scanline and frame-timing counter mapped read-only at 0x0980_4000:
//! - Moto G Pure: MediaTek DISP_RDMA0 (`0x1400d000`), output line at +0xfc.
//! - Moto G Play 2024 (Fogona): Qualcomm MDSS INTF_1 (`0x05e6b000`, block at
//!   +0x800), active vertical timings + live `FRAME_COUNT` / `LINE_COUNT`.

/// Active raster row `0..1599`, or `1600` during vertical blanking.
#[cfg(moto_board)]
pub fn scan_line() -> u32 {
    unsafe { (0x0980_40fc as *const u32).read_volatile() & 0x1fff }
}

#[cfg(fogona_board)]
mod fg_intf {
    const HSYNC_CTL: usize = 0x0980_4808;
    const VSYNC_PERIOD_F0: usize = 0x0980_480c;
    const DISPLAY_V_START_F0: usize = 0x0980_481c;
    const DISPLAY_V_END_F0: usize = 0x0980_4824;
    const FRAME_COUNT: usize = 0x0980_48ac;
    const LINE_COUNT: usize = 0x0980_48b0;

    #[inline(always)]
    fn rd(addr: usize) -> u32 {
        unsafe { (addr as *const u32).read_volatile() }
    }

    pub fn raw_line() -> u32 {
        rd(LINE_COUNT) & 0x1fff
    }

    pub fn frame_count() -> u32 {
        rd(FRAME_COUNT)
    }

    pub fn timings() -> (u32, u64) {
        let h_total = (rd(HSYNC_CTL) >> 16).max(1);
        let v_total = (rd(VSYNC_PERIOD_F0) / h_total).max(1640);
        let seed_period = if v_total <= 2100 { 11_111_111 } else { 16_666_667 };
        (v_total, seed_period)
    }

    pub fn scan_line() -> u32 {
        let h_total = (rd(HSYNC_CTL) >> 16).max(1);
        let v_start = rd(DISPLAY_V_START_F0) / h_total;
        let v_end = rd(DISPLAY_V_END_F0).saturating_add(1) / h_total;
        let raw = raw_line();
        if raw >= v_start && raw < v_end {
            (raw - v_start).min(1599)
        } else {
            1600
        }
    }
}

#[cfg(fogona_board)]
pub use fg_intf::{frame_count, raw_line, scan_line, timings};
