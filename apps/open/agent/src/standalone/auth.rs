//! Sign in with ChatGPT for a locally running client. Only the browser sees
//! the login page. No passwords, account cookies, or Mac credentials here.
use super::Result;
use crate::secure::{b64url, hex, random, sha256, unb64url, unpercent};
use ring::signature;
use serde_json::{json, Value};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::TcpListener,
    sync::{atomic::{AtomicBool, Ordering}, Mutex},
    time::{Duration, Instant},
};
use violet::{http, time::now_utc};

static SESSION_WRITE: Mutex<()> = Mutex::new(());

const ISSUER: &str = "https://auth.openai.com";
const RESOURCE: &str = "https://api.openai.com/v1";
const TOKEN: &str = "https://auth.openai.com/api/accounts/oauth/token";
const CALLBACK: &str = "http://127.0.0.1:1001/auth/callback";
const HOST_ID: &str = "/data/agent.openai-host";
const SESSION: &str = "/data/agent.openai-session";
const INVALID: &str = "Couldn’t verify your OpenAI sign-in.";
const CLOCK: &str = "Couldn’t confirm the sign-in time. Connect to Wi-Fi and retry.";
const STORAGE: &str = "Couldn’t save the connection on this phone.";
const NETWORK: &str = "Can’t reach OpenAI. Check Wi-Fi and the clock.";
const PLAN: &str = "Allow ChatGPT plan usage to chat here.";
const RECONNECT: &str = "Please sign in again to reconnect.";

pub fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key]
        .as_str()
        .filter(|s| !s.is_empty() && !s.chars().any(char::is_control))
        .ok_or(INVALID)
}
pub(super) fn form(items: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (key, value) in items {
        if !out.is_empty() {
            out.push('&');
        }
        out.push_str(key);
        out.push('=');
        for byte in value.bytes() {
            if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
                out.push(byte as char);
            } else {
                out.push_str(&format!("%{byte:02X}"));
            }
        }
    }
    out
}
fn save(path: &str, data: &[u8]) -> Result<()> {
    let tmp = format!("{path}.next");
    let write = || -> std::io::Result<()> {
        let mut f = fs::File::create(&tmp)?;
        f.write_all(data)?;
        f.sync_all()?;
        drop(f);
        fs::rename(&tmp, path)?;
        fs::File::open(path)?.sync_all()
    };
    if write().is_err() {
        let _ = fs::remove_file(tmp);
        return Err(STORAGE);
    }
    Ok(())
}
fn host_id() -> Result<String> {
    match fs::read_to_string(HOST_ID) {
        Ok(s) if s.starts_with("urn:uuid:") && s.len() == 45 => return Ok(s),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
        _ => return Err(STORAGE),
    }
    let mut bytes = random::<16>();
    bytes[6] = (bytes[6] & 15) | 64;
    bytes[8] = (bytes[8] & 63) | 128;
    let h = hex(&bytes);
    let s = format!(
        "urn:uuid:{}-{}-{}-{}-{}",
        &h[..8],
        &h[8..12],
        &h[12..16],
        &h[16..20],
        &h[20..]
    );
    save(HOST_ID, s.as_bytes())?;
    Ok(s)
}

struct Attempt {
    state: String,
    nonce: String,
    verifier: String,
}
impl Attempt {
    fn new() -> Self {
        Self {
            state: b64url(&random::<32>()),
            nonce: b64url(&random::<32>()),
            verifier: b64url(&random::<32>()),
        }
    }
    fn url(&self, host: &str, client: Option<&str>) -> String {
        let challenge = b64url(&sha256(&[self.verifier.as_bytes()]));
        let mut fields = vec![
            ("client_id", client.unwrap_or("dynamic_agent_client")),
            ("ext_agent_host_id", host),
            ("response_type", "code"),
            ("redirect_uri", CALLBACK),
            ("resource", RESOURCE),
            (
                "scope",
                "openid profile email offline_access resource.invoke chatgpt.tokens.use.direct",
            ),
            ("state", &self.state),
            ("nonce", &self.nonce),
            ("code_challenge_method", "S256"),
            ("code_challenge", &challenge),
        ];
        if client.is_none() {
            fields.push(("agent_name_hint", "Violet Agent"));
        }
        format!("{ISSUER}/api/accounts/authorize?{}", form(&fields))
    }

    fn callback(&self, path: &str, registered: Option<&str>) -> Result<(String, String)> {
        let query = path.strip_prefix("/auth/callback?").ok_or(INVALID)?;
        let mut params = std::collections::HashMap::new();
        for pair in query.split('&') {
            let (k, v) = pair.split_once('=').ok_or(INVALID)?;
            if params
                .insert(unpercent(k), unpercent(&v.replace('+', " ")))
                .is_some()
            {
                return Err(INVALID);
            }
        }
        if params.get("state") != Some(&self.state)
            || params.get("iss").is_some_and(|s| s != ISSUER)
        {
            return Err(INVALID);
        }
        if params.contains_key("error") {
            return Err("Sign-in was declined.");
        }
        let id = params
            .remove("client_id")
            .or_else(|| registered.map(str::to_owned))
            .ok_or(INVALID)?;
        if id.is_empty() || id == "dynamic_agent_client" || registered.is_some_and(|old| old != id)
        {
            return Err(INVALID);
        }
        let code = params
            .remove("code")
            .filter(|s| !s.is_empty())
            .ok_or(INVALID)?;
        Ok((id, code))
    }
}

fn verify_id(jwt: &str, jwks: &Value, client: &str, nonce: &str, now: i64) -> Result<Value> {
    let (signed, sig) = jwt.rsplit_once('.').ok_or(INVALID)?;
    let (header, claims) = signed.split_once('.').ok_or(INVALID)?;
    let decode = |s: &str| unb64url(s).filter(|b| b64url(b) == s).ok_or(INVALID);
    let header: Value = serde_json::from_slice(&decode(header)?).map_err(|_| INVALID)?;
    let kid = field(&header, "kid")?;
    if header["alg"] != "RS256" || header.get("crit").is_some() {
        return Err(INVALID);
    }
    let key = jwks["keys"]
        .as_array()
        .and_then(|keys| {
            keys.iter().find(|k| {
                k["kid"] == kid
                    && k["kty"] == "RSA"
                    && (k["use"].is_null() || k["use"] == "sig")
                    && (k["alg"].is_null() || k["alg"] == "RS256")
            })
        })
        .ok_or(INVALID)?;
    let rsa = signature::RsaPublicKeyComponents {
        n: decode(field(key, "n")?)?,
        e: decode(field(key, "e")?)?,
    };
    rsa.verify(
        &signature::RSA_PKCS1_2048_8192_SHA256,
        signed.as_bytes(),
        &decode(sig)?,
    )
    .map_err(|_| INVALID)?;
    let c: Value = serde_json::from_slice(&decode(claims)?).map_err(|_| INVALID)?;
    check_claims(&c, client, nonce, now)?;
    Ok(c)
}

fn check_claims(c: &Value, client: &str, nonce: &str, now: i64) -> Result<()> {
    if c["exp"].as_i64().unwrap_or(0) <= now
        || c["nbf"].as_i64().is_some_and(|t| t > now)
        || c["iat"].as_i64().is_none_or(|t| t > now + 60)
    {
        return Err("Sign-in time is invalid or expired. Try again.");
    }
    if c["iss"] != ISSUER || c["nonce"] != nonce {
        return Err("OpenAI’s response didn’t match this sign-in.");
    }
    if !(c["aud"] == client
        || c["aud"]
            .as_array()
            .is_some_and(|a| a.iter().any(|s| s == client) && (a.len() == 1 || c["azp"] == client)))
        || (!c["azp"].is_null() && c["azp"] != client)
    {
        return Err("OpenAI returned a different agent ID.");
    }
    field(c, "sub")?;
    Ok(())
}

// Only use the fresh HTTPS token POST response for this time sample. The
// device may still be counting from the build timestamp, and JWKS can be cached.
fn issuer_clock(response: &http::Response) -> Option<(i64, Instant)> {
    let mut dates = response
        .headers
        .iter()
        .filter(|(k, _)| k.eq_ignore_ascii_case("date"));
    let date = httpdate::parse_http_date(&dates.next()?.1).ok()?;
    if dates.next().is_some() {
        return None;
    }
    let seconds = date.duration_since(std::time::UNIX_EPOCH).ok()?.as_secs();
    Some((seconds.try_into().ok()?, Instant::now()))
}

fn verification_time(sample: Option<(i64, Instant)>, synced: Option<i64>) -> Result<i64> {
    match sample {
        Some((utc, received)) => Ok(utc + received.elapsed().as_secs() as i64),
        None => synced.ok_or(CLOCK),
    }
}

fn get_token(fields: &[(&str, &str)]) -> Result<(Value, Option<(i64, Instant)>)> {
    let r = http::request_with_limit(
        "POST",
        TOKEN,
        &[("Content-Type", "application/x-www-form-urlencoded")],
        form(fields).as_bytes(),
        65536,
    )
    .map_err(|_| NETWORK)?;
    if r.status != 200 {
        return Err(match r.status {
            400 | 401 | 403 => RECONNECT,
            _ => NETWORK,
        });
    }
    Ok((
        serde_json::from_slice(&r.body).map_err(|_| INVALID)?,
        issuer_clock(&r),
    ))
}
fn granted(token: &Value) -> bool {
    let mut scopes = token["scope"]
        .as_str()
        .unwrap_or("")
        .split_ascii_whitespace();
    scopes.clone().any(|s| s == "chatgpt.tokens.use.direct")
        && scopes.any(|s| s == "resource.invoke")
}
fn store_token(token: &Value, registration: Value) -> Result<String> {
    let _write = SESSION_WRITE.lock().map_err(|_| STORAGE)?;
    store_token_unlocked(token, registration)
}
fn store_token_unlocked(token: &Value, mut registration: Value) -> Result<String> {
    if !granted(token) {
        return Err(PLAN);
    }
    let access = field(token, "access_token")?;
    let ttl = token["expires_in"]
        .as_i64()
        .filter(|t| *t > 0 && *t < 31536000)
        .ok_or(INVALID)?;
    registration["scope"] = token["scope"].clone();
    registration["access"] = json!(access);
    registration["expires"] = json!(now_utc() + ttl);
    if !token["refresh_token"].is_null() {
        registration["refresh"] = json!(field(token, "refresh_token")?);
    }
    field(&registration, "refresh")?;
    save(SESSION, registration.to_string().as_bytes())?;
    Ok(access.to_owned())
}
fn load() -> Result<Value> {
    serde_json::from_slice(&fs::read(SESSION).map_err(|_| RECONNECT)?).map_err(|_| RECONNECT)
}
pub fn account() -> Option<String> {
    let session = load().ok()?;
    field(&session, "refresh").ok()?;
    Some(
        session["email"]
            .as_str()
            .unwrap_or("ChatGPT connected")
            .to_owned(),
    )
}
/// Hash only the verified issuer/subject identity; never use email, client ID,
/// a bearer token or an unverified browser value to choose conversation state.
fn scope_of(session: &Value) -> Option<String> {
    field(session, "refresh").ok()?;
    let sub = field(session, "sub").ok().filter(|s| s.len() <= 4096)?;
    Some(hex(&sha256(&[ISSUER.as_bytes(), b"\0", sub.as_bytes()])))
}
pub(super) fn conversation_scope() -> Option<String> { scope_of(&load().ok()?) }
/// Serialize final transcript commit with sign-in, refresh and disconnect writes.
pub(super) fn with_conversation_scope<T>(expected: &str, run: impl FnOnce() -> Result<T>) -> Result<T> {
    let _write = SESSION_WRITE.lock().map_err(|_| STORAGE)?;
    if conversation_scope().as_deref() != Some(expected) { return Err("ChatGPT account changed. Reopen Agent."); }
    run()
}
pub fn access() -> Result<String> {
    access_with(|fields| get_token(fields).map(|(token, _)| token))
}
pub(super) fn access_controlled(control: &dyn http::RequestControl) -> Result<String> {
    control.remaining().map_err(|_| NETWORK)?;
    access_with(|fields| {
        let (status, reader) = http::stream_controlled(
            "POST", TOKEN, &[("Content-Type", "application/x-www-form-urlencoded")],
            form(fields).as_bytes(), control,
        ).map_err(|_| NETWORK)?;
        if status != 200 { return Err(if matches!(status, 400 | 401 | 403) { RECONNECT } else { NETWORK }); }
        let mut body = Vec::new();
        reader.take(65537).read_to_end(&mut body).map_err(|_| NETWORK)?;
        control.remaining().map_err(|_| NETWORK)?;
        if body.len() > 65536 { return Err(INVALID); }
        serde_json::from_slice(&body).map_err(|_| INVALID)
    })
}
fn unchanged_session(original: &Value, current: &Value) -> Result<()> {
    if original == current { Ok(()) } else { Err(RECONNECT) }
}
fn access_with(mut refresh: impl FnMut(&[(&str, &str)]) -> Result<Value>) -> Result<String> {
    let v = load()?;
    if v["expires"].as_i64().unwrap_or(0) > now_utc() + 120 {
        return Ok(field(&v, "access")?.to_owned());
    }
    let mut token = refresh(&[
        ("grant_type", "refresh_token"),
        ("client_id", field(&v, "client")?),
        ("refresh_token", field(&v, "refresh")?),
        ("resource", RESOURCE),
    ])?;
    if token.get("scope").is_none() { token["scope"] = v["scope"].clone(); }
    // A refresh finishing after sign-out/reconnection must never recreate the old session.
    let _write = SESSION_WRITE.lock().map_err(|_| STORAGE)?;
    unchanged_session(&v, &load()?)?;
    store_token_unlocked(&token, v)
}
pub fn disconnect() -> Result<()> {
    let old = {
        let _write = SESSION_WRITE.lock().map_err(|_| STORAGE)?;
        let old = load()?;
        save(
            SESSION,
            json!({"client":old["client"],"sub":old["sub"]})
                .to_string()
                .as_bytes(),
        )?;
        old
    };
    let body = form(&[
        ("client_id", field(&old, "client")?),
        ("token", field(&old, "refresh")?),
        ("token_type_hint", "refresh_token"),
    ]);
    let result = http::request_with_limit(
        "POST",
        "https://auth.openai.com/api/accounts/oauth/revoke",
        &[("Content-Type", "application/x-www-form-urlencoded")],
        body.as_bytes(),
        16384,
    );
    if matches!(result,Ok(r) if r.status==200) {
        Ok(())
    } else {
        Err("Signed out here. Check access in ChatGPT settings.")
    }
}

fn receive(socket: TcpListener, url: &str, cancel: &AtomicBool) -> Result<String> {
    socket.set_nonblocking(true).map_err(|_| INVALID)?;
    let start = Instant::now();
    let mut offered = false;
    // The cold browser load can take three minutes on the trial image.
    while start.elapsed() < Duration::from_secs(600) {
        if cancel.load(Ordering::Acquire) {
            return Err("Sign-in cancelled.");
        }
        let (mut conn, _) = match socket.accept() {
            Ok(pair) => pair,
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                std::thread::sleep(Duration::from_millis(80));
                continue;
            }
            _ => return Err(INVALID),
        };
        conn.set_nonblocking(false).map_err(|_| INVALID)?;
        let _ = conn.set_read_timeout(Some(Duration::from_secs(3)));
        let _ = conn.set_write_timeout(Some(Duration::from_secs(3)));
        let mut input = BufReader::new((&conn).take(16384));
        let mut request = String::new();
        if input.read_line(&mut request).is_err() {
            continue;
        }
        let Some(path) = request
            .strip_prefix("GET ")
            .and_then(|r| r.split_once(" HTTP/1.").map(|x| x.0))
        else {
            continue;
        };
        let mut host = false;
        let mut line = String::new();
        loop {
            line.clear();
            if input.read_line(&mut line).unwrap_or(0) == 0 {
                host = false;
                break;
            }
            if line == "\r\n" {
                break;
            }
            if line
                .split_once(':')
                .is_some_and(|(k, _)| k.eq_ignore_ascii_case("Host"))
            {
                if host || !line.trim_end().eq_ignore_ascii_case("Host: 127.0.0.1:1001") {
                    host = false;
                    break;
                }
                host = true
            }
        }
        if !host {
            let _ = conn.write_all(
                b"HTTP/1.1 400 Bad Request\r\nConnection: close\r\nContent-Length: 0\r\n\r\n",
            );
            continue;
        }
        let done = path == "/cancel" || (offered && path.starts_with("/auth/callback?"));
        let status = if !offered && path == "/start" {
            offered = true;
            format!("302 Found\r\nLocation: {url}")
        } else if done {
            "200 OK".into()
        } else {
            "404 Not Found".into()
        };
        let body = if done { "Return to Violet Agent." } else { "" };
        let _=write!(conn,"HTTP/1.1 {status}\r\nCache-Control: no-store\r\nReferrer-Policy: no-referrer\r\nContent-Type: text/plain\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{body}",body.len());
        if done {
            return Ok(path.into());
        }
    }
    Err("Sign-in expired. Try again.")
}

pub fn login(cancel: &AtomicBool) -> Result<()> {
    super::support::ensure("violet-auth").map_err(|_| "Couldn’t prepare sign-in. Check Wi-Fi and retry.")?;
    if cancel.load(Ordering::Acquire) { return Err("Sign-in cancelled."); }
    let old = load().ok();
    let client = old.as_ref().and_then(|v| v["client"].as_str());
    let a = Attempt::new();
    let url = a.url(&host_id()?, client);
    let socket =
        TcpListener::bind("127.0.0.1:1001").map_err(|_| "Can’t start the sign-in window.")?;
    if !violet::sys("open /apps/violet-auth").starts_with("ok") {
        return Err("Install the matching Violet sign-in browser.");
    }
    let path = receive(socket, &url, cancel)?;
    // The unprivileged browser cannot open other apps. Bring the Agent
    // back here as soon as the browser has returned the callback.
    let _ = violet::sys("open /apps/agent");
    if path == "/cancel" {
        return Err("Sign-in cancelled.");
    }
    let (id, code) = a.callback(&path, client).map_err(|e| {
        if e == INVALID {
            "OpenAI didn’t return a matching sign-in code."
        } else {
            e
        }
    })?;
    if cancel.load(Ordering::Acquire) {
        return Err("Sign-in cancelled.");
    }
    let (token, sample) = get_token(&[
        ("grant_type", "authorization_code"),
        ("client_id", &id),
        ("code", &code),
        ("code_verifier", &a.verifier),
        ("redirect_uri", CALLBACK),
        ("resource", RESOURCE),
    ])?;
    let keys = http::request_with_limit(
        "GET",
        "https://auth.openai.com/.well-known/jwks.json",
        &[],
        &[],
        131072,
    )
    .map_err(|_| NETWORK)?;
    if keys.status != 200 {
        return Err(NETWORK);
    }
    let claims = verify_id(
        field(&token, "id_token").map_err(|_| "OpenAI didn’t return an ID token.")?,
        &serde_json::from_slice(&keys.body).map_err(|_| INVALID)?,
        &id,
        &a.nonce,
        verification_time(sample, violet::time::network_time().map(|_| now_utc()))?,
    )?;
    if old.as_ref().is_some_and(|v| v["sub"] != claims["sub"]) {
        return Err(INVALID);
    }
    if cancel.load(Ordering::Acquire) {
        return Err("Sign-in cancelled.");
    }
    store_token(
        &token,
        json!({"client":id,"sub":claims["sub"],"email":claims["email"],"id_token":token["id_token"]}),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn conversation_scope_uses_verified_subject_and_not_email_client_or_tokens() {
        let a = json!({"sub":"account-a","refresh":"fake-a","email":"one@example.invalid","client":"first"});
        let b = json!({"sub":"account-a","refresh":"fake-b","email":"two@example.invalid","client":"second"});
        assert_eq!(scope_of(&a), scope_of(&b));
        assert_ne!(scope_of(&a), scope_of(&json!({"sub":"account-b","refresh":"fake"})));
        assert!(scope_of(&json!({"sub":"account-a"})).is_none());
        assert!(scope_of(&json!({"refresh":"fake","email":"same@example.invalid"})).is_none());
    }
    #[test]
    fn late_refresh_cannot_restore_signed_out_or_replaced_session() {
        let old = json!({"client":"fake", "refresh":"old", "access":"fake"});
        assert!(unchanged_session(&old, &old).is_ok());
        assert!(unchanged_session(&old, &json!({"client":"fake"})).is_err());
        assert!(unchanged_session(&old, &json!({"client":"other", "refresh":"new"})).is_err());
        assert!(unchanged_session(&old, &json!({"client":"fake", "refresh":"rotated"})).is_err());
    }

    #[test]
    fn only_first_registration_sends_name_and_never_the_verifier() {
        let a = Attempt::new();
        let b = Attempt::new();
        assert_ne!(a.state, b.state);
        assert_ne!(a.nonce, b.nonce);
        assert_ne!(a.verifier, b.verifier);
        let url = a.url("urn:uuid:example", None);
        assert!(url.contains("client_id=dynamic_agent_client&"));
        assert!(url.contains("agent_name_hint=Violet%20Agent"));
        assert!(url.contains("redirect_uri=http%3A%2F%2F127.0.0.1%3A1001%2Fauth%2Fcallback"));
        assert!(url.contains("code_challenge_method=S256"));
        assert!(!url.contains(&a.verifier));
        let again = b.url("urn:uuid:example", Some("registered"));
        assert!(!again.contains("agent_name_hint"));
        assert!(again.contains("client_id=registered&ext_agent_host_id=urn%3Auuid%3Aexample"));
    }

    #[test]
    fn unsynced_handset_checks_time_against_fresh_token_response() {
        let mut response = http::Response {
            status: 200,
            headers: vec![("Date".into(), "Tue, 22 Dec 2026 06:10:14 GMT".into())],
            body: vec![],
        };
        let now = verification_time(issuer_clock(&response), None).unwrap();
        let claims = json!({"iss": ISSUER, "sub":"subject", "nonce":"abc", "aud":"client",
                            "iat":1797919814_i64, "exp":1797920114_i64});
        assert!(check_claims(&claims, "client", "abc", now - 5400).is_err());
        assert!(check_claims(&claims, "client", "abc", now).is_ok());
        assert!(check_claims(&claims, "client", "abc", now + 300).is_err());
        assert!(check_claims(&claims, "client", "wrong", now).is_err());
        assert!(check_claims(&claims, "other", "abc", now).is_err());
        response.headers.push(response.headers[0].clone());
        assert_eq!(verification_time(issuer_clock(&response), None), Err(CLOCK));
        response.headers.clear();
        assert_eq!(
            verification_time(issuer_clock(&response), Some(now)),
            Ok(now)
        );
        assert_eq!(verification_time(issuer_clock(&response), None), Err(CLOCK));
    }

    #[test]
    fn callback_binds_attempt_and_registration() {
        let a = Attempt::new();
        let path = format!("/auth/callback?state={}&code=a%2Bb", a.state);
        assert_eq!(a.callback(&path, None), Err(INVALID));
        assert_eq!(
            a.callback(&path, Some("saved")),
            Ok(("saved".into(), "a+b".into()))
        );
        let path = format!("{path}&client_id=issued");
        assert_eq!(a.callback(&path, None), Ok(("issued".into(), "a+b".into())));
        assert_eq!(a.callback(&path, Some("other")), Err(INVALID));
        assert_eq!(Attempt::new().callback(&path, None), Err(INVALID));
        for suffix in [
            "&iss=https%3A%2F%2Finvalid.example",
            "&state=another",
            "&co%64e=dup",
        ] {
            assert_eq!(a.callback(&format!("{path}{suffix}"), None), Err(INVALID));
        }
        assert_eq!(
            a.callback(&format!("{path}&error=access_denied"), None),
            Err("Sign-in was declined.")
        );
    }

    #[test]
    fn usage_requires_both_scopes_and_a_verified_identity() {
        assert!(!granted(&json!({"scope":"openid resource.invoke"})));
        assert!(!granted(
            &json!({"scope":"resource.invoke chatgpt.tokens.use.direct.extra"})
        ));
        assert!(granted(
            &json!({"scope":"chatgpt.tokens.use.direct resource.invoke"})
        ));
        let jwt = format!("{}.e30.AA", b64url(br#"{"alg":"RS256","kid":"fake"}"#));
        let jwks = json!({"keys":[{"kid":"fake","kty":"RSA","n":"AQ","e":"AQAB"}]});
        assert_eq!(verify_id(&jwt, &jwks, "client", "nonce", 1), Err(INVALID));
    }

    #[test]
    fn redirect_is_one_use_and_loopback_only() {
        let socket = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = socket.local_addr().unwrap();
        let worker = std::thread::spawn(move || {
            receive(
                socket,
                "https://auth.openai.com/example",
                &AtomicBool::new(false),
            )
        });
        let get = |host: &str, path: &str| {
            let mut client = std::net::TcpStream::connect(addr).unwrap();
            client
                .set_read_timeout(Some(Duration::from_secs(4)))
                .unwrap();
            write!(client, "GET {path} HTTP/1.1\r\nHost: {host}\r\n\r\n").unwrap();
            let mut result = String::new();
            client.read_to_string(&mut result).unwrap();
            result
        };
        let local = "127.0.0.1:1001";
        assert!(get("untrusted.example", "/start").starts_with("HTTP/1.1 400"));
        assert!(get(local, "/auth/callback?code=test").starts_with("HTTP/1.1 404"));
        assert!(get(local, "/start").contains("Location: https://auth.openai.com/example\r\n"));
        assert!(get(local, "/start").starts_with("HTTP/1.1 404"));
        assert!(get(local, "/cancel").starts_with("HTTP/1.1 200"));
        assert_eq!(worker.join().unwrap(), Ok("/cancel".to_owned()));
    }

    #[test]
    #[ignore = "Contacts public OpenAI endpoints without credentials"]
    fn public_endpoints() {
        let keys = http::request_with_limit(
            "GET",
            "https://auth.openai.com/.well-known/jwks.json",
            &[],
            &[],
            131072,
        )
        .unwrap();
        assert_eq!(keys.status, 200);
        let jwks: Value = serde_json::from_slice(&keys.body).unwrap();
        assert!(jwks["keys"]
            .as_array()
            .unwrap()
            .iter()
            .any(|k| k["kty"] == "RSA"));
        let (status, _) = http::post_stream(
            "https://api.openai.com/v1/responses",
            &[("Content-Type", "application/json")],
            b"{}",
        )
        .unwrap();
        assert_eq!(status, 401);
    }
}
