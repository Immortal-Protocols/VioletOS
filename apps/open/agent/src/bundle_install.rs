//! Stop-and-wait transfer into the runtime's existing bounded, verified bundle installer.
//! No payload is retained here. Successful progress means the runtime accepted that chunk;
//! only verified finish may publish a successful installed receipt.
use std::time::{Duration, Instant};

#[allow(dead_code, unexpected_cfgs)]
#[path = "../../../../runtime/open/bundle.rs"]
pub(crate) mod format;

pub const MAX_CHUNK: usize = 64 << 10;
pub const PROGRESS_RETRY: Duration = Duration::from_secs(2);
pub const IDLE_TIMEOUT: Duration = Duration::from_secs(60);
const APPROVAL_TIMEOUT: Duration = Duration::from_secs(120);
const APPROVAL_POLL: Duration = Duration::from_millis(500);

#[derive(Clone, Debug)]
pub struct Spec {
    pub name: String,
    pub title: String,
    pub request: String,
    pub size: u32,
    pub sha256: String,
}
impl Spec {
    pub fn checked(
        name: &str,
        title: &str,
        request: &str,
        size: u64,
        bytes: u64,
        sha256: &str,
    ) -> Result<Self, String> {
        if name.is_empty()
            || name.len() > 12
            || name == "agent"
            || name == "python"
            || !name
                .bytes()
                .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b"_-".contains(&b))
            || title.is_empty()
            || title.len() > 512
            || title.chars().any(char::is_control)
            || request.is_empty()
            || request.len() > 128
            || !request
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-".contains(&b))
            || size < format::HEADER_SIZE as u64
            || size > format::MAX_BUNDLE as u64
            || bytes != size
            || sha256.len() != 64
            || !sha256
                .bytes()
                .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
        {
            return Err("invalid bundle install metadata".into());
        }
        Ok(Self {
            name: name.into(),
            title: title.into(),
            request: request.into(),
            size: size as u32,
            sha256: sha256.into(),
        })
    }
    pub fn matches(&self, name: &str, request: &str) -> bool {
        self.name == name && self.request == request
    }
}

pub trait Backend {
    fn push(&mut self, spec: &Spec, offset: u32, data: &[u8]) -> Result<(), String>;
    fn finish(&mut self, spec: &Spec) -> Result<(), String>;
    fn abort(&mut self, spec: &Spec, reviewing: bool);
}

pub enum Finish { Committed, Pending }

pub struct Transfer {
    pub spec: Spec,
    next: u32,
    touched: Instant,
    reported: Instant,
    failed: bool,
    review_started: Option<Instant>,
}

impl Transfer {
    pub fn new(spec: Spec, now: Instant) -> Self {
        Self {
            spec,
            next: 0,
            touched: now,
            reported: now,
            failed: false,
            review_started: None,
        }
    }
    pub fn expired(&self, now: Instant) -> bool {
        match self.review_started {
            // Match the trusted installer's review lifetime. Retries never extend it.
            Some(start) => now.saturating_duration_since(start) >= APPROVAL_TIMEOUT,
            None => now.saturating_duration_since(self.touched) >= IDLE_TIMEOUT,
        }
    }
    pub fn reviewing(&self) -> bool {
        self.review_started.is_some()
    }
    pub fn review_due(&self, now: Instant) -> bool {
        self.reviewing() && now.saturating_duration_since(self.reported) >= APPROVAL_POLL
    }
    /// Reannounce durable progress if the peer stopped sending. A progress
    /// retry never extends the deadline, acknowledges new bytes or commits.
    pub fn progress_retry(&mut self, now: Instant) -> Option<u32> {
        if self.reviewing() || self.failed || self.expired(now) || now.saturating_duration_since(self.reported) < PROGRESS_RETRY {
            return None;
        }
        self.reported = now;
        Some(self.next)
    }
    pub fn push(
        &mut self,
        offset: u32,
        data: &[u8],
        now: Instant,
        backend: &mut dyn Backend,
    ) -> Result<u32, String> {
        let result = (|| {
            if self.failed || self.expired(now) {
                return Err("bundle transfer expired".into());
            }
            if offset != self.next || data.is_empty() || data.len() > MAX_CHUNK {
                return Err("bundle chunk out of order or oversized".into());
            }
            let next = offset
                .checked_add(data.len() as u32)
                .ok_or("bundle length overflow")?;
            if next > self.spec.size || (next != self.spec.size && data.len() % 512 != 0) {
                return Err("bundle chunk exceeds or misaligns transfer".into());
            }
            if offset == 0 {
                let header = format::parse_header(data).map_err(String::from)?;
                if header.total_size != self.spec.size {
                    return Err("bundle header size differs from offer".into());
                }
            }
            backend.push(&self.spec, offset, data)?;
            self.next = next;
            self.touched = now;
            self.reported = now;
            Ok(next)
        })();
        if result.is_err() {
            self.abort(backend);
        }
        result
    }
    /// Standalone installs have no Mac transfer loop to resume a pending review.
    pub fn finish(
        mut self,
        now: Instant,
        backend: &mut dyn Backend,
    ) -> Result<Spec, (Spec, String)> {
        match self.try_finish(now, backend) {
            Ok(Finish::Committed) => Ok(self.spec),
            Ok(Finish::Pending) => {
                self.abort(backend);
                Err((self.spec, "install approval pending".into()))
            }
            Err(why) => Err((self.spec, why)),
        }
    }
    pub fn try_finish(
        &mut self,
        now: Instant,
        backend: &mut dyn Backend,
    ) -> Result<Finish, String> {
        let result = if self.failed || self.expired(now) || self.next != self.spec.size {
            Err("bundle transfer is incomplete or expired".into())
        } else {
            backend.finish(&self.spec)
        };
        if let Err(why) = result {
            if why == "install approval pending" || (self.reviewing() && matches!(why.as_str(), "busy" | "not allowed")) {
                // Runtime retained the verified upload. Only retry the same finish,
                // never replay bytes or publish a receipt before Display approves.
                self.review_started.get_or_insert(now);
                self.reported = now;
                return Ok(Finish::Pending);
            }
            self.abort(backend);
            return Err(why);
        }
        Ok(Finish::Committed)
    }
    pub fn abort(&mut self, backend: &mut dyn Backend) {
        if !self.failed {
            backend.abort(&self.spec, self.reviewing());
            self.failed = true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Default)]
    struct Fake {
        bytes: Vec<u8>,
        committed: Vec<u8>,
        max_chunk: usize,
        fail_push: bool,
        fail_finish: bool,
        aborts: usize,
    }
    impl Backend for Fake {
        fn push(&mut self, _: &Spec, offset: u32, bytes: &[u8]) -> Result<(), String> {
            if self.fail_push {
                return Err("disk write failed".into());
            }
            assert_eq!(offset as usize, self.bytes.len());
            self.max_chunk = self.max_chunk.max(bytes.len());
            self.bytes.extend_from_slice(bytes);
            Ok(())
        }
        fn finish(&mut self, spec: &Spec) -> Result<(), String> {
            let hash = hash(&self.bytes);
            if self.fail_finish || hash != spec.sha256 {
                return Err("download changed".into());
            }
            self.committed = self.bytes.clone();
            Ok(())
        }
        fn abort(&mut self, _: &Spec, _: bool) {
            self.bytes.clear();
            self.aborts += 1;
        }
    }
    fn hash(data: &[u8]) -> String {
        let mut sha = format::Sha256::new();
        sha.update(data);
        sha.finish().iter().map(|b| format!("{b:02x}")).collect()
    }
    fn fixture(size: usize) -> (Vec<u8>, Spec) {
        let code = vec![0x5a; size];
        let raw = format::encode_with(
            "bin/game",
            "caps: audio-out\n",
            &[("bin/game", 0o755, &code)],
            true,
        )
        .unwrap();
        let hash = hash(&raw);
        let spec = Spec::checked(
            "game",
            "Game",
            "req-1",
            raw.len() as u64,
            raw.len() as u64,
            &hash,
        )
        .unwrap();
        (raw, spec)
    }
    #[test]
    fn more_than_old_limit_streams_bounded_with_exact_receipt() {
        let (raw, spec) = fixture((8 << 20) + 8192);
        let now = Instant::now();
        let mut transfer = Transfer::new(spec, now);
        let mut fake = Fake::default();
        for (i, chunk) in raw.chunks(14336).enumerate() {
            assert_eq!(
                transfer
                    .push((i * 14336) as u32, chunk, now, &mut fake)
                    .unwrap() as usize,
                ((i + 1) * 14336).min(raw.len())
            );
        }
        transfer.finish(now, &mut fake).unwrap();
        assert_eq!(fake.committed, raw);
        assert_eq!(fake.max_chunk, 14336);
    }
    #[test]
    fn failures_never_replace_prior_install() {
        for mode in 0..5 {
            let (raw, spec) = fixture(4096);
            let now = Instant::now();
            let mut transfer = Transfer::new(spec, now);
            let mut fake = Fake {
                committed: b"prior".to_vec(),
                ..Fake::default()
            };
            match mode {
                0 => {
                    assert!(transfer.push(512, &raw[..512], now, &mut fake).is_err());
                }
                1 => {
                    fake.fail_push = true;
                    assert!(transfer.push(0, &raw[..512], now, &mut fake).is_err());
                }
                2 => {
                    transfer.push(0, &raw[..512], now, &mut fake).unwrap();
                    assert!(transfer.finish(now, &mut fake).is_err());
                }
                3 => {
                    let mut changed = raw.clone();
                    *changed.last_mut().unwrap() ^= 1;
                    for (i, chunk) in changed.chunks(14336).enumerate() {
                        transfer
                            .push((i * 14336) as u32, chunk, now, &mut fake)
                            .unwrap();
                    }
                    assert!(transfer.finish(now, &mut fake).is_err());
                }
                _ => {
                    transfer.abort(&mut fake);
                    assert!(transfer.push(0, &raw[..512], now, &mut fake).is_err());
                }
            }
            assert_eq!(fake.committed, b"prior");
            assert_eq!(fake.aborts, 1);
        }
    }
    #[test]
    fn lost_ready_and_durable_ack_are_retried_without_extending_expiry() {
        let (raw, spec) = fixture(4096);
        let now = Instant::now();
        let mut transfer = Transfer::new(spec, now);
        let mut fake = Fake::default();
        assert_eq!(transfer.progress_retry(now + PROGRESS_RETRY / 2), None);
        // The initial ready packet was lost. Reannounce zero, without writing.
        assert_eq!(transfer.progress_retry(now + PROGRESS_RETRY), Some(0));
        assert_eq!(transfer.progress_retry(now + PROGRESS_RETRY), None);
        let received_at = now + PROGRESS_RETRY;
        transfer.push(0, &raw[..512], received_at, &mut fake).unwrap();
        // The only durable progress ACK was also lost. Reannounce its prefix.
        assert_eq!(transfer.progress_retry(received_at + PROGRESS_RETRY), Some(512));
        assert_eq!(fake.bytes, raw[..512]);
        assert!(fake.committed.is_empty());
        for n in 2..30 { let _ = transfer.progress_retry(received_at + PROGRESS_RETRY * n); }
        assert!(transfer.expired(received_at + IDLE_TIMEOUT));
        assert_eq!(transfer.progress_retry(received_at + IDLE_TIMEOUT), None);
        transfer.abort(&mut fake);
        assert_eq!(transfer.progress_retry(received_at + IDLE_TIMEOUT), None);
        assert_eq!(fake.aborts, 1);
    }

    #[test]
    fn metadata_header_and_timeout_limits_are_existing_limits() {
        let (raw, spec) = fixture(4096);
        let now = Instant::now();
        assert!(Spec::checked(
            "game",
            "Game",
            "req",
            format::MAX_BUNDLE as u64 + 1,
            format::MAX_BUNDLE as u64 + 1,
            &spec.sha256
        )
        .is_err());
        assert!(Spec::checked("game", "Game", "", 64, 64, &spec.sha256).is_err());
        let mut wrong = raw.clone();
        wrong[44..48].copy_from_slice(&64u32.to_le_bytes());
        let mut fake = Fake::default();
        let mut transfer = Transfer::new(spec.clone(), now);
        assert!(transfer.push(0, &wrong[..512], now, &mut fake).is_err());
        let mut transfer = Transfer::new(spec, now);
        assert!(transfer
            .push(0, &raw[..512], now + IDLE_TIMEOUT, &mut fake)
            .is_err());
        assert!(!transfer.spec.matches("game", "stale-request"));
    }
}
