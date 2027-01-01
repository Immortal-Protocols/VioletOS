//! Violet Shield: personal details out of the records that leave the phone.
//!
//! The Sentinel (services/sentinel/mod.rs `queue`) sends each `violet-log-v1`
//! record (shield.rs `record_line`) to the paired Mac, which scores it and keeps
//! it in `shield-verdicts.jsonl`. The phone keeps no copy. While scrubbing is on
//! (the default; Settings › Phone Link, "Hide personal details") every line is
//! passed through [`line`] first:
//!
//! - **Paths** (`OPEN_R`, `OPEN_W`, `EXEC`): `/apps`, `/bin`, `/lib`, `/dev` and
//!   `/proc` are the system's and stay. Elsewhere the first component (and under
//!   `/data` the app's folder) stays and the rest becomes `~` and eight hex digits
//!   of a keyed hash, plus a short extension: `/data/notes/~1a2b3c4d.txt`. The key
//!   is random per boot and never leaves the phone, so the Mac can tell one file
//!   from another within a boot but cannot guess the names.
//! - **Hosts** (`SOCK_CONN`, `SOCK_TX`): reduced to the registrable domain
//!   ([`host`]); IPv4 addresses to their first two octets, private and link-local
//!   ones to `lan`, IPv6 ones to `ip6`. No key: the Mac reduces the flows its
//!   relay saw the same way to match them (ShieldWindows.swift `shieldReportedTarget`,
//!   tools/shield-trainer/windows.py `reported_target`).
//! - **System commands** (`SYS_CTL`): the verb stays, the arguments are dropped.
//! - **Everything else** the phone wrote itself; it and what stays above still go
//!   through [`redact`]: GitHub and AWS tokens, JWTs, pairing codes, email
//!   addresses, phone numbers and IPv4 addresses.
//!
//! Pure and allocation-only, so the host tests run it as it ships
//! (targets/qemu/test_shield_host.sh).
use alloc::string::String;

/// "raw" here means the owner chose to send records unscrubbed (for debugging).
/// No file, or anything else, means scrub. Under shield.rs `STATE_PREFIX`, so
/// apps cannot write it; only the runtime does, for Settings.
pub const RAW_FILE: &str = "/data/.shield-raw";

/// Whether a restart scrubs: yes unless Settings saved "raw".
pub fn scrub_at_boot(saved: Option<&[u8]>) -> bool {
    !saved.is_some_and(|d| d.trim_ascii() == b"raw")
}

/// One record line, scrubbed. A line that is not nine tab-separated fields is
/// redacted whole.
pub fn line(line: &str, key: &[u8; 16]) -> String {
    let mut f = line.splitn(9, '\t');
    let head: [&str; 7] = core::array::from_fn(|_| f.next().unwrap_or(""));
    let (Some(detail), Some(target)) = (f.next(), f.next()) else { return redact(line) };
    let (detail, target) = match head[4] {
        "OPEN_R" | "OPEN_W" | "EXEC" => (path(detail, key), redact(target)),
        "SOCK_CONN" => (reported_target(detail), reported_target(target)),
        "SOCK_TX" => (redact(detail), reported_target(target)),
        "SYS_CTL" => (command(detail), redact(target)),
        _ => (redact(detail), redact(target)),
    };
    let mut out = String::with_capacity(line.len());
    for h in head {
        out.push_str(h);
        out.push('\t');
    }
    out.push_str(&detail);
    out.push('\t');
    out.push_str(&target);
    out
}

/// A path with everything below its app's folder replaced by a keyed hash.
pub fn path(p: &str, key: &[u8; 16]) -> String {
    let Some(rest) = p.strip_prefix('/') else { return hidden("", p, key) };
    let root = rest.split('/').next().unwrap_or("");
    if matches!(root, "apps" | "bin" | "lib" | "dev" | "proc") {
        return redact(p);
    }
    let keep = if root == "data" { 2 } else { 1 };
    // The byte after the kept components' slash, if anything follows it.
    let mut cut = 0;
    for _ in 0..keep {
        match p[cut + 1..].find('/') {
            Some(i) => cut += 1 + i,
            None => return redact(p),
        }
    }
    hidden(&p[..=cut], &p[cut + 1..], key)
}

fn hidden(kept: &str, rest: &str, key: &[u8; 16]) -> String {
    let mut out = redact(kept);
    if rest.is_empty() {
        return out;
    }
    out.push('~');
    push_hex32(&mut out, siphash(key, rest.as_bytes()) as u32);
    let last = rest.rsplit('/').next().unwrap_or("");
    if let Some((stem, ext)) = last.rsplit_once('.') {
        if !stem.is_empty() && (1..=5).contains(&ext.len()) && ext.bytes().all(|b| b.is_ascii_alphanumeric()) {
            out.push('.');
            out.push_str(ext);
        }
    }
    out
}

/// `host:port` (or a bare host) as the phone reports it when scrubbing. The
/// same function twice gives the same answer, so the Mac can apply it to both
/// sides of a comparison.
pub fn reported_target(t: &str) -> String {
    let (h, port) = match t.rsplit_once(':') {
        Some((h, p)) if !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit())
            && (!h.contains(':') || h.starts_with('[') && h.ends_with(']')) => (h, Some(p)),
        _ => (t, None),
    };
    let mut out = host(h);
    if let Some(p) = port {
        out.push(':');
        out.push_str(p);
    }
    out
}

/// Second-level labels under which a registrable domain has three labels
/// (`example.co.uk`). An approximation of the public suffix list, which would
/// not fit the image.
const SECOND_LEVEL: [&str; 10] = ["co", "com", "net", "org", "ac", "gov", "edu", "ne", "or", "go"];

/// A host name reduced to its registrable domain, lowercased.
pub fn host(h: &str) -> String {
    let mut h = String::from(h);
    h.make_ascii_lowercase();
    if h.contains(':') {
        return String::from("ip6");
    }
    if let Some(q) = ipv4(&h) {
        let private = q[0] == 10 || (q[0] == 172 && (16..32).contains(&q[1])) || (q[0] == 192 && q[1] == 168)
            || (q[0] == 169 && q[1] == 254) || (q[0] == 100 && (64..128).contains(&q[1]));
        if q[0] == 127 || q == [0, 0, 0, 0] {
            return h;
        }
        if private {
            return String::from("lan");
        }
        return alloc::format!("{}.{}.0.0", q[0], q[1]);
    }
    if h.ends_with(".violet") {
        return h;
    }
    let labels: alloc::vec::Vec<&str> = h.split('.').collect();
    let n = labels.len();
    let keep = if n >= 3 && labels[n - 1].len() == 2 && SECOND_LEVEL.contains(&labels[n - 2]) { 3 } else { 2 };
    if n <= keep {
        return redact(&h);
    }
    redact(&labels[n - keep..].join("."))
}

fn ipv4(s: &str) -> Option<[u8; 4]> {
    let mut q = [0u8; 4];
    let mut parts = s.split('.');
    for b in &mut q {
        let p = parts.next()?;
        if p.is_empty() || p.len() > 3 || !p.bytes().all(|c| c.is_ascii_digit()) {
            return None;
        }
        *b = p.parse().ok()?;
    }
    parts.next().is_none().then_some(q)
}

/// A system command's verb without its arguments.
pub fn command(c: &str) -> String {
    let mut words = c.split(' ').filter(|w| !w.is_empty());
    let mut out = redact(words.next().unwrap_or(""));
    if words.next().is_some() {
        out.push_str(" [args]");
    }
    out
}

/// Secrets and contact details out of free text: each matching word becomes a
/// bracketed tag. Words are split at spaces, tabs and slashes; a phone number
/// may contain spaces.
pub fn redact(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = String::with_capacity(s.len());
    let mut i = 0;
    while i < b.len() {
        if matches!(b[i], b' ' | b'/' | b'\t') {
            out.push(b[i] as char);
            i += 1;
            continue;
        }
        if let Some((end, tag)) = number(b, i) {
            out.push_str(tag);
            i = end;
            continue;
        }
        let mut j = i;
        while j < b.len() && !matches!(b[j], b' ' | b'/' | b'\t') {
            j += 1;
        }
        out.push_str(word(&s[i..j]).unwrap_or(&s[i..j]));
        i = j;
    }
    out
}

/// A run of digits and phone separators from `i`: 9 or more digits are a number
/// (a dotted quad is an address). It must end the word it is in.
fn number(b: &[u8], i: usize) -> Option<(usize, &'static str)> {
    let (mut j, mut digits, mut end) = (i, 0, i);
    if b[i] == b'+' {
        j += 1;
    }
    while j < b.len() && (b[j].is_ascii_digit() || matches!(b[j], b'-' | b'.' | b'(' | b')' | b' ')) {
        if b[j].is_ascii_digit() {
            digits += 1;
            end = j + 1;
        }
        j += 1;
    }
    if digits == 0 || end < b.len() && !matches!(b[end], b' ' | b'/' | b'\t' | b',' | b';' | b')') {
        return None;
    }
    let run = core::str::from_utf8(&b[i..end]).ok()?;
    if ipv4(run).is_some() {
        return Some((end, "[ip]"));
    }
    (digits >= 9).then_some((end, "[number]"))
}

/// A secret or an address, as the tag that replaces the whole word.
fn word(w: &str) -> Option<&'static str> {
    const TOKENS: [&str; 6] = ["ghp_", "gho_", "ghu_", "ghs_", "ghr_", "github_pat_"];
    if w.contains("violet-agent:1?") {
        return Some("[pairing-code]");
    }
    if TOKENS.iter().any(|t| w.contains(t)) || run_after(w, "AKIA", |c| c.is_ascii_uppercase() || c.is_ascii_digit()) >= 12
        || run_after(w, "ASIA", |c| c.is_ascii_uppercase() || c.is_ascii_digit()) >= 12
        || run_after(w, "eyJ", |c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.')) >= 10 {
        return Some("[secret]");
    }
    if let Some((user, domain)) = w.split_once('@') {
        if !user.is_empty() && domain.split_once('.').is_some_and(|(a, z)| !a.is_empty() && !z.is_empty()) {
            return Some("[email]");
        }
    }
    None
}

/// The length of the run of `ok` bytes right after the first `prefix` in `w`.
fn run_after(w: &str, prefix: &str, ok: impl Fn(u8) -> bool) -> usize {
    w.find(prefix).map_or(0, |at| w.as_bytes()[at + prefix.len()..].iter().take_while(|&&c| ok(c)).count())
}

fn push_hex32(out: &mut String, v: u32) {
    for shift in (0..8).rev() {
        out.push(char::from(b"0123456789abcdef"[(v >> (shift * 4)) as usize & 15]));
    }
}

/// SipHash-2-4: a keyed hash, so names cannot be recovered without the key.
pub fn siphash(key: &[u8; 16], data: &[u8]) -> u64 {
    let k0 = u64::from_le_bytes(key[..8].try_into().unwrap());
    let k1 = u64::from_le_bytes(key[8..].try_into().unwrap());
    let mut v = [k0 ^ 0x736f6d6570736575, k1 ^ 0x646f72616e646f6d, k0 ^ 0x6c7967656e657261, k1 ^ 0x7465646279746573];
    fn round(v: &mut [u64; 4]) {
        v[0] = v[0].wrapping_add(v[1]); v[1] = v[1].rotate_left(13); v[1] ^= v[0]; v[0] = v[0].rotate_left(32);
        v[2] = v[2].wrapping_add(v[3]); v[3] = v[3].rotate_left(16); v[3] ^= v[2];
        v[0] = v[0].wrapping_add(v[3]); v[3] = v[3].rotate_left(21); v[3] ^= v[0];
        v[2] = v[2].wrapping_add(v[1]); v[1] = v[1].rotate_left(17); v[1] ^= v[2]; v[2] = v[2].rotate_left(32);
    }
    let compress = |v: &mut [u64; 4], m: u64| {
        v[3] ^= m;
        round(v);
        round(v);
        v[0] ^= m;
    };
    let mut chunks = data.chunks_exact(8);
    for c in &mut chunks {
        compress(&mut v, u64::from_le_bytes(c.try_into().unwrap()));
    }
    let mut last = [0u8; 8];
    last[..chunks.remainder().len()].copy_from_slice(chunks.remainder());
    last[7] = data.len() as u8;
    compress(&mut v, u64::from_le_bytes(last));
    v[2] ^= 0xff;
    for _ in 0..4 {
        round(&mut v);
    }
    v[0] ^ v[1] ^ v[2] ^ v[3]
}

#[cfg(test)]
mod tests {
    use super::*;
    use alloc::format;

    const KEY: [u8; 16] = [7; 16];

    fn rec(kind: &str, detail: &str, target: &str) -> String {
        format!("1200\t104\tnotes\t1a2b3c4d\t{kind}\t0\t3\t{detail}\t{target}")
    }

    fn fields(l: &str) -> (String, String) {
        let f: alloc::vec::Vec<&str> = l.split('\t').collect();
        assert_eq!(f.len(), 9, "{l:?}");
        assert_eq!(&f[..7], &["1200", "104", "notes", "1a2b3c4d", f[4], "0", "3"]);
        (f[7].into(), f[8].into())
    }

    #[test]
    fn siphash_matches_the_reference_vector() {
        // The paper's test vector: key 00..0f, message 00..0e.
        let key: [u8; 16] = core::array::from_fn(|i| i as u8);
        let msg: [u8; 15] = core::array::from_fn(|i| i as u8);
        assert_eq!(siphash(&key, &msg), 0xa129ca6149be45e5);
    }

    #[test]
    fn paths_keep_the_app_folder_and_hide_the_rest() {
        let (d, t) = fields(&line(&rec("OPEN_R", "/data/notes/Diary of Sam.txt", ""), &KEY));
        assert!(d.starts_with("/data/notes/~") && d.ends_with(".txt") && d.len() == "/data/notes/~12345678.txt".len(), "{d}");
        assert!(!d.contains("Sam") && t.is_empty());
        // Consistent within a boot, different under another key, different per file.
        assert_eq!(path("/data/notes/Diary of Sam.txt", &KEY), d);
        assert_ne!(path("/data/notes/Diary of Sam.txt", &[8; 16]), d);
        assert_ne!(path("/data/notes/Other.txt", &KEY), d);
        assert!(path("/tmp/photos/IMG_2041.jpeg", &KEY).starts_with("/tmp/~"));
        assert!(path("relative/name", &KEY).starts_with('~'));
        // The system's own folders, and an app's folder itself, stay as they are:
        // the Mac's tier-0 rule reads /bin, /lib and /apps/OWNER.
        for p in ["/apps/.agent-install", "/apps/photosync/main", "/bin/sh", "/lib/libc.so", "/dev/violet/sys", "/data/notes", "/data/.grants", "/tmp"] {
            assert_eq!(path(p, &KEY), p);
        }
        assert_eq!(fields(&line(&rec("EXEC", "/apps/notes/notes", ""), &KEY)).0, "/apps/notes/notes");
        assert_eq!(fields(&line(&rec("OPEN_W", "/bin/sh", ""), &KEY)).0, "/bin/sh");
        // No extension for a name without one, or a long one.
        assert!(!path("/data/a/README", &KEY).contains('.'));
        assert!(!path("/data/a/x.verylongext", &KEY).contains('.'));
        assert!(!path("/data/a/.hidden", &KEY).contains(".hidden"));
    }

    #[test]
    fn hosts_keep_the_registrable_domain() {
        let (d, t) = fields(&line(&rec("SOCK_CONN", "alice.dropbox.example.com:443", "alice.dropbox.example.com:443"), &KEY));
        assert_eq!((d.as_str(), t.as_str()), ("example.com:443", "example.com:443"));
        let (d, t) = fields(&line(&rec("SOCK_TX", "131136B", "drop.c2-exfil.test:4444"), &KEY));
        assert_eq!((d.as_str(), t.as_str()), ("131136B", "c2-exfil.test:4444"));
        assert_eq!(reported_target("News.BBC.co.uk:443"), "bbc.co.uk:443");
        assert_eq!(reported_target("bbc.co.uk"), "bbc.co.uk");
        assert_eq!(reported_target("example.com:443"), "example.com:443");
        assert_eq!(reported_target("sentinel.violet:7000"), "sentinel.violet:7000");
        assert_eq!(reported_target("time.violet"), "time.violet");
        assert_eq!(reported_target("localhost:80"), "localhost:80");
        assert_eq!(reported_target("74.125.250.129:19302"), "74.125.0.0:19302");
        for lan in ["192.168.1.20:8080", "10.0.0.5:22", "172.20.1.1:1", "169.254.3.3:5", "100.70.0.1:9"] {
            assert_eq!(reported_target(lan), format!("lan:{}", lan.rsplit_once(':').unwrap().1));
        }
        assert_eq!(reported_target("127.0.0.1:631"), "127.0.0.1:631");
        assert_eq!(reported_target("[fe80::1]:443"), "ip6:443");
        assert_eq!(reported_target("fe80::1"), "ip6");
        assert_eq!(reported_target(":443"), ":443");
        assert_eq!(reported_target(""), "");
        // The table the Mac's and the Python companion's copies are tested against.
        for l in include_str!("../../tools/shield-trainer/fixtures/reported_targets.tsv").lines().filter(|l| !l.starts_with('#')) {
            let (input, want) = l.split_once('\t').unwrap();
            assert_eq!(reported_target(input), want, "{input}");
            assert_eq!(reported_target(want), want, "{want}");
        }
        // The same function twice: the Mac reduces both sides of a comparison.
        for t in ["a.b.example.co.uk:1", "74.125.250.129:2", "lan:3", "192.168.0.1:4", "x.y.z:5", "ip6:6", "fe80::1:7"] {
            assert_eq!(reported_target(&reported_target(t)), reported_target(t), "{t}");
        }
    }

    #[test]
    fn system_commands_lose_their_arguments() {
        let (d, _) = fields(&line(&rec("SYS_CTL", "set wifi.psk hunter2 home-network", ""), &KEY));
        assert_eq!(d, "set [args]");
        assert_eq!(command("status"), "status");
        assert_eq!(command(""), "");
    }

    #[test]
    fn secrets_and_contact_details_are_redacted() {
        let cases = [
            ("token ghp_0123456789abcdefABCDEF0123456789abcd", "token [secret]"),
            ("Authorization=github_pat_11AAAAA", "[secret]"),
            ("key AKIAIOSFODNN7EXAMPLE end", "key [secret] end"),
            ("eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOiIxIn0.sig", "[secret]"),
            ("code violet-agent:1?r=x&k=AA&s=BB", "code [pairing-code]"),
            ("mail sam.doe@example.org now", "mail [email] now"),
            ("call +1 415 555 0100 today", "call [number] today"),
            ("call (415) 555-0100", "call [number]"),
            ("from 203.0.113.9 ok", "from [ip] ok"),
        ];
        for (raw, want) in cases {
            assert_eq!(redact(raw), want, "{raw:?}");
        }
        // What the phone writes itself is left as it is.
        for text in ["shield 7 for 30s", "status -1", "warn 397 margin 12", "0x40001000 len=4096", "would-quarantine 8", "131136B", "v1.2.3", "a@b"] {
            assert_eq!(redact(text), text);
        }
        // Inside a path that stays, too.
        assert_eq!(path("/data/sam@example.org/x", &KEY).split('~').next().unwrap(), "/data/[email]/");
    }

    #[test]
    fn other_records_keep_their_shape() {
        for (kind, detail) in [("SCORE", "warn 397 margin 12"), ("QUARANTINED", "shield 7 for 30s"), ("EXIT", "status 0"), ("MEM_WX", "0x1000 len=4096")] {
            let l = rec(kind, detail, "");
            assert_eq!(line(&l, &KEY), l);
        }
        // Not nine fields: redacted whole, never passed through unchanged with a secret in it.
        assert_eq!(line("odd line ghp_abc", &KEY), "odd line [secret]");
        // A tab or newline cannot appear in a field (record_line replaces them), and none is added.
        let l = line(&rec("OPEN_R", "/data/notes/a b.txt", ""), &KEY);
        assert_eq!(l.matches('\t').count(), 8);
        assert!(!l.contains('\n'));
    }

    #[test]
    fn the_switch_defaults_to_scrubbing() {
        assert!(scrub_at_boot(None));
        assert!(scrub_at_boot(Some(b"")));
        assert!(scrub_at_boot(Some(b"scrub\n")));
        assert!(!scrub_at_boot(Some(b"raw\n")));
    }
}
