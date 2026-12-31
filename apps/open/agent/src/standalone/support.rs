//! Check support preinstalled by the factory or OS updater. No network path.
//! The signed image selects a pinned version from shared persistent storage.
use serde_json::Value;
use std::{fs::File, io::Read};
const MANIFEST: &str = "/etc/agent-support.json";
const ROLES: &[&str] = &["violet-auth", "agent-zoey", "native-tools", "violet-sdk", "os-inputs"];

fn digest(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}
fn matching(row: &Value, reply: &str) -> bool {
    let mut fields = reply.split_whitespace();
    let Some("ok") = fields.next() else { return false };
    let Some(pin) = fields.next() else { return false };
    fields.next().is_none() && digest(pin) && (row["metadata_sha256"].as_str() == Some(pin)
        || row["compatible_metadata_sha256"].as_array().is_some_and(|xs| xs.iter().any(|x| x.as_str()==Some(pin))))
}
fn check(bytes: &[u8], role: &str, query: impl FnOnce(&str) -> String) -> Result<(), &'static str> {
    if !ROLES.contains(&role) { return Err("Unknown system support role.") }
    let value: Value = serde_json::from_slice(bytes).map_err(|_| "Invalid system support manifest.")?;
    if value["schema"].as_u64() != Some(1) { return Err("Unsupported system support manifest.") }
    let rows = value["packages"].as_array().ok_or("Missing system support packages.")?;
    let mut found = rows.iter().filter(|p| p["name"].as_str() == Some(role));
    let row = found.next().ok_or("System support role is absent.")?;
    if found.next().is_some() || !row["metadata_sha256"].as_str().is_some_and(digest) {
        return Err("Invalid system support identity.");
    }
    if matching(row, &query(&format!("support-package {role}"))) { Ok(()) }
    else {
        Err(match role {
            "violet-auth" => "Install the matching Violet sign-in browser.",
            "agent-zoey" => "Install the matching Violet voice pack.",
            _ => "Install the matching Violet support package.",
        })
    }
}
pub(super) fn ensure(role: &str) -> Result<(), &'static str> {
    let mut file = match File::open(MANIFEST) {
        Ok(file) => file,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()), // older developer images
        Err(_) => return Err("System support manifest is unavailable."),
    };
    let mut bytes = Vec::new();
    file.by_ref().take((128 << 10) + 1).read_to_end(&mut bytes).map_err(|_| "System support manifest is unavailable.")?;
    if bytes.len() > 128 << 10 { return Err("System support manifest is too large.") }
    check(&bytes, role, violet::sys)
}
#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    #[test]
    fn an_offline_preinstalled_package_is_used_without_writes_or_fetching() {
        let pin="ab".repeat(32);
        let bytes=json!({"schema":1,"packages":[{"name":"agent-zoey","metadata_sha256":pin}]}).to_string();
        assert!(check(bytes.as_bytes(),"agent-zoey",|cmd| {
            assert_eq!(cmd,"support-package agent-zoey"); format!("ok {pin}")
        }).is_ok());
        assert!(check(bytes.as_bytes(),"agent-zoey",|_|"error bundle not installed".into()).is_err());
        assert!(check(bytes.as_bytes(),"agent-zoey",|_|format!("ok {}","cd".repeat(32))).is_err());
    }
    #[test]
    fn offline_setup_errors_identify_the_required_package() {
        for (role, expected) in [
            ("violet-auth", "Install the matching Violet sign-in browser."),
            ("agent-zoey", "Install the matching Violet voice pack."),
        ] {
            let manifest = json!({"schema":1,"packages":[{"name":role,"metadata_sha256":"ab".repeat(32)}]}).to_string();
            for reply in ["error bundle not installed".to_owned(), format!("ok {}", "cd".repeat(32))] {
                assert_eq!(check(manifest.as_bytes(), role, |_| reply), Err(expected));
            }
            assert_eq!(check(b"{}", role, |_| unreachable!()), Err("Unsupported system support manifest."));
        }
    }
    #[test]
    fn only_reviewed_legacy_support_is_compatible() {
        let pin="ab".repeat(32);let old="cd".repeat(32);
        let row=json!({"metadata_sha256":pin,"compatible_metadata_sha256":[old]});
        assert!(matching(&row,&format!("ok {old}")));
        assert!(!matching(&row,&format!("ok {}","ef".repeat(32))));
        assert!(!matching(&row,&format!("ok {old} unexpected")));
    }
}
