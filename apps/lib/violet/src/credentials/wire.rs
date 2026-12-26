//! V1. All integers little endian. Strings are NUL-terminated, zero-padded UTF-8.
#![allow(dead_code)]
pub const COMMAND: u32 = 0x56b4;
pub const VERSION: u8 = 1;
pub const ADVERTISE: u8 = 1;
pub const LIST: u8 = 2;
pub const SET: u8 = 3;
pub const BEGIN: u8 = 4;
pub const PENDING: u8 = 5;
pub const FINISH: u8 = 6;
pub const TAKE: u8 = 7;
pub const CANCEL: u8 = 8;
pub const SESSION: u8 = 9;
pub const REQUEST_DEFAULT: u8 = 10;
pub const IS_DEFAULT: u8 = 11;
pub const DEFAULT_PENDING: u8 = 12;
pub const DEFAULT_DECIDE: u8 = 13;
pub const PROVIDER: u8 = 1;
pub const BROWSER: u8 = 2;
pub const FILL: u8 = 1;
pub const SAVE: u8 = 2;
pub const DECLINED: u8 = 3;
pub const FILLED: u8 = 4;
pub const SAVED: u8 = 5;
pub const CHOOSE_PROVIDER: u8 = 6;
pub const SIZE: usize = 2195;
pub const OWNER: core::ops::Range<usize> = 16..81;
pub const HASH: core::ops::Range<usize> = 81..113;
pub const SITE: core::ops::Range<usize> = 113..401;
pub const USER: core::ops::Range<usize> = 401..1170;
pub const SECRET: core::ops::Range<usize> = 1170..SIZE;

pub fn put(dst: &mut [u8], s: &str) -> Option<()> {
    if s.len() >= dst.len() || s.contains('\0') {
        return None;
    }
    dst.fill(0);
    dst[..s.len()].copy_from_slice(s.as_bytes());
    Some(())
}
pub fn get(bytes: &[u8]) -> Option<&str> {
    let n = bytes.iter().position(|b| *b == 0)?;
    if bytes[n..].iter().any(|b| *b != 0) {
        return None;
    }
    core::str::from_utf8(&bytes[..n]).ok()
}
pub fn ticket(b: &[u8]) -> u64 {
    u64::from_le_bytes(b[8..16].try_into().unwrap())
}
pub fn wipe(b: &mut [u8]) {
    for v in b {
        unsafe { core::ptr::write_volatile(v, 0) }
    }
}

/// Accept only serialized HTTPS origins. The browser is responsible for
/// canonicalizing and verifying its top-level document, including TLS.
pub fn web_origin(site: &str) -> bool {
    let Some(hostport) = site.strip_prefix("https://") else {
        return false;
    };
    let host = if let Some((h, p)) = hostport.rsplit_once(':') {
        if p.starts_with('0')
            || p == "443"
            || !p.bytes().all(|b| b.is_ascii_digit())
            || p.parse::<u16>().is_err()
        {
            return false;
        }
        h
    } else {
        hostport
    };
    host.len() <= 253
        && host.split('.').all(|label| {
            (1..=63).contains(&label.len())
                && !label.starts_with('-')
                && !label.ends_with('-')
                && label
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        })
}
