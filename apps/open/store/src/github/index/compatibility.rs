//! No network calls. Inspect the signed facts against the running image and
//! ask the directory planner about the actual wrapped size, not download size.
use super::{Preview, Release, ReleaseAsset};

fn check(row: &Release, target: &str, fit: impl FnOnce(u32, &str) -> String) -> Result<(), String> {
    let facts = row
        .compatibility
        .as_ref()
        .ok_or("Compatibility unknown. Refresh Store.")?;
    if !super::super::versions::safe_tag(&row.tag) {
        return Err("Invalid release tag.".into());
    }
    let name = row.asset.to_ascii_lowercase();
    if !name.ends_with(".elf") && !name.ends_with(".vbdl") {
        return Err("Unsupported phone release format.".into());
    }
    if !name.ends_with(".vbdl") && row.size > super::super::MAX_ELF_BYTES as u64 {
        return Err("Too large for the phone Store.".into());
    }
    let mut fields = target.split_whitespace();
    let (Some(api), Some(arch), Some(_free)) = (
        fields.next().and_then(|f| f.parse::<u32>().ok()),
        fields.next(),
        fields.next().and_then(|f| f.parse::<u64>().ok()),
    ) else {
        return Err("Cannot check this device. Update VioletOS.".into());
    };
    let minimum = row.policy_api.unwrap_or(0).max(facts.min_api);
    if minimum > api {
        return Err(format!(
            "Needs VioletOS API {minimum}. This device has {api}."
        ));
    }
    if facts.program != arch && facts.program != "python" {
        return Err(format!(
            "Requires {}. This device uses {arch}.",
            facts.program
        ));
    }
    if facts.program == "python" && !fields.clone().any(|f| f == "python") {
        return Err("Install Python first.".into());
    }
    for requirement in &facts.requires {
        if !fields.clone().any(|f| f == requirement) {
            return Err(format!("Requires {requirement} support."));
        }
    }
    let policy = row.update_policy.as_deref().unwrap_or("replace");
    match fit(facts.staged_bytes, policy).trim() {
        "ok" => Ok(()),
        "error fresh installs only" => {
            Err("Fresh installs only. Your app and data are unchanged.".into())
        }
        "error bundle transfer in progress" => {
            Err("Another install is running. Try again shortly.".into())
        }
        "error insufficient app storage" | "error app storage is fragmented" => {
            Err("Free up app storage and try again.".into())
        }
        "error too many installed apps" => Err("No free app slots.".into()),
        "error different install origin, remove first" => {
            Err("Update from the original source.".into())
        }
        other => Err(other
            .strip_prefix("error ")
            .unwrap_or("Cannot check app storage. Refresh Store.")
            .into()),
    }
}

impl Preview {
    pub(crate) fn assess(&mut self, pkg: &str, target: &str, sys: impl Fn(&str) -> String) {
        self.blocked.clear();
        for (r, status) in &self.choices {
            if *status == "Revoked" {
                continue;
            }
            if let Err(why) = check(r, target, |bytes, policy| {
                sys(&format!(
                    "store-fit {pkg} {bytes} {} {} {policy}",
                    self.owner, self.repo
                ))
            }) {
                self.blocked.insert(r.url.clone(), why);
            }
        }
    }

    pub(super) fn available(&self, r: &Release) -> bool {
        !self.blocked.contains_key(&r.url)
    }

    pub(in crate::github) fn by_tag(&self, tag: &str) -> Option<&Release> {
        self.choices
            .iter()
            .find(|(r, status)| r.tag == tag && *status != "Revoked" && self.available(r))
            .map(|(r, _)| r)
    }

    pub fn unavailable(&self) -> Option<&str> {
        if self.stale() {
            return Some("Catalogue out of date. Refresh Store.");
        }
        if self.latest().is_some() {
            return None;
        }
        Some(
            self.choices
                .iter()
                .find_map(|(r, _)| self.blocked.get(&r.url).map(String::as_str))
                .unwrap_or(if self.choices.is_empty() {
                    "No compatible release"
                } else {
                    "Release · Revoked"
                }),
        )
    }

    pub(in crate::github) fn check_asset(
        &self,
        pkg: &str,
        asset: &ReleaseAsset,
    ) -> Result<(), String> {
        let (r, status) = self
            .choice(Some(asset))
            .ok_or("Release changed. Refresh Store.")?;
        if *status == "Revoked" || !self.permits(&r.tag) {
            return Err("Release unavailable".into());
        }
        check(r, &violet::sys("store-target"), |bytes, policy| {
            violet::sys(&format!(
                "store-fit {pkg} {bytes} {} {} {policy}",
                self.owner, self.repo
            ))
        })
    }
}
