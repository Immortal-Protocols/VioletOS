//! Local wall-clock timezone & 12/24-hour conversion for the trusted status bar.
//!
//! Pure `no_std` integer math matching `apps/lib/violet/src/time.rs`'s 20 Settings
//! cities (`time.city` index `0..20`) and POSIX DST rules.

/// POSIX TZ rules for the 20 cities in Settings (`apps/lib/violet/src/time.rs::ZONES`).
pub const ZONES: [&str; 20] = [
    "PST8PDT,M3.2.0,M11.1.0",        // 0  San Francisco
    "PST8PDT,M3.2.0,M11.1.0",        // 1  Oakland
    "PST8PDT,M3.2.0,M11.1.0",        // 2  Los Angeles
    "PST8PDT,M3.2.0,M11.1.0",        // 3  Seattle
    "EST5EDT,M3.2.0,M11.1.0",        // 4  New York
    "CST6CDT,M3.2.0,M11.1.0",        // 5  Chicago
    "CST6CDT,M3.2.0,M11.1.0",        // 6  Austin
    "EST5EDT,M3.2.0,M11.1.0",        // 7  Miami
    "MST7MDT,M3.2.0,M11.1.0",        // 8  Denver
    "EST5EDT,M3.2.0,M11.1.0",        // 9  Boston
    "HST10",                         // 10 Honolulu
    "AKST9AKDT,M3.2.0,M11.1.0",      // 11 Anchorage
    "CST6",                          // 12 Mexico City
    "GMT0BST,M3.5.0/1,M10.5.0",      // 13 London
    "CET-1CEST,M3.5.0,M10.5.0/3",    // 14 Paris
    "CET-1CEST,M3.5.0,M10.5.0/3",    // 15 Berlin
    "JST-9",                         // 16 Tokyo
    "AEST-10AEDT,M10.1.0,M4.1.0/3",  // 17 Sydney
    "IST-5:30",                      // 18 Mumbai
    "EET-2EEST,M4.5.5/0,M10.5.4/24", // 19 Cairo
];

fn civil(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + (m <= 2) as i64, m, d)
}

fn days_from_civil(y: i64, m: u32, d: u32) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let mp = (m as i64 + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

#[derive(Clone, Copy)]
struct Change {
    month: u32,
    week: u32,
    day: u32,
    time: i64,
}

#[derive(Clone, Copy)]
struct Zone {
    offset: i64,
    dst: Option<(i64, Change, Change)>,
}

struct Parser<'a>(&'a [u8]);
impl<'a> Parser<'a> {
    fn eat(&mut self, b: u8) -> bool {
        if self.0.first() == Some(&b) {
            self.0 = &self.0[1..];
            true
        } else {
            false
        }
    }
    fn skip_name(&mut self) -> bool {
        let mut n = 0usize;
        while self.0.first().is_some_and(|b| b.is_ascii_alphabetic()) {
            self.0 = &self.0[1..];
            n += 1;
        }
        n >= 3
    }
    fn number(&mut self, max: i64) -> Option<i64> {
        let mut n = 0usize;
        let mut v = 0i64;
        while let Some(&b) = self.0.first() {
            if !b.is_ascii_digit() {
                break;
            }
            v = v * 10 + (b - b'0') as i64;
            self.0 = &self.0[1..];
            n += 1;
            if n > 3 {
                return None;
            }
        }
        (n > 0 && v <= max).then_some(v)
    }
    fn hms(&mut self, max_hours: i64) -> Option<i64> {
        let neg = if self.eat(b'-') {
            true
        } else {
            let _ = self.eat(b'+');
            false
        };
        let mut t = self.number(max_hours)? * 3600;
        if self.eat(b':') {
            t += self.number(59)? * 60;
            if self.eat(b':') {
                t += self.number(59)?;
            }
        }
        Some(if neg { -t } else { t })
    }
    fn change(&mut self) -> Option<Change> {
        if !self.eat(b'M') {
            return None;
        }
        let month = self.number(12).filter(|&m| m >= 1)? as u32;
        if !self.eat(b'.') {
            return None;
        }
        let week = self.number(5).filter(|&w| w >= 1)? as u32;
        if !self.eat(b'.') {
            return None;
        }
        let day = self.number(6)? as u32;
        let time = if self.eat(b'/') { self.hms(167)? } else { 7200 };
        Some(Change { month, week, day, time })
    }
}

fn parse(tz: &str) -> Option<Zone> {
    let mut p = Parser(tz.as_bytes());
    if !p.skip_name() {
        return None;
    }
    let offset = -p.hms(24)?;
    if p.0.is_empty() {
        return Some(Zone { offset, dst: None });
    }
    if !p.skip_name() {
        return None;
    }
    let dst_offset = if p.0.first() == Some(&b',') { offset + 3600 } else { -p.hms(24)? };
    if !p.eat(b',') {
        return None;
    }
    let start = p.change()?;
    if !p.eat(b',') {
        return None;
    }
    let end = p.change()?;
    p.0.is_empty().then_some(Zone { offset, dst: Some((dst_offset, start, end)) })
}

fn month_days(year: i64, month: u32) -> u32 {
    match month {
        2 if year % 4 == 0 && (year % 100 != 0 || year % 400 == 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

fn change_at(c: Change, year: i64) -> i64 {
    let first = days_from_civil(year, c.month, 1);
    let weekday = (first + 4).rem_euclid(7) as u32; // 0 Sunday
    let mut day = 1 + (c.day + 7 - weekday) % 7 + (c.week - 1) * 7;
    if day > month_days(year, c.month) {
        day -= 7;
    }
    (first + day as i64 - 1) * 86_400 + c.time
}

/// Offset in seconds east of UTC for `city` (`0..ZONES.len()`) at `utc_secs`.
pub fn offset_secs(city: usize, utc_secs: i64) -> i64 {
    let tz = ZONES[city.min(ZONES.len() - 1)];
    let Some(z) = parse(tz) else { return 0 };
    let Some((dst_offset, start, end)) = z.dst else { return z.offset };
    let (year, _, _) = civil((utc_secs + z.offset).div_euclid(86_400));
    let start_utc = change_at(start, year) - z.offset;
    let end_utc = change_at(end, year) - dst_offset;
    let daylight = if start_utc < end_utc {
        start_utc <= utc_secs && utc_secs < end_utc
    } else {
        !(end_utc <= utc_secs && utc_secs < start_utc)
    };
    if daylight { dst_offset } else { z.offset }
}

/// Local minute of day (`0..1440`) for `city` at `utc_secs`.
pub fn local_minute_of_day(utc_secs: i64, city: usize) -> u32 {
    let local = utc_secs + offset_secs(city, utc_secs);
    (local.rem_euclid(86_400) / 60) as u32
}

/// Status-band minute value (`hour * 60 + minute`) for Display's `status_band::time`.
/// When `hour_24` is false (default), formats in 12-hour clock (`1..=12`, so midnight
/// and noon both render as `12:mm`, and `22:55` renders as `10:55`).
pub fn band_minute(utc_secs: i64, city: usize, hour_24: bool) -> u32 {
    let m = local_minute_of_day(utc_secs, city);
    if hour_24 {
        m
    } else {
        let h24 = m / 60;
        let h12 = match h24 % 12 {
            0 => 12,
            h => h,
        };
        h12 * 60 + (m % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(y: i64, m: u32, d: u32, h: i64, min: i64) -> i64 {
        days_from_civil(y, m, d) * 86_400 + h * 3600 + min * 60
    }

    #[test]
    fn all_zones_parse() {
        for tz in ZONES {
            assert!(parse(tz).is_some(), "zone failed to parse: {tz}");
        }
    }

    #[test]
    fn san_francisco_winter_12h_and_24h() {
        // Sun Dec 6 2026 06:55 UTC -> Sat Dec 5 2026 22:55 PST (10:55 PM)
        let t = utc(2026, 12, 6, 6, 55);
        assert_eq!(local_minute_of_day(t, 0), 22 * 60 + 55);
        assert_eq!(band_minute(t, 0, false), 10 * 60 + 55);
        assert_eq!(band_minute(t, 0, true), 22 * 60 + 55);
    }

    #[test]
    fn san_francisco_summer_dst() {
        // Jul 15 2026 19:30 UTC -> 12:30 PDT (UTC-7)
        let t = utc(2026, 7, 15, 19, 30);
        assert_eq!(band_minute(t, 0, false), 12 * 60 + 30);
        assert_eq!(band_minute(t, 0, true), 12 * 60 + 30);
    }

    #[test]
    fn midnight_and_noon_12h() {
        // Dec 6 2026 08:05 UTC -> 00:05 PST -> 12:05 in 12h, 0:05 in 24h
        let midnight = utc(2026, 12, 6, 8, 5);
        assert_eq!(band_minute(midnight, 0, false), 12 * 60 + 5);
        assert_eq!(band_minute(midnight, 0, true), 5);

        // Dec 6 2026 20:00 UTC -> 12:00 PST -> 12:00 in both
        let noon = utc(2026, 12, 6, 20, 0);
        assert_eq!(band_minute(noon, 0, false), 12 * 60);
        assert_eq!(band_minute(noon, 0, true), 12 * 60);

        // Dec 6 2026 21:05 UTC -> 13:05 PST -> 1:05 in 12h, 13:05 in 24h
        let one_pm = utc(2026, 12, 6, 21, 5);
        assert_eq!(band_minute(one_pm, 0, false), 60 + 5);
        assert_eq!(band_minute(one_pm, 0, true), 13 * 60 + 5);
    }

    #[test]
    fn half_hour_and_southern_hemisphere_zones() {
        // Mumbai (index 18, IST = UTC+5:30): 06:55 UTC -> 12:25 IST
        let t = utc(2026, 12, 6, 6, 55);
        assert_eq!(band_minute(t, 18, false), 12 * 60 + 25);
        // Sydney (index 17, AEDT in Dec = UTC+11): 06:55 UTC -> 17:55 AEDT -> 5:55 PM
        assert_eq!(band_minute(t, 17, false), 5 * 60 + 55);
        assert_eq!(band_minute(t, 17, true), 17 * 60 + 55);
        // Clamping out-of-range city falls back to Cairo (index 19, EET = UTC+2): 08:55
        assert_eq!(band_minute(t, 999, false), 8 * 60 + 55);
    }
}
