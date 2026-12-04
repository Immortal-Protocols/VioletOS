//! Connac command ABI used by the XT2163DL vendor driver.
pub const SCAN_BYTES: usize = 1188;
/// The US 5 GHz primary channels scanned, in gen4m CMD_SCAN_REQ_V2's main
/// list (32 entries with 2.4 GHz's 11): the non-DFS ones and DFS 100-144.
/// Dual-band access points often put their 5 GHz radio on a DFS channel; a
/// scan without them left the phone on the slower 2.4 GHz radio. The scan is
/// passive (no probe requests), so a DFS channel is only listened to.
const FIVE_GHZ: &[u8] = &[36, 40, 44, 48, 149, 153, 157, 161, 165, 100, 104, 108, 112, 116, 120, 124, 128, 132, 136, 140, 144];
/// DFS 52-64, in the request's extension list (ucChannelListExtNum, 826, and
/// arChannelListExtend, 830).
const FIVE_GHZ_EXTENDED: &[u8] = &[52, 56, 60, 64];
const MAIN_COUNT: u8 = 11 + FIVE_GHZ.len() as u8;
pub const CHANNEL_COUNT: u8 = MAIN_COUNT + FIVE_GHZ_EXTENDED.len() as u8;
const _: () = assert!(MAIN_COUNT == 32);
/// A 5 GHz channel this station scans and joins on.
pub fn five_ghz(channel: u8) -> bool {
    FIVE_GHZ.contains(&channel) || FIVE_GHZ_EXTENDED.contains(&channel)
}
pub fn request(id: u8) -> [u8; SCAN_BYTES] {
    let mut p = [0; SCAN_BYTES];
    p[0] = id;
    p[3] = 1;
    p[7] = 1;
    // Passive, no probe requests, US 2.4 GHz and 5 GHz primary channels.
    p[154..156].copy_from_slice(&120u16.to_le_bytes());
    p[158] = 4;
    p[159] = MAIN_COUNT;
    for (i, c) in p[160..182].chunks_exact_mut(2).enumerate() {
        c.copy_from_slice(&[1, 1 + i as u8]);
    }
    for (pair, channel) in p[182..224].chunks_exact_mut(2).zip(FIVE_GHZ) {
        pair.copy_from_slice(&[2, *channel]);
    }
    p[826] = FIVE_GHZ_EXTENDED.len() as u8;
    for (pair, channel) in p[830..894].chunks_exact_mut(2).zip(FIVE_GHZ_EXTENDED) {
        pair.copy_from_slice(&[2, *channel]);
    }
    p[828..830].copy_from_slice(&100u16.to_le_bytes());
    p[1112..1118].fill(0xff);
    p
}
#[derive(Clone, Copy)]
pub struct AccessPoint {
    pub bssid: [u8; 6],
    pub ssid: [u8; 32],
    pub ssid_len: usize,
    pub channel: u8,
    /// Received signal estimate in dBm; zero when the driver has no sample.
    pub rssi: i8,
    pub rates: [u8; 16],
    pub rate_count: usize,
    /// Joinable with a passphrase: CCMP-128 with `akm`, and `mfp` when not 0.
    pub wpa2_psk_ccmp: bool,
    /// Key management this station uses here: 2 (PSK) or 6 (PSK with SHA-256).
    pub akm: u8,
    /// Management frame protection (802.11w) on this link: 0 none, 1 negotiated,
    /// 2 negotiated because the access point requires it.
    pub mfp: u8,
    /// No security: no RSN or WPA element and the privacy bit clear.
    pub open: bool,
    pub rsne: [u8; 257],
    pub rsne_len: usize,
    /// Joinable with WPA3-Personal: CCMP-128, SAE (00-0F-AC:8) and management
    /// frame protection capable (`offer`). Transition mode sets this and
    /// `wpa2_psk_ccmp`.
    pub sae: bool,
    /// Joinable with 802.1X: CCMP-128 and key management 00-0F-AC:1 or :5,
    /// with any frame protection it requires (`offer`).
    pub eap: bool,
    /// The access point's RSN offer (`offer`): OFFER_* key managements and its
    /// capabilities field, as advertised.
    pub offers: u8,
    pub rsn_caps: u16,
    /// Its RSN Extension element (ID 244) as sent, if any, and whether it says
    /// SAE Hash-to-Element (bit 5). `h2e_only`: BSS membership selector 123
    /// in its rates (only stations using H2E may join).
    pub rsnxe: [u8; 16],
    pub rsnxe_len: usize,
    pub h2e: bool,
    pub h2e_only: bool,
    /// Its HT Capabilities element's body (ID 45, 26 bytes) when it has one:
    /// an 802.11n access point.
    pub ht_cap: [u8; 26],
    pub ht: bool,
    /// It speaks WMM (QoS: vendor element 00-50-f2 type 2), which 802.11n
    /// rates and aggregation need.
    pub wmm: bool,
}

/// Key managements in an RSN element (`AccessPoint::offers`).
pub const OFFER_PSK: u8 = 1;
pub const OFFER_PSK_SHA256: u8 = 2;
pub const OFFER_SAE: u8 = 4;
pub const OFFER_8021X: u8 = 8;
pub const OFFER_8021X_SHA256: u8 = 16;

impl Default for AccessPoint {
    fn default() -> Self {
        Self {
            bssid: [0; 6],
            ssid: [0; 32],
            ssid_len: 0,
            channel: 0,
            rssi: 0,
            rates: [0; 16],
            rate_count: 0,
            wpa2_psk_ccmp: false,
            akm: 0,
            mfp: 0,
            open: false,
            rsne: [0; 257],
            rsne_len: 0,
            sae: false,
            eap: false,
            offers: 0,
            rsn_caps: 0,
            rsnxe: [0; 16],
            rsnxe_len: 0,
            h2e: false,
            h2e_only: false,
            ht_cap: [0; 26],
            ht: false,
            wmm: false,
        }
    }
}

impl AccessPoint {
    pub fn profile_id(&self) -> u32 {
        self.bssid
            .iter()
            .fold(2166136261u32, |v, b| (v ^ *b as u32).wrapping_mul(16777619))
            .max(2)
    }
    /// Radio can join it with some key: a passphrase (WPA2 or WPA3), an
    /// 802.1X sign-in, or none.
    pub fn joinable(&self) -> bool {
        self.wpa2_psk_ccmp || self.sae || self.eap || self.open
    }
    /// The key managements it offers, as the suite types (00-0F-AC:n) sae.rs
    /// `choose` takes, and how many.
    pub fn akms(&self) -> ([u8; 5], usize) {
        let mut out = [0u8; 5];
        let mut n = 0;
        for (bit, akm) in [(OFFER_PSK, 2), (OFFER_PSK_SHA256, 6), (OFFER_SAE, 8), (OFFER_8021X, 1), (OFFER_8021X_SHA256, 5)] {
            if self.offers & bit != 0 {
                out[n] = akm;
                n += 1;
            }
        }
        (out, n)
    }
    pub fn mfp_capable(&self) -> bool {
        self.rsn_caps & (1 << 7) != 0
    }
}

fn suites<'a>(fields: &mut &'a [u8]) -> Option<&'a [u8]> {
    let count = u16::from_le_bytes(fields.get(..2)?.try_into().ok()?) as usize;
    let end = 2 + 4 * count;
    let list = fields.get(2..end)?;
    *fields = &fields[end..];
    Some(list)
}

/// Management frame protection is negotiated only with the access points that
/// require it (the ones that cannot be joined at all without it), until it has
/// been seen working on the handset's firmware. Building with
/// VIOLET_WIFI_PMF_WHEN_OFFERED set uses it with every access point that
/// offers it.
pub const PMF_WHEN_OFFERED: bool = option_env!("VIOLET_WIFI_PMF_WHEN_OFFERED").is_some();

/// What a WPA2-Personal station can agree with the access point that sent this
/// RSN element: (joinable, key management 2 or 6, management frame protection
/// 0 to 2). `when_offered`: protect frames wherever the access point can, not
/// only where it must. None: the element is malformed.
pub fn personal(rsn: &[u8], when_offered: bool) -> Option<(bool, u8, u8)> {
    if rsn.get(..6)? != [1, 0, 0, 15, 172, 4] {
        return Some((false, 0, 0));
    }
    let mut rest = &rsn[6..];
    let ccmp = suites(&mut rest)?
        .chunks_exact(4)
        .any(|s| s == [0, 15, 172, 4]);
    let akms = suites(&mut rest)?;
    let offers = |akm: u8| akms.chunks_exact(4).any(|s| s == [0, 15, 172, akm]);
    let mut caps = 0;
    // BIP-CMAC-128 protects group management frames unless the element names another cipher.
    let mut bip = true;
    if !rest.is_empty() {
        caps = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?);
        rest = &rest[2..];
    }
    if !rest.is_empty() {
        let pmkids = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?) as usize;
        rest = rest.get(2 + 16 * pmkids..)?;
    }
    if !rest.is_empty() {
        bip = rest.get(..4)? == [0, 15, 172, 6];
    }
    let (capable, required) = (caps & (1 << 7) != 0, caps & (1 << 6) != 0);
    // Required without capable is not a valid combination; a required
    // protection this station cannot provide leaves nothing to join.
    if required && !(capable && bip) {
        return Some((false, 0, 0));
    }
    let mfp = match (required, capable && bip && when_offered) {
        (true, _) => 2,
        (false, true) => 1,
        _ => 0,
    };
    let akm = if offers(6) && (mfp != 0 || !offers(2)) {
        6
    } else if offers(2) {
        2
    } else {
        return Some((false, 0, 0));
    };
    Some((ccmp, akm, if ccmp { mfp } else { 0 }))
}

/// What else than PSK an RSN element offers: (OFFER_* bits, its
/// capabilities field, joinable with SAE, joinable with 802.1X and the frame
/// protection that link takes, 0 to 2). Group and pairwise CCMP-128 are
/// required as for PSK. SAE needs management frame protection capable
/// (WPA3 requires it) and is protected on every link; 802.1X is protected
/// where the access point requires it, or where it is capable and
/// `when_offered`. None: the element is malformed.
pub fn offer(rsn: &[u8], when_offered: bool) -> Option<(u8, u16, bool, bool, u8)> {
    if rsn.get(..6)? != [1, 0, 0, 15, 172, 4] {
        return Some((0, 0, false, false, 0));
    }
    let mut rest = &rsn[6..];
    let ccmp = suites(&mut rest)?.chunks_exact(4).any(|s| s == [0, 15, 172, 4]);
    let akms = suites(&mut rest)?;
    let mut offers = 0;
    for s in akms.chunks_exact(4) {
        offers |= match s {
            [0, 15, 172, 2] => OFFER_PSK,
            [0, 15, 172, 6] => OFFER_PSK_SHA256,
            [0, 15, 172, 8] => OFFER_SAE,
            [0, 15, 172, 1] => OFFER_8021X,
            [0, 15, 172, 5] => OFFER_8021X_SHA256,
            _ => 0,
        };
    }
    let mut caps = 0;
    let mut bip = true;
    if !rest.is_empty() {
        caps = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?);
        rest = &rest[2..];
    }
    if !rest.is_empty() {
        let pmkids = u16::from_le_bytes(rest.get(..2)?.try_into().ok()?) as usize;
        rest = rest.get(2 + 16 * pmkids..)?;
    }
    if !rest.is_empty() {
        bip = rest.get(..4)? == [0, 15, 172, 6];
    }
    let (capable, required) = (caps & (1 << 7) != 0, caps & (1 << 6) != 0);
    let protectable = capable && bip;
    // Required without capable (or with a cipher Radio lacks) leaves nothing.
    let possible = ccmp && (!required || protectable);
    let sae = possible && offers & OFFER_SAE != 0 && protectable;
    let eap = possible && offers & (OFFER_8021X | OFFER_8021X_SHA256) != 0;
    let mfp = match (required, protectable && when_offered) {
        _ if !eap => 0,
        (true, _) => 2,
        (false, true) => 1,
        _ => 0,
    };
    Some((offers, caps, sae, eap, mfp))
}

/// Access points one scan keeps. Busy buildings show dozens.
pub const MAX_APS: usize = 32;

pub type Results = ScanResults<MAX_APS>;

pub struct ScanResults<const N: usize> {
    pub preferred_ssid: [u8; 32],
    pub preferred_len: usize,
    pub aps: [AccessPoint; N],
    pub ap_count: usize,
    pub frames: u32,
    pub name: [u8; 32],
    pub name_len: usize,
    pub channels: u8,
}
impl<const N: usize> Default for ScanResults<N> {
    fn default() -> Self {
        Self {
            preferred_ssid: [0; 32], preferred_len: 0, aps: [AccessPoint::default(); N],
            ap_count: 0, frames: 0, name: [0; 32], name_len: 0, channels: 0,
        }
    }
}
impl<const N: usize> ScanResults<N> {
    /// Empty the results in place (they are too large to rebuild on the stack).
    pub fn clear(&mut self) {
        self.preferred_ssid = [0; 32];
        self.preferred_len = 0;
        self.ap_count = 0;
        self.frames = 0;
        self.name = [0; 32];
        self.name_len = 0;
        self.channels = 0;
    }
    pub fn frame(&mut self, frame: &[u8]) {
        self.frame_with_signal(frame, 0, None);
    }

    pub fn frame_with_signal(&mut self, frame: &[u8], rssi: i8, active_bssid: Option<[u8; 6]>) {
        if frame.len() < 36 || !matches!(frame[0], 0x80 | 0x50) || frame[1] & 3 != 0 {
            return;
        }
        let mut ap = AccessPoint::default();
        ap.rssi = rssi;
        ap.bssid.copy_from_slice(&frame[16..22]);
        let mut wpa_element = false;
        let mut tags = &frame[36..];
        while !tags.is_empty() {
            let Some(h) = tags.get(..2) else { return };
            let len = h[1] as usize;
            let Some(v) = tags.get(2..2 + len) else {
                return;
            };
            match h[0] {
                0 => {
                    if len > 32 {
                        return;
                    }
                    ap.ssid[..len].copy_from_slice(v);
                    ap.ssid_len = len;
                }
                1 | 50 => {
                    for &rate in v {
                        // BSS membership selector 123: SAE hash-to-element only.
                        if rate == 0x80 | 123 {
                            ap.h2e_only = true;
                        }
                        if ap.rate_count == ap.rates.len() {
                            break;
                        }
                        ap.rates[ap.rate_count] = rate;
                        ap.rate_count += 1;
                    }
                }
                // RSN Extension: SAE Hash-to-Element is bit 5 of the first octet
                // (after the 4-bit field length).
                244 if len >= 1 && len + 2 <= ap.rsnxe.len() => {
                    ap.rsnxe_len = len + 2;
                    ap.rsnxe[..len + 2].copy_from_slice(&tags[..len + 2]);
                    ap.h2e = v[0] & (1 << 5) != 0;
                }
                // Vendor element: Microsoft's WPA (00-50-f2 type 1).
                221 if v.starts_with(&[0, 0x50, 0xf2, 1]) => wpa_element = true,
                // WMM's information or parameter element (00-50-f2 type 2).
                221 if len >= 7 && v.starts_with(&[0, 0x50, 0xf2, 2]) && v[4] <= 1 => ap.wmm = true,
                45 if len == 26 => {
                    ap.ht_cap.copy_from_slice(v);
                    ap.ht = true;
                }
                3 if len == 1 => ap.channel = v[0],
                61 if len >= 1 => ap.channel = v[0],
                48 => {
                    if ap.rsne_len != 0 {
                        return;
                    }
                    ap.rsne_len = len + 2;
                    ap.rsne[..ap.rsne_len].copy_from_slice(&tags[..ap.rsne_len]);
                    let Some((supported, akm, mfp)) = personal(v, PMF_WHEN_OFFERED) else { return };
                    ap.wpa2_psk_ccmp = supported && frame[34] & 0x10 != 0;
                    if ap.wpa2_psk_ccmp {
                        (ap.akm, ap.mfp) = (akm, mfp);
                    }
                    // What WPA3 and 802.1X joins need (join.rs `plan` sets the
                    // link's key management and protection for them).
                    let Some((offers, caps, sae, eap, _)) = offer(v, PMF_WHEN_OFFERED) else { return };
                    (ap.offers, ap.rsn_caps) = (offers, caps);
                    ap.sae = sae && frame[34] & 0x10 != 0;
                    ap.eap = eap && frame[34] & 0x10 != 0;
                }
                _ => {}
            }
            tags = &tags[2 + len..];
        }
        ap.open = ap.rsne_len == 0 && !wpa_element && frame[34] & 0x10 == 0;
        self.frames = self.frames.saturating_add(1);
        if ap.ssid[..ap.ssid_len].iter().all(|&b| b == 0) {
            return;
        }
        if self.name_len == 0 {
            self.name_len = ap.ssid_len;
            for (out, &b) in self.name.iter_mut().zip(&ap.ssid[..ap.ssid_len]) {
                *out = if b.is_ascii_graphic() || b == 32 {
                    b
                } else {
                    b'?'
                };
            }
        }
        if ap.bssid == [0; 6] || ap.bssid[0] & 1 != 0 {
            return;
        }
        self.record(ap, active_bssid);
    }

    /// Store the latest parsed observation. A connected scan keeps the actual
    /// active radio when observed, even if it arrives after the table filled.
    pub fn record(&mut self, ap: AccessPoint, active_bssid: Option<[u8; 6]>) {
        if let Some(old) = self.aps[..self.ap_count]
            .iter_mut()
            .find(|p| p.bssid == ap.bssid)
        {
            *old = ap;
        } else if self.ap_count < self.aps.len() {
            self.aps[self.ap_count] = ap;
            self.ap_count += 1;
        } else if ap.joinable()
            && !ap.open
            && ap.ssid_len == self.preferred_len
            && ap.ssid[..ap.ssid_len] == self.preferred_ssid[..self.preferred_len]
        {
            if let Some(other) = self.aps.iter_mut().rev().find(|p| {
                !(p.joinable() && !p.open)
                    || p.ssid_len != ap.ssid_len
                    || p.ssid[..p.ssid_len] != ap.ssid[..ap.ssid_len]
            }) {
                *other = ap;
            }
        } else if ap.rssi < 0 || active_bssid == Some(ap.bssid) {
            if let Some(weak) = self.aps.iter_mut()
                .filter(|p| Some(p.bssid) != active_bssid)
                .filter(|p| self.preferred_len == 0 || p.ssid[..p.ssid_len] != self.preferred_ssid[..self.preferred_len])
                .min_by_key(|p| if p.rssi == 0 { i8::MIN } else { p.rssi })
            {
                if active_bssid == Some(ap.bssid) || weak.rssi == 0 || ap.rssi > weak.rssi {
                    *weak = ap;
                }
            }
        }
    }
    pub fn receive(&mut self, packet: &[u8], id: u8) -> bool {
        if packet.len() < 16 {
            return false;
        }
        let len = u16::from_le_bytes([packet[0], packet[1]]) as usize;
        let Some(p) = packet.get(..len) else {
            return false;
        };
        if p.len() < 16 {
            return false;
        }
        let ty = u16::from_le_bytes([p[2], p[3]]);
        match ty & 0xe00f {
            0xe000 => {
                let Some(event) = p.get(16..) else {
                    return false;
                };
                if event.len() < 20
                    || event[2..4] != [0, 0xe0]
                    || event[4] != 0x0d
                    || event[12] != id
                {
                    return false;
                }
                self.channels = event[16];
                // A firmware that does not take the extension list scans the main one.
                (self.channels == CHANNEL_COUNT || self.channels == MAIN_COUNT) && event[17] == 7
            }
            0xe001 => {
                if p[10] & 0x12 != 0 {
                    return false;
                } // bad frame checksum or integrity check
                if let Some(frame) = management_frame(p) {
                    self.frame(frame);
                }
                false
            }
            _ => false,
        }
    }
}

/// Decode the RX descriptor before interpreting a received management frame.
pub fn management_frame(p: &[u8]) -> Option<&[u8]> {
    if p.len() < 16 {
        return None;
    }
    let n = u16::from_le_bytes([p[0], p[1]]) as usize;
    let p = p.get(..n)?;
    if p.len() < 16 {
        return None;
    }
    let ty = u16::from_le_bytes([p[2], p[3]]);
    if ty & 0xe00f != 0xe001 || p[10] & 0x12 != 0 {
        return None;
    }
    rx_payload(p)
}

pub fn rx_payload(p: &[u8]) -> Option<&[u8]> {
    let n = u16::from_le_bytes(p.get(..2)?.try_into().ok()?) as usize;
    let p = p.get(..n)?;
    let groups = (u16::from_le_bytes(p.get(2..4)?.try_into().ok()?) >> 9) & 15;
    let base = 16
        + [16, 8, 24, 16]
            .iter()
            .enumerate()
            .filter(|(i, _)| groups & (1 << i) != 0)
            .map(|(_, n)| n)
            .sum::<usize>();
    p.get(base + if p.get(6)? & 0x40 != 0 { 2 } else { 0 }..)
}
