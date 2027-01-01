//! Pinned release selection, verification and installation provenance.
use super::*;
use std::io::Write;

pub const VERSION_LIMIT: usize = 8;
const POLICY_ASSET: &str = "violet-install.json";
const RECEIPT_MAX_BYTES: usize = 1024;
const INSTALL_PENDING: &[u8] = b"install pending\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PolicyAsset {
    url: String,
    digest: String,
    size: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Version {
    pub repo: String,
    pub tag: String,
    pub commit: String,
    pub asset: ReleaseAsset,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Updates {
    pub source: String,
    pub latest: bool,
    pub published: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Receipt {
    pub updates: Option<Updates>,
    pub repo: String,
    pub version: String,
    pub commit: Option<String>,
    pub digest: String,
    pub bytes: u64,
    /// The downloaded artifact matches its published digest.
    pub verified: bool,
    pub fresh_only: bool,
}

pub(super) fn is_commit(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn valid_sha256(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(super) fn asset_digest(value: Option<&json::Val>) -> Result<Option<String>, String> {
    match value {
        None | Some(json::Val::Null) => Ok(None),
        Some(value) => value
            .as_str()
            .and_then(|v| v.strip_prefix("sha256:"))
            .filter(|v| valid_sha256(v))
            .map(|v| Some(v.to_string()))
            .ok_or_else(|| "Invalid published SHA-256".into()),
    }
}

pub(super) fn safe_tag(tag: &str) -> bool {
    !tag.is_empty()
        && tag.len() <= 128
        && !tag.chars().any(|c| c.is_control() || c.is_whitespace())
        && tag
            .split('/')
            .all(|part| !part.is_empty() && part != "." && part != "..")
}

fn escaped_ref(name: &str) -> String {
    let mut encoded = String::new();
    for b in name.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            encoded.push(b as char);
        } else {
            encoded.push_str(&format!("%{b:02X}"));
        }
    }
    encoded
}

fn github_json(url: &str) -> Result<json::Val, String> {
    let resp = http_get_follow(
        url,
        &[
            ("Accept", "application/vnd.github+json"),
            ("User-Agent", "VioletOS"),
        ],
    )?;
    if resp.status != 200 {
        return Err(format!("GitHub returned HTTP {}", resp.status));
    }
    json::parse(&resp.body).map_err(|_| "Malformed GitHub response".into())
}

/// Look up the actual ref, and peel an annotated tag to its commit. The release
/// API's target_commitish can be just a mutable branch and is not sufficient.
pub(super) fn resolve_ref(repo: &str, namespace: &str, name: &str) -> Result<String, String> {
    resolve_ref_with(repo, namespace, name, &mut github_json)
}

fn resolve_ref_with(repo: &str, namespace: &str, name: &str, get: &mut impl FnMut(&str) -> Result<json::Val, String>) -> Result<String, String> {
    if !safe_tag(name) || !matches!(namespace, "heads" | "tags") {
        return Err("Invalid source ref".into());
    }
    let url = format!(
        "https://api.github.com/repos/{repo}/git/ref/{namespace}/{}",
        escaped_ref(name)
    );
    let mut response = get(&url)?;
    for _ in 0..5 {
        let object = response
            .get("object")
            .ok_or("Source ref is missing its object")?;
        let sha = object
            .get("sha")
            .and_then(json::Val::as_str)
            .filter(|v| is_commit(v))
            .ok_or("Invalid source object")?
            .to_string();
        match object.get("type").and_then(json::Val::as_str) {
            Some("commit") => return Ok(sha),
            Some("tag") if namespace == "tags" => {
                response = get(&format!(
                    "https://api.github.com/repos/{repo}/git/tags/{sha}"
                ))?;
            }
            _ => return Err("Source ref is not a commit".into()),
        }
    }
    Err("Too many nested source tags".into())
}

pub(super) fn policy_asset(rel: &json::Val) -> Result<Option<PolicyAsset>, String> {
    let Some(assets) = rel.get("assets").and_then(json::Val::as_arr) else {
        return Ok(None);
    };
    let Some(asset) = assets
        .iter()
        .find(|asset| asset.get("name").and_then(json::Val::as_str) == Some(POLICY_ASSET))
    else {
        return Ok(None);
    };
    let url = asset
        .get("browser_download_url")
        .and_then(json::Val::as_str)
        .filter(|url| valid_download_url(url))
        .ok_or("Invalid install policy URL")?;
    let size = asset
        .get("size")
        .and_then(json::Val::as_u64)
        .filter(|n| *n > 0 && *n <= 4096)
        .ok_or("Invalid install policy size")?;
    let digest =
        asset_digest(asset.get("digest"))?.ok_or("Install policy needs a published digest")?;
    Ok(Some(PolicyAsset {
        url: url.into(),
        digest,
        size,
    }))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum InstallPolicy {
    Replace,
    FreshOnly,
    CredentialMigration(Vec<String>),
}

/// How the refusal of a release that needs a higher API level begins (`needs_api`).
pub(super) const NEEDS_NEWER: &str = "This release needs a newer VioletOS";

/// A release may name the lowest API level it runs on ("min_api", the number its
/// manifest's "min-api:" line has; runtime/open/abi.rs `API_LEVEL`). A phone below
/// it is not given the release: the Open Runtime would refuse to start the app.
fn needs_api(root: &json::Val, have: u32) -> Result<(), String> {
    match root.get("min_api").map(json::Val::as_u64) {
        None => Ok(()),
        Some(Some(need)) if need <= u64::from(have) => Ok(()),
        Some(Some(need)) => Err(format!("{NEEDS_NEWER} (API level {need}; this phone has {have})")),
        Some(None) => Err("Invalid install policy".into()),
    }
}

fn parse_policy(bytes: &[u8], pkg: &str, digest: &str) -> Result<InstallPolicy, String> {
    let root = json::parse(bytes).map_err(|_| "Invalid install policy")?;
    if root.get("schema").and_then(json::Val::as_u64) != Some(1)
        || root.get("package").and_then(json::Val::as_str) != Some(pkg)
        || root.get("artifact_sha256").and_then(json::Val::as_str) != Some(digest)
    {
        return Err("Install policy does not match this artifact".into());
    }
    needs_api(&root, violet::api_level())?;
    match root.get("update_policy").and_then(json::Val::as_str) {
        Some("fresh-install-only") => Ok(InstallPolicy::FreshOnly),
        Some("replace") => Ok(InstallPolicy::Replace),
        Some("credential-migration") => {
            let list = root.get("credential_slots").and_then(json::Val::as_arr).ok_or("Missing protected slots")?;
            if !(1..=4).contains(&list.len()) { return Err("Invalid protected slots".into()); }
            let mut slots = Vec::new();
            for item in list {
                let slot = item.as_str().filter(|s| !s.is_empty() && s.len() <= 32
                    && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))).ok_or("Invalid protected slot")?;
                if slots.iter().any(|s| s == slot) { return Err("Repeated protected slot".into()); }
                slots.push(slot.to_string());
            }
            Ok(InstallPolicy::CredentialMigration(slots))
        },
        _ => Err("Unsupported install policy".into()),
    }
}

pub(super) fn install_policy(pkg: &str, asset: &ReleaseAsset) -> Result<InstallPolicy, String> {
    let Some(policy) = &asset.policy else {
        return Ok(InstallPolicy::Replace);
    };
    let digest = asset
        .digest
        .as_deref()
        .ok_or("Install policy needs a verified artifact")?;
    let bytes = read_bounded(&policy.url, 4096)?.ok_or("Missing install policy")?;
    if bytes.len() as u64 != policy.size || sha256_hex(&bytes) != policy.digest {
        return Err("Install policy SHA-256 or size mismatch".into());
    }
    parse_policy(&bytes, pkg, digest)
}

/// The image Store is the installer's HTTPS resolver. Catalogue data,
/// receipts and URL input are hints only. Resolve every release again using
/// GitHub's numeric route and check ownership on both sides of the lookup.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub(super) struct Publisher {
    pub owner: u64,
    pub repo: u64,
}

fn identity(repo: &str, repository: &json::Val) -> Result<Publisher, String> {
    let repository_id = repository.get("id").and_then(json::Val::as_u64).filter(|n| *n != 0).ok_or("Missing repository identity")?;
    let owner = repository.get("owner").and_then(|o| o.get("id")).and_then(json::Val::as_u64).filter(|n| *n != 0).ok_or("Missing publisher identity")?;
    if !repository.get("full_name").and_then(json::Val::as_str).is_some_and(|name| name.eq_ignore_ascii_case(repo)) {
        return Err("Repository identity changed".into());
    }
    if owner >= 1 << 53 || repository_id >= 1 << 53 { return Err("Inexact GitHub identity".into()); }
    Ok(Publisher { owner, repo: repository_id })
}

pub(super) fn publisher(repo: &str) -> Result<Publisher, String> {
    identity(repo, &github_json(&format!("https://api.github.com/repos/{repo}"))?)
}

fn check_release(release: &json::Val, asset: &ReleaseAsset) -> Result<u64, String> {
    if asset.digest.is_none() || asset.tag.is_none() || release.get("tag_name").and_then(json::Val::as_str) != asset.tag.as_deref()
        || release.get("draft") != Some(&json::Val::Bool(false))
        || release.get("prerelease") != Some(&json::Val::Bool(false)) {
        return Err("Expected a stable release with a published SHA-256".into());
    }
    let matches = release.get("assets").and_then(json::Val::as_arr).is_some_and(|assets| assets.iter().any(|a| {
        a.get("name").and_then(json::Val::as_str) == Some(asset.name.as_str())
            && a.get("browser_download_url").and_then(json::Val::as_str) == Some(asset.url.as_str())
            && a.get("size").and_then(json::Val::as_u64) == Some(asset.size)
            && asset_digest(a.get("digest")).is_ok_and(|d| d == asset.digest)
    }));
    if !matches || policy_asset(release)? != asset.policy {
        return Err("Release artifact or policy changed".into());
    }
    release.get("id").and_then(json::Val::as_u64).filter(|&id| id != 0 && id < 1 << 53)
        .ok_or_else(|| "Missing release identity".into())
}

pub(super) fn policy_digest(asset: &ReleaseAsset) -> Option<&str> {
    asset.policy.as_ref().map(|p| p.digest.as_str())
}

fn indexed_asset(release: &json::Val, row: &violet::store_index::Release) -> Result<ReleaseAsset, String> {
    let kind = match row.asset.to_ascii_lowercase().rsplit('.').next() {
        Some("vbdl") => AssetKind::Vbdl,
        Some("elf") => AssetKind::Elf,
        _ => return Err("Unsupported release format".into()),
    };
    let asset = ReleaseAsset { name: row.asset.clone(), url: row.url.clone(), size: row.size,
        tag: Some(row.tag.clone()), digest: Some(row.sha256.clone()), kind, policy: policy_asset(release)? };
    if !valid_download_url(&asset.url) || policy_digest(&asset) != row.policy_sha256.as_deref() {
        return Err("Release policy changed. Refresh Store.".into());
    }
    Ok(asset)
}

// Get resolves the exact signed tag, including a Reviewed offer outside
// the recent releases window. verify_release checks the live asset again.
pub(super) fn indexed_version(repo: &str, row: &violet::store_index::Release, id: u64) -> Result<Version, String> {
    indexed_version_with(repo, row, id, &mut github_json)
}

fn indexed_version_with(
    repo: &str, row: &violet::store_index::Release, id: u64,
    get: &mut impl FnMut(&str) -> Result<json::Val, String>,
) -> Result<Version, String> {
    let tag = row.tag.as_str();
    if !safe_tag(tag) { return Err("Invalid release tag".into()); }
    let release = get(&format!("https://api.github.com/repositories/{id}/releases/tags/{}", escaped_ref(tag)))?;
    let asset = indexed_asset(&release, row)?;
    check_release(&release, &asset)?;
    Ok(Version { repo: repo.into(), tag: tag.into(), commit: resolve_ref_with(repo, "tags", tag, get)?, asset })
}

/// The release ID, and the developer's signature for the installer
/// (` signed KEY SIG`, or empty when the release has none).
pub(super) fn verify_release(repo: &str, origin: Publisher, asset: &ReleaseAsset) -> Result<(u64, String), String> {
    let tag = asset.tag.as_deref().filter(|s| safe_tag(s)).ok_or("Missing release tag")?;
    let release = github_json(&format!("https://api.github.com/repositories/{}/releases/tags/{}", origin.repo, escaped_ref(tag)))?;
    let id = check_release(&release, asset)?;
    let signed = match signature_asset(&release, asset)? {
        Some(sig) => {
            let bytes = read_bounded(&sig.url, SIGNATURE_MAX)?.ok_or("Missing developer signature")?;
            if bytes.len() as u64 != sig.size || sha256_hex(&bytes) != sig.digest {
                return Err("Developer signature SHA-256 or size mismatch".into());
            }
            parse_signature(&bytes)?
        }
        None => String::new(),
    };
    if publisher(repo)? != origin { return Err("Repository ownership changed".into()); }
    Ok((id, signed))
}

const SIGNATURE_SUFFIX: &str = ".vsig";
const SIGNATURE_MAX: usize = 512;

/// `FILE.vsig` beside the release file (tools/store_sign.py). Only the
/// Open Runtime verifies it and decides; a present but unusable signature
/// stops the install rather than falling back to an unsigned one.
fn signature_asset(rel: &json::Val, asset: &ReleaseAsset) -> Result<Option<PolicyAsset>, String> {
    let name = format!("{}{SIGNATURE_SUFFIX}", asset.name);
    let Some(found) = rel.get("assets").and_then(json::Val::as_arr)
        .and_then(|all| all.iter().find(|a| a.get("name").and_then(json::Val::as_str) == Some(name.as_str()))) else {
        return Ok(None);
    };
    let url = found.get("browser_download_url").and_then(json::Val::as_str)
        .filter(|url| valid_download_url(url)).ok_or("Invalid developer signature URL")?;
    let size = found.get("size").and_then(json::Val::as_u64)
        .filter(|n| *n > 0 && *n <= SIGNATURE_MAX as u64).ok_or("Invalid developer signature size")?;
    let digest = asset_digest(found.get("digest"))?.ok_or("Developer signature needs a published digest")?;
    Ok(Some(PolicyAsset { url: url.into(), digest, size }))
}

/// `VDEVSIG1 KEY SIG` to the installer's ` signed KEY SIG`: lowercase hex,
/// a 65-byte key and a DER signature of at most 72 bytes.
pub(super) fn parse_signature(bytes: &[u8]) -> Result<String, String> {
    let hex = |s: &str| s.len() % 2 == 0 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b));
    let text = core::str::from_utf8(bytes).map_err(|_| "Invalid developer signature")?;
    match text.split_whitespace().collect::<Vec<_>>()[..] {
        ["VDEVSIG1", key, sig] if key.len() == 130 && key.starts_with("04") && hex(key)
            && (16..=144).contains(&sig.len()) && hex(sig) => Ok(format!(" signed {key} {sig}")),
        _ => Err("Invalid developer signature".into()),
    }
}

/// Resolve protected provenance from GitHub directly. The artifact, exact
/// tag commit and the publisher/repository identities all come from its API.
/// A repository transfer to a different publisher cannot inherit the account.
pub(super) fn protected_release(origin: Publisher, release_id: u64, repo: &str, asset: &ReleaseAsset, commit: &str, slots: &[String]) -> Result<String, String> {
    if asset.kind != AssetKind::Vbdl || asset.digest.is_none() || !is_commit(commit) {
        return Err("Protected installs require an exact native bundle release".into());
    }
    let tag = asset.tag.as_deref().ok_or("Missing protected release tag")?;
    let version = tag.strip_prefix('v').unwrap_or(tag);
    let parts = version.split('.').collect::<Vec<_>>();
    if parts.len() != 3 || parts.iter().any(|v| v.is_empty() || (v.len() > 1 && v.starts_with('0'))
        || !v.bytes().all(|b| b.is_ascii_digit()) || v.parse::<u32>().is_err()) {
        return Err("Protected installs require a numeric major.minor.patch version".into());
    }
    if resolve_ref(repo, "tags", tag)? != commit { return Err("Protected release tag changed".into()); }
    let Publisher { owner, repo: repository_id } = origin;
    Ok(format!("{owner} {repository_id} {release_id} {version} {commit} {}", slots.join(",")))
}

pub(super) fn guard_update(existing: bool, prior: bool, selected: bool) -> Result<(), String> {
    if existing && (prior || selected) {
        Err(
            "This release supports fresh installs only; updating could lose access to app data"
                .into(),
        )
    } else {
        Ok(())
    }
}

/// What of a release this phone could have, if anything.
fn candidate(release: &json::Val, pkg_id: &str, arch: TargetArch) -> Result<Option<ReleaseAsset>, String> {
    let named = release.get("tag_name").and_then(json::Val::as_str).is_some_and(safe_tag);
    if !named || release.get("draft") == Some(&json::Val::Bool(true)) {
        return Ok(None);
    }
    Ok(pick_asset_in_release(release, pkg_id, arch)?.filter(|asset| asset.digest.is_some()))
}
/// Whether this phone could have it. (Of those that came out before the last `VERSION_LIMIT` it is never asked.)
pub fn fits(release: &json::Val, pkg_id: &str) -> bool {
    matches!(candidate(release, pkg_id, TargetArch::current()), Ok(Some(_)))
}

fn candidates(data: &[u8], pkg_id: &str, arch: TargetArch) -> Result<Vec<ReleaseAsset>, String> {
    let json = json::parse(data).map_err(|_| "Malformed GitHub release list")?;
    let releases = json.as_arr().ok_or("Malformed GitHub release list")?;
    let mut out = Vec::new();
    let mut first_error = None;
    for release in releases.iter().take(VERSION_LIMIT) {
        match candidate(release, pkg_id, arch) {
            Ok(Some(asset)) => out.push(asset),
            Ok(None) => {},
            Err(error) => { first_error.get_or_insert(error); }
        }
    }
    if out.is_empty() {
        if let Some(error) = first_error { return Err(error); }
    }
    Ok(out)
}

fn pin_versions(
    repo: &str,
    assets: Vec<ReleaseAsset>,
    mut resolve: impl FnMut(&str) -> Result<String, String>,
) -> Result<Vec<Version>, String> {
    let mut pinned = Vec::new();
    let mut resolved: Vec<(String, Result<String, String>)> = Vec::new();
    let mut first_error = None;
    for asset in assets {
        let tag = asset.tag.clone().expect("candidate has a tag");
        let result = match resolved.iter().find(|(key, _)| key == &tag) {
            Some((_, result)) => result.clone(),
            None => {
                let result = resolve(&tag);
                resolved.push((tag.clone(), result.clone()));
                result
            }
        };
        match result {
            Ok(commit) => pinned.push(Version { repo: repo.into(), tag, commit, asset }),
            Err(error) => { first_error.get_or_insert(error); }
        }
    }
    if pinned.is_empty() {
        if let Some(error) = first_error {
            return Err(format!("Could not verify any release tags: {error}"));
        }
    }
    Ok(pinned)
}

pub(super) fn selected_version(
    repo: &str, preview: &index::Preview, tag: &str,
    get: &mut impl FnMut(&str) -> Result<json::Val, String>,
) -> Result<Version, String> {
    if !preview.permits(tag) { return Err("Release unavailable. Refresh Store.".into()); }
    let row = preview.by_tag(tag).ok_or("No matching indexed release")?;
    indexed_version_with(repo, row, preview.repository_id(), get)
}

/// Only unindexed repositories need a live list. Indexed callers pass the
/// exact tag selected from the verified catalogue, including older reviews.
pub(super) fn fetch_versions(
    repo: &str, pkg_id: &str, selected: Option<(&index::Preview, &str)>,
) -> Result<Vec<Version>, String> {
    let repo = normalize_repo(repo).ok_or("Invalid GitHub repository")?;
    if let Some((preview, tag)) = selected {
        return selected_version(&repo, preview, tag, &mut github_json).map(|v| vec![v]);
    }
    let resp = http_get_follow(
        &format!("https://api.github.com/repos/{repo}/releases?per_page={VERSION_LIMIT}"),
        &[
            ("User-Agent", "VioletOS"),
            ("Accept", "application/vnd.github+json"),
        ],
    )?;
    if resp.status != 200 {
        return Err(format!("GitHub returned HTTP {}", resp.status));
    }
    let assets = candidates(&resp.body, pkg_id, TargetArch::current())?;
    pin_versions(&repo, assets, |tag| {
        resolve_ref(&repo, "tags", tag)
    })
}

pub(super) fn verify_asset(asset: &ReleaseAsset, length: u64, digest: &str) -> Result<(), String> {
    if asset.size != length {
        return Err("Download size does not match published asset".into());
    }
    if asset
        .digest
        .as_ref()
        .is_some_and(|expected| expected != digest)
    {
        return Err("Release checksum mismatch".into());
    }
    Ok(())
}

/// Bounded download for the published install policy.
fn read_bounded(url: &str, limit: usize) -> Result<Option<Vec<u8>>, String> {
    let (status, length, stream) = network::stream(url, &[("User-Agent", "VioletOS")])
        .map_err(network::error)?;
    if status == 404 {
        return Ok(None);
    }
    if status != 200 {
        return Err(format!("Download returned HTTP {status}"));
    }
    if length.is_some_and(|n| n > limit as u64) {
        return Err("File exceeds size limit".into());
    }
    let mut bytes = Vec::new();
    stream
        .take(limit as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(network::error)?;
    if bytes.len() > limit || length.is_some_and(|n| n != bytes.len() as u64) {
        return Err("Invalid download length".into());
    }
    Ok(Some(bytes))
}

fn receipt_name(pkg: &str, prefix: char) -> Option<String> {
    if !matches!(prefix, 'p' | 'q' | 'r')
        || is_reserved_pkg(pkg)
        || pkg.is_empty()
        || pkg.len() > 12
        || !pkg.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'-' | b'_'))
    {
        return None;
    }
    // Runtime permits a built-in app to write /data/OWNER and /data/OWNER.*.
    // Neither /data/p-* nor /data/r-* belongs to Store.
    Some(format!("store.{prefix}-{pkg}"))
}

fn receipt_path(pkg: &str, prefix: char) -> Option<PathBuf> {
    if cfg!(not(target_env = "musl")) && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return None;
    }
    Some(cache_path().with_file_name(receipt_name(pkg, prefix)?))
}

fn present_or_uncertain(path: &Path) -> bool {
    match fs::metadata(path) {
        Ok(_) => true,
        Err(error) => error.kind() != std::io::ErrorKind::NotFound,
    }
}

fn write_synced(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = fs::File::create(path)?;
    file.write_all(bytes)?;
    file.sync_all()
}

fn encode_receipt(r: &Receipt) -> String {
    let mut out = String::from("{");
    for (index, (name, value)) in [
        ("repo", r.repo.as_str()),
        ("version", r.version.as_str()),
        ("commit", r.commit.as_deref().unwrap_or("")),
        ("sha256", r.digest.as_str()),
    ]
    .iter()
    .enumerate()
    {
        if index > 0 {
            out.push(',');
        }
        json::push_escaped(&mut out, name);
        out.push(':');
        json::push_escaped(&mut out, value);
    }
    if let Some(u) = &r.updates {
        out.push_str(",\"source\":");
        json::push_escaped(&mut out, &u.source);
        out.push_str(&format!(",\"latest\":{},\"published\":{}", u.latest, u.published));
    }
    out.push_str(&format!(
        ",\"bytes\":{},\"verified\":{},\"fresh_only\":{}}}",
        r.bytes, r.verified, r.fresh_only
    ));
    out
}

fn decode_receipt(bytes: &[u8]) -> Option<Receipt> {
    if bytes.len() > RECEIPT_MAX_BYTES {
        return None;
    }
    let root = json::parse(bytes).ok()?;
    let field = |name| root.get(name)?.as_str();
    let repo = field("repo")?;
    let version = field("version")?;
    let digest = field("sha256")?;
    let commit = field("commit")?;
    let size = root.get("bytes")?.as_u64()?;
    if normalize_repo(repo)?.as_str() != repo
        || !safe_tag(version)
        || !valid_sha256(digest)
        || (!commit.is_empty() && !is_commit(commit))
        || size == 0
        || size > MAX_BUNDLE_BYTES as u64
    {
        return None;
    }
    let updates = match root.get("latest") {
        Some(json::Val::Bool(latest)) => Some(Updates {
            source: field("source")?.into(),
            latest: *latest,
            published: root.get("published")?.as_u64()?.try_into().ok()?,
        }),
        _ => None,
    };
    Some(Receipt {
        updates,
        repo: repo.into(),
        version: version.into(),
        digest: digest.into(),
        bytes: size,
        commit: (!commit.is_empty()).then(|| commit.to_string()),
        verified: root.get("verified") == Some(&json::Val::Bool(true)),
        fresh_only: root.get("fresh_only") == Some(&json::Val::Bool(true)),
    })
}

pub(super) fn read_receipt(path: &Path) -> Option<Receipt> {
    decode_receipt(&fs::read(path).ok()?)
}

pub fn load_receipt(pkg: &str) -> Option<Receipt> {
    read_receipt(&receipt_path(pkg, 'p')?)
}

/// Whether the store installed what goes by this name, though it may have lost the receipt (`commit_receipt`).
pub fn came_through_store(pkg: &str) -> bool {
    receipt_path(pkg, 'p').is_some_and(|path| present_or_uncertain(&path))
}

pub fn protected_update(pkg: &str) -> bool {
    receipt_path(pkg, 'r').is_some_and(|path| present_or_uncertain(&path))
        || load_receipt(pkg).is_some_and(|receipt| receipt.fresh_only)
}

/// A separate per-package guard survives a failed receipt write after installation.
/// Record it before the installer commits; it is cleared only after a successful
/// removal or a new unprotected install into a previously empty package slot.
pub(super) fn persist_update_guard(pkg: &str) -> Result<(), String> {
    if cfg!(not(target_env = "musl")) && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return Ok(());
    }
    let path = receipt_path(pkg, 'r').ok_or("Invalid update protection package")?;
    write_synced(&path, b"fresh-install-only\n")
        .map_err(|e| format!("Could not record update protection: {e}"))
}

/// Mark a possibly mutating install before calling Runtime. A crash after the
/// package commit cannot expose the previous receipt as the new release.
pub(super) fn begin_receipt(pkg: &str) -> Result<(), String> {
    if cfg!(not(target_env = "musl")) && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return Ok(());
    }
    let path = receipt_path(pkg, 'p').ok_or("Invalid install receipt package")?;
    let scratch = receipt_path(pkg, 'q').ok_or("Invalid install receipt package")?;
    stage_receipt(&path, &scratch)
        .map_err(|e| format!("Could not record pending install: {e}"))
}

pub(super) fn restore_previous_receipt(pkg: &str) -> Result<(), String> {
    if cfg!(not(target_env = "musl")) && std::env::var_os("VIOLET_FAKE_DATA").is_none() {
        return Ok(());
    }
    let path = receipt_path(pkg, 'p').ok_or("Invalid install receipt package")?;
    let scratch = receipt_path(pkg, 'q').ok_or("Invalid install receipt package")?;
    restore_receipt(&path, &scratch)
        .map_err(|e| format!("Could not restore previous receipt: {e}"))
}

pub(super) fn replace_receipt_bytes(path: &Path, scratch: &Path, bytes: &[u8]) -> std::io::Result<()> {
    write_synced(scratch, bytes)?;
    fs::rename(scratch, path)?;
    fs::File::open(path)?.sync_all()
}

pub(super) fn stage_receipt(path: &Path, scratch: &Path) -> std::io::Result<()> {
    let mut previous = Vec::new();
    match fs::File::open(path) {
        Ok(file) => {
            file.take((RECEIPT_MAX_BYTES + 1) as u64).read_to_end(&mut previous)?;
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    let mut staged = INSTALL_PENDING.to_vec();
    // A previous ambiguous install is not a valid receipt and cannot be
    // revived by declining a later one.
    if decode_receipt(&previous).is_some() {
        staged.extend_from_slice(&previous);
    }
    replace_receipt_bytes(path, scratch, &staged)
}

pub(super) fn restore_receipt(path: &Path, scratch: &Path) -> std::io::Result<()> {
    let mut staged = Vec::new();
    fs::File::open(path)?
        .take((INSTALL_PENDING.len() + RECEIPT_MAX_BYTES + 1) as u64)
        .read_to_end(&mut staged)?;
    if let Some(previous) = staged.strip_prefix(INSTALL_PENDING) {
        if decode_receipt(previous).is_some() {
            replace_receipt_bytes(path, scratch, previous)?;
        }
    }
    Ok(())
}

pub(super) fn clear_update_guard(pkg: &str) {
    if let Some(path) = receipt_path(pkg, 'r') {
        let _ = fs::remove_file(path);
    }
}

pub(super) fn remove_receipt(pkg: &str) {
    for prefix in ['p', 'q'] {
        if let Some(path) = receipt_path(pkg, prefix) {
            let _ = fs::remove_file(path);
        }
    }
    clear_update_guard(pkg);
}

fn commit_receipt(path: &Path, pending: &Path, receipt: &Receipt) -> bool {
    if replace_receipt_bytes(path, pending, encode_receipt(receipt).as_bytes()).is_ok()
        && read_receipt(path).as_ref() == Some(receipt)
    {
        return true;
    }
    // The package is installed, but its source receipt could not be confirmed.
    // The durable marker replaced the previous receipt before mutation.
    // The target file now contains either the marker or the new receipt,
    // even if power is lost before the scratch-file deletion is durable.
    let _ = write_synced(path, b"receipt unavailable\n");
    let _ = fs::remove_file(pending);
    false
}

pub fn change_updates(pkg: &str, digest: &str, updates: Updates) -> Option<()> {
    let _guard = queue::INSTALLS.start(pkg, Duration::ZERO).ok()?;
    let mut receipt = load_receipt(pkg).filter(|r| r.verified && r.digest == digest)?;
    receipt.updates = Some(updates);
    let encoded = encode_receipt(&receipt);
    if encoded.len() > RECEIPT_MAX_BYTES { return None; }
    replace_receipt_bytes(&receipt_path(pkg, 'p')?, &receipt_path(pkg, 'q')?, encoded.as_bytes()).ok()
}

pub(super) fn save_receipt(pkg: &str, receipt: &Receipt) -> bool {
    let (Some(path), Some(pending)) = (receipt_path(pkg, 'p'), receipt_path(pkg, 'q')) else {
        return false;
    };
    commit_receipt(&path, &pending, receipt)
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_developer_signature_file_becomes_the_installer_words_or_is_refused() {
        let key = format!("04{}", "ab".repeat(64));
        let good = format!("VDEVSIG1 {key} {}\n", "30".repeat(8));
        assert_eq!(super::parse_signature(good.as_bytes()), Ok(format!(" signed {key} {}", "30".repeat(8))));
        for bad in [String::new(), good.replace("VDEVSIG1", "VDEVSIG2"), good.replace("04ab", "02ab"),
                    format!("VDEVSIG1 {key} 3"), format!("VDEVSIG1 {key} {} extra", "30".repeat(8)),
                    good.to_uppercase(), format!("VDEVSIG1 {key} {}", "30".repeat(73))] {
            assert!(super::parse_signature(bad.as_bytes()).is_err(), "{bad}");
        }
    }

    #[test]
    fn only_the_signature_named_for_the_chosen_file_is_used() {
        let digest = "c".repeat(64);
        let rel = json::parse(format!(r#"{{"assets":[
            {{"name":"app-aarch64.vbdl.vsig","browser_download_url":"https://github.com/a/b/releases/download/v1/app-aarch64.vbdl.vsig","size":220,"digest":"sha256:{digest}"}},
            {{"name":"other.elf.vsig","browser_download_url":"https://github.com/a/b/releases/download/v1/other.elf.vsig","size":2000,"digest":null}}]}}"#).as_bytes()).unwrap();
        let asset = |name: &str| super::ReleaseAsset { name: name.into(), url: String::new(), size: 1, kind: super::AssetKind::Vbdl,
            tag: None, digest: None, policy: None };
        let found = super::signature_asset(&rel, &asset("app-aarch64.vbdl")).unwrap().unwrap();
        assert_eq!((found.size, found.digest.as_str()), (220, digest.as_str()));
        assert_eq!(super::signature_asset(&rel, &asset("app-armv7.vbdl")), Ok(None));
        assert!(super::signature_asset(&rel, &asset("other.elf")).is_err());
    }

    use super::*;

    #[test]
    fn api_identity_and_release_must_match_the_actual_asset() {
        let repo = json::parse(br#"{"id":11,"owner":{"id":9},"full_name":"new/demo"}"#).unwrap();
        assert_eq!(identity("New/demo", &repo), Ok(Publisher { owner: 9, repo: 11 }));
        assert!(identity("old/demo", &repo).is_err());
        let release = json::parse(format!(r#"{{"draft":false,"prerelease":false,"tag_name":"v1","id":22,
            "assets":[{{"name":"demo.elf","size":10,"browser_download_url":"https://github.com/new/demo/releases/download/v1/demo.elf",
            "digest":"sha256:{}"}}]}}"#, "a".repeat(64)).as_bytes()).unwrap();
        let mut asset = pick_asset_in_release(&release, "demo", TargetArch::Aarch64).unwrap().unwrap();
        assert_eq!(check_release(&release, &asset), Ok(22));
        asset.digest = Some("b".repeat(64));
        assert!(check_release(&release, &asset).is_err());
        asset.digest = None;
        assert!(check_release(&release, &asset).is_err());
    }

    #[test]
    fn browsable_versions_require_published_digest_and_valid_tag() {
        let digest = "a".repeat(64);
        let release = format!(
            r#"[{{"tag_name":"v1","assets":[{{"name":"checklist-aarch64.elf","browser_download_url":"https://example.com/a.elf","size":200,"digest":"sha256:{digest}"}}]}},{{"tag_name":"v0","assets":[{{"name":"checklist.elf","browser_download_url":"https://example.com/a.elf","size":100}}]}}]"#
        );
        let found = candidates(release.as_bytes(), "checklist", TargetArch::Aarch64).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].tag.as_deref(), Some("v1"));
        assert!(verify_asset(&found[0], 200, &digest).is_ok());
        assert!(verify_asset(&found[0], 201, &digest).is_err());
        assert!(verify_asset(&found[0], 200, &"b".repeat(64)).is_err());
        assert_eq!(escaped_ref("release/1"), "release%2F1");
        assert!(!safe_tag("release/../branch"));
        assert!(json::parse(format!("{}0{}", "[".repeat(80), "]".repeat(80)).as_bytes()).is_err());
        let policy = format!(
            r#"{{"schema":1,"package":"checklist","update_policy":"fresh-install-only","artifact_sha256":"{digest}"}}"#
        );
        assert_eq!(
            parse_policy(policy.as_bytes(), "checklist", &digest),
            Ok(InstallPolicy::FreshOnly)
        );
        assert!(parse_policy(policy.as_bytes(), "another", &digest).is_err());
        let protected = format!(r#"{{"schema":1,"package":"checklist","update_policy":"credential-migration","artifact_sha256":"{digest}","credential_slots":["account","messages"]}}"#);
        assert_eq!(parse_policy(protected.as_bytes(), "checklist", &digest), Ok(InstallPolicy::CredentialMigration(vec!["account".into(), "messages".into()])));
        let level = |text: &str| needs_api(&json::parse(text.as_bytes()).unwrap(), 2);
        assert_eq!(level(r#"{"schema":1}"#), Ok(()));
        assert_eq!(level(r#"{"min_api":1}"#), Ok(()));
        assert_eq!(level(r#"{"min_api":2}"#), Ok(()));
        assert_eq!(level(r#"{"min_api":3}"#), Err("This release needs a newer VioletOS (API level 3; this phone has 2)".into()));
        assert_eq!(level(r#"{"min_api":"3"}"#), Err("Invalid install policy".into()));
        assert!(parse_policy(protected.replace("messages", "account").as_bytes(), "checklist", &digest).is_err());

        assert!(guard_update(true, false, true).is_err());
        assert!(guard_update(true, true, false).is_err());
        assert!(guard_update(false, true, true).is_ok());
    }

    #[test]
    fn browsing_skips_bad_metadata_and_individual_unresolved_tags() {
        let digest = "a".repeat(64);
        let releases = format!(r#"[
            {{"tag_name":"bad-digest","assets":[{{"name":"app.elf","browser_download_url":"https://example.com/bad.elf","size":20,"digest":"not-a-digest"}}]}},
            {{"tag_name":"unresolved","assets":[{{"name":"app.elf","browser_download_url":"https://example.com/missing.elf","size":20,"digest":"sha256:{digest}"}}]}},
            {{"tag_name":"good","assets":[{{"name":"app.elf","browser_download_url":"https://example.com/good.elf","size":20,"digest":"sha256:{digest}"}}]}}
        ]"#);
        let assets = candidates(releases.as_bytes(), "app", TargetArch::Aarch64).unwrap();
        assert_eq!(assets.len(), 2);
        let versions = pin_versions("owner/app", assets.clone(), |tag| {
            if tag == "good" { Ok("b".repeat(40)) } else { Err("GitHub returned HTTP 503".into()) }
        }).unwrap();
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].tag, "good");
        assert!(pin_versions("owner/app", assets, |_| Err("GitHub returned HTTP 503".into()))
            .unwrap_err().contains("Could not verify any release tags"));
    }

    #[test]
    fn automatic_release_selection_reports_policy_failures_without_falling_back() {
        let digest = "a".repeat(64);
        let releases = format!(r#"[
            {{"tag_name":"v4","assets":[{{"name":"app-aarch64.vbdl","browser_download_url":"https://example.com/v4.vbdl","size":20,"digest":"sha256:{digest}"}},{{"name":"violet-install.json","browser_download_url":"https://example.com/v4.json","size":20,"digest":"sha256:{digest}"}}]}},
            {{"tag_name":"v3","assets":[{{"name":"app-aarch64.vbdl","browser_download_url":"https://example.com/v3.vbdl","size":20,"digest":"sha256:{digest}"}}]}},
            {{"tag_name":"v2","assets":[{{"name":"app-aarch64.vbdl","browser_download_url":"https://example.com/v2.vbdl","size":20,"digest":"sha256:{digest}"}}]}}
        ]"#);
        let prepare = |asset: &ReleaseAsset| {
            if asset.policy.is_some() {
                parse_policy(b"{ malformed", "app", &digest)
            } else { Ok(InstallPolicy::Replace) }
        };
        let choose = |updating, installed| select_release_asset(
            releases.as_bytes(), "app", TargetArch::Aarch64, updating, installed, prepare,
        );
        assert!(choose(false, None).unwrap_err().contains("Retry Install"));
        assert!(choose(true, Some("v2")).unwrap_err().contains("Retry Update"));
        // A transient outage must stop selection at the first candidate too.
        let mut attempted = Vec::new();
        let error = select_release_asset(releases.as_bytes(), "app", TargetArch::Aarch64,
            true, Some("v2"), |asset| { attempted.push(asset.tag.clone()); Err::<(), _>("HTTP 503".into()) }).unwrap_err();
        assert!(error.contains("HTTP 503") && error.contains("installed version kept"));
        assert_eq!(attempted, vec![Some("v4".into())]);
        assert!(choose(true, Some("v3")).unwrap_err().contains("installed version kept"));
        assert!(choose(true, Some("unknown")).is_err());
        assert!(choose(true, None).is_err());

        let bad_policy_digest = releases.replace(
            &format!(r#""browser_download_url":"https://example.com/v4.json","size":20,"digest":"sha256:{digest}""#),
            r#""browser_download_url":"https://example.com/v4.json","size":20,"digest":"sha256:invalid""#,
        );
        assert!(select_release_asset(bad_policy_digest.as_bytes(), "app", TargetArch::Aarch64,
            false, None, |_| Ok(())).unwrap_err().contains("Could not verify release"));

        // The valid fresh-only policy is an authorization denial, never a
        // malformed-candidate reason to select the previous replacement.
        let (selected, fresh_only) = select_release_asset(
            releases.as_bytes(), "app", TargetArch::Aarch64, true, Some("v2"), |_| Ok(true),
        ).unwrap().unwrap();
        assert_eq!(selected.tag.as_deref(), Some("v4"));
        assert!(guard_update(true, false, fresh_only).is_err());
    }

    #[test]
    fn receipts_and_guards_are_owned_and_pending_hides_stale_provenance() {
        for prefix in ['p', 'q', 'r'] {
            assert_eq!(receipt_name("checklist", prefix).unwrap(), format!("store.{prefix}-checklist"));
            assert_eq!(receipt_name("abcdefghijkl", prefix).unwrap().len(), 20);
            assert!(receipt_name("abcdefghijklm", prefix).is_none());
            assert!(receipt_name("../other", prefix).is_none());
            assert!(receipt_name("store", prefix).is_none());
        }
        assert!(receipt_name("checklist", '/').is_none());
        let unique = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos();
        let root = std::env::temp_dir().join(format!("store-receipt-{}-{unique}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let path = root.join(receipt_name("checklist", 'p').unwrap());
        let pending = root.join(receipt_name("checklist", 'q').unwrap());
        let guard = root.join(receipt_name("checklist", 'r').unwrap());
        let mut receipt = Receipt {
            updates: None,
            repo: "example/checklist".into(), version: "v1".into(), commit: Some("a".repeat(40)),
            digest: "b".repeat(64), bytes: 50, verified: true, fresh_only: true,
        };
        write_synced(&path, encode_receipt(&receipt).as_bytes()).unwrap();
        assert_eq!(read_receipt(&path), Some(receipt.clone()));
        write_synced(&guard, b"fresh-install-only\n").unwrap();
        write_synced(&path, b"install pending\n").unwrap();
        assert!(read_receipt(&path).is_none());
        assert!(present_or_uncertain(&guard));
        receipt.version = "v2".into();
        // Force a failed scratch write after the durable marker. It must never reveal the old receipt.
        fs::create_dir(&pending).unwrap();
        assert!(!commit_receipt(&path, &pending, &receipt));
        assert!(read_receipt(&path).is_none());
        assert!(present_or_uncertain(&guard));
        assert!(write_synced(&pending, b"fresh-install-only\n").is_err());
        fs::remove_dir(&pending).unwrap();
        assert!(commit_receipt(&path, &pending, &receipt));
        assert_eq!(read_receipt(&path), Some(receipt));
        assert!(present_or_uncertain(&guard));
        fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn receipt_round_trip_and_tamper_rejection() {
        let receipt = Receipt {
            updates: Some(Updates { source: "31/42".into(), latest: true, published: 123 }),
            repo: "example/checklist".into(),
            version: "v0.2".into(),
            commit: Some("a".repeat(40)),
            digest: "b".repeat(64),
            bytes: 50,
            verified: true,
            fresh_only: true,
        };
        let encoded = encode_receipt(&receipt);
        assert_eq!(decode_receipt(encoded.as_bytes()), Some(receipt));
        assert!(decode_receipt(encoded.replace(&"b".repeat(64), "bad").as_bytes()).is_none());
        assert!(decode_receipt(b"{}").is_none());
    }
}
