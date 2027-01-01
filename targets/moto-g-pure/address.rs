//! The station's Wi-Fi address, one for each network, on both phones (the
//! Moto G Pure's wlan_axi.rs and the Moto G Play's wlan/service.rs).
//!
//! An address that is the same everywhere lets every network, and anyone
//! listening near one, follow the phone from place to place: the chip's
//! factory address, or one made from the serial number printed on the
//! phone's label, are such addresses. This one is HMAC-SHA256 of the
//! network's name under a key that never leaves the phone: Storage derives
//! it from the device root key once /data is open (services/storage/
//! storage.rs `publish_wifi_address_key`) and the supervisor maps the page
//! into Radio alone, read-only, at KEY_VA. So:
//!
//! - the same network sees the same address at every join and boot (a new
//!   one each time took a new DHCP lease each time, until a router had none
//!   left to give);
//! - two networks see two addresses that nothing links, not even the serial;
//! - the address is locally administered (bit 1 of the first byte) and
//!   unicast (bit 0 clear): no vendor's, no group's.
//!
//! Until the key is there (the volume is not open yet), and for a scan that
//! names no network, the address is one made at random once per boot
//! (`Boot`), which says nothing about the phone either.

use super::sha256::hmac;

/// Where Radio finds the key (supervisor.c RADIO_WIFI_ADDRESS_KEY): 32
/// bytes, all zero until Storage writes them.
pub const KEY_VA: usize = 0x0c00_2000;

/// What the address is a hash of, before the network's name (and so what
/// tells it from every other use of the key).
const LABEL: &[u8] = b"violet wifi address v1";

/// Locally administered and unicast.
pub fn local(mut a: [u8; 6]) -> [u8; 6] {
    a[0] = (a[0] & !3) | 2;
    a
}

/// The address for the network named `ssid` (at most 32 bytes) under `key`.
pub fn for_network(key: &[u8; 32], ssid: &[u8]) -> [u8; 6] {
    let mut h = hmac(key, &[LABEL, &[ssid.len() as u8], ssid]);
    let a = local(h[..6].try_into().unwrap());
    for x in h.iter_mut() {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
    a
}

/// The key in the page at `page`, if Storage has written it.
///
/// # Safety
/// `page` points at 32 readable bytes.
pub unsafe fn read_key(page: *const u8) -> Option<[u8; 32]> {
    let mut key = [0u8; 32];
    for (i, b) in key.iter_mut().enumerate() {
        *b = page.add(i).read_volatile();
    }
    (key != [0; 32]).then_some(key)
}

/// The address made at random for this boot, for before the key and for
/// scans: made once, the first time it is needed.
pub struct Boot(Option<[u8; 6]>);
impl Boot {
    pub const fn new() -> Self {
        Boot(None)
    }
    /// `random` fills its argument from the phone's random source, or says
    /// it could not.
    pub fn get(&mut self, random: impl FnOnce(&mut [u8; 6]) -> bool) -> Option<[u8; 6]> {
        if self.0.is_none() {
            let mut a = [0; 6];
            if random(&mut a) {
                self.0 = Some(local(a));
            }
        }
        self.0
    }
}

/// The address to use: the network's own once there is a key and a name,
/// else this boot's.
pub fn choose(key: Option<[u8; 32]>, ssid: &[u8], boot: &mut Boot, random: impl FnOnce(&mut [u8; 6]) -> bool) -> Option<[u8; 6]> {
    match key {
        Some(mut k) if !ssid.is_empty() => {
            let a = for_network(&k, ssid);
            for x in k.iter_mut() {
                unsafe { core::ptr::write_volatile(x, 0) };
            }
            Some(a)
        }
        _ => boot.get(random),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_address_for_each_network_and_none_alike() {
        let key = [7u8; 32];
        let home = for_network(&key, b"home");
        // The same network, the same address, at every join and boot.
        assert_eq!(home, for_network(&key, b"home"));
        // Another network, or another phone's key, another address.
        assert_ne!(home, for_network(&key, b"cafe"));
        assert_ne!(home, for_network(&key, b"home "));
        assert_ne!(home, for_network(&[8u8; 32], b"home"));
        for a in [home, for_network(&key, b"cafe"), for_network(&key, &[0xff; 32])] {
            assert_eq!(a[0] & 3, 2, "{a:02x?} is locally administered and unicast");
        }
        // HMAC-SHA256(key, label || length || name), its first six bytes
        // with bit 1 set and bit 0 clear (computed independently).
        assert_eq!(home, local(hmac(&key, &[b"violet wifi address v1", &[4], b"home"])[..6].try_into().unwrap()));
    }

    #[test]
    fn before_the_key_one_random_address_for_the_whole_boot() {
        let mut boot = Boot::new();
        let mut calls = 0;
        let mut random = |a: &mut [u8; 6]| {
            calls += 1;
            *a = [0xff, 1, 2, 3, 4, 5];
            true
        };
        let first = choose(None, b"home", &mut boot, &mut random).unwrap();
        assert_eq!(first, [0xfe, 1, 2, 3, 4, 5]);
        // A scan (no name) and another network get the same one, and the
        // random source is asked once.
        assert_eq!(choose(None, b"", &mut boot, &mut random), Some(first));
        assert_eq!(choose(Some([7; 32]), b"", &mut boot, &mut random), Some(first));
        assert_eq!(calls, 1);
        // With the key, the network's own.
        assert_eq!(choose(Some([7; 32]), b"home", &mut boot, |_| unreachable!()), Some(for_network(&[7; 32], b"home")));
        // Without a random source and without a key there is none.
        assert_eq!(choose(None, b"home", &mut Boot::new(), |_| false), None);
    }

    #[test]
    fn an_all_zero_page_is_no_key() {
        let page = [0u8; 32];
        assert_eq!(unsafe { read_key(page.as_ptr()) }, None);
        let mut page = [0u8; 32];
        page[31] = 1;
        assert_eq!(unsafe { read_key(page.as_ptr()) }, Some(page));
    }
}
