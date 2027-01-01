//! Installer state, independent of the catalogue, receipts and first-use grants.
use super::super::{policy, sys};
use super::{Entry, Fs, Medium, Release, Store};
use alloc::string::String;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    #[default]
    Legacy,
    Local,
    Github {
        owner: u64,
        repo: u64,
    },
}

impl Origin {
    pub(super) fn check_update(self, incoming: Self) -> Result<(), &'static str> {
        if self != Self::Legacy && self != incoming {
            return Err("different install origin, remove first");
        }
        Ok(())
    }

    pub(super) fn from_release(r: &Release) -> Self {
        Self::Github {
            owner: r.provenance.publisher,
            repo: r.provenance.repository,
        }
    }
}

pub const REVIEW_PENDING: &str = "install approval pending";

/// Domain separator of a developer release signature (docs/store-releases.md).
pub const DEVELOPER_MAGIC: &[u8; 8] = b"VDEVSIG1";

/// The SHA-256 a developer's P-256 key signs: the magic, GitHub's numeric
/// repository ID and the release file's published SHA-256. Binding the
/// repository keeps one app's signed file from becoming another app's.
pub fn developer_message(repo: u64, artifact: &[u8; 32]) -> [u8; 32] {
    let mut m = [0u8; 48];
    m[..8].copy_from_slice(DEVELOPER_MAGIC);
    m[8..16].copy_from_slice(&repo.to_le_bytes());
    m[16..].copy_from_slice(artifact);
    super::super::sha256(&m)
}

/// Check a developer signature (uncompressed P-256 key, DER ECDSA
/// signature) and return the key's fingerprint, SHA-256 of its 65 bytes.
/// `verify` is the ECDSA check; the host tests replace it.
pub fn developer_key(
    key: &[u8; 65],
    sig: &[u8],
    repo: u64,
    artifact: &[u8; 32],
    verify: impl FnOnce(&[u8; 65], &[u8; 32], &[u8]) -> bool,
) -> Result<[u8; 32], &'static str> {
    if key[0] != 4 || sig.is_empty() || sig.len() > 72 || !verify(key, &developer_message(repo, artifact), sig) {
        return Err("invalid developer signature");
    }
    Ok(super::super::sha256(key))
}

/// Trust on first use. The first signed install records its key; every
/// later update must carry a valid signature by the same key. An unsigned
/// app may become signed. Changing keys means removing the app first.
pub(super) fn check_developer(old: [u8; 32], new: [u8; 32]) -> Result<(), &'static str> {
    if old == [0; 32] || old == new {
        Ok(())
    } else if new == [0; 32] {
        Err("update is not signed by the app's developer")
    } else {
        Err("different developer key, remove first")
    }
}

/// Never serialized. A retry must present the same artifact, verified bundle,
/// title and origin against the same sealed directory. A Display answer is
/// consumed once, including if the subsequent commit fails.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Review {
    pub name: String,
    pub reason: String,
    pub shown: bool,
    pub answer: Option<bool>,
    pub until: u64,
    generation: u32,
    title: String,
    origin: Origin,
    artifact: [u8; 32],
    bundle: [u8; 32],
}

// Profile::parse gives an overlong manifest no capabilities.
fn effective(text: &str) -> u16 {
    if text.len() <= policy::MANIFEST_MAX {
        policy::declared_caps(text) & !policy::PRIVILEGED
    } else {
        0
    }
}

impl Store {
    /// Same installed baseline as the trusted update question. Receipts
    /// and app-controlled data have no bearing on these values.
    pub fn status(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            if e.package || e.name == super::PROTECTION_ENTRY {
                continue;
            }
            let origin = match e.origin {
                Origin::Local => String::from("local"),
                Origin::Legacy => String::from("legacy"),
                Origin::Github { owner, repo } => alloc::format!("{owner}/{repo}"),
            };
            out.push_str(&alloc::format!(
                "{}\t{origin}\t{}\t",
                e.name,
                self.revoked(e)
            ));
            let caps = effective(&e.manifest);
            for (cap, word) in policy::CAPS {
                if caps & cap.bit() != 0 {
                    out.push_str(word);
                    out.push(' ');
                }
            }
            out.push('\n');
        }
        out
    }

    /// Keep this separate from the capabilities report. At most 31 rows of
    /// name + original artifact digest fit in one 4096-byte sys response.
    pub fn artifacts(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            if e.package || !matches!(e.origin, Origin::Github { .. }) { continue; }
            out.push_str(&e.name);
            out.push('\t');
            const HEX: &[u8] = b"0123456789abcdef";
            for byte in e.artifact {
                out.push(HEX[(byte >> 4) as usize] as char);
                out.push(HEX[(byte & 15) as usize] as char);
            }
            out.push('\n');
        }
        out
    }

    pub(super) fn additions(&self, name: &str, manifest: &str) -> String {
        let mut text = String::new();
        let Some(old) = self.entries.iter().find(|e| e.name == name) else {
            return text;
        };
        let added = effective(manifest) & !effective(&old.manifest);
        for (cap, word) in policy::CAPS {
            if added & cap.bit() != 0 {
                text.push_str(if text.is_empty() { "Adds " } else { " " });
                text.push_str(word);
            }
        }
        text
    }

    pub(super) fn authorize(&mut self, e: &Entry, whole: [u8; 32]) -> Result<(), &'static str> {
        let Some(old) = self.entries.iter().find(|old| old.name == e.name) else {
            return Ok(());
        };
        old.origin.check_update(e.origin)?;
        check_developer(old.developer, e.developer)?;
        // Protected upgrades already require the stronger trusted migration
        // question, with the same manifest delta. Packages have no app data.
        if e.protected.is_some() || e.package {
            return Ok(());
        }
        let mut reason = String::new();
        if old.origin == Origin::Legacy {
            reason = match e.origin {
                Origin::Local => "Bind to local installs. ".into(),
                Origin::Github { owner, repo } => {
                    alloc::format!("Bind to GitHub owner {owner} repo {repo}. ")
                }
                Origin::Legacy => return Err("missing install origin"),
            };
        }
        reason.push_str(&self.additions(&e.name, &e.manifest));
        if reason.is_empty() {
            return Ok(());
        }
        let now = sys::now_ns();
        if let Some(r) = &self.review {
            if r.generation != self.generation || now >= r.until {
                return Err("install approval expired");
            }
            if r.name != e.name
                || r.origin != e.origin
                || r.artifact != e.artifact
                || r.bundle != whole
                || r.title != e.title
                || r.reason != reason
            {
                return Err("another install approval pending");
            }
            let allow = r.answer.ok_or(REVIEW_PENDING)?;
            self.review = None;
            return if allow {
                Ok(())
            } else {
                Err("install approval denied")
            };
        }
        self.review = Some(Review {
            name: e.name.clone(),
            title: e.title.clone(),
            origin: e.origin,
            artifact: e.artifact,
            bundle: whole,
            reason,
            generation: self.generation,
            shown: false,
            answer: None,
            until: now.saturating_add(120_000_000_000),
        });
        Err(REVIEW_PENDING)
    }

    pub fn review_stale(&self, now: u64) -> bool {
        self.review
            .as_ref()
            .is_some_and(|r| r.generation != self.generation || now >= r.until)
    }

    /// Only the boot-image GitHub resolver may enter this path. The
    /// original ELF digest can differ from its locally wrapped VBDL digest.
    pub fn finish_github(
        &mut self,
        fs: &mut Fs,
        m: &mut dyn Medium,
        name: &str,
        len: u32,
        expected: [u8; 32],
        owner: u64,
        repo: u64,
        artifact: [u8; 32],
        developer: [u8; 32],
        time: u32,
    ) -> Result<(), &'static str> {
        if owner == 0 || repo == 0 || artifact == [0; 32] {
            return Err("missing GitHub identity");
        }
        self.push_bundle_chunk_inner(
            fs,
            m,
            name,
            name,
            len,
            &[],
            time,
            Some(expected),
            super::BundleSource::Github { owner, repo, artifact, developer },
        )
        .map(|_| ())
    }
}

/// Reconstruct the digest of the single-file release, including its VMF1
/// trailer. Store streams the payload without the trailer in a VBDL.
pub(super) fn matches_wrapped(
    m: &mut dyn Medium,
    first: u32,
    meta: &super::super::bundle::BundleMeta,
    expected: [u8; 32],
) -> bool {
    let [file] = meta.files.as_slice() else {
        return false;
    };
    if file.path != meta.entrypoint
        || file.offset % 512 != 0
        || file.len as usize > super::MAX_PROGRAM
    {
        return false;
    }
    let Some((mut sha, _)) = super::hash_prefix(m, first + file.offset / 512, file.len) else {
        return false;
    };
    if meta.manifest.is_empty() && sha.clone().finish() == expected {
        return true;
    }
    let Ok(len) = u16::try_from(meta.manifest.len()) else {
        return false;
    };
    sha.update(meta.manifest.as_bytes());
    sha.update(&len.to_le_bytes());
    sha.update(b"VMF1");
    sha.finish() == expected
}
