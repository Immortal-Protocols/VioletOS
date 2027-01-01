//! Joining a WPA3-Personal (SAE) or 802.1X (WPA2/WPA3-Enterprise) network:
//! the method from the scan's RSN element and the network's credential
//! (`plan`), then authentication on the air and the keys for the 4-way
//! handshake (`run`). WPA2-Personal and open networks joined without a
//! credential never come here: radio.rs joins them as it always did.
//!
//! - SAE: the password element (hunting-and-pecking, or hash-to-element when
//!   the access point has it) is computed before the channel is asked for;
//!   the commit and confirm (sae.rs) take the place of Open System
//!   authentication inside the channel grant, then association with AKM 8
//!   and frame protection, then the handshake with the SAE PMK and PMKID.
//! - 802.1X: Open System authentication and association (AKM 1 or 5), then
//!   EAP over EAPOL (eap.rs, its TLS on Mbed TLS: eap_tls_mbedtls.c) until the
//!   server's EAP-Success, then the handshake with the MSK's first half as
//!   the PMK. The server is always checked against the credential's authority
//!   and server name.
//!
//! - Transition mode (an access point offering PSK and SAE): SAE first, and
//!   WPA2 with the PSK on the same access point if SAE fails there, unless
//!   the network is known to take WPA3 (FLAG_SAE_ONLY). SAE has not been
//!   seen working on the handset's firmware, and a network that joins with
//!   WPA2 today must keep joining.
//!
//! `secure` is the whole join radio.rs runs for a network with a credential
//! (every access point with its name, 5 GHz first), `join_one` one access
//! point of it, which radio.rs's rejoin after a link failure also uses.
//! `secret` is Radio's answer to a WIFI_SECRET piece.
//!
//! The hardware is reached only through wlan_axi.rs (`Axi`) and `Env`, so the
//! host tests (tests/integration/radio) run this file unchanged against a
//! register model of the firmware and a software access point.
use super::credential::{self, Credential, Store, FLAG_BINDING, FLAG_SAE_ONLY, METHOD_PEAP, METHOD_TLS};
use super::passive_scan::{self, AccessPoint, OFFER_8021X, OFFER_8021X_SHA256};
use super::radio_io::{expired, now};
use super::wlan_axi::{Axi, MANAGEMENT_MAX};
use super::{eap, sae, station};
use crate::protocol::*;

/// How the link authenticates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Method {
    /// WPA2-Personal: radio.rs's own path, with the PSK.
    Psk,
    Sae { h2e: bool },
    Eap,
}

/// What the link agrees with `ap`, given the network's credential and
/// whether its PSK is at hand: the access point as this link uses it (its
/// `akm` and `mfp` set) and the method, or the JOIN_* reason it cannot be
/// joined. A network the credential says takes SAE is never joined with PSK
/// (JOIN_DOWNGRADE), whatever a same-named access point offers.
pub fn plan(ap: &AccessPoint, credential: Option<&Credential>, psk: bool) -> Result<(AccessPoint, Method), u32> {
    let mut link = *ap;
    match credential {
        Some(c) if c.sae() => {
            let (akms, n) = ap.akms();
            let sae_only = c.flags & FLAG_SAE_ONLY != 0;
            match sae::choose(&akms[..n], ap.sae && ap.mfp_capable(), ap.h2e, ap.h2e_only, true, psk, sae_only) {
                Some(sae::Akm::Sae { h2e }) if ap.sae => {
                    link.akm = 8;
                    // WPA3 protects management frames on every SAE link.
                    link.mfp = if ap.rsn_caps & (1 << 6) != 0 { 2 } else { 1 };
                    Ok((link, Method::Sae { h2e }))
                }
                Some(sae::Akm::Psk { .. }) if ap.wpa2_psk_ccmp => Ok((link, Method::Psk)),
                _ if sae_only && ap.wpa2_psk_ccmp => Err(JOIN_DOWNGRADE),
                _ if !psk && ap.wpa2_psk_ccmp => Err(JOIN_NO_KEY),
                _ => Err(JOIN_NOT_FOUND),
            }
        }
        Some(c) if c.eap() => {
            if !ap.eap {
                return Err(JOIN_NOT_FOUND);
            }
            let rsn = ap.rsne.get(2..ap.rsne_len).unwrap_or(&[]);
            let (offers, _, _, _, mfp) = passive_scan::offer(rsn, passive_scan::PMF_WHEN_OFFERED).ok_or(JOIN_NOT_FOUND)?;
            // SHA-256 key management where frames are protected, or where it is all there is.
            link.akm = if offers & OFFER_8021X_SHA256 != 0 && (mfp != 0 || offers & OFFER_8021X == 0) { 5 } else { 1 };
            link.mfp = mfp;
            Ok((link, Method::Eap))
        }
        _ if ap.wpa2_psk_ccmp => Ok((link, Method::Psk)),
        _ if ap.sae || ap.eap => Err(JOIN_NO_KEY),
        _ => Err(JOIN_NOT_FOUND),
    }
}

/// What a join needs from its surroundings.
pub trait Env {
    /// Fresh random bytes (the supervisor's generator on the handset).
    fn random(&mut self, out: &mut [u8]) -> bool;
    /// Memory for one TLS session, 16-byte aligned (services/radio/tls.c).
    fn tls_memory(&mut self) -> (*mut u8, usize);
    /// The best time known, Unix seconds (0: none), for certificate dates.
    fn unix_time(&mut self) -> u64;
    /// Where the supplicant's EAP state lives during an 802.1X join. It holds
    /// the password, so Radio keeps it in its own memory (not the stack); it
    /// is dropped (wiped) after.
    fn eap_slot(&mut self) -> &mut Option<eap::Eap>;
    /// The 4-way handshake on the associated link: the Transition Disable
    /// bits message 3 carried, or a JOIN_* reason (wpa.rs on the handset).
    fn handshake(&mut self, axi: &mut Axi, link: &AccessPoint, pmk: &[u8; 32], pmkid: Option<&[u8; 16]>) -> Result<u8, u32>;
    /// The WPA2-Personal handshake on the associated link with the network's
    /// PSK, as radio.rs's own WPA2 path runs it (wpa.rs `authorize`).
    fn psk_handshake(&mut self, axi: &mut Axi, link: &AccessPoint) -> Result<(), u32>;
    /// The channels tried so far, the last in the low byte (moto-debug's
    /// "wlan_result" on the handset).
    fn tried(&mut self, _channels: u32) {}
}

/// Radio's answer to a WIFI_SECRET piece (runtime/protocol.rs): 0 taken,
/// 1 the credential is whole, INVALID refused (the store is then empty);
/// arg 0 drops the credential.
pub fn secret(store: &mut Store, m: &Message) -> Message {
    if m.arg == 0 {
        store.clear();
        return Message::result(0);
    }
    let mut piece = [0u8; credential::PIECE];
    piece[..32].copy_from_slice(&m.data);
    piece[32..].copy_from_slice(&m.tail);
    let answer = match store.piece(m.value, m.arg, &piece) {
        credential::Piece::More => Message::result(0),
        credential::Piece::Complete => Message::result(1),
        credential::Piece::Refused => Message::error(INVALID),
    };
    wipe(&mut piece);
    answer
}

/// Join the network `target` names with its credential: each access point
/// with its name, 5 GHz first (`join_one`). A refused password, sign-in or
/// certificate ends the join; an access point that does not answer leaves
/// the next one to try. `psk`: the network's PSK is at hand. The link
/// joined and its Transition Disable bits.
pub fn secure(axi: &mut Axi, aps: &[AccessPoint], target: &AccessPoint, c: &Credential, psk: bool, env: &mut dyn Env) -> Result<Joined, u32> {
    let ssid = &target.ssid[..target.ssid_len];
    let mut last = JOIN_NOT_FOUND;
    let mut tried = 0u32;
    for pass in 0..2 {
        for ap in aps {
            if ap.open || !ap.joinable() || ap.ssid[..ap.ssid_len] != *ssid || (ap.channel > 14) != (pass == 0) {
                continue;
            }
            tried = tried << 8 | u32::from(ap.channel);
            env.tried(tried);
            match join_one(axi, ap, c, psk, env) {
                Ok(joined) => return Ok(joined),
                Err(e) => {
                    axi.leave();
                    last = e;
                    if matches!(e, JOIN_AUTH | JOIN_SERVER_REFUSED | JOIN_SIGN_IN_REFUSED) {
                        return Err(e);
                    }
                }
            }
        }
    }
    Err(last)
}

/// Whether a failed SAE attempt on `ap` may be followed by WPA2 there: a
/// transition-mode access point, the PSK at hand, and the network not known
/// to take WPA3.
pub fn psk_fallback(ap: &AccessPoint, c: &Credential, psk: bool) -> bool {
    ap.wpa2_psk_ccmp && psk && c.flags & FLAG_SAE_ONLY == 0
}

/// Join one access point with the network's credential: the method `plan`
/// picks, and on a transition-mode access point where SAE fails, WPA2 with
/// the PSK (`psk_fallback`), whose outcome is then the answer.
pub fn join_one(axi: &mut Axi, ap: &AccessPoint, c: &Credential, psk: bool, env: &mut dyn Env) -> Result<Joined, u32> {
    let (link, method) = plan(ap, Some(c), psk)?;
    if method == Method::Psk {
        return psk_join(axi, &link, env);
    }
    match run(axi, &link, method, c, env) {
        Err(_) if matches!(method, Method::Sae { .. }) && psk_fallback(ap, c, psk) => {
            axi.leave();
            let (link, _) = plan(ap, None, psk)?;
            psk_join(axi, &link, env)
        }
        result => result,
    }
}

/// WPA2-Personal on `link`: association, then the handshake with the PSK.
fn psk_join(axi: &mut Axi, link: &AccessPoint, env: &mut dyn Env) -> Result<Joined, u32> {
    let aid = axi.associate(link)?;
    env.psk_handshake(axi, link)?;
    Ok(Joined { link: *link, aid, transition_disable: 0 })
}

/// A link that authenticated and has its keys.
#[derive(Clone, Copy)]
pub struct Joined {
    pub link: AccessPoint,
    pub aid: u16,
    /// Transition Disable bits from message 3 (sae.rs TRANSITION_DISABLE_SAE).
    pub transition_disable: u8,
}

fn wipe(b: &mut [u8]) {
    for x in b {
        unsafe { core::ptr::write_volatile(x, 0) };
    }
}

/// Authenticate on `link` (from `plan`, never Psk) with `credential`,
/// associate, and run the handshake.
pub fn run(axi: &mut Axi, link: &AccessPoint, method: Method, credential: &Credential, env: &mut dyn Env) -> Result<Joined, u32> {
    match method {
        Method::Sae { h2e } => {
            let (aid, mut pmk, pmkid) = sae_associate(axi, link, credential.password, h2e, env)?;
            let result = env.handshake(axi, link, &pmk, Some(&pmkid));
            wipe(&mut pmk);
            Ok(Joined { link: *link, aid, transition_disable: result? })
        }
        Method::Eap => {
            let aid = axi.associate(link)?;
            let mut pmk = eap_authenticate(axi, credential, env)?;
            let result = env.handshake(axi, link, &pmk, None);
            wipe(&mut pmk);
            Ok(Joined { link: *link, aid, transition_disable: result? })
        }
        Method::Psk => Err(JOIN_NOT_FOUND),
    }
}

// ------------------------------------------------------------------ SAE

/// The channel grant asked for an SAE join: the exchange (with its
/// retransmissions) and the association both happen inside it.
pub const SAE_GRANT_MS: u32 = 4000;
/// Wait this long for the access point's next SAE frame before sending ours
/// again (hostapd's dot11RSNASAERetransPeriod is 1 s; the grant is shorter).
pub const SAE_RETRANSMIT_MS: u32 = 400;
/// The exchange gives up after this, leaving the grant's rest to association.
pub const SAE_BUDGET_MS: u32 = 2800;

/// SAE then association: the association ID, the PMK and the PMKID.
pub fn sae_associate(axi: &mut Axi, link: &AccessPoint, password: &[u8], h2e: bool, env: &mut dyn Env) -> Result<(u16, [u8; 32], [u8; 16]), u32> {
    let (station, bssid) = (axi.station, link.bssid);
    // The password element first: hunting-and-pecking takes a while and
    // must not eat into the channel grant.
    let pwe = if h2e {
        let mut pt = sae::pt(&link.ssid[..link.ssid_len], password, None).ok_or(JOIN_AUTH)?;
        let pwe = sae::pwe_from_pt(&pt, &station, &bssid);
        wipe(&mut pt);
        pwe
    } else {
        sae::hunting_and_pecking(password, &station, &bssid)
    };
    let Some(mut pwe) = pwe else { return Err(JOIN_AUTH) };
    let exchange = sae::Sae::new(&pwe, h2e, &mut |b: &mut [u8; 32]| env.random(b));
    wipe(&mut pwe);
    let mut s = exchange.ok_or(JOIN_HANDSHAKE_TIMEOUT)?;
    let mut keys = None;
    let mut committed = false;
    let aid = axi.associate_with(link, SAE_GRANT_MS, &mut |axi: &mut Axi| {
        let mut body = [0u8; sae::BODY_MAX];
        let mut frame = [0u8; 24 + sae::BODY_MAX];
        let mut rx = [0u8; MANAGEMENT_MAX];
        let mut send = |axi: &mut Axi, s: &mut sae::Sae| {
            let n = s.message(&mut body);
            let f = station::sae_request(link, axi.station, &body[..n], &mut frame);
            // A full TX ring is a lost frame: the timer sends it again.
            let _ = axi.send_management(link, &frame[..f]);
        };
        send(axi, &mut s);
        let (start, mut sent) = (now(), now());
        loop {
            let n = axi.next_management(&mut rx)?;
            let step = match station::sae_response(&rx[..n], link, axi.station) {
                Some(b) if n != 0 => {
                    let was = s.state;
                    let step = s.receive(b);
                    committed |= was == sae::State::Committed && s.state == sae::State::Confirmed;
                    step
                }
                _ if expired(sent, SAE_RETRANSMIT_MS) => s.timeout(),
                _ => sae::Step::Ignore,
            };
            match step {
                sae::Step::Send => {
                    send(axi, &mut s);
                    sent = now();
                }
                sae::Step::Done => {
                    keys = s.pmk().map(|(pmk, pmkid)| (*pmk, *pmkid));
                    return Ok(());
                }
                // The access point refused (or never answered). With its commit
                // seen but no confirm, the passwords differed: the access point
                // drops a confirm it cannot verify.
                sae::Step::Fail(_) => return Err(if committed { JOIN_AUTH } else { JOIN_NO_ANSWER }),
                sae::Step::Ignore => {}
            }
            if expired(start, SAE_BUDGET_MS) {
                return Err(if committed { JOIN_AUTH } else { JOIN_NO_ANSWER });
            }
        }
    })?;
    drop(s);
    let (pmk, pmkid) = keys.ok_or(JOIN_AUTH)?;
    Ok((aid, pmk, pmkid))
}

// ---------------------------------------------------------------- 802.1X

/// No EAP request this long after an EAPOL-Start: send it again (at most
/// three times).
pub const EAP_START_MS: u32 = 3000;
/// The whole exchange, which waits on the network's RADIUS server.
pub const EAP_LIMIT_MS: u32 = 30_000;

/// The TLS session (eap_tls_mbedtls.c, on Mbed TLS) as eap.rs's `Tls`.
pub struct EapTls {
    mem: *mut u8,
}

extern "C" {
    fn eap_tls_size() -> usize;
    fn eap_tls_open(
        mem: *mut u8,
        ca: *const u8,
        ca_len: usize,
        name: *const u8,
        cert: *const u8,
        cert_len: usize,
        key: *const u8,
        key_len: usize,
        entropy: *const u8,
        entropy_len: usize,
        days: u32,
        seconds: u32,
    ) -> i32;
    fn eap_tls_input(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_tls_output(mem: *mut u8, out: *mut u8, max: usize) -> usize;
    fn eap_tls_established(mem: *mut u8) -> i32;
    fn eap_tls_export(mem: *mut u8, label: *const u8, label_len: usize, out: *mut u8, len: usize) -> i32;
    fn eap_tls_write(mem: *mut u8, data: *const u8, len: usize) -> i32;
    fn eap_tls_read(mem: *mut u8, out: *mut u8, max: usize) -> usize;
    fn eap_tls_error(mem: *mut u8) -> i32;
    fn eap_tls_close(mem: *mut u8);
}

impl EapTls {
    /// A session in `mem` (`size` bytes) that trusts only `credential`'s
    /// authority and server name, at `unix` seconds. None: the memory is too
    /// small, the authority is not a CA certificate, the client key cannot be
    /// read, or there is no time at all.
    pub fn open(mem: *mut u8, size: usize, credential: &Credential, entropy: &[u8; 32], unix: u64) -> Option<EapTls> {
        let mut name = [0u8; 65];
        let server = credential.server;
        if mem.is_null() || unsafe { eap_tls_size() } > size || server.len() >= name.len() || server.contains(&0) || unix == 0 {
            return None;
        }
        name[..server.len()].copy_from_slice(server);
        // Days from 1 January of year 0, as eap_tls_open takes them.
        let (days, seconds) = (719_528 + unix / 86_400, unix % 86_400);
        let tls = credential.method == METHOD_TLS;
        let (cert, key) = if tls { (credential.cert, credential.key) } else { (&[][..], &[][..]) };
        let rc = unsafe {
            eap_tls_open(
                mem,
                credential.ca.as_ptr(),
                credential.ca.len(),
                name.as_ptr(),
                if tls { cert.as_ptr() } else { core::ptr::null() },
                cert.len(),
                if tls { key.as_ptr() } else { core::ptr::null() },
                key.len(),
                entropy.as_ptr(),
                entropy.len(),
                days as u32,
                seconds as u32,
            )
        };
        (rc == 0).then_some(EapTls { mem })
    }
    /// What ended the session (eap_tls_error).
    pub fn error(&self) -> i32 {
        unsafe { eap_tls_error(self.mem) }
    }
}

impl Drop for EapTls {
    /// The session's keys and the client's key go with it, and the
    /// library's key slots are free again.
    fn drop(&mut self) {
        unsafe { eap_tls_close(self.mem) };
        let n = unsafe { eap_tls_size() };
        wipe(unsafe { core::slice::from_raw_parts_mut(self.mem, n) });
    }
}

impl eap::Tls for EapTls {
    fn input(&mut self, data: &[u8]) -> bool {
        unsafe { eap_tls_input(self.mem, data.as_ptr(), data.len()) == 1 }
    }
    fn output(&mut self, out: &mut [u8]) -> usize {
        unsafe { eap_tls_output(self.mem, out.as_mut_ptr(), out.len()) }
    }
    fn established(&self) -> bool {
        unsafe { eap_tls_established(self.mem) == 1 }
    }
    fn export(&mut self, label: &[u8], out: &mut [u8]) -> bool {
        unsafe { eap_tls_export(self.mem, label.as_ptr(), label.len(), out.as_mut_ptr(), out.len()) == 1 }
    }
    fn write(&mut self, data: &[u8]) -> bool {
        unsafe { eap_tls_write(self.mem, data.as_ptr(), data.len()) == 1 }
    }
    fn read(&mut self, out: &mut [u8]) -> usize {
        unsafe { eap_tls_read(self.mem, out.as_mut_ptr(), out.len()) }
    }
}

/// EAP over EAPOL on the associated link until the server's EAP-Success:
/// the PMK (the MSK's first half).
pub fn eap_authenticate(axi: &mut Axi, c: &Credential, env: &mut dyn Env) -> Result<[u8; 32], u32> {
    let mut entropy = [0u8; 32];
    let mut challenge = [0u8; 16];
    if !env.random(&mut entropy) || !env.random(&mut challenge) {
        return Err(JOIN_HANDSHAKE_TIMEOUT);
    }
    let unix = env.unix_time();
    let (mem, size) = env.tls_memory();
    let tls = EapTls::open(mem, size, c, &entropy, unix);
    wipe(&mut entropy);
    // An authority that is not a CA, a client key that cannot be read, or no
    // clock: nothing a server could fix.
    let mut tls = tls.ok_or(JOIN_SERVER_REFUSED)?;
    let state = match c.method {
        METHOD_PEAP => eap::Eap::peap(c.outer_identity(), c.identity, c.password, challenge, c.flags & FLAG_BINDING != 0),
        _ => eap::Eap::tls(c.identity),
    };
    wipe(&mut challenge);
    let slot = env.eap_slot();
    *slot = Some(state.ok_or(JOIN_SIGN_IN_REFUSED)?);
    let result = exchange(axi, slot.as_mut().unwrap(), &mut tls, c.method == METHOD_TLS);
    *env.eap_slot() = None;
    drop(tls);
    result
}

/// eap_tls_error for a fatal alert the server sent: this plus the alert.
const RECEIVED_ALERT: i32 = 256;

/// Whether a TLS error is the server refusing the client's certificate: a
/// fatal bad_certificate, unsupported_certificate, certificate_revoked,
/// certificate_expired, certificate_unknown, unknown_ca or access_denied
/// alert from it (RFC 5246 7.2.2). Radio's own refusal of the server's
/// certificate is one of Mbed TLS's errors, never a received alert.
pub fn client_certificate_refused(error: i32) -> bool {
    matches!(error - RECEIVED_ALERT, 42..=46 | 48 | 49)
}

fn exchange(axi: &mut Axi, state: &mut eap::Eap, tls: &mut EapTls, client_certificate: bool) -> Result<[u8; 32], u32> {
    let mut frame = [0u8; 1536];
    let mut out = [0u8; 4 + eap::PACKET_MAX];
    let start_frame = eap::eapol_header(true, 0);
    axi.transmit_eapol(&start_frame)?;
    let (begun, mut started, mut starts, mut heard) = (now(), now(), 1u32, false);
    loop {
        let n = axi.receive_eapol(&mut frame)?;
        if let Some(packet) = (n != 0).then(|| eap::from_eapol(&frame[..n])).flatten() {
            heard = true;
            let from_server_failure = packet.first() == Some(&4);
            match state.receive(tls, packet, &mut out[4..]) {
                eap::Step::Send(len) => {
                    out[..4].copy_from_slice(&eap::eapol_header(false, len));
                    // A lost response is asked for again by the authenticator.
                    let _ = axi.transmit_eapol(&out[..4 + len]);
                }
                eap::Step::Success => {
                    let msk = state.msk().ok_or(JOIN_SIGN_IN_REFUSED)?;
                    let mut pmk = [0u8; 32];
                    pmk.copy_from_slice(&msk[..32]);
                    return Ok(pmk);
                }
                // The server said no after the tunnel was up (identity,
                // password), or refused the client certificate with a TLS
                // alert (EAP-TLS: RADIUS servers send one before their
                // EAP-Failure), or the tunnel never came up (the server's
                // certificate, name or dates, or no suite in common).
                eap::Step::Failure => {
                    let error = tls.error();
                    return Err(if (from_server_failure && (eap::Tls::established(tls) || error == 0))
                        || (client_certificate && client_certificate_refused(error))
                    {
                        JOIN_SIGN_IN_REFUSED
                    } else {
                        JOIN_SERVER_REFUSED
                    })
                }
                eap::Step::None => {}
            }
        }
        if !heard && expired(started, EAP_START_MS) {
            if starts == 3 {
                return Err(JOIN_HANDSHAKE_TIMEOUT);
            }
            let _ = axi.transmit_eapol(&start_frame);
            starts += 1;
            started = now();
        }
        if expired(begun, EAP_LIMIT_MS) {
            return Err(JOIN_HANDSHAKE_TIMEOUT);
        }
    }
}
