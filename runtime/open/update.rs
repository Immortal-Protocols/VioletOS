//! Full-system updates: the `update` commands of /dev/violet/sys, for
//! Settings (which fetches a signed bundle over HTTPS) and the Agent (which
//! may push one). Either app puts each piece of the bundle, at most 64 KiB,
//! in its own /data/NAME.ota-staging (`staging`: only that app can write or
//! read it, policy.rs `owns_data`; the name is too long for /data to keep it
//! across restarts) and then:
//!
//!   update info               "slot=SECTORS running=a|b trial=0|1", or "slot=0"
//!                             (no updates); trial=1: the running slot is not yet
//!                             marked successful, and Storage refuses to write
//!   update manifest           the 512-byte manifest (Storage holds it until apply)
//!   update check              the supervisor checks the manifest: "ok version=V system=S"
//!   update write SECTOR       the piece into the inactive slot from SECTOR
//!   update hash FIRST COUNT   Storage reads back and hashes COUNT (<= 2048) sectors
//!   update apply              the supervisor checks signature, version and the
//!                             read-back digest and makes the slot the next boot
//!
//! A refusal answers "error refused=N system=S" (N as in ota_verify,
//! supervisor.c). Only the supervisor can make a slot bootable: whatever an
//! app writes here is booted only if it is a signed system for this phone,
//! no older than the running one (system/package-manager/ota.rs).
use crate::protocol::*;
use alloc::string::String;

use super::Files;

/// Where `app` (/apps/NAME) stages each piece: /data/NAME.ota-staging.
pub fn staging(app: &str) -> String {
    alloc::format!("/data/{}.ota-staging", app.trim_start_matches("/apps/"))
}
/// The steps into the inactive boot slot. On AArch32 this process makes
/// them: Runtime's APPSTORE requests to Storage, the pieces through its
/// window (data.rs). On AArch64 the file bridge makes them itself, with the
/// staged pieces it holds under /data (datalink.rs `update`, services/files
/// proto.rs UPDATE): this process reaches no sector of the slot.
#[cfg(not(target_arch = "aarch64"))]
mod slot {
    use super::*;
    const WINDOW: *mut u8 = super::super::data::WINDOW;
    const WINDOW_BYTES: usize = 128 * 512;
    /// In APPSTORE's value: the inactive boot slot (services/storage/storage.rs).
    const SLOT: u32 = 1 << 31;
    /// Runtime's APPSTORE request to Storage, waited for (data.rs `app_call`).
    fn storage(op: u32, value: u32, count: u32) -> Message {
        super::super::data::app_call(op, value, count)
    }
    pub fn info() -> u32 {
        let r = storage(GET, SLOT, 0);
        if r.op == OK { r.value } else { 0 }
    }
    pub fn hash(first: u32, count: u32) -> Option<u32> {
        let r = storage(EXECUTE, SLOT | HASH | first, count);
        (r.op == OK).then_some(r.value)
    }
    /// Copy the staged piece into the window and write it at `sector`.
    pub fn write(fs: &mut Files, chunk: &str, sector: u32, exact: Option<usize>) -> Result<u32, &'static str> {
        let data = fs.with(chunk, |d| d.to_vec()).ok_or("nothing staged")?;
        if data.is_empty() || data.len() > WINDOW_BYTES || exact.is_some_and(|n| n != data.len()) {
            return Err("bad piece size");
        }
        let n = data.len().div_ceil(512);
        let _ = fs.unlink(chunk, false);
        // The window is free of the background write-back's request first (data.rs).
        super::super::data::settle();
        unsafe {
            core::ptr::copy_nonoverlapping(data.as_ptr(), WINDOW, data.len());
            core::ptr::write_bytes(WINDOW.add(data.len()), 0, n * 512 - data.len());
        }
        if storage(EXECUTE, SLOT | sector, n as u32).op != OK {
            return Err("write failed");
        }
        Ok(n as u32)
    }
}
#[cfg(target_arch = "aarch64")]
mod slot {
    use super::*;
    use super::super::data::{proto, update};
    pub fn info() -> u32 {
        match update(proto::UPDATE_INFO, "", &[]) {
            Ok((r, _)) if r.op == OK => r.value,
            _ => 0,
        }
    }
    pub fn hash(first: u32, count: u32) -> Option<u32> {
        update(proto::UPDATE_HASH, "", &[first, count]).ok().filter(|(r, _)| r.op == OK).map(|(r, _)| r.value)
    }
    /// The bridge reads the staged piece, removes it and writes it at `sector`.
    pub fn write(_: &mut Files, chunk: &str, sector: u32, exact: Option<usize>) -> Result<u32, &'static str> {
        match update(proto::UPDATE_WRITE, chunk, &[sector, exact.unwrap_or(0) as u32]) {
            Ok((r, n)) if r.op == OK => Ok(n),
            Ok(_) => Err("write failed"),
            Err(proto::ENOENT) => Err("nothing staged"),
            Err(proto::EINVAL) => Err("bad piece size"),
            Err(_) => Err("write failed"),
        }
    }
}
use slot::write;
/// In APPSTORE's value: the slot's read-back hash; numbers stay below it.
const HASH: u32 = 1 << 30;
const CHECK: u32 = 0x3141_544f; // "OTA1"
const APPLY: u32 = 0x3241_544f; // "OTA2"
/// The apps that may update the system.
pub fn allowed(path: &str) -> bool {
    path == super::wifi::SETTINGS_APP || path == super::appstore::INSTALLER || path == "/apps/home"
}

fn number(w: Option<&str>) -> Option<u32> {
    w.and_then(|w| w.parse::<u32>().ok()).filter(|&v| v < HASH)
}

pub fn command<'a>(path: &str, fs: &mut Files, mut words: impl Iterator<Item = &'a str>) -> String {
    if !allowed(path) {
        return String::from("error only Settings and the agent update the system\n");
    }
    let info = slot::info;
    let chunk = staging(path);
    const SIZE: u32 = !(3 << 30);
    let r = match words.next() {
        Some("info") => {
            let v = info();
            return if v & SIZE == 0 {
                String::from("slot=0\n")
            } else {
                alloc::format!("slot={} running={} trial={}\n", v & SIZE, if v >> 31 == 0 { 'a' } else { 'b' }, v >> 30 & 1)
            };
        }
        Some("manifest") => match info() & SIZE {
            0 => Err("no slot"),
            cap => write(fs, &chunk, cap - 1, Some(512)),
        },
        Some("write") => match number(words.next()) {
            Some(sector) => write(fs, &chunk, sector, None),
            None => Err("usage: update write SECTOR"),
        },
        Some("hash") => match (number(words.next()), number(words.next())) {
            (Some(first), Some(count)) => slot::hash(first, count).ok_or("hash failed"),
            _ => Err("usage: update hash FIRST COUNT"),
        },
        Some(verb @ ("check" | "apply")) => {
            let r = super::request(EXECUTE, INSTALL, if verb == "apply" { APPLY } else { CHECK });
            crate::log!("update {}: {} {}", verb, if r.op == OK { "version" } else { "refused" }, r.value);
            return if r.op == OK {
                alloc::format!("ok version={} system={}\n", r.value, r.arg)
            } else {
                alloc::format!("error refused={} system={}\n", r.value, r.arg)
            };
        }
        _ => Err("usage: update info|manifest|check|write|hash|apply"),
    };
    match r {
        Ok(n) => alloc::format!("ok {}\n", n),
        Err(e) => alloc::format!("error {}\n", e),
    }
}
