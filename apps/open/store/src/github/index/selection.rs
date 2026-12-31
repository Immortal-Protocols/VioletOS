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
            .find(|(r, status)| *status == "Reviewed" && self.available(r))
            .or_else(|| self.latest())
    }

    pub(super) fn latest(&self) -> Option<&(Release, &'static str)> {
        self.choices.iter().find(|(r, status)| *status != "Revoked" && self.available(r))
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
                r.tag == tag && self.available(r)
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
        _pkg: &str,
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
        let v = versions::indexed_version(repo, r, self.repo)?;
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
                compatibility: None, policy_api: None, policy_sha256: None, update_policy: None,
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
            blocked: Default::default(),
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

    fn pin_two(p: &Preview, annotated: bool) -> versions::Version {
        use crate::github::json;
        let release = format!(r#"{{"draft":false,"prerelease":false,"tag_name":"v2","id":22,
            "assets":[{{"name":"demo.elf","size":345,"browser_download_url":"https://github.com/dev/demo/releases/download/v2/demo.elf",
            "digest":"sha256:{}"}}]}}"#, "02".repeat(32));
        let mut urls = Vec::new();
        let version = versions::selected_version("dev/demo", p, "v2", &mut |url| {
            urls.push(url.to_owned());
            let body = match urls.len() {
                1 => release.clone(),
                2 if annotated => format!(r#"{{"object":{{"type":"tag","sha":"{}"}}}}"#, "b".repeat(40)),
                _ => format!(r#"{{"object":{{"type":"commit","sha":"{}"}}}}"#, "a".repeat(40)),
            };
            json::parse(body.as_bytes())
        }).unwrap();
        let mut expected = vec![
            "https://api.github.com/repositories/34/releases/tags/v2".to_string(),
            "https://api.github.com/repos/dev/demo/git/ref/tags/v2".to_string(),
        ];
        if annotated { expected.push(format!("https://api.github.com/repos/dev/demo/git/tags/{}", "b".repeat(40))); }
        assert_eq!(urls, expected);
        assert_eq!(version.commit, "a".repeat(40));
        version
    }

    #[test]
    fn explicit_version_pins_only_the_selected_signed_release() {
        let mut p = split();
        for v in 4..=12 { p.choices.insert(0, row(v, "Not reviewed")); }
        assert_eq!(p.version_tags().last().unwrap(), "v2");
        assert_eq!(pin_two(&p, false), pin_two(&p, true));
        let denied = |p: &Preview, tag| {
            assert!(versions::selected_version("dev/demo", p, tag, &mut |_| panic!("no eligible release")).is_err());
        };
        denied(&p, "v99");
        let two = receipt(2, false);
        p.bind(&two.digest, Some(&two));
        denied(&p, "v3");
        let url = p.by_tag("v2").unwrap().url.clone();
        p.blocked.insert(url, "Unavailable".into());
        denied(&p, "v2");
        p.blocked.clear();
        p.choices.last_mut().unwrap().1 = "Revoked";
        denied(&p, "v2");
        p.choices.last_mut().unwrap().1 = "Reviewed";
        p.end = 0;
        denied(&p, "v2");
    }

    #[test]
    fn a_changed_upload_stops_before_the_ref_lookup() {
        let mut calls = 0;
        let result = versions::selected_version("dev/demo", &split(), "v2", &mut |url| {
            calls += 1;
            assert_eq!(url, "https://api.github.com/repositories/34/releases/tags/v2");
            crate::github::json::parse(format!(r#"{{"draft":false,"prerelease":false,"tag_name":"v2","id":22,
                "assets":[{{"name":"demo.elf","size":345,"browser_download_url":"https://github.com/dev/demo/releases/download/v2/demo.elf",
                "digest":"sha256:{}"}}]}}"#, "ff".repeat(32)).as_bytes())
        });
        assert!(result.unwrap_err().contains("artifact or policy changed"));
        assert_eq!(calls, 1);
    }

    #[test]
    fn browsing_is_local_and_confirmation_waits_for_the_requested_tag() {
        let p = split();
        let mut s = crate::Store::new();
        let mut entry = crate::catalogue::build("", "").into_iter().find(|e| e.key == "skybreak").unwrap();
        entry.from = Some("dev/demo".into());
        entry.preview = Some(p.clone());
        s.entries = vec![entry.clone()];
        s.page = Some(crate::Page::new(&entry.key, 0.0));
        s.browse_versions(&entry);
        let page = s.page.as_ref().unwrap();
        assert_eq!(page.signed_tags.as_ref().unwrap(), &["v3", "v2"]);
        assert!(!page.versions_loading && page.versions.is_none());
        s.select_version(&entry, 1);
        assert_eq!(s.page.as_ref().unwrap().checking_tag.as_deref(), Some("v2"));
        s.select_version(&entry, 1);
        assert!(s.fetching.is_empty());
        for tag in ["v3", "v2"] {
            s.worker_tx.send(crate::github::WorkerMsg::Versions {
                key: entry.key.clone(), tag: Some(tag.into()), result: Ok(vec![pin_two(&p, false)]),
            }).unwrap();
            s.poll_worker();
            assert_eq!(s.page.as_ref().unwrap().versions_loading, tag != "v2");
        }
        assert!(s.fetching.is_empty());
        s.select_version(&entry, 1);
        assert!(s.fetching.contains_key(&entry.key));

        s.fetching.clear();
        s.page = Some(crate::Page::new(&entry.key, 0.0));
        s.request_number(&entry, "99");
        assert!(matches!(s.page.as_ref().unwrap().versions, Some(Err(_))));
        s.request_number(&entry, "2");
        assert_eq!(s.page.as_ref().unwrap().checking_tag.as_deref(), Some("v2"));
    }

    #[test]
    fn compatibility_is_per_asset_and_recomputed_for_each_target() {
        let mut p = split();
        let assess = |p: &mut Preview, target: &str| p.assess("demo", target, |q| {
            assert_eq!(q, "store-fit demo 131072 12 34 replace");
            "ok".into()
        });
        let target = "1 aarch64 900000 preview";
        assess(&mut p, target);
        assert!(p.unavailable().unwrap().contains("unknown"));
        for (r, _) in &mut p.choices {
            r.compatibility = Some(violet::store_index::Compatibility {
                program: "aarch64".into(), min_api: 1, requires: vec![], staged_bytes: 131072,
            });
        }
        p.choices[0].0.policy_api = Some(2);
        let mut sibling = p.choices[1].clone();
        sibling.0.url.push_str(".vbdl");
        sibling.0.compatibility.as_mut().unwrap().requires.push("camera".into());
        p.choices.insert(1, sibling);
        assess(&mut p, target);
        assert_eq!(p.release().unwrap().url, p.choices[2].0.url);
        assert!(p.alternative().is_none() && !p.permits("v3"));
        let visible = p.figures().releases;
        assert_eq!(visible.len(), 2);
        assert!(!visible[0].fits && visible[1].fits);
        assess(&mut p, "2 aarch64 900000 phone camera");
        assert_eq!(p.release().unwrap().url, p.choices[1].0.url);
        assert_eq!(p.alternative().unwrap().tag, "v3");
        let old = receipt(1, false);
        p.bind(&old.digest, Some(&old));
        assert_eq!(p.update().unwrap().tag, "v2");
        p.assess("demo", target, |_| "error insufficient app storage".into());
        assert!(p.update().is_none());
        assess(&mut p, target);
        assert_eq!(p.update().unwrap().tag, "v2");
        assess(&mut p, "2 aarch32 900000 phone");
        assert!(p.update().is_none() && p.unavailable().unwrap().contains("aarch64"));
        assert!(p.figures().releases.iter().all(|r| !r.fits));
        assess(&mut p, "");
        assert!(p.release().is_none());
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
