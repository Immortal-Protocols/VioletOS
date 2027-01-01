//! VioletFS's CRC-32 with larger tables, for the power-cut tests
//! (`--cfg host_aes`, as crypt/tests/host_aes.rs). The shipped one goes four
//! bits at a time, to stay small on the phone; tests/integration runs it.
use std::cell::Cell;

const T: [[u32; 256]; 8] = {
    let mut t = [[0u32; 256]; 8];
    let mut n = 0;
    while n < 256 {
        let (mut c, mut k) = (n as u32, 0);
        while k < 8 {
            c = if c & 1 != 0 { 0xedb8_8320 ^ (c >> 1) } else { c >> 1 };
            k += 1;
        }
        t[0][n] = c;
        n += 1;
    }
    let mut j = 1;
    while j < 8 {
        let mut n = 0;
        while n < 256 {
            t[j][n] = t[0][(t[j - 1][n] & 255) as usize] ^ (t[j - 1][n] >> 8);
            n += 1;
        }
        j += 1;
    }
    t
};

thread_local!(static SHIPPED: Cell<bool> = const { Cell::new(false) });

/// violetfs/mod.rs asks this first; None: it goes on by itself.
pub fn crc32(data: &[u8]) -> Option<u32> {
    if SHIPPED.get() {
        return None;
    }
    let mut c = !0u32;
    let mut eights = data.chunks_exact(8);
    for b in &mut eights {
        let v = u64::from_le_bytes(b.try_into().unwrap()) ^ c as u64;
        c = (0..8).fold(0, |c, k| c ^ T[7 - k][(v >> (8 * k)) as usize & 255]);
    }
    for b in eights.remainder() {
        c = T[0][((c ^ *b as u32) & 255) as usize] ^ (c >> 8);
    }
    Some(!c)
}

#[test]
fn the_host_s_crc_gives_the_shipped_one_s_answers() {
    let data = crate::files_tests::bytes(7, 5000);
    for (from, to) in (0..100).map(|n| (n % 9, n)).filter(|(a, b)| a <= b).chain([(0, 508), (0, 4096), (3, 5000)]) {
        SHIPPED.set(true);
        let shipped = crate::violetfs::crc32(&data[from..to]);
        SHIPPED.set(false);
        assert_eq!(Some(shipped), crc32(&data[from..to]), "{from}..{to}");
        assert_eq!(shipped, crate::violetfs::crc32(&data[from..to]), "{from}..{to}");
    }
    assert_eq!(crc32(b"123456789"), Some(0xcbf4_3926));
}
