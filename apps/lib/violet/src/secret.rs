//! The secret a system app owns: Settings' Wi-Fi networks, the Agent's
//! identity, the WireGuard profile. The Open Runtime keeps it sealed with
//! Storage's credential vault (runtime/open/secrets.rs) and knows whose it is
//! from the program that asks, so nothing here names one. Any other app gets
//! `PermissionDenied`.
//!
//! Off the phone (host tests, previews) the secret is the plain file `path`.
use std::io;

#[cfg(target_os = "linux")]
mod phone {
    use std::{fs::OpenOptions, io, os::fd::AsRawFd};
    const LOAD: u32 = 0x56b4;
    const SAVE: u32 = 0x56b5;
    const PLAIN: u32 = 0x56b6;
    /// The most one secret may be.
    const MAX: usize = 256 * 1024;

    /// A u32 length and the bytes, wiped when it goes.
    struct Buffer(Vec<u8>);
    impl Buffer {
        fn new(n: usize) -> Buffer {
            let mut b = vec![0; 4 + n];
            b[..4].copy_from_slice(&(n as u32).to_le_bytes());
            Buffer(b)
        }
    }
    impl Drop for Buffer {
        fn drop(&mut self) {
            for b in &mut self.0 {
                unsafe { core::ptr::write_volatile(b, 0) }
            }
        }
    }
    fn ask(command: u32, buffer: &mut Buffer) -> io::Result<usize> {
        let fd = OpenOptions::new().read(true).write(true).open("/dev/violet/sys")?;
        let r = unsafe { libc::ioctl(fd.as_raw_fd(), command as _, buffer.0.as_mut_ptr()) };
        if r < 0 { Err(io::Error::last_os_error()) } else { Ok(r as usize) }
    }
    pub fn load() -> io::Result<Vec<u8>> {
        let mut room = 4096;
        loop {
            let mut b = Buffer::new(room);
            let n = ask(LOAD, &mut b)?;
            if n <= room {
                return Ok(b.0[4..4 + n].to_vec());
            }
            if n > MAX {
                return Err(io::ErrorKind::InvalidData.into());
            }
            room = n;
        }
    }
    pub fn save(secret: &[u8]) -> io::Result<()> {
        let mut b = Buffer::new(secret.len());
        b.0[4..].copy_from_slice(secret);
        ask(SAVE, &mut b).map(drop)
    }
    pub fn plain() -> bool {
        ask(PLAIN, &mut Buffer::new(0)).map_or(true, |n| n != 0)
    }
}

/// The secret. `NotFound`: there is none. Any other error: it could not be
/// opened now, which is not the same: do not save an empty one over it.
pub fn load(path: &str) -> io::Result<Vec<u8>> {
    #[cfg(target_os = "linux")]
    if on_phone() {
        return phone::load();
    }
    std::fs::read(path)
}
/// Keep `secret` instead; on the phone it is on the disk when this returns.
/// Nothing (`b""`) forgets it. After an error the old one is still kept, or
/// already the new one.
pub fn save(path: &str, secret: &[u8]) -> io::Result<()> {
    #[cfg(target_os = "linux")]
    if on_phone() {
        return phone::save(secret);
    }
    if secret.is_empty() {
        return match std::fs::remove_file(path) {
            Err(e) if e.kind() != io::ErrorKind::NotFound => Err(e),
            _ => Ok(()),
        };
    }
    std::fs::write(path, secret)
}
/// The secret belongs in its old plain file for now: an older system that
/// reads it there may still come back.
pub fn is_plain() -> bool {
    #[cfg(target_os = "linux")]
    if on_phone() {
        return phone::plain();
    }
    true
}
#[cfg(target_os = "linux")]
fn on_phone() -> bool {
    std::path::Path::new("/dev/violet/sys").exists()
}
