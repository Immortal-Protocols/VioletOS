//! Moves a sealed file from one sealing key to another (mount.rs `settle`).
//!
//! The Sentinel's and the Bluetooth service's files travel through the Open
//! Runtime, sealed (system/sentinel/seal.rs has the construction, which this
//! file repeats without a heap): "vss1." and the hex of nonce, ciphertext and
//! tag. On the Moto G Play their keys came from a root key every phone
//! shared. Storage seals them again under this phone's, once, before the
//! runtime can reach /data, so neither service ever has to accept a text
//! the shared key sealed.
//!
//! The new text is written to a file of its own and renamed over the old one
//! in one commit: a power cut leaves the old file or the new one.
use super::crypt::{hmac, same, wipe, Sha256};
use super::violetfs::{Error, Fs, BLOCK, ROOT, S_FILE};
use crate::blockdev::BlockDev;

const PREFIX: &[u8] = b"vss1.";
const NONCE: usize = 16;
const TAG: usize = 32;
/// Ciphertext taken at a time: whole blocks of the key stream.
const PIECE: usize = 512;
/// No service seals more than its 64 KiB window: a longer file is not one.
const LONGEST: u64 = 0x2_0000;
/// Blocks a rewrite needs beside the file's own: the folders, the inodes and
/// the maps, each written to a new place, and a mount after a failure.
const SPARE: u32 = 16;
/// Beside the other system files in /.vfs, where no request can name it.
const NEXT: &[u8] = b"reseal";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Found {
    /// No such file.
    Absent,
    /// Sealed under the new key already.
    Current,
    /// It was sealed under the old key and is now under the new one.
    Moved,
    /// Neither key sealed it. Left as it is: nobody will open it.
    Foreign,
    /// Sealed under the old key, and the volume is too full to write it
    /// again. Seen before anything is written: a volume this full may not
    /// have the blocks to be mounted again after a write that failed.
    NoRoom,
}

/// The two keys a sealing master gives for `label`.
struct Keys {
    enc: [u8; 32],
    mac: [u8; 32],
}
impl Keys {
    fn new(master: &[u8; 32], label: &[u8]) -> Keys {
        Keys { enc: hmac(master, &[b"enc", label]), mac: hmac(master, &[b"mac", label]) }
    }
    /// Encrypt or decrypt `data`, `at` bytes (a multiple of 32) into the text.
    fn stream(&self, nonce: &[u8], at: usize, data: &mut [u8]) {
        for (n, chunk) in data.chunks_mut(32).enumerate() {
            let mut pad = hmac(&self.enc, &[nonce, &((at / 32 + n) as u32).to_le_bytes()]);
            for (b, p) in chunk.iter_mut().zip(&pad) {
                *b ^= p;
            }
            wipe(&mut pad);
        }
    }
}
impl Drop for Keys {
    fn drop(&mut self) {
        wipe(&mut self.enc);
        wipe(&mut self.mac);
    }
}

/// HMAC-SHA-256 of a message that comes in pieces.
struct Mac {
    inner: Sha256,
    outer: Sha256,
}
impl Mac {
    fn new(key: &[u8; 32]) -> Mac {
        let (mut inner, mut outer) = (Sha256::new(), Sha256::new());
        let (mut i, mut o) = ([0x36u8; 64], [0x5cu8; 64]);
        for n in 0..32 {
            i[n] ^= key[n];
            o[n] ^= key[n];
        }
        inner.update(&i);
        outer.update(&o);
        wipe(&mut i);
        wipe(&mut o);
        Mac { inner, outer }
    }
    fn update(&mut self, data: &[u8]) {
        self.inner.update(data);
    }
    fn finish(self) -> [u8; 32] {
        let Mac { inner, mut outer } = self;
        outer.update(&inner.finish());
        outer.finish()
    }
}

fn unhex(text: &[u8], out: &mut [u8]) -> bool {
    let digit = |c: u8| match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        _ => None,
    };
    text.len() == 2 * out.len()
        && text.chunks(2).zip(out).all(|(pair, b)| match (digit(pair[0]), digit(pair[1])) {
            (Some(hi), Some(lo)) => {
                *b = hi << 4 | lo;
                true
            }
            _ => false,
        })
}
fn hex(bytes: &[u8], out: &mut [u8]) {
    for (b, pair) in bytes.iter().zip(out.chunks_mut(2)) {
        pair[0] = b"0123456789abcdef"[(b >> 4) as usize];
        pair[1] = b"0123456789abcdef"[(b & 15) as usize];
    }
}

fn read<D: BlockDev>(fs: &mut Fs<D>, ino: u32, at: u64, out: &mut [u8]) -> Result<(), Error> {
    (fs.read(ino, at, out)? == out.len()).then_some(()).ok_or(Error::Corrupt)
}
fn write<D: BlockDev>(fs: &mut Fs<D>, ino: u32, at: u64, data: &[u8]) -> Result<(), Error> {
    (fs.write(ino, at, data)? == data.len()).then_some(()).ok_or(Error::NoSpace)
}

/// What a sealed text's parts are and which key sealed it.
struct Text {
    /// Bytes of ciphertext.
    len: usize,
    nonce: [u8; NONCE],
    /// The nonce its plaintext gets under the new key.
    next: [u8; NONCE],
    found: Found,
}
const BODY: u64 = (PREFIX.len() + 2 * NONCE) as u64;

/// Read the text in `ino` once. `Moved` here: the old key sealed it.
fn look<D: BlockDev>(fs: &mut Fs<D>, ino: u32, old: &Keys, new: &Keys, buf: &mut [u8]) -> Result<Text, Error> {
    let mut t = Text { len: 0, nonce: [0; NONCE], next: [0; NONCE], found: Found::Foreign };
    let mut size = fs.stat(ino)?.size;
    if size > LONGEST {
        return Ok(t);
    }
    // seal.rs takes a text with line ends after it.
    let mut last = [0u8; 1];
    while size > 0 {
        read(fs, ino, size - 1, &mut last)?;
        if last[0] != b'\n' {
            break;
        }
        size -= 1;
    }
    let fixed = BODY + 2 * TAG as u64;
    if size < fixed || (size - fixed) % 2 != 0 {
        return Ok(t);
    }
    t.len = ((size - fixed) / 2) as usize;
    let mut head = [0u8; BODY as usize];
    let mut tail = [0u8; 2 * TAG];
    let mut tag = [0u8; TAG];
    read(fs, ino, 0, &mut head)?;
    read(fs, ino, BODY + 2 * t.len as u64, &mut tail)?;
    if &head[..PREFIX.len()] != PREFIX || !unhex(&head[PREFIX.len()..], &mut t.nonce) || !unhex(&tail, &mut tag) {
        return Ok(t);
    }
    let (mut under_old, mut under_new, mut nonce) = (Mac::new(&old.mac), Mac::new(&new.mac), Mac::new(&new.mac));
    under_old.update(&t.nonce);
    under_new.update(&t.nonce);
    nonce.update(b"nonce");
    let (text, raw) = buf[..3 * PIECE].split_at_mut(2 * PIECE);
    let mut at = 0;
    while at < t.len {
        let n = PIECE.min(t.len - at);
        read(fs, ino, BODY + 2 * at as u64, &mut text[..2 * n])?;
        if !unhex(&text[..2 * n], &mut raw[..n]) {
            return Ok(t);
        }
        under_old.update(&raw[..n]);
        under_new.update(&raw[..n]);
        old.stream(&t.nonce, at, &mut raw[..n]);
        nonce.update(&raw[..n]);
        at += n;
    }
    wipe(raw);
    t.next.copy_from_slice(&nonce.finish()[..NONCE]);
    t.found = if same(&under_new.finish(), &tag) {
        Found::Current
    } else if same(&under_old.finish(), &tag) {
        Found::Moved
    } else {
        Found::Foreign
    };
    Ok(t)
}

/// Seal /data's file `name` under the master key `new` if `old` sealed it.
/// `sys` is /.vfs. `Err`: nothing changed on the disk; mount again.
pub fn file<D: BlockDev>(fs: &mut Fs<D>, sys: u32, name: &[u8], label: &[u8], old: &[u8; 32], new: &[u8; 32], buf: &mut [u8]) -> Result<Found, Error> {
    let from = match fs.lookup(ROOT, name) {
        Ok(ino) => ino,
        Err(Error::NotFound) => return Ok(Found::Absent),
        Err(e) => return Err(e),
    };
    let was = fs.stat(from)?;
    if was.kind() != S_FILE {
        return Ok(Found::Foreign);
    }
    let (old, new) = (Keys::new(old, label), Keys::new(new, label));
    let t = look(fs, from, &old, &new, buf)?;
    if t.found != Found::Moved {
        return Ok(t.found);
    }
    // The new file's blocks and what a commit writes beside them.
    if fs.statfs()?.free_blocks < was.size.div_ceil(BLOCK as u64) as u32 + SPARE {
        return Ok(Found::NoRoom);
    }
    match fs.unlink(sys, NEXT) {
        Ok(()) | Err(Error::NotFound) => {}
        Err(e) => return Err(e),
    }
    let to = fs.create(sys, NEXT, was.mode, was.owner)?;
    let mut head = [0u8; BODY as usize];
    head[..PREFIX.len()].copy_from_slice(PREFIX);
    hex(&t.next, &mut head[PREFIX.len()..]);
    write(fs, to, 0, &head)?;
    let mut tag = Mac::new(&new.mac);
    tag.update(&t.next);
    {
        let (text, raw) = buf[..3 * PIECE].split_at_mut(2 * PIECE);
        let mut at = 0;
        while at < t.len {
            let n = PIECE.min(t.len - at);
            read(fs, from, BODY + 2 * at as u64, &mut text[..2 * n])?;
            if !unhex(&text[..2 * n], &mut raw[..n]) {
                return Err(Error::Corrupt);
            }
            old.stream(&t.nonce, at, &mut raw[..n]);
            new.stream(&t.next, at, &mut raw[..n]);
            tag.update(&raw[..n]);
            hex(&raw[..n], &mut text[..2 * n]);
            write(fs, to, BODY + 2 * at as u64, &text[..2 * n])?;
            at += n;
        }
    }
    let mut tail = [0u8; 2 * TAG];
    hex(&tag.finish(), &mut tail);
    write(fs, to, BODY + 2 * t.len as u64, &tail)?;
    // Read back before the old one goes.
    if look(fs, to, &old, &new, buf)?.found != Found::Current {
        return Err(Error::Corrupt);
    }
    fs.utime(to, was.mtime)?;
    fs.rename(sys, NEXT, ROOT, name)?;
    fs.commit()?;
    Ok(Found::Moved)
}
