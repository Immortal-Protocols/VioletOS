//! Location and root-key records shared with the Fogona offline converter.
use super::{crc32, extent, RootKey};
use extent::Place;

pub const RECORD: usize = extent::SMALL_FIRST + 2;
const TAG: &[u8] = b"VioletOS data place v1\n";

pub fn record(p: Place, done: bool) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[..TAG.len()].copy_from_slice(TAG);
    for (k, v) in [p.first, p.count, p.raw as u32, done as u32]
        .into_iter()
        .enumerate()
    {
        s[24 + 4 * k..28 + 4 * k].copy_from_slice(&v.to_le_bytes());
    }
    let sum = crc32(&s[..508]);
    s[508..].copy_from_slice(&sum.to_le_bytes());
    s
}
pub fn parse(s: &[u8; 512]) -> Option<(Place, bool)> {
    let w =
        |k: usize| u32::from_le_bytes([s[24 + 4 * k], s[25 + 4 * k], s[26 + 4 * k], s[27 + 4 * k]]);
    let sum = u32::from_le_bytes([s[508], s[509], s[510], s[511]]);
    if &s[..TAG.len()] != TAG || crc32(&s[..508]) != sum || w(1) == 0 || w(2) > 1 || w(3) > 1 {
        return None;
    }
    Some((
        Place {
            first: w(0),
            count: w(1),
            raw: w(2) == 1,
        },
        w(3) == 1,
    ))
}
pub const ROOT_SECTOR: usize = 1112;
const ROOT_TAG: &[u8] = b"VioletOS root key v1\n";
pub fn root_sector(key: &[u8; 32]) -> [u8; 512] {
    let mut s = [0u8; 512];
    s[..ROOT_TAG.len()].copy_from_slice(ROOT_TAG);
    s[32..64].copy_from_slice(key);
    let sum = crc32(&s[..508]);
    s[508..].copy_from_slice(&sum.to_le_bytes());
    s
}
pub fn parse_root(s: &[u8; 512]) -> Option<RootKey> {
    let sum = u32::from_le_bytes([s[508], s[509], s[510], s[511]]);
    let key: &[u8; 32] = s[32..64].try_into().unwrap();
    (&s[..ROOT_TAG.len()] == ROOT_TAG
        && crc32(&s[..508]) == sum
        && !key.iter().all(|b| *b == key[0]))
    .then(|| RootKey::new(key))
}
