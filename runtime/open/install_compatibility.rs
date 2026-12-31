//! Installed applications and advisory Store queries use the same image facts.
//! A permission declaration alone never makes a feature mandatory.
use super::super::{abi::API_LEVEL, bundle::BundleMeta};
use super::{Fs, InstallError, Origin, Store};
use alloc::string::String;

impl Store {
    fn supports(&self, fs: &Fs, feature: &str) -> bool {
        match feature {
            "phone" => cfg!(any(fogona_board, moto_board)),
            "preview" => cfg!(qemu_board),
            "camera" => {
                #[cfg(target_os = "none")]
                {
                    super::super::device::camera::present(self.camera_mapped)
                }
                #[cfg(not(target_os = "none"))]
                {
                    self.camera_mapped
                }
            }
            "bluetooth" => cfg!(all(any(fogona_board, moto_board), not(no_bluetooth))),
            "gpu" => {
                #[cfg(target_os = "none")]
                {
                    super::super::gpu::present()
                }
                #[cfg(not(target_os = "none"))]
                {
                    cfg!(fogona_vulkan)
                }
            }
            "musl" => fs
                .stat(if cfg!(target_pointer_width = "64") {
                    "/lib/ld-musl-aarch64.so.1"
                } else {
                    "/lib/ld-musl-armhf.so.1"
                })
                .is_some(),
            "python" => fs.contents("/bin/python3").is_some_and(|b| {
                b.starts_with(b"\x7fELF")
                    && b.get(4)
                        == Some(&if cfg!(target_pointer_width = "64") {
                            2
                        } else {
                            1
                        })
            }),
            _ => false,
        }
    }

    pub fn target_info(&self, fs: &Fs) -> String {
        let arch = if cfg!(target_pointer_width = "64") {
            "aarch64"
        } else {
            "aarch32"
        };
        let mut out = alloc::format!("{} {} {}", API_LEVEL, arch, self.room().1);
        for feature in [
            "phone",
            "preview",
            "camera",
            "bluetooth",
            "gpu",
            "python",
            "musl",
        ] {
            if self.supports(fs, feature) {
                out.push(' ');
                out.push_str(feature);
            }
        }
        out.push('\n');
        out
    }

    /// Dry run. Keep the live extent allocated, including during updates.
    pub fn store_fit(
        &self,
        fs: &Fs,
        name: &str,
        bytes: u32,
        origin: Origin,
        policy: &str,
    ) -> Result<(), InstallError> {
        if Self::support_bundle_name(name) {
            return Err(InstallError::Invalid("reserved system name"));
        }
        self.check_slot(fs, name).map_err(InstallError::Invalid)?;
        if self.upload.is_some() {
            return Err(InstallError::Busy);
        }
        if let Some(old) = self.entries.iter().find(|e| e.name == name) {
            old.origin
                .check_update(origin)
                .map_err(InstallError::Invalid)?;
            if policy == "fresh-install-only" {
                return Err(InstallError::Invalid("fresh installs only"));
            }
            if old.protected.is_some() != (policy == "credential-migration") {
                return Err(InstallError::Protected);
            }
        }
        self.plan_bundle(name, bytes).map(|_| ())
    }

    pub fn store_query(&self, fs: &Fs, mut args: core::str::SplitWhitespace<'_>) -> String {
        let parse = |s: Option<&str>| s.and_then(|v| v.parse::<u64>().ok()).filter(|v| *v > 0);
        let (Some(name), Some(bytes), Some(owner), Some(repo), Some(policy), None) = (
            args.next(),
            args.next().and_then(|v| v.parse().ok()),
            parse(args.next()),
            parse(args.next()),
            args.next(),
            args.next(),
        ) else {
            return String::from("error invalid Store check\n");
        };
        match self.store_fit(fs, name, bytes, Origin::Github { owner, repo }, policy) {
            Ok(()) => String::from("ok\n"),
            Err(why) => alloc::format!("error {}\n", why.reason()),
        }
    }

    pub(super) fn check_manifest(&self, fs: &Fs, text: &str) -> Result<(), &'static str> {
        let mut found = false;
        for (k, v) in text
            .lines()
            .filter_map(|l| l.split('#').next()?.split_once(':'))
        {
            match k.trim() {
                "min-api" => {
                    if found {
                        return Err("duplicate minimum API");
                    }
                    found = true;
                    if v.trim().parse::<u32>().map_err(|_| "invalid minimum API")? > API_LEVEL {
                        return Err("this release needs a newer VioletOS");
                    }
                }
                "requires" => {
                    for feature in v
                        .split(|c: char| c == ',' || c.is_whitespace())
                        .filter(|f| !f.is_empty())
                    {
                        if !self.supports(fs, feature) {
                            return Err("required device feature unavailable");
                        }
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }

    // The host storage tests deliberately use opaque payloads. On the device,
    // use the real process manager's loader without executing the app.
    pub(super) fn check_program(
        &self,
        fs: &Fs,
        meta: &BundleMeta,
        head: &[u8],
    ) -> Result<(), &'static str> {
        self.check_manifest(fs, &meta.manifest)?;
        #[cfg(target_os = "none")]
        {
            let file = meta
                .files
                .iter()
                .find(|f| f.path == meta.entrypoint)
                .ok_or("missing entrypoint")?;
            if head.starts_with(b"#!/bin/python3\n")
                || (file.path.ends_with(".py") && !head.starts_with(b"#!"))
            {
                if !self.supports(fs, "python") {
                    return Err("Python is required");
                }
            } else {
                let plan = super::super::procmgr::elf::plan_head(head, u64::from(file.len))?;
                if plan.interp && !self.supports(fs, "musl") {
                    return Err("dynamic loader unavailable");
                }
            }
        }
        let _ = head;
        Ok(())
    }
}
