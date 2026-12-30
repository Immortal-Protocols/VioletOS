//! Install image-pinned support bundles through the normal sealed installer.
//! The signed initfs owns this manifest. No account material enters this path.
use crate::{bundle_install, secure};
use serde_json::Value;
use std::{
    fs::File,
    io::{self, Read},
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::Instant,
};

const MANIFEST: &str = "/etc/agent-support.json";
const MAX_MANIFEST: u64 = 128 << 10;
const ROLES: &[&str] = &["violet-auth", "agent-zoey", "native-tools", "os-inputs", "violet-sdk"];
static INSTALL: Mutex<()> = Mutex::new(());
static PREPARING: AtomicBool = AtomicBool::new(false);

type Result<T> = std::result::Result<T, String>;
type Download = (u16, Option<u64>, Box<dyn Read + Send>);

#[derive(Clone, Debug)]
struct Package {
    name: String,
    title: String,
    bytes: u64,
    sha256: String,
    metadata_sha256: String,
    compatible_metadata_sha256: Vec<String>,
    url: String,
}
impl Package {
    fn spec(&self) -> Result<bundle_install::Spec> {
        bundle_install::Spec::checked(
            &self.name, &self.title, "system-support", self.bytes, self.bytes, &self.sha256,
        )
    }
}
fn digest(value: &str) -> bool {
    value.len() == 64 && value.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn https(value: &str) -> bool {
    let Some(rest) = value.strip_prefix("https://") else { return false };
    let host = rest.split('/').next().unwrap_or("");
    !host.is_empty() && !host.contains(['@', '?', '#', '\\'])
        && !value.chars().any(|c| c.is_whitespace() || c.is_control() || c == '\\')
        && !value.contains('#') && value.len() <= 4096
}
fn parse(bytes: &[u8]) -> Result<Vec<Package>> {
    if bytes.len() > MAX_MANIFEST as usize { return Err("System support manifest is too large.".into()) }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "System support manifest is invalid.")?;
    if value["schema"].as_u64() != Some(1) { return Err("Unsupported system support manifest.".into()) }
    let rows = value["packages"].as_array().ok_or("Missing system support packages.")?;
    if rows.is_empty() || rows.len() > ROLES.len() { return Err("Invalid system support package count.".into()) }
    let mut packages: Vec<Package> = Vec::with_capacity(rows.len());
    for row in rows {
        let field = |key: &str| row[key].as_str().map(str::to_owned).ok_or("Invalid system support package.");
        let compatible_metadata_sha256 = match row.get("compatible_metadata_sha256") {
            None => Vec::new(),
            Some(value) => {
                let aliases = value.as_array().ok_or("Invalid system support compatibility pins.")?;
                let mut pins = Vec::with_capacity(aliases.len());
                for alias in aliases {
                    let pin = alias.as_str().ok_or("Invalid system support compatibility pin.")?;
                    if !digest(pin) || pins.iter().any(|previous| previous == pin) {
                        return Err("Invalid system support compatibility pin.".into());
                    }
                    pins.push(pin.to_owned());
                }
                pins
            }
        };
        let package = Package {
            name: field("name")?, title: field("title")?,
            bytes: row["bytes"].as_u64().ok_or("Invalid system support package length.")?,
            sha256: field("sha256")?, metadata_sha256: field("metadata_sha256")?,
            compatible_metadata_sha256, url: field("url")?,
        };
        if !ROLES.contains(&package.name.as_str()) || packages.iter().any(|p| p.name == package.name)
            || !digest(&package.metadata_sha256) || !https(&package.url)
        { return Err("Invalid system support identity or URL.".into()) }
        package.spec()?;
        packages.push(package);
    }
    Ok(packages)
}
fn manifest() -> Result<Option<Vec<Package>>> {
    let file = match File::open(MANIFEST) {
        Ok(file) => file,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(_) => return Err("Could not read system support manifest.".into()),
    };
    let mut bytes = Vec::new();
    file.take(MAX_MANIFEST + 1).read_to_end(&mut bytes)
        .map_err(|_| "Could not read system support manifest.")?;
    parse(&bytes).map(Some)
}
fn installed(package: &Package, query: &str) -> bool {
    let mut fields = query.split_whitespace();
    if fields.next() != Some("ok") { return false }
    let Some(pin) = fields.next() else { return false };
    fields.next().is_none() && (pin == package.metadata_sha256
        || package.compatible_metadata_sha256.iter().any(|compatible| compatible == pin))
}

/// This helper is also the host-test entry point. It uses the real Transfer.
fn install_stream(package: &Package, length: Option<u64>, reader: &mut dyn Read,
                  backend: &mut dyn bundle_install::Backend) -> Result<()> {
    if length.is_some_and(|n| n != package.bytes) {
        return Err("System support download length differs from its image pin.".into());
    }
    let spec = package.spec()?;
    let mut transfer = bundle_install::Transfer::new(spec, Instant::now());
    let mut full = bundle_install::format::Sha256::new();
    let mut metadata = bundle_install::format::Sha256::new();
    let mut prefix = 0;
    let mut chunk = vec![0u8; bundle_install::MAX_CHUNK];
    let mut offset = 0u64;
    let mut started = false;
    let result = (|| {
        while offset < package.bytes {
            let want = (package.bytes - offset).min(chunk.len() as u64) as usize;
            let bytes = &mut chunk[..want];
            reader.read_exact(bytes).map_err(|_| "System support download was interrupted.")?;
            if offset == 0 {
                let header = bundle_install::format::parse_header(bytes).map_err(str::to_owned)?;
                if !header.chunked() { return Err("System support needs a chunked bundle.".into()) }
                prefix = header.metadata_end().ok_or("System support metadata overflow.")? as u64;
            }
            full.update(bytes);
            if offset < prefix {
                metadata.update(&bytes[..(prefix - offset).min(want as u64) as usize]);
            }
            started = true;
            transfer.push(offset as u32, bytes, Instant::now(), backend)?;
            offset += want as u64;
        }
        let mut extra = [0u8; 1];
        loop {
            match reader.read(&mut extra) {
                Ok(0) => break,
                Ok(_) => return Err("System support download exceeds its image pin.".into()),
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(_) => return Err("System support download was interrupted.".into()),
            }
        }
        if secure::hex(&full.finish()) != package.sha256
            || secure::hex(&metadata.finish()) != package.metadata_sha256
        { return Err("System support download differs from its image pin.".into()) }
        Ok(())
    })();
    if let Err(error) = result {
        if started { transfer.abort(backend); }
        return Err(error);
    }
    transfer.finish(Instant::now(), backend).map(|_| ()).map_err(|(_, e)| e)
}
fn ensure_with(package: &Package, mut query: impl FnMut() -> String,
               fetch: impl FnOnce(&str) -> Result<Download>,
               backend: &mut dyn bundle_install::Backend) -> Result<()> {
    if installed(package, &query()) { return Ok(()) }
    let (status, length, mut reader) = fetch(&package.url)?;
    if status != 200 { return Err("System support download is unavailable.".into()) }
    install_stream(package, length, &mut *reader, backend)?;
    if !installed(package, &query()) { return Err("System support installation was not confirmed.".into()) }
    Ok(())
}

pub(super) fn ensure(name: &str) -> Result<()> {
    if !ROLES.contains(&name) { return Err("Unknown system support role.".into()) }
    // Legacy developer images retain their already-installed packages.
    let Some(packages) = manifest()? else { return Ok(()) };
    let package = packages.iter().find(|p| p.name == name).ok_or("System support role is absent.")?;
    if installed(package, &violet::sys(&format!("support-package {name}"))) { return Ok(()) }
    let _install = INSTALL.lock().map_err(|_| "System support installer is unavailable.")?;
    let _writer = crate::llm::writer_guard()?;
    let mut sys = |cmd: &str| violet::sys(cmd);
    let mut backend = crate::RuntimeBundle { stage: "/data/agent.bundle-chunk", sys: &mut sys };
    ensure_with(package, || violet::sys(&format!("support-package {name}")), |url| {
        violet::http::get_stream_follow(url,
            &[("Accept", "application/octet-stream"), ("User-Agent", "VioletOS")],
            &[("User-Agent", "VioletOS")], 5)
            .map_err(|_| "System support download could not connect.".into())
    }, &mut backend)
}

pub(super) fn prepare() {
    if PREPARING.swap(true, Ordering::AcqRel) { return }
    if std::thread::Builder::new().name("agent-support".into()).spawn(|| {
        match manifest() {
            Ok(Some(packages)) => for package in packages {
                if ensure(&package.name).is_err() {
                    println!("agent: system support {} unavailable", package.name);
                }
            },
            Ok(None) => (),
            Err(_) => println!("agent: system support manifest unavailable"),
        }
        PREPARING.store(false, Ordering::Release);
    }).is_err() { PREPARING.store(false, Ordering::Release); }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::RefCell, io::Cursor, rc::Rc};
    #[derive(Default)]
    struct State { staged: Vec<u8>, committed: Vec<u8>, pin: String, aborts: usize, max: usize }
    struct Backend(Rc<RefCell<State>>);
    impl bundle_install::Backend for Backend {
        fn push(&mut self, _: &bundle_install::Spec, offset: u32, data: &[u8]) -> Result<()> {
            let mut s = self.0.borrow_mut();
            assert_eq!(offset as usize, s.staged.len());
            s.max = s.max.max(data.len()); s.staged.extend_from_slice(data); Ok(())
        }
        fn finish(&mut self, spec: &bundle_install::Spec) -> Result<()> {
            let mut s = self.0.borrow_mut();
            assert_eq!(secure::hex(&secure::sha256(&[&s.staged])), spec.sha256);
            let end = bundle_install::format::parse_header(&s.staged).unwrap().metadata_end().unwrap() as usize;
            s.pin = secure::hex(&secure::sha256(&[&s.staged[..end]]));
            s.committed = std::mem::take(&mut s.staged); Ok(())
        }
        fn abort(&mut self, _: &bundle_install::Spec) {
            let mut s = self.0.borrow_mut(); s.staged.clear(); s.aborts += 1;
        }
    }
    fn fixture() -> (Package, Vec<u8>) {
        let content = vec![0x5a; 3 * bundle_install::MAX_CHUNK + 17];
        let data = bundle_install::format::encode_with("run", "caps:\n", &[("run", 0o755, &content)], true).unwrap();
        let prefix = bundle_install::format::parse_header(&data).unwrap().metadata_end().unwrap() as usize;
        (Package { name: "agent-zoey".into(), title: "Violet Voice".into(), bytes: data.len() as u64,
            sha256: secure::hex(&secure::sha256(&[&data])), metadata_sha256: secure::hex(&secure::sha256(&[&data[..prefix]])),
            compatible_metadata_sha256: Vec::new(),
            url: "https://downloads.tellviolet.com/support/voice.vbdl".into() }, data)
    }
    fn json(package: &Package) -> Value {
        serde_json::json!({"schema":1,"packages":[{"name":package.name,"title":package.title,"bytes":package.bytes,
            "sha256":package.sha256,"metadata_sha256":package.metadata_sha256,"url":package.url}]})
    }
    #[test]
    fn image_manifest_rejects_unknown_roles_duplicates_and_unsafe_urls() {
        let (package, _) = fixture();
        let valid = json(&package); assert_eq!(parse(&serde_json::to_vec(&valid).unwrap()).unwrap().len(), 1);
        for url in ["http://example.org/v.vbdl", "https://", "https://user@example.org/v", "https://example.org/\r\nX: y", "https://example.org/#fragment"] {
            let mut v = valid.clone(); v["packages"][0]["url"] = url.into();
            assert!(parse(&serde_json::to_vec(&v).unwrap()).is_err());
        }
        let mut v = valid.clone(); v["packages"][0]["name"] = "agent".into();
        assert!(parse(&serde_json::to_vec(&v).unwrap()).is_err());
        let mut v = valid.clone(); let duplicate = v["packages"][0].clone(); v["packages"].as_array_mut().unwrap().push(duplicate);
        assert!(parse(&serde_json::to_vec(&v).unwrap()).is_err());
    }
    #[test]
    fn exact_sealed_identity_does_not_download_or_install() {
        let (package, _) = fixture(); let state = Rc::new(RefCell::new(State::default()));
        ensure_with(&package, || format!("ok {}", package.metadata_sha256), |_| panic!("unexpected fetch"), &mut Backend(state.clone())).unwrap();
        assert!(state.borrow().committed.is_empty()); assert_eq!(state.borrow().aborts, 0);
    }
    #[test]
    fn only_explicit_compatible_metadata_skips_a_canonical_download() {
        let (package, data) = fixture();
        let alias = "a".repeat(64);
        let mut value = json(&package);
        value["packages"][0]["compatible_metadata_sha256"] = serde_json::json!([alias]);
        let package = parse(&serde_json::to_vec(&value).unwrap()).unwrap().remove(0);
        let state = Rc::new(RefCell::new(State { pin: alias, ..State::default() }));
        ensure_with(&package, || format!("ok {}", state.borrow().pin),
            |_| panic!("compatible package should stay installed"), &mut Backend(state.clone())).unwrap();
        assert!(state.borrow().committed.is_empty());
        state.borrow_mut().pin = "b".repeat(64);
        ensure_with(&package, || format!("ok {}", state.borrow().pin),
            |_| Ok((200, Some(data.len() as u64), Box::new(Cursor::new(data.clone())))), &mut Backend(state.clone())).unwrap();
        assert_eq!(state.borrow().committed, data);
        assert_eq!(state.borrow().pin, package.metadata_sha256);
    }
    #[test]
    fn compatibility_pins_are_optional_and_strict_sha256_values() {
        let (package, _) = fixture();
        assert!(parse(&serde_json::to_vec(&json(&package)).unwrap()).unwrap()[0].compatible_metadata_sha256.is_empty());
        for invalid in [serde_json::json!(null), serde_json::json!("*"), serde_json::json!([null]),
            serde_json::json!(["*"]), serde_json::json!(["a".repeat(63)]), serde_json::json!(["A".repeat(64)]),
            serde_json::json!(["a".repeat(64), "a".repeat(64)])] {
            let mut value = json(&package);
            value["packages"][0]["compatible_metadata_sha256"] = invalid;
            assert!(parse(&serde_json::to_vec(&value).unwrap()).is_err());
        }
    }
    #[test]
    fn same_name_with_a_different_identity_is_updated_with_bounded_chunks() {
        let (package, data) = fixture(); let state = Rc::new(RefCell::new(State { pin: "0".repeat(64), ..State::default() }));
        ensure_with(&package, || format!("ok {}", state.borrow().pin), |_| Ok((200, Some(data.len() as u64), Box::new(Cursor::new(data.clone())))), &mut Backend(state.clone())).unwrap();
        let s = state.borrow(); assert_eq!(s.committed, data); assert_eq!(s.pin, package.metadata_sha256);
        assert_eq!(s.max, bundle_install::MAX_CHUNK);
    }
    #[test]
    fn failed_fetch_leaves_prior_install_and_a_retry_can_finish() {
        let (package, data) = fixture();
        let state = Rc::new(RefCell::new(State { committed: b"old package".to_vec(), pin: "0".repeat(64), ..State::default() }));
        assert!(ensure_with(&package, || format!("ok {}", state.borrow().pin),
            |_| Ok((503, None, Box::new(Cursor::new(Vec::new())))), &mut Backend(state.clone())).is_err());
        assert_eq!(state.borrow().committed, b"old package");
        assert_eq!(state.borrow().aborts, 0);
        let mut partial = Cursor::new(data[..bundle_install::MAX_CHUNK + 3].to_vec());
        assert!(install_stream(&package, None, &mut partial, &mut Backend(state.clone())).is_err());
        assert_eq!(state.borrow().aborts, 1);
        assert_eq!(state.borrow().committed, b"old package");
        ensure_with(&package, || format!("ok {}", state.borrow().pin),
            |_| Ok((200, None, Box::new(Cursor::new(data.clone())))), &mut Backend(state.clone())).unwrap();
        assert_eq!(state.borrow().committed, data);
    }
    #[test]
    fn interruption_bad_length_and_bad_hash_never_publish() {
        let (package, data) = fixture();
        for kind in 0..5 {
            let state = Rc::new(RefCell::new(State { committed: b"previous".to_vec(), ..State::default() }));
            let mut raw = data.clone(); let mut p = package.clone(); let mut len = None;
            match kind {
                0 => raw.truncate(bundle_install::MAX_CHUNK + 7),
                1 => len = Some(package.bytes + 1),
                2 => { let last = raw.len() - 1; raw[last] ^= 1; },
                3 => p.metadata_sha256 = "0".repeat(64),
                _ => raw.push(0),
            }
            assert!(install_stream(&p, len, &mut Cursor::new(raw), &mut Backend(state.clone())).is_err());
            let s = state.borrow(); assert_eq!(s.committed, b"previous"); assert!(s.staged.is_empty());
            assert!(s.aborts > 0 || kind == 1);
        }
    }
}
