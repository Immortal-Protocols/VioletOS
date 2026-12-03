//! Only the signed Agent reads the station-provisioned secret.
use ring::hmac;
use serde_json::Value;

fn hex(s: &str, len: usize) -> bool {
    s.len() == len && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

fn credential() -> Option<(String, String)> {
    let key = std::fs::read_to_string("/data/.publish-key").ok()?;
    let (workspace, secret) = key.split_once('.')?;
    (hex(workspace, 32) && hex(secret, 32)).then(|| (workspace.into(), secret.into()))
}

pub fn workspace() -> Option<String> {
    credential().map(|(workspace, _)| workspace)
}

pub fn proof(request: &Value) -> Option<String> {
    let (workspace, secret) = credential()?;
    if request["workspace"].as_str()? != workspace { return None; }
    let operation = request["operation"].as_str()?;
    let hash = request["hash"].as_str()?;
    let challenge = request["challenge"].as_str()?;
    let mut parts = challenge.split('.');
    let stamp = parts.next()?;
    if !matches!(operation, "usage" | "publish") || !hex(hash, 64) ||
        stamp.len() != 13 || !stamp.bytes().all(|b| b.is_ascii_digit()) ||
        !hex(parts.next()?, 32) || !hex(parts.next()?, 64) || parts.next().is_some() { return None; }
    let message = serde_json::to_vec(&["violet-phone-v2", &workspace, operation, hash, challenge]).ok()?;
    let key = hmac::Key::new(hmac::HMAC_SHA256, secret.as_bytes());
    Some(super::secure::hex(hmac::sign(&key, &message).as_ref()))
}
