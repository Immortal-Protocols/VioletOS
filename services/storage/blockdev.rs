//! The block device a filesystem sits on: 512-byte sectors, a volatile write
//! cache and a flush that empties it. Nothing here touches hardware, so the
//! filesystem above it builds and is tested on the host.
pub const SECTOR: usize = 512;

pub trait BlockDev {
    /// Size of the device in sectors.
    fn sectors(&self) -> u64;
    /// Read `buf.len() / 512` sectors starting at `lba`.
    fn read(&mut self, lba: u64, buf: &mut [u8]) -> Result<(), ()>;
    /// Write `buf.len() / 512` sectors starting at `lba`. The device may hold
    /// them in a volatile cache, in any order, until `flush` returns.
    fn write(&mut self, lba: u64, buf: &[u8]) -> Result<(), ()>;
    /// Make every earlier write durable.
    fn flush(&mut self) -> Result<(), ()>;
    /// Tell the device these sectors no longer hold data (eMMC TRIM). Optional.
    fn discard(&mut self, _lba: u64, _sectors: u64) -> Result<(), ()> {
        Ok(())
    }
    /// HMAC-SHA-256 of `parts` under the integrity key of what this device
    /// holds, for use `kind` (`MAC_*`), if it has one: the encrypted volume
    /// (crypt/) does, derived from its volume key. None: nothing on this
    /// device is authenticated, and VioletFS above it runs without (as on
    /// every test disk).
    fn mac(&self, _kind: u8, _parts: &[&[u8]]) -> Option<[u8; 32]> {
        None
    }
    /// The two sectors beside the device where its integrity record lives
    /// (`k` 0 or 1; anchor.rs): outside the sectors `read` and `write`
    /// reach. Only a device whose `mac` is Some has them.
    fn side_read(&mut self, _k: u64, _buf: &mut [u8]) -> Result<(), ()> {
        Err(())
    }
    fn side_write(&mut self, _k: u64, _buf: &[u8]) -> Result<(), ()> {
        Err(())
    }
}

/// What a device's `mac` is for: a metadata block's term in VioletFS's
/// running tag, the integrity record itself, the app store's directory.
pub const MAC_TERM: u8 = 1;
pub const MAC_ANCHOR: u8 = 2;
pub const MAC_APPS: u8 = 3;
