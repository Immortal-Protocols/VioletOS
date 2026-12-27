//! The GPU service's reading of the page gpu_ceiling.h writes.
use super::governor::{Level, BASE, TOP};

pub const HZ: u64 = 19_200_000;
const MAGIC: u32 = 0x4743_4c31;
const TRIP_MC: i32 = 65_000;
const MAX_AGE_MS: u32 = 1500;

/// The highest step the supervisor's page allows at `now`. Everything that is
/// not a fresh, whole and plausible page is 320 MHz.
pub fn ceiling(p: &[u32; 16], now: u64) -> Level {
    let sampled = u64::from(p[7]) | u64::from(p[8]) << 32;
    let mc = (((p[5] << 20) as i32) >> 20) * 100;
    if p[0] == 0 || p[0] & 1 != 0 || p[1] != MAGIC || p[2] > u32::from(TOP)
        || p[6] != 1 || p[5] & (1 << 21) == 0 || mc != p[4] as i32 || !(0..TRIP_MC).contains(&mc)
        || u64::from(p[9]) != HZ || !(1..=MAX_AGE_MS).contains(&p[12])
        || now < sampled || now - sampled >= u64::from(p[12]) * (HZ / 1000)
        || p[15] != 1
    {
        return BASE;
    }
    p[2] as Level
}

#[cfg(test)]
mod tests {
    use super::*;
    const T: u64 = 1 << 33;
    fn page() -> [u32; 16] {
        let mut p = [0; 16];
        (p[0], p[1], p[2], p[4], p[5], p[6]) = (2, MAGIC, 2, 45_100, 1 << 21 | 451, 1);
        (p[8], p[9], p[10], p[12], p[15]) = (2, HZ as u32, 16_667, 1500, 1);
        p
    }
    #[test]
    fn a_fresh_page_gives_its_step() {
        for l in 0..3 { let mut p = page(); p[2] = l; assert_eq!(ceiling(&p, T), l as Level); }
    }
    #[test]
    fn any_wrong_word_is_the_base() {
        for (i, v) in [(0, 0), (0, 3), (1, 0), (2, 3), (2, u32::MAX), (4, 45_000), (5, 451), (6, 0), (6, 2), (8, 3), (9, 0), (9, 1_000_000), (12, 0), (12, 1501), (15, 0), (15, 2)] {
            let mut p = page();
            p[i] = v;
            assert_eq!(ceiling(&p, T), BASE, "word {i} = {v}");
        }
        assert_eq!(ceiling(&[0; 16], T), BASE);
        assert_eq!(ceiling(&[u32::MAX; 16], T), BASE);
    }
    #[test]
    fn an_old_or_future_sample_is_the_base() {
        assert_eq!(ceiling(&page(), T + 28_799_999), 2);
        assert_eq!(ceiling(&page(), T + 28_800_000), BASE);
        assert_eq!(ceiling(&page(), T - 1), BASE);
    }
    #[test]
    fn a_hot_or_impossible_temperature_is_the_base() {
        for raw in 0..4096u32 {
            let mut p = page();
            p[5] = 1 << 21 | raw;
            p[4] = ((((raw << 20) as i32) >> 20) * 100) as u32;
            assert_eq!(ceiling(&p, T), if raw < 650 { 2 } else { BASE });
        }
    }
    /// What gpu_ceiling.h writes: test_gpu_ceiling.c checks the same words.
    #[test]
    fn the_supervisors_own_page_is_understood() {
        let p = [106, 0x47434c31, 2, 0, 45_000, 0x2001c2, 1, 518_400_000, 0, 19_200_000, 16_667, 50_000, 1500, 33_000, 0, 1];
        assert_eq!(ceiling(&p, 518_400_000), 2);
        assert_eq!(ceiling(&p, 518_400_000 + 28_800_000), BASE);
    }
}
