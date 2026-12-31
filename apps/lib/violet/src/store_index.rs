//! Verify the exact Pages bytes and the independent offline verdicts before
//! making a catalogue available to Store. Expiry permits stale browsing only.
use ring::signature::{UnparsedPublicKey, ECDSA_P256_SHA256_ASN1, ED25519};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};

#[cfg(feature = "net")]
pub mod cache;

#[path = "../../../../store/verdict.rs"]
mod verdict;
use verdict::Verdicts;

pub const LIMIT: usize = 2 << 20;
pub const INDEX_KEY: &str = include_str!("../../../../store/index.pub");
pub const VERDICT_KEY: &str = include_str!("../../../../store/verdict.pub");

#[derive(Debug, Deserialize)]
pub struct Catalogue {
    pub schema_version: u32,
    pub sequence: u64,
    pub generated_at: u64,
    pub expires: u64,
    pub apps: Vec<App>,
    pub names: BTreeMap<String, String>,
    verdicts: Signed,
    delegated: Option<Delegation>,
    #[serde(skip)]
    approvals: BTreeSet<[u8; 40]>,
    #[serde(skip)]
    pub decisions: Vec<u8>,
    #[serde(skip)]
    pub signature: Vec<u8>,
    #[serde(skip)]
    digest: Vec<u8>,
}

#[derive(Debug, Deserialize)]
struct Delegation {
    key: String,
    certificate: String,
    reviews: Vec<Approval>,
    signature: String,
}

#[derive(Debug, Deserialize)]
struct Approval {
    repo_id: u64,
    sha256: String,
}

impl Delegation {
    fn verify(&self, decisions: &[u8], owner: &[u8], index: &[u8]) -> Result<BTreeSet<[u8; 40]>, &'static str> {
        let invalid = "Invalid delegated reviews";
        let key = hex(&self.key)?;
        if key == index || key.len() != 32 || !(1..=512).contains(&self.reviews.len()) {
            return Err(invalid);
        }
        let parent = ring::digest::digest(&ring::digest::SHA256, decisions);
        let mut cert = b"VDA1".to_vec();
        cert.extend_from_slice(parent.as_ref());
        cert.extend_from_slice(&key);
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, owner)
            .verify(&cert, &hex(&self.certificate)?)
            .map_err(|_| invalid)?;
        let mut records = BTreeSet::new();
        for r in &self.reviews {
            let hash: [u8; 32] = hex(&r.sha256)?.try_into().map_err(|_| invalid)?;
            if !(1..(1u64 << 53)).contains(&r.repo_id) || hash == [0; 32]
                || !records.insert(review_record(r.repo_id, &hash)) {
                return Err(invalid);
            }
        }
        let mut payload = b"VRA1".to_vec();
        payload.extend_from_slice(parent.as_ref());
        for record in &records {
            payload.extend_from_slice(record);
        }
        UnparsedPublicKey::new(&ED25519, key)
            .verify(&payload, &hex(&self.signature)?)
            .map_err(|_| invalid)?;
        Ok(records)
    }
}

fn review_record(repo: u64, hash: &[u8; 32]) -> [u8; 40] {
    let mut row = [0; 40];
    row[..8].copy_from_slice(&repo.to_le_bytes());
    row[8..].copy_from_slice(hash);
    row
}

#[derive(Debug, Deserialize)]
struct Signed {
    body: String,
    signature: String,
}

#[derive(Debug, Deserialize)]
pub struct App {
    pub repo_id: u64,
    pub owner_id: u64,
    pub owner: String,
    pub repo: String,
    pub name: String,
    pub title: String,
    pub description: String,
    pub stars: u32,
    #[serde(default)]
    pub statistics: Option<Statistics>,
    #[serde(default)]
    pub topics: Vec<String>,
    #[serde(default)]
    pub language: String,
    // Search also excludes projects with only revoked Mac assets. Keep these
    // out of the phone's release selection and installation paths.
    #[serde(default)]
    mac_releases: Vec<MacDigest>,
    pub releases: Vec<Release>,
}

/// Sampled once per UTC day. The history is descriptive only, never an offer.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Statistics {
    pub sampled_at: u64,
    pub downloads: BTreeMap<String, u64>,
    pub truncated: bool,
    #[serde(default)]
    pub history: Vec<History>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct History {
    pub tag: String,
    pub published_at: String,
    pub notes: String,
}

#[derive(Debug, Deserialize)]
struct MacDigest {
    sha256: String,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Compatibility {
    pub program: String,
    pub min_api: u32,
    pub requires: Vec<String>,
    pub staged_bytes: u32,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Release {
    pub compatibility: Option<Compatibility>,
    pub policy_api: Option<u32>,
    pub policy_sha256: Option<String>,
    pub update_policy: Option<String>,
    pub tag: String,
    #[serde(default)]
    pub published_at: String,
    pub asset: String,
    pub url: String,
    pub size: u64,
    pub sha256: String,
    pub caps: Vec<String>,
    pub why: String,
}

fn hex(value: &str) -> Result<Vec<u8>, &'static str> {
    if value.len() % 2 != 0 || !value.is_ascii() {
        return Err("Invalid hex");
    }
    (0..value.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&value[i..i + 2], 16).map_err(|_| "Invalid hex"))
        .collect()
}

pub fn stale(generated_at: u64, expires: u64, now: u64) -> bool {
    now >= expires || now.saturating_add(300) < generated_at
}

impl Catalogue {
    pub fn verify(
        body: &[u8],
        signature: &[u8],
        index_key: &str,
        verdict_key: &str,
    ) -> Result<Self, &'static str> {
        if body.len() > LIMIT {
            return Err("Catalogue too large");
        }
        UnparsedPublicKey::new(&ED25519, hex(index_key.trim())?)
            .verify(body, signature)
            .map_err(|_| "Invalid catalogue signature")?;
        let mut doc: Self = serde_json::from_slice(body).map_err(|_| "Invalid catalogue")?;
        if doc.schema_version != 1
            || doc.sequence == 0
            || doc.expires <= doc.generated_at
            || doc.expires - doc.generated_at > 48 * 3600
        {
            return Err("Unsupported catalogue");
        }
        doc.decisions = hex(&doc.verdicts.body)?;
        doc.signature = hex(&doc.verdicts.signature)?;
        UnparsedPublicKey::new(&ECDSA_P256_SHA256_ASN1, hex(verdict_key.trim())?)
            .verify(&doc.decisions, &doc.signature)
            .map_err(|_| "Invalid verdict signature")?;
        Verdicts::parse(&doc.decisions).ok_or("Invalid verdicts")?;
        if let Some(d) = doc.delegated.take() {
            doc.approvals = d.verify(&doc.decisions, &hex(verdict_key.trim())?, &hex(index_key.trim())?)?;
        }
        doc.digest = ring::digest::digest(&ring::digest::SHA256, body)
            .as_ref()
            .to_vec();
        let mut ids = BTreeSet::new();
        let mut names = BTreeSet::new();
        for (id, name) in &doc.names {
            if !id
                .parse::<u64>()
                .is_ok_and(|n| n != 0 && id == &n.to_string())
                || !names.insert(name)
                || !(1..=12).contains(&name.len())
                || matches!(
                    name.as_str(),
                    "agent" | "home" | "settings" | "store" | "python"
                )
                || !name
                    .bytes()
                    .all(|x| x.is_ascii_lowercase() || x.is_ascii_digit() || b"-_".contains(&x))
            {
                return Err("Invalid name reservation");
            }
        }
        for app in &doc.apps {
            let slug = |s: &str| {
                !matches!(s, "" | "." | "..")
                    && s.bytes()
                        .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))
            };
            if app.owner_id == 0
                || !ids.insert(app.repo_id)
                || !slug(&app.owner)
                || !slug(&app.repo)
                || doc.names.get(&app.repo_id.to_string()) != Some(&app.name)
            {
                return Err("Invalid listing");
            }
            let prefix = format!(
                "https://github.com/{}/{}/releases/download/",
                app.owner, app.repo
            );
            for r in &app.releases {
                if !r.url.starts_with(&prefix)
                    || r.size == 0
                    || r.size > 512 << 20
                    || hex(&r.sha256)?.len() != 32
                    || r.tag.is_empty()
                    || r.asset.is_empty()
                {
                    return Err("Invalid release");
                }
            }
        }
        Ok(doc)
    }

    pub fn stale(&self, now: u64) -> bool {
        stale(self.generated_at, self.expires, now)
    }

    pub fn accept(&self, old: Option<&Self>, now: u64) -> Result<(), &'static str> {
        if self.stale(now) {
            return Err("Catalogue out of date");
        }
        if let Some(old) = old {
            if self.sequence < old.sequence
                || (self.sequence == old.sequence && self.digest != old.digest)
                || !self.verdicts().follows(old.verdicts())
                || (self.decisions == old.decisions && !self.approvals.is_superset(&old.approvals))
                || old
                    .names
                    .iter()
                    .any(|(id, name)| self.names.get(id) != Some(name))
            {
                return Err("Catalogue or verdict rollback");
            }
        }
        Ok(())
    }

    fn verdicts(&self) -> Verdicts<'_> {
        Verdicts::parse(&self.decisions).unwrap()
    }

    /// Search project metadata, including source-only projects. A match never
    /// grants an install, a review badge or a choice of release.
    pub fn search(&self, query: &str) -> Vec<&App> {
        let query = query.to_lowercase();
        let verdicts = self.verdicts();
        let mut hits: Vec<_> = self
            .apps
            .iter()
            .filter(|a| {
                if verdicts.blocks(Some(a.repo_id), &[0; 32]) {
                    return false;
                }
                if !(a.releases.is_empty() && a.mac_releases.is_empty())
                    && !a
                        .releases
                        .iter()
                        .map(|r| &r.sha256)
                        .chain(a.mac_releases.iter().map(|r| &r.sha256))
                        .any(|digest| {
                            hex(digest)
                                .ok()
                                .and_then(|d| d.try_into().ok())
                                .is_some_and(|d| !verdicts.blocks(Some(a.repo_id), &d))
                        })
                {
                    return false;
                }
                let fields = format!(
                    "{}/{} {} {} {} {} {}",
                    a.owner,
                    a.repo,
                    a.name,
                    a.title,
                    a.description,
                    a.language,
                    a.topics.join(" ")
                )
                .to_lowercase();
                query.split_whitespace().all(|word| fields.contains(word))
            })
            .collect();
        hits.sort_by_key(|a| std::cmp::Reverse(a.stars));
        hits.truncate(10);
        hits
    }

    pub fn status(&self, repo: u64, release: &Release) -> &'static str {
        let Ok(hash) =
            hex(&release.sha256).and_then(|x| x.try_into().map_err(|_| "Invalid digest"))
        else {
            return "Not reviewed";
        };
        let verdicts = self.verdicts();
        if verdicts.blocks(Some(repo), &hash) {
            "Revoked"
        } else if verdicts.reviewed(repo, &hash)
            || self.approvals.contains(&review_record(repo, &hash))
        {
            "Reviewed"
        } else {
            "Not reviewed"
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    use ring::{
        rand::SystemRandom,
        signature::{EcdsaKeyPair, Ed25519KeyPair, KeyPair, ECDSA_P256_SHA256_ASN1_SIGNING},
    };
    use serde_json::json;

    #[test]
    fn reads_python_publisher_output() {
        let doc = Catalogue::verify(
            include_bytes!("../../../../store/tests/catalogue.json"),
            &hex(include_str!("../../../../store/tests/signature.hex").trim()).unwrap(),
            include_str!("../../../../store/tests/index.pub"),
            include_str!("../../../../store/tests/verdict.pub"),
        )
        .unwrap();
        doc.accept(None, 121).unwrap();
        let release = &doc.apps[0].releases[0];
        assert_eq!(release.caps, ["mic", "net"]);
        assert_eq!(doc.status(100, release), "Not reviewed");
        assert_eq!(doc.status(200, release), "Revoked");
    }

    #[test]
    fn project_search_includes_source_only_matches_in_star_order() {
        let mut doc = Catalogue::verify(
            include_bytes!("../../../../store/tests/catalogue.json"),
            &hex(include_str!("../../../../store/tests/signature.hex").trim()).unwrap(),
            include_str!("../../../../store/tests/index.pub"),
            include_str!("../../../../store/tests/verdict.pub"),
        )
        .unwrap();
        doc.apps = (1..=12)
            .map(|n| {
                serde_json::from_value(json!({
            "repo_id": n + 100, "owner_id": 42, "owner": "source", "repo": format!("meter-{n}"),
            "name": format!("meter-{n}"), "title": "Sound meter", "description": "Decibel display",
            "topics": ["audio"], "stars": n, "language": "Rust", "releases": []
        })).unwrap()
            })
            .collect();
        let hits = doc.search("SOUND  rust AUDIO decibel");
        assert_eq!(hits.len(), 10);
        assert_eq!(hits[0].repo, "meter-12");
        assert_eq!(doc.search("source/meter-7").len(), 1);
        assert!(doc.search("no-match").is_empty());
    }

    fn encode(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect()
    }

    #[test]
    fn independent_keys_rollback_expiry_and_schema() {
        let rng = SystemRandom::new();
        let index = Ed25519KeyPair::from_seed_unchecked(&[13; 32]).unwrap();
        let key = encode(index.public_key().as_ref());
        let pk = EcdsaKeyPair::generate_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, &rng).unwrap();
        let offline =
            EcdsaKeyPair::from_pkcs8(&ECDSA_P256_SHA256_ASN1_SIGNING, pk.as_ref(), &rng).unwrap();
        let vkey = encode(offline.public_key().as_ref());
        let make = |sequence: u64, floor: u64, revoked: bool| {
            let mut v = b"VVT1".to_vec();
            v.extend(floor.to_le_bytes());
            v.extend([1, 0, revoked as u8, 0]);
            v.extend(9u64.to_le_bytes());
            v.extend([17; 32]);
            if revoked {
                v.extend(9u64.to_le_bytes());
                v.extend([0; 32]);
            }
            let sig = offline.sign(&rng, &v).unwrap();
            json!({"schema_version":1,"sequence":sequence,"generated_at":1000,"expires":2000,
                "apps":[],"names":{},"verdicts":{"body":encode(&v),"signature":encode(sig.as_ref())}})
        };
        let check = |doc: serde_json::Value| {
            let bytes = doc.to_string();
            Catalogue::verify(
                bytes.as_bytes(),
                index.sign(bytes.as_bytes()).as_ref(),
                &key,
                &vkey,
            )
        };
        let delegate = Ed25519KeyPair::from_seed_unchecked(&[42; 32]).unwrap();
        let grant = |mut doc: serde_json::Value| {
            let body = hex(doc["verdicts"]["body"].as_str().unwrap()).unwrap();
            let parent = ring::digest::digest(&ring::digest::SHA256, &body);
            let cert = [b"VDA1".as_slice(), parent.as_ref(), delegate.public_key().as_ref()].concat();
            let payload = [b"VRA1".as_slice(), parent.as_ref(), &review_record(9, &[22; 32])].concat();
            doc["delegated"] = json!({
                "key": encode(delegate.public_key().as_ref()),
                "certificate": encode(offline.sign(&rng, &cert).unwrap().as_ref()),
                "reviews": [{"repo_id":9, "sha256":"16".repeat(32), "tag":"v1"}],
                "signature": encode(delegate.sign(&payload).as_ref())
            });
            doc
        };
        let old = check(make(2, 2, true)).unwrap();
        assert!(old.accept(None, 1999).is_ok());
        assert!(old.stale(2000));
        assert!(old.accept(None, 2001).is_err());
        for doc in [
            make(1, 3, true),
            make(3, 1, false),
            make(3, 2, false),
            make(3, 3, false),
        ] {
            assert!(check(doc).unwrap().accept(Some(&old), 1500).is_err());
        }
        assert!(check(make(3, 3, true))
            .unwrap()
            .accept(Some(&old), 1500)
            .is_ok());
        let mut bad = make(4, 4, true);
        bad["schema_version"] = json!(2);
        assert!(check(bad).is_err());
        let mut bad = make(4, 4, true);
        bad["verdicts"]["signature"] = json!("00");
        assert!(check(bad).is_err());
        assert!(Catalogue::verify(b"{}", &[0; 64], &key, &vkey).is_err());
        let release = Release {
            compatibility: None, policy_api: None, policy_sha256: None, update_policy: None,
            tag: "v1".into(),
            published_at: String::new(),
            asset: "demo.elf".into(),
            url: String::new(),
            size: 3,
            sha256: "11".repeat(32),
            caps: vec![],
            why: String::new(),
        };
        let newer = Release { sha256: "16".repeat(32), ..release.clone() };
        let doc = grant(make(1, 1, false));
        let granted = check(doc.clone()).unwrap();
        assert_eq!(granted.status(9, &newer), "Reviewed");
        assert_eq!(granted.status(8, &newer), "Not reviewed");
        assert_eq!(granted.status(9, &release), "Reviewed");
        assert_eq!(check(grant(make(2, 2, true))).unwrap().status(9, &newer), "Revoked");
        assert!(check(make(2, 1, false)).unwrap().accept(Some(&granted), 1500).is_err());
        let mut replay = make(2, 2, false);
        replay["delegated"] = doc["delegated"].clone();
        assert!(check(replay).is_err());
        let mut bad = doc;
        bad["delegated"]["reviews"][0]["repo_id"] = json!(10);
        assert!(check(bad).is_err());
        let clean = check(make(1, 1, false)).unwrap();
        assert_eq!(clean.status(9, &release), "Reviewed");
        assert_eq!(clean.status(8, &release), "Not reviewed");
        assert_eq!(old.status(9, &release), "Revoked");
    }
}
