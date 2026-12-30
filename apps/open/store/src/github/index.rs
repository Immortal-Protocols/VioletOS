//! A single signed source once the OS ships trust roots. URL adds do not
//! acquire a review mark or permissions from a similarly named listing.
mod selection;
mod compatibility;
use super::{cache_path, classify_kind, versions, ReleaseAsset, RemoteRepo, TargetArch};
use std::{
    fs,
    io::Read,
    path::Path,
    time::{SystemTime, UNIX_EPOCH},
};
use violet::store_index::{Catalogue, Release, INDEX_KEY, LIMIT, VERDICT_KEY};

const URL: &str = "https://immortal-protocols.github.io/VioletOS/store-index.json";

// The layout fixtures exercise a pre-provisioning image. Select that fixture
// explicitly in tests, independent of the keys in the checkout.
#[cfg(test)]
std::thread_local! {
    static TEST_IMAGE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub fn enabled() -> bool {
    #[cfg(not(test))]
    let pins = (INDEX_KEY, VERDICT_KEY);
    #[cfg(test)]
    let pins = if TEST_IMAGE.get() {
        (
            include_str!("../../../../../store/tests/index.pub"),
            include_str!("../../../../../store/tests/verdict.pub"),
        )
    } else {
        ("", "")
    };
    // Partial provisioning is an error, never permission to fall back.
    !pins.0.trim().is_empty() || !pins.1.trim().is_empty()
}

pub fn artifact<'a>(report: &'a str, package: &str) -> Option<&'a str> {
    report.lines().filter_map(|l| l.split_once('\t')).find_map(|(id, digest)|
        (id == package && digest.len() == 64).then_some(digest))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Preview {
    owner: u64,
    repo: u64,
    start: u64,
    end: u64,
    installed: Option<selection::Installed>,
    pub developer: bool,
    blocked: std::collections::HashMap<String, String>,
    choices: Vec<(Release, &'static str)>,
}

impl Preview {
    fn choice(&self, version: Option<&ReleaseAsset>) -> Option<&(Release, &'static str)> {
        match version {
            None if self.developer => self.latest(),
            None => self.primary().or_else(|| self.choices.iter().find(|(r, status)| *status == "Revoked" && self.available(r))),
            Some(asset) => self.choices.iter().find(|(r, _)| self.available(r) && matches_asset(r, asset)),
        }
    }

    pub fn stale(&self) -> bool {
        violet::store_index::stale(self.start, self.end, now())
    }

    /// Only the compatible release offered by default can promote a listing.
    pub fn reviewed(&self) -> bool {
        self.primary().is_some_and(|(_, status)| *status == "Reviewed") && !self.stale()
    }

    pub fn contains(&self, asset: &ReleaseAsset) -> bool {
        self.choice(Some(asset)).is_some_and(|(_, status)| *status != "Revoked")
    }

    pub fn release(&self) -> Option<&Release> {
        self.choice(None).map(|p| &p.0)
    }

    // The worker holds a snapshot from when Get was tapped. Compare it to
    // the last verified cache just before committing either bundle format.
    pub(super) fn recheck(&self, asset: &ReleaseAsset) -> Result<(), String> {
        let path = cache_path().with_extension("index");
        let (doc, _) = Cache { path: &path, index: INDEX_KEY, verdict: VERDICT_KEY }.read()?;
        let unchanged = self.choice(Some(asset)).is_some_and(|(selected, status)| {
            *status != "Revoked" && doc.apps.iter().any(|app|
                app.repo_id == self.repo && app.owner_id == self.owner &&
                app.releases.iter().any(|r| r == selected && doc.status(self.repo, r) == *status))
        });
        if self.stale() || doc.stale(now()) || !unchanged {
            return Err("Release or review changed. Refresh Store.".into());
        }
        Ok(())
    }

    pub fn source(&self) -> String {
        format!("{}/{}", self.owner, self.repo)
    }

    pub fn for_tag(&self, tag: &str, installed: Option<&[String]>) -> Option<String> {
        if self.stale() { return None; }
        self.choices.iter().find(|(r,status)| r.tag == tag && self.available(r) && *status != "Revoked").map(|(r,status)| Self::details(r,status,installed))
    }

    pub fn summary(&self, asset: Option<&ReleaseAsset>, installed: Option<&[String]>) -> String {
        if self.stale() { return "Review status unavailable · Refresh Store".into(); }
        if let Some(why) = self.unavailable() { return why.into(); }
        let chosen = match asset {
            Some(a) => self.choice(Some(a)),
            None => self.offer().and_then(|offer| self.choices.iter().find(|(r, _)| r == offer)),
        };
        let Some((r, status)) = chosen else {
            return "Not reviewed · Permissions unavailable".into();
        };
        Self::details(r, status, installed)
    }

    fn details(r: &Release, status: &str, installed: Option<&[String]>) -> String {
        let mut line = format!(
            "{status} · {}",
            if r.caps.is_empty() {
                "No permissions".into()
            } else {
                r.caps.join(", ")
            }
        );
        if let Some(old) = installed {
            let added: Vec<_> = r
                .caps
                .iter()
                .filter(|c| !old.contains(c))
                .cloned()
                .collect();
            if !added.is_empty() {
                line.push_str(&format!(" · Adds {}", added.join(", ")));
            }
        }
        line
    }

    // Bind the GitHub API result to what was displayed. Runtime checks
    // origin, permission growth and revocations on the actual bytes.
    pub(super) fn check(
        &self,
        origin: versions::Publisher,
        asset: Option<&ReleaseAsset>,
        explicit: bool,
    ) -> Result<(), String> {
        if self.stale() {
            return Err("Catalogue out of date. Refresh Store.".into());
        }
        let selected = self.choice(if explicit { asset } else { None });
        if selected.is_some_and(|(r, _)| !self.permits(&r.tag)) {
            return Err("Choose an eligible release or change Updates.".into());
        }
        if self.owner != origin.owner
            || self.repo != origin.repo
            || !selected
                .zip(asset)
                .is_some_and(|((r, status), a)| *status != "Revoked" && matches_asset(r, a))
        {
            return Err("Release changed or unavailable. Refresh Store.".into());
        }
        Ok(())
    }
}

fn matches_asset(r: &Release, asset: &ReleaseAsset) -> bool {
    asset.tag.as_deref() == Some(&r.tag)
        && asset.name == r.asset
        && asset.url == r.url
        && asset.size == r.size
        && versions::policy_digest(asset) == r.policy_sha256.as_deref()
        && asset.digest.as_deref() == Some(&r.sha256)
}

fn listings(doc: &Catalogue) -> Vec<RemoteRepo> {
    let target = violet::sys("store-target");
    doc.apps
        .iter()
        .map(|a| {
            let mut choices = Vec::new();
            let mut releases = a.releases.as_slice();
            while let Some(first) = releases.first() {
                let n = releases.iter().take_while(|r| r.tag == first.tag).count();
                let (assets, rest) = releases.split_at(n);
                releases = rest;
                // Keep siblings until the target check. A preferred bundle
                // can require hardware that the standalone build does not.
                let mut group: Vec<_> = assets.iter().map(|r| (r.clone(), doc.status(a.repo_id, r))).collect();
                group.sort_by_key(|(r, status)| {
                    let score = super::asset_score(&r.asset, r.size, &a.name, TargetArch::current());
                    (*status != "Reviewed", core::cmp::Reverse(score.map(|s| s.0)))
                });
                choices.extend(group);
            }
            let mut preview = Preview {
                owner: a.owner_id,
                repo: a.repo_id,
                start: doc.generated_at,
                end: doc.expires,
                choices,
                blocked: Default::default(),
                installed: None,
                developer: false,
            };
            preview.assess(&a.name, &target, violet::sys);
            let date = preview.primary().map_or("", |(r, _)| r.published_at.as_str());
            RemoteRepo {
                full_name: format!("{}/{}", a.owner, a.repo),
                name: a.repo.clone(),
                owner: a.owner.clone(),
                description: a.description.clone(),
                stars: a.stars,
                forks: 0,
                created: date.get(..10).unwrap_or("").into(),
                pushed: crate::made::seconds(date),
                topics: Vec::new(),
                default_branch: String::new(),
                pkg_id: a.name.clone(),
                title: a.title.clone(),
                kind: classify_kind(&a.repo, &a.name, &a.description, &[]),
                preview: Some(preview),
            }
        })
        .collect()
}

fn publish(doc: &Catalogue) -> Result<(), String> {
    let path = cache_path().with_extension("verdict");
    fs::write(path, &doc.decisions).map_err(|_| "Could not stage verdicts")?;
    let sig = doc
        .signature
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>();
    let answer = violet::sys(&format!("store-verdicts {sig}"));
    if answer.trim() != "ok" {
        return Err("Could not apply Store verdicts".into());
    }
    Ok(())
}

struct Cache<'a> {
    path: &'a Path,
    index: &'a str,
    verdict: &'a str,
}

impl Cache<'_> {
    fn read(&self) -> Result<(Catalogue, String), String> {
        let mut buf = Vec::new();
        fs::File::open(self.path)
            .and_then(|f| f.take((LIMIT + 512) as u64).read_to_end(&mut buf))
            .map_err(|_| "No saved catalogue")?;
        let end = buf
            .iter()
            .take(256)
            .position(|b| *b == b'\n')
            .ok_or("Invalid cache")?;
        let tag = std::str::from_utf8(&buf[..end]).map_err(|_| "Invalid cache")?;
        let data = &buf[end + 1..];
        let sig = data.get(..64).ok_or("Missing signature")?;
        Ok((
            Catalogue::verify(&data[64..], sig, self.index, self.verdict)?,
            safe_tag(tag).into(),
        ))
    }

    fn refresh(
        &self,
        time: u64,
        mut fetch: impl FnMut(&str, &str, usize) -> Result<violet::http::Response, String>,
        apply: impl Fn(&Catalogue) -> Result<(), String>,
    ) -> Result<Vec<RemoteRepo>, String> {
        let prior = self.read().ok();
        let etag = prior
            .as_ref()
            .filter(|(d, _)| !d.stale(time))
            .map_or("", |(_, t)| t.as_str());
        let resp = fetch(URL, etag, LIMIT)?;
        if resp.status == 304 && !etag.is_empty() {
            let (doc, _) = prior.ok_or("Missing saved catalogue")?;
            apply(&doc)?;
            return Ok(listings(&doc));
        }
        if resp.status != 200 {
            return Err("Catalogue unavailable".into());
        }
        let sig = fetch(&format!("{URL}.sig"), "", 64)?;
        if sig.status != 200 {
            return Err("Missing catalogue signature".into());
        }
        let doc = Catalogue::verify(&resp.body, &sig.body, self.index, self.verdict)?;
        doc.accept(prior.as_ref().map(|(doc, _)| doc), time)?;
        apply(&doc)?;
        let mut buf = safe_tag(resp.header("etag").unwrap_or(""))
            .as_bytes()
            .to_vec();
        buf.push(b'\n');
        buf.extend_from_slice(&sig.body);
        buf.extend_from_slice(&resp.body);
        versions::replace_receipt_bytes(self.path, &self.path.with_extension("pending"), &buf)
            .map_err(|_| "Cannot save catalogue")?;
        Ok(listings(&doc))
    }
}

fn safe_tag(tag: &str) -> &str {
    if tag.len() <= 240 && tag.bytes().all(|b| b.is_ascii_graphic()) {
        tag
    } else {
        ""
    }
}

pub fn load() -> Vec<RemoteRepo> {
    let path = cache_path().with_extension("index");
    let cache = Cache {
        path: &path,
        index: INDEX_KEY,
        verdict: VERDICT_KEY,
    };
    match cache.read() {
        Ok((doc, _)) if publish(&doc).is_ok() => listings(&doc),
        _ => Vec::new(),
    }
}

pub fn fetch() -> Result<Vec<RemoteRepo>, String> {
    let path = cache_path().with_extension("index");
    let cache = Cache {
        path: &path,
        index: INDEX_KEY,
        verdict: VERDICT_KEY,
    };
    cache.refresh(
        now(),
        |url, tag, limit| {
            let mut headers = vec![("User-Agent", "VioletOS")];
            if !tag.is_empty() {
                headers.push(("If-None-Match", tag));
            }
            violet::http::request_with_limit("GET", url, &headers, &[], limit)
                .map_err(|e| e.to_string())
        },
        publish,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue;
    use violet::http::Response;

    const BODY: &[u8] = include_bytes!("../../../../../store/tests/catalogue.json");
    const SIG: &str = include_str!("../../../../../store/tests/signature.hex");

    fn response(url: &str, _: &str, limit: usize) -> Result<Response, String> {
        let body = if url == URL {
            assert_eq!(limit, LIMIT);
            BODY.to_vec()
        } else {
            assert_eq!(url, format!("{URL}.sig"));
            assert_eq!(limit, 64);
            (0..128)
                .step_by(2)
                .map(|i| u8::from_str_radix(&SIG[i..i + 2], 16).unwrap())
                .collect()
        };
        Ok(Response {
            status: 200,
            headers: vec![("ETag".into(), "\"first\"".into())],
            body,
        })
    }

    fn cache(path: &Path) -> Cache<'_> {
        Cache {
            path,
            index: include_str!("../../../../../store/tests/index.pub"),
            verdict: include_str!("../../../../../store/tests/verdict.pub"),
        }
    }

    #[test]
    fn refresh_revalidates_both_signatures_and_keeps_the_previous_file_on_failure() {
        let root =
            std::env::temp_dir().join(format!("store-index-{}-{}", std::process::id(), now()));
        fs::create_dir(&root).unwrap();
        let path = root.join("store.index");
        let cache = cache(&path);
        let apply = |doc: &Catalogue| {
            assert_eq!(doc.decisions.len(), 56);
            Ok(())
        };
        let first = cache.refresh(121, response, apply).unwrap();
        let saved = fs::read(&path).unwrap();
        let again = cache
            .refresh(
                122,
                |url, tag, _| {
                    assert_eq!((url, tag), (URL, "\"first\""));
                    Ok(Response {
                        status: 304,
                        headers: vec![],
                        body: vec![],
                    })
                },
                apply,
            )
            .unwrap();
        assert_eq!(first, again);
        assert!(cache
            .refresh(
                123,
                |url, tag, limit| {
                    let mut data = response(url, tag, limit)?;
                    if url == URL {
                        data.body[0] ^= 1;
                    }
                    Ok(data)
                },
                |_| panic!("invalid data reached Runtime")
            )
            .is_err());
        assert!(cache
            .refresh(123, response, |_| Err("verdict rollback".into()))
            .is_err());
        assert!(cache.refresh(172920, response, apply).is_err());
        assert_eq!(fs::read(&path).unwrap(), saved);
        assert!(cache.read().unwrap().0.stale(172920));
        fs::write(&path, b"corrupt").unwrap();
        assert!(cache.read().is_err());
        assert_eq!(cache.refresh(124, response, apply).unwrap(), first);
        fs::remove_file(path).unwrap();
        fs::remove_dir(root).unwrap();
    }

    #[test]
    fn only_the_current_reviewed_offer_leads_the_store() {
        use crate::shelf;
        TEST_IMAGE.set(true);
        let keys = cache(Path::new("unused"));
        let sig = response(&format!("{URL}.sig"), "", 64).unwrap();
        let doc = Catalogue::verify(BODY, &sig.body, keys.index, keys.verdict).unwrap();
        let mut remote = listings(&doc);
        // This signed schema-1 fixture predates inspection. Supply a compatible
        // result for these layout/identity tests only.
        for r in &mut remote { r.preview.as_mut().unwrap().blocked.clear(); }
        // Exercise presentation with synthetic outcomes after signature verification.
        for repo in &mut remote {
            let p = repo.preview.as_mut().unwrap();
            p.end = now() + 600;
            assert!(!p.reviewed());
            p.choices[0].1 = "Not reviewed";
        }
        let p = remote[1].preview.as_mut().unwrap();
        let mut old = p.choices[0].0.clone();
        old.tag = "v2".into();
        old.sha256 = "f".repeat(64);
        p.choices[0].0.tag = "v3".into();
        p.choices.push((old, "Reviewed"));
        assert!(p.reviewed());
        assert_eq!(p.release().unwrap().tag, "v2");
        assert_eq!(p.alternative().unwrap().tag, "v3");
        assert!(p.for_tag("v3", None).unwrap().starts_with("Not reviewed"));
        let mut entries = catalogue::build_with_state("", "", "", &remote);
        entries.sort_by_key(|e| e.reviewed());
        entries[0].title = "Alpha".into();
        entries[0].fetched = 999;
        entries[1].title = "Zeta Alpha".into();
        assert!(entries[1].status().unwrap().starts_with("v2 · Reviewed"));
        let mut installed = entries[1].clone();
        let p = installed.preview.as_mut().unwrap();
        p.bind(&p.choices[0].0.sha256.clone(), None);
        assert_eq!(installed.status().unwrap(), "v3 · Not reviewed");
        assert!(installed.reviewed(), "the ranking still uses the public v2 offer");
        assert!(catalogue::shown(&entries, "", catalogue::TOP).0[0].reviewed());
        assert!(catalogue::narrowed(&entries, "Alpha")[0].reviewed());
        assert!(catalogue::by_fetched(entries.iter().collect())[0].reviewed());

        let mut apps = shelf::all(&entries, &remote, "", &|_| None);
        for app in &mut apps {
            app.name = if app.reviewed { "Zeta Alpha" } else { "Alpha" }.into();
            app.since = if app.reviewed { "2025" } else { "2026" }.into();
            app.kind = 1;
            app.by = "maker".into();
            app.here = true;
            app.removable = true;
        }
        for list in [shelf::of(&apps, 1), shelf::by(&apps, "maker"), shelf::made(&apps, "maker"),
                     shelf::here(&apps), shelf::search(&apps, "Alpha")] {
            assert_eq!(list.len(), 2);
            assert!(list[0].reviewed && !list[1].reviewed);
        }
        entries[1].revoked = true;
        assert!(!entries[1].reviewed());
        entries[1].revoked = false;
        entries[1].preview.as_mut().unwrap().end = 1;
        assert_eq!(catalogue::narrowed(&entries, "Alpha")[0].title, "Alpha");
        TEST_IMAGE.set(false);
    }

    #[test]
    fn signed_listing_drives_local_search_preview_and_download_selection() {
        TEST_IMAGE.set(true);
        let keys = cache(Path::new("unused"));
        let sig = response(&format!("{URL}.sig"), "", 64).unwrap();
        let doc = Catalogue::verify(BODY, &sig.body, keys.index, keys.verdict).unwrap();
        let mut remote = listings(&doc);
        // This signed schema-1 fixture predates inspection. Supply a compatible
        // result for these layout/identity tests only.
        for r in &mut remote { r.preview.as_mut().unwrap().blocked.clear(); }
        for repo in &mut remote {
            repo.preview.as_mut().unwrap().end = now() + 600;
        }
        let mut entries = catalogue::build_with_state(
            "pixelstudio\tPixel\n",
            "",
            "pixelstudio\t167\tPixel\n",
            &remote,
        );
        assert_eq!(entries.len(), 2, "only signed listings are shown");
        for entry in &mut entries {
            entry.installed_status("pixelstudio\t130/100\tfalse\tnet", "");
        }
        assert_eq!(catalogue::narrowed(&entries, "ALICE")[0].id, "pixelstudio");
        assert_eq!(catalogue::narrowed(&entries, "Tiny").len(), 2);
        let first = catalogue::narrowed(&entries, "alice/")[0];
        assert_eq!(first.uses, ["mic", "net"]);
        let preview = first.preview.as_ref().unwrap();
        let r = preview.release().unwrap();
        assert_eq!(first.status().unwrap(), format!("{} · Not reviewed · mic, net · Adds mic", r.tag));
        assert!(catalogue::narrowed(&entries, "bob/")[0]
            .status()
            .unwrap()
            .contains(" · Revoked"));
        let origin = versions::Publisher {
            owner: 130,
            repo: 100,
        };
        let mut asset = ReleaseAsset {
            name: r.asset.clone(),
            size: r.size,
            url: r.url.clone(),
            tag: Some(r.tag.clone()),
            digest: Some(r.sha256.clone()),
            policy: None,
            kind: super::super::AssetKind::Elf,
        };
        preview.check(origin, Some(&asset), false).unwrap();
        assert!(preview
            .check(
                versions::Publisher {
                    owner: 131,
                    ..origin
                },
                Some(&asset),
                false
            )
            .is_err());
        asset.digest = Some("b".repeat(64));
        assert!(preview.check(origin, Some(&asset), true).is_err());
        assert!(preview.check(origin, None, false).is_err());
        let mut local = first.clone();
        local.installed_status("pixelstudio\tlocal\ttrue\t", "");
        assert!(local.preview.is_none() && local.from.is_none());
        assert_eq!(local.status().unwrap(), "Installed version revoked");

        let mut store = crate::Store::new();
        store.entries = entries;
        store.remote = remote;
        store.query = "alice".into();
        store.inspect_url("alice/violetos-pixelstudio");
        assert_eq!(store.page_entry().unwrap().uses, ["mic", "net"]);
        assert!(store.downloading.is_empty());
        store.page = None;
        store.inspect_url("other/unlisted");
        let url = store.page_entry().unwrap();
        assert!(url.preview.is_none() && url.unavailable().is_some());
        assert_eq!(
            url.line.as_deref(),
            Some("Not reviewed · Permissions unavailable")
        );
        assert!(store.downloading.is_empty());
    }
}
