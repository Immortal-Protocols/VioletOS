//! The text of /dev/violet/bluetooth's lines: hex, decimal, addresses.
//! Small and without core::fmt, which the Open Runtime keeps out of its
//! hot paths for size.
use alloc::string::String;
use alloc::vec::Vec;

const DIGITS: &[u8; 16] = b"0123456789abcdef";

pub fn hex_into(s: &mut String, b: &[u8]) {
    for &x in b {
        s.push(DIGITS[(x >> 4) as usize] as char);
        s.push(DIGITS[(x & 15) as usize] as char);
    }
}
pub fn hex(b: &[u8]) -> String {
    let mut s = String::with_capacity(b.len() * 2);
    hex_into(&mut s, b);
    s
}
pub fn unhex(s: &str) -> Option<Vec<u8>> {
    let b = s.as_bytes();
    if b.len() % 2 != 0 {
        return None;
    }
    let nib = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    };
    b.chunks(2).map(|p| Some(nib(p[0])? << 4 | nib(p[1])?)).collect()
}
pub fn dec_into(s: &mut String, mut n: u64) {
    let mut d = [0u8; 20];
    let mut i = 20;
    loop {
        i -= 1;
        d[i] = b'0' + (n % 10) as u8;
        n /= 10;
        if n == 0 {
            break;
        }
    }
    for &c in &d[i..] {
        s.push(c as char);
    }
}
pub fn int_into(s: &mut String, n: i64) {
    if n < 0 {
        s.push('-');
    }
    dec_into(s, n.unsigned_abs());
}
pub fn num(s: &str) -> Option<u32> {
    if s.is_empty() || s.len() > 9 {
        return None;
    }
    s.bytes().try_fold(0u32, |n, c| c.is_ascii_digit().then(|| n * 10 + (c - b'0') as u32))
}

/// An LE address: its type (0 public, 1 random) and the 6 bytes in wire
/// order (least significant first), written "aa:bb:cc:dd:ee:ff/p" (or "/r"),
/// most significant byte first as everyone writes them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Addr {
    pub kind: u8,
    pub b: [u8; 6],
}
impl Addr {
    pub fn text_into(&self, s: &mut String) {
        for i in (0..6).rev() {
            hex_into(s, &[self.b[i]]);
            if i > 0 {
                s.push(':');
            }
        }
        s.push_str(if self.kind & 1 == 1 { "/r" } else { "/p" });
    }
    pub fn text(&self) -> String {
        let mut s = String::new();
        self.text_into(&mut s);
        s
    }
    pub fn parse(t: &str) -> Option<Addr> {
        let (a, k) = t.split_once('/')?;
        let kind = match k {
            "p" => 0,
            "r" => 1,
            _ => return None,
        };
        let parts: Vec<&str> = a.split(':').collect();
        if parts.len() != 6 {
            return None;
        }
        let mut b = [0u8; 6];
        for (i, p) in parts.iter().enumerate() {
            let v = unhex(p)?;
            if v.len() != 1 {
                return None;
            }
            b[5 - i] = v[0];
        }
        Some(Addr { kind, b })
    }
    /// Most significant byte first (for crypto::resolves).
    pub fn msb(&self) -> [u8; 6] {
        let mut m = self.b;
        m.reverse();
        m
    }
}
