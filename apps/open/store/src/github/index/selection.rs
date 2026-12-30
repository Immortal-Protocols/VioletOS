use super::{matches_asset, versions, Preview, Release, ReleaseAsset};

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Installed {
    digest: String,
    tag: String,
    published: i64,
    status: &'static str,
    latest: Option<bool>,
}

fn numeric(tag: &str) -> Option<[u64; 3]> {
    let mut parts = [0; 3];
    for (i, s) in tag.strip_prefix('v').unwrap_or(tag).split('.').enumerate() {
        if !s.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *parts.get_mut(i)? = s.parse().ok()?;
    }
    Some(parts)
}

fn newer(r: &Release, old: &Installed) -> bool {
    if r.sha256 == old.digest || r.tag == old.tag {
        return false;
    }
    let date = crate::made::seconds(&r.published_at);
    let ordered = match (numeric(&r.tag), numeric(&old.tag)) {
        (Some(a), Some(b)) => a > b,
        _ => false,
    };
    ordered && (old.published == 0 || date > old.published)
}

impl Preview {
    pub(super) fn primary(&self) -> Option<&(Release, &'static str)> {
        self.choices
            .iter()
            .find(|(_, status)| *status == "Reviewed")
            .or_else(|| self.latest())
    }

    pub(super) fn latest(&self) -> Option<&(Release, &'static str)> {
        self.choices.iter().find(|(_, status)| *status != "Revoked")
    }

    pub fn bind(&mut self, digest: &str, receipt: Option<&versions::Receipt>) {
        self.installed = None;
        let receipt = receipt.filter(|r| r.verified && r.digest == digest);
        let row = self
            .choices
            .iter()
            .find(|(r, _)| r.sha256 == digest && receipt.is_none_or(|old| old.version == r.tag));
        let stored = receipt
            .and_then(|r| r.updates.as_ref())
            .filter(|u| u.source == self.source());
        let Some(tag) = receipt
            .map(|r| &r.version)
            .or_else(|| row.map(|(r, _)| &r.tag))
        else {
            return;
        };
        let status = row.map_or("Review status unavailable", |(_, status)| *status);
        self.installed = Some(Installed {
            digest: digest.to_owned(),
            tag: tag.clone(),
            published: stored
                .map(|u| u.published)
                .filter(|&v| v != 0)
                .or_else(|| row.map(|(r, _)| crate::made::seconds(&r.published_at)))
                .unwrap_or_default(),
            status,
            latest: stored
                .map(|u| u.latest)
                .or_else(|| (status == "Reviewed").then_some(false)),
        });
    }

    pub(in crate::github) fn check_baseline(&self, pkg: &str) -> Result<(), String> {
        let Some(old) = &self.installed else {
            return Ok(());
        };
        let report = violet::sys("store-status");
        let unchanged = report.lines().any(|row| {
            let mut fields = row.split('\t');
            fields.next() == Some(pkg) && fields.next() == Some(self.source().as_str())
        }) && super::artifact(&violet::sys("store-artifacts"), pkg)
            == Some(old.digest.as_str());
        if !unchanged {
            return Err("Installed version changed. Refresh Store.".into());
        }
        Ok(())
    }

    pub fn installed_tag(&self) -> Option<&str> {
        self.installed.as_ref().map(|i| i.tag.as_str())
    }

    pub fn installed_label(&self) -> Option<String> {
        let i = self.installed.as_ref()?;
        let status = if self.stale() {
            "Review status unavailable"
        } else {
            i.status
        };
        Some(format!("{} · {status}", i.tag))
    }

    pub fn preference(&self) -> Option<&'static str> {
        Some(match self.installed.as_ref()?.latest {
            Some(true) => "Latest developer releases",
            Some(false) => "Reviewed releases only",
            None => "Choose update preference",
        })
    }

    pub fn toggle(&self, pkg: &str) -> Option<()> {
        let i = self.installed.as_ref()?;
        versions::change_updates(
            pkg,
            &i.digest,
            versions::Updates {
                latest: i.latest == Some(false),
                source: self.source(),
                published: i.published,
            },
        )
    }

    pub fn alternative(&self) -> Option<&Release> {
        if self.stale() {
            return None;
        }
        let (r, status) = self.latest()?;
        (*status == "Not reviewed" && self.primary()?.1 == "Reviewed").then_some(r)
    }

    pub fn offer(&self) -> Option<&Release> {
        self.update().or_else(|| self.release())
    }

    pub fn other_label(&self) -> Option<String> {
        let dev = self.alternative()?;
        if self.developer {
            Some(format!("Choose {} · Reviewed", self.primary()?.0.tag))
        } else {
            Some(format!("Choose {} · Not reviewed", dev.tag))
        }
    }

    pub fn permits(&self, tag: &str) -> bool {
        !self.stale()
            && self.choices.iter().any(|(r, status)| {
                r.tag == tag
                    && *status != "Revoked"
                    && (*status == "Reviewed"
                        || self
                            .installed
                            .as_ref()
                            .is_none_or(|i| i.latest != Some(false)))
            })
    }

    pub fn update(&self) -> Option<&Release> {
        if self.stale() {
            return None;
        }
        let old = self.installed.as_ref()?;
        let (r, _) = if old.latest? {
            self.latest()
        } else {
            self.primary().filter(|(_, status)| *status == "Reviewed")
        }?;
        newer(r, old).then_some(r)
    }

    pub(in crate::github) fn resolve(
        &self,
        repo: &str,
        pkg: &str,
        replace: bool,
    ) -> Result<versions::Version, String> {
        if self.stale() {
            return Err("Catalogue out of date. Refresh Store.".into());
        }
        let r = if replace {
            self.update()
        } else if self.developer {
            self.alternative()
        } else {
            self.primary().map(|(r, _)| r)
        }
        .ok_or("No eligible release. Check versions.")?;
        let v = versions::indexed_version(repo, pkg, &r.tag, self.repo)?;
        if !matches_asset(r, &v.asset) {
            return Err("Release changed. Refresh Store.".into());
        }
        Ok(v)
    }

    pub(in crate::github) fn tracking(&self, asset: &ReleaseAsset) -> Option<versions::Updates> {
        let (r, status) = self.choice(Some(asset))?;
        Some(versions::Updates {
            source: self.source(),
            latest: *status == "Not reviewed"
                || self
                    .installed
                    .as_ref()
                    .is_some_and(|i| i.latest == Some(true)),
            published: crate::made::seconds(&r.published_at),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(v: u8, status: &'static str) -> (Release, &'static str) {
        (
            Release {
                tag: format!("v{v}"),
                published_at: format!("2026-01-{v:02}T12:00:00Z"),
                asset: "demo.elf".into(),
                url: format!("https://github.com/dev/demo/releases/download/v{v}/demo.elf"),
                size: 345,
                sha256: format!("{v:02x}").repeat(32),
                caps: vec![],
                why: String::new(),
            },
            status,
        )
    }

    fn split() -> Preview {
        Preview {
            owner: 12,
            repo: 34,
            start: super::super::now() - 10,
            end: super::super::now() + 600,
            statistics: None,
            choices: vec![row(3, "Not reviewed"), row(2, "Reviewed")],
            installed: None,
            developer: false,
        }
    }

    fn receipt(v: u8, latest: bool) -> versions::Receipt {
        let r = row(v, "").0;
        versions::Receipt {
            repo: "dev/demo".into(),
            version: r.tag,
            commit: None,
            digest: r.sha256,
            bytes: r.size,
            verified: true,
            fresh_only: false,
            updates: Some(versions::Updates {
                latest,
                source: "12/34".into(),
                published: crate::made::seconds(&r.published_at),
            }),
        }
    }

    #[test]
    fn daily_figures_never_treat_the_reviewed_size_as_a_newer_developer_build() {
        let mut p = split();
        assert_eq!(p.figures().size, 0);
        p.developer = true;
        assert_eq!(p.figures().size, 345);
        p.developer = false;
        let two = receipt(2, false);
        p.bind(&two.digest, Some(&two));
        let figures = p.figures();
        assert!(!figures.releases[0].fits && figures.releases[1].fits);
    }

    #[test]
    fn get_and_update_track_different_choices_without_changing_rank() {
        let mut p = split();
        assert_eq!(p.release().unwrap().tag, "v2");
        p.developer = true;
        assert!(p.reviewed());
        assert_eq!(p.release().unwrap().tag, "v3");
        p.developer = false;
        let two = receipt(2, false);
        p.bind(&two.digest, Some(&two));
        assert!(p.update().is_none() && !p.permits("v3"));
        p.choices[0].1 = "Reviewed";
        assert!(p.alternative().is_none());
        assert_eq!(p.update().unwrap().tag, "v3");
        let three = receipt(3, true);
        p.bind(&three.digest, Some(&three));
        assert_eq!(p.installed_label().unwrap(), "v3 · Reviewed");
        assert!(p.update().is_none());
        p.choices.insert(0, row(4, "Not reviewed"));
        assert_eq!(p.update().unwrap().tag, "v4");
        p.bind(&three.digest, Some(&receipt(3, false)));
        assert!(p.update().is_none());
        p.choices.insert(0, row(5, "Reviewed"));
        assert_eq!(p.update().unwrap().tag, "v5");
    }

    #[test]
    fn never_suggest_downgrades_reuploads_expired_or_revoked_releases() {
        let mut p = split();
        let three = receipt(3, false);
        p.bind(&three.digest, Some(&three));
        assert!(p.update().is_none());
        p.choices[1].1 = "Revoked";
        assert!(!p.reviewed() && !p.permits("v2"));
        assert_eq!(p.release().unwrap().tag, "v3");
        p.choices[0].0.sha256 = "f".repeat(64);
        p.choices[0].1 = "Reviewed";
        assert!(p.update().is_none());
        p.choices.insert(0, row(4, "Reviewed"));
        p.choices[0].0.published_at = "2026-01-01T00:00:00Z".into();
        assert!(p.update().is_none());
        p.choices[0].0 = row(4, "").0;
        p.bind(&"a".repeat(64), Some(&three));
        assert!(p.update().is_none() && p.installed_label().is_none());
        p.bind(&three.digest, Some(&three));
        assert!(p.update().is_some());
        p.end = 1;
        assert!(!p.reviewed() && p.update().is_none() && !p.permits("v4"));
    }
}
