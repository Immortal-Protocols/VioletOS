# RFC: Moto G Play 2024 (`fogona`) Wi-Fi Reliability, Switchability & Observability

**Status:** Draft RFC  
**Baseline:** `origin/main` at `741e7b6`  
**Targets:** Moto G Play 2024 (`XT2413-2`, Qualcomm SM6225 / WCN3990 WLAN + lwIP), shared Open Runtime (`runtime/open/wifi.rs`), and Settings/Home Wi-Fi UX (`apps/open/settings`, `apps/open/home`).  
**Companion skeletons (non-compiling design sketches):** [`spikes/fogona-wifi-rfc/`](../spikes/fogona-wifi-rfc/)

---

## 1. Motivation

While Moto G Pure (`ellis`) received Phase 1–3 fixes from [`docs/wifi-reliability-rfc.md`](wifi-reliability-rfc.md), auditing the Moto G Play 2024 (`fogona`) WLAN driver, Open Runtime Wi-Fi manager, and Settings/Home UX reveals **17 concrete root causes** across reliability, switchability, and observability. Several of the worst field symptoms (periodic disconnects, permanent boot-long Wi-Fi lockups, inability to switch networks or forget a broken saved network, and blank/misleading diagnostics) arise from bugs in the Fogona driver and the UX/runtime layer compounding one another.

---

## 2. Root-Cause Audit

### A. Moto G Play (`fogona`) Driver & Firmware Reliability

1. **WPA2 GTK group rekeys are sent unencrypted (`clear = 1`), causing periodic drops.**
   - `targets/moto-g-play-2024/wlan/fogona-wpa-wire.inc:285` hardcodes `clear = 1` in `station_send_data(station_bssid, 0x888e, eapol_out, eapol_length, 1)`.
   - `station_send_data()` (`fogona-wpa-wire.inc:114, 129`) sets `Protected = 0` and `HTT_DATA_TX_DESC_FLAGS0_NO_ENCRYPT` whenever `clear != 0`.
   - After PTK installation (`peer_authorized == 1`), IEEE 802.11i requires Group Key Handshake Message 2 to be PTK-encrypted (compare `moto-g-pure/wlan_axi.rs:502`, which passes `self.pairwise_ready`). Compliant APs drop unencrypted GTK M2 and deauthenticate the phone on the first rekey interval or whenever another client disconnects.

2. **Incoming Deauth (`0xc0`) and Disassoc (`0xa0`) frames are silently ignored → "zombie connected" state.**
   - `fogona-station-wire.inc:108-142` (`station_accept_management`) returns early for any non-beacon management frame outside `JOIN_WAIT_AUTH` / `JOIN_WAIT_ASSOC`.
   - The only link-loss trigger is WMI `0x6001` (`WMI_PEER_STA_KICKOUT_EVENTID`, `modem_smem.c:1013-1020`). When an AP deauths an idle phone, or when lwIP loses its DHCP lease on renewal, `wlan/service.rs:246-253` never checks `dhcp_supplied_address(&iface)` and keeps advertising `connected != 0` and `online = 1` while all traffic blackholes.
   - Fogona has no 802.11 Null-Data keepalives and no in-driver `relink()` loop: when `0x6001` eventually fires, `service.rs:250` calls `state.leave()`, waiting up to 30 s (`WATCH_NS`) for Open Runtime's auto-connector to run a full scan + DHCP cycle.

3. **A single failed `fg_driver_leave()` permanently bricks Wi-Fi until reboot.**
   - `wlan/service.rs:144` runs `self.available &= fg_driver_leave() != 0;`.
   - `modem_smem.c:1930-1954` unconditionally transmits `VDEV_DOWN` (`0x5007`), `PEER_DELETE` (`0x6002`), and `VDEV_STOP` (`0x5006`) and waits 1 s for `WMI_VDEV_STOPPED` (`0x5002`)—even if a failed join never created the peer or started the VDEV (`JOIN_WAIT_VDEV`, `JOIN_WAIT_AUTH`). If firmware omits `0x5002`, `self.available` flips to `false` with no recovery path for the rest of the boot.
   - `fg_driver_leave()` also sends no 802.11 Deauthentication frame to the AP before tearing down locally.

4. **HTT TX descriptor bitmap (`station_tx_in_use`) leaks across disconnects and switches.**
   - `station_tx_in_use` (`fogona-wpa-wire.inc:18, 107, 138, 215`) is only cleared by HTT TX completion events (`p[0] == 7`) and is **never reset in `fg_driver_leave()`**. Any frames in flight during a disconnect or switch leak out of the 16-slot pool permanently; after 16 leaked slots, `station_send_data()` always returns `0`, blocking even EAPOL M2 and DHCP.
   - In addition, `wlan_htc_send()` (`modem_smem.c:660`) rejects sends whenever `endpoint && tx != hardware_read`, capping WMI/HTT CE TX to 1 in-flight packet at a time and causing bursty lwIP sends to fail with `ERR_IF`.

5. **Unhandled GLINK commands permanently halt modem transport.**
   - `discover_once()` (`modem_smem.c:1670-1673`) returns `0` on any unexpected GLINK opcode (e.g., channel close, SSR, or large intent), which `fg_driver_poll()` (`modem_smem.c:1877`) latches into `discovery.running = 0` permanently.

6. **Dense-environment scan starvation, 12 s timeout race, and single-BSSID joins.**
   - `wlan_wmi_passive_scan()` (`modem_smem.c:785-790`) scans all 11 2.4 GHz channels *before* 5 GHz (36 channels × 150 ms passive dwell = 5.4 s+ before overhead). `RESULTS` (`passive_scan.rs:273`) and `security[32]` (`fogona-station-wire.inc:52`) both hard-cap at 32 BSSIDs in arrival order with no RSSI eviction—so 32 weak 2.4 GHz neighbor BSSIDs fill both tables before 5 GHz is scanned.
   - First-boot scan shares `wait_driver(12000, ...)` (`service.rs:201`) with modem/TFTP/WLFW/HTC bring-up; timing out returns `OFFLINE` while the scan keeps running in firmware. `kind & 0x42` (`modem_smem.c:1060`) also ignores `WMI_SCAN_EVENT_DEQUEUED` (`0x10`) and `PREEMPTED` (`0x20`).
   - Unlike Moto G Pure, `wlan/scan.rs:60-75` tries only **one** BSSID. `faster()` (`scan.rs:24-34`) blindly swaps a 2.4 GHz pick for the first-seen 5 GHz BSSID regardless of RSSI, with no fallback across mesh APs or back to 2.4 GHz.

7. **Association Request vs. `WMI_PEER_ASSOC` capability mismatch & narrow security.**
   - `fogona_station_request()` delegates to `moto-g-pure/station.rs:93-106`, advertising 802.11n HT + WMM/QoS + 64 KiB A-MPDUs to the AP, while `fogona-station-wire.inc:257-263` programs `WMI_PEER_ASSOC` as legacy 11a/11g without `WMI_PEER_QOS` or `WMI_PEER_HT`, and `station_data_rx()` drops A-MSDU and HT-Control frames (`fogona-wpa-wire.inc:179-182`).
   - `wlan/scan.rs:7-18` and `service.rs:149` only permit WPA2-PSK-CCMP (`akm == 2`) without PMF-required; Open networks, WPA3-SAE, WPA2-PSK-SHA256, PMF-required, TKIP-group mixed routers, and 802.1X all appear as `"Not supported"`.

### B. Switchability (Driver + Open Runtime + Settings)

8. **Scanning while connected is a silent no-op on Fogona.**
   - `wlan/service.rs:197-208` skips `fg_driver_scan()` whenever `self.connected != 0` and immediately returns `Message::result(1)`. Opening Settings › Wi-Fi (`enter()` calls `scan()`) or tapping **"Scan again"** while connected shows a stale list from whenever the phone originally joined; users must manually Disconnect before they can discover other networks.

9. **Switching tears down the working connection *before* scanning, then joins by stale BSSID ID.**
   - `runtime/open/wifi.rs:540-546` queues `Leave → Scan → Forget → Join(id_B)`. If the passive re-scan misses `id_B` or the join fails, network A is already lost, `JOIN_NOT_FOUND` (49) is returned, and Settings does not refresh `self.nets` after the failed join chain (`apps/open/settings/src/wifi.rs:442-474`).

10. **Permanent UI lockout for a saved network with a stale/wrong password on Moto G Play.**
    - Fogona's `service.rs:160-170` maps *all* handshake failures to `JOIN_HANDSHAKE_TIMEOUT` (57) and never returns `JOIN_AUTH` (52).
    - Settings (`apps/open/settings/src/wifi.rs:350-357, 462`) only opens `Page::Details` (and its **Forget** button) when `self.state.is_joined(&net)` is true, and only re-prompts for a password on `code == 52`. Tapping a saved network whose password changed loops forever with `57`—with no UI path to forget it or enter a new password.

11. **Auto-connector silently drops user taps while showing a misleading idle card.**
    - While Open Runtime's `Auto` is scanning or joining, `state.busy` is `"scanning"`/`"joining"`, making `App::busy()` true (`apps/open/settings/src/wifi.rs:309-311`) so taps on networks or Scan silently return. Because `self.joining` is `None`, `wifi_ui.rs:260-272` displays `"Not connected / Choose a network below"` with no spinner and no way to preempt `auto_job`.

12. **Missing Settings Wi-Fi controls & error-swallowing race.**
    - No Wi-Fi On/Off toggle (`EXECUTE RADIO 0`), no Saved Networks list (cannot inspect/forget out-of-range or disconnected saved networks), and no hidden-SSID join.
    - Pressing Back from `Page::Password` while a join is running leaves `self.joining = Some(...)`; if it fails, `apps/open/settings/src/wifi.rs:465` only populates the error when `self.page` is still `Page::Password`, silently swallowing the error on `Page::List`.

### C. Observability (Driver, Runtime, USB & UI)

13. **RSSI/SNR is discarded in the driver and faked as 3 full bars in the UI.**
    - Qualcomm WMI `WMI_MGMT_RX` (`tag == 44`, `modem_smem.c:926`) already delivers channel frequency (`+0`) and SNR/RSSI (`+4`) on every beacon, but both are ignored. `GET SCAN` / `wifi list` carries no RSSI, and `wifi_ui.rs:214, 273` hardcode `bars = 3`.

14. **No live IP/link diagnostics in `wifi state`, Settings Details, or Home.**
    - `runtime/open/wifi.rs:479-482` exposes no IPv4 address, netmask, gateway, DNS server, BSSID, channel, RSSI, `reconnecting`/`unavailable` state, or last disconnect reason.
    - `wifi_ui.rs:353-380` (`Page::Details`) shows only Status, Security, Channel, and Saved. If `GET SCAN` no longer contains the connected BSSID, `runtime/open/wifi.rs:469-476` returns an empty `ssid`.
    - Home (`apps/open/home/src/main.rs:134-141`) forces `Loading` for the first 20 s and otherwise collapses state to binary `Connected` / `Off`.

15. **USB diagnostics clobber failure history and hide modem crashes.**
    - `fg_radio_log()` (`radio_platform.c:41-49`) overwrites a single 64-byte `last_event` buffer on every event (including routine HTT TX completions), erasing auth/WMI/key-install/scan failure details before `fogona-host status` reads them.
    - `live_crash_reason()` (SMEM item 421) is disabled under `#ifndef FOGONA_RADIO` (`modem_smem.c:1459`).

16. **Blocking waits in Radio stall app sockets and synchronous Open Runtime queries.**
    - `wait_driver(12000)`, `wait_driver(16000)`, and `station_net_join()` (up to 30 s DHCP in `ip/client.c:239`) halt Radio's single IPC loop, freezing `open_sockets_poll()` and blocking any synchronous `request(GET, PROFILE, 0)` (`runtime/open/wifi.rs:450`) whenever `self.job.is_none()`.

17. **Protocol/runtime parity gaps on Fogona.**
    - Fogona does not implement `EXECUTE WIFI_SECRET`, `GET/EXECUTE RELAY`, or `GET RADIO` diagnostic text (e.g., `WIFI RECONNECTING`, `MODEM CRASHED`), so Open Runtime and Settings cannot tell transient recovery from permanent radio failure.

---

## 3. Target Architecture

```text
  Settings › Wi-Fi & Home (apps/open/{settings,home})
   • Wi-Fi toggle, real 0..3 RSSI bars, Saved Networks list, Forget/Edit on any saved SSID
   • Auto-connector status + spinner; user taps preempt background auto_job
   • Details view: SSID, BSSID, band/ch, RSSI dBm, IPv4/GW/DNS, security, GTK rekeys, last error
                                        │ /dev/violet/sys ("wifi ...")
                                        ▼
  Open Runtime WifiManager (runtime/open/wifi.rs)
   • Preemptible AutoConnector (cancels/replaces auto_job on user scan/join/leave)
   • Non-destructive switch: scan while connected -> join target by SSID+candidates -> fallback
   • Rich `wifi state` + `wifi info` (IP/GW/DNS/BSSID/RSSI/stage/reconnecting/disconnect_reason)
   • Never blocks Open Runtime on synchronous GET PROFILE while Radio is busy
                                        │ async Runtime tickets
                                        ▼
  Fogona Radio Service & Driver (targets/moto-g-play-2024/wlan/)
   • Stage-tracked lifecycle: vdev_started / peer_created / vdev_up (leave never bricks radio)
   • PTK-encrypted EAPOL when peer_authorized; TX bitmap cleared on leave; multi-slot CE TX
   • Deauth/Disassoc RX + DHCP lease check + 30 s Null-Data keepalive + bounded relink()
   • Wrong-password detection: JOIN_AUTH (52) on >=3 M1 repeats or supplicant reject vs 57
   • RSSI-ranked 64-AP scan (5 GHz + active/passive), connected scan, multi-BSSID fallback
   • FgWlanHandoff: 16-entry ring log, structured counters, SMEM 421 modem crash string
```

---

## 4. Detailed Design

### 4.1 Fogona Driver Reliability & Lifecycle (`spikes/fogona-wifi-rfc/fogona_radio_fsm.c`)

- **PTK-encrypted EAPOL for GTK rekeys:** Change `station_wpa_tick()` to pass `clear = !peer_authorized` (and `0` once `key_installed >= 1` for pairwise key), matching IEEE 802.11i and Moto G Pure. Verify incoming post-auth non-EAPOL data frames have `Protected` (`p[1] & 0x40`) set on WPA2 links.
- **Stage-tracked `fg_driver_leave()` (no permanent bricking):**
  - Track `vdev_started`, `peer_created`, and `vdev_up` explicitly as WMI commands succeed.
  - Only send `VDEV_DOWN` if `vdev_up`, `PEER_DELETE` if `peer_created`, and `VDEV_STOP` if `vdev_started`.
  - Send an 802.11 Deauthentication frame (`reason = 3`, deauth leaving) before tearing down when `vdev_up` is true.
  - Always reset `station_tx_in_use = 0`, `eapol_length = 0`, `key_head = key_tail = key_installed = 0`, `station_descriptor = 0`, and `station_stage = JOIN_IDLE` even if a teardown WMI ack times out—record a `leave_timeout` counter instead of clearing `self.available`.
- **Link-loss detection & fast `relink()`:**
  - In `station_accept_management()`, accept `0xc0` (Deauth) and `0xa0` (Disassoc) from `station_bssid` while associated: record IEEE 802.11 reason code (`f[24] | f[25] << 8`), drop `peer_authorized`, and enter `RadioState::Reconnecting`.
  - In `service.rs`, also check `station_net_has_ip()` (`dhcp_supplied_address(&iface)`) while connected.
  - Transmit a 802.11 Null-Data frame every 30 s of TX/RX idle; enter `Reconnecting` on consecutive TX failures (e.g., 16 in a row, not 1) or beacon miss.
  - In `Reconnecting`, retry the current SSID's candidate BSSIDs with exponential backoff (0.5 s, 0.5 s, 2 s, 4 s … up to 30 s) while reporting `WIFI RECONNECTING` on `GET RADIO` and keeping `connected != 0` until explicit leave or give-up.
- **Wrong-password detection (`JOIN_AUTH` vs `JOIN_HANDSHAKE_TIMEOUT`):**
  - Count EAPOL M1 receptions (`eapol_m1_count`) and supplicant rejections (`result == -1 || result == -2`). Return `JOIN_AUTH` (52) when `eapol_m1_count >= 3` or supplicant rejects a frame; return `JOIN_HANDSHAKE_TIMEOUT` (57) on silence/timeout.
- **Capability alignment & security expansion:**
  - Gate HT/WMM IEs in `station::request()` on a driver capability flag so Fogona does not advertise HT/WMM to the AP unless `WMI_PEER_ASSOC` also configures `WMI_PEER_QOS | WMI_PEER_HT` and `station_data_rx()` handles A-MSDU/HT-Control.
  - Enable Open networks (`SCAN_OPEN`, skip 4-way handshake + `WMI_PEER_AUTHORIZE` immediately) in Phase 2, followed by `WIFI_SECRET` + `join.rs` (WPA3-SAE / PMF / 802.1X) and TKIP group cipher.
- **CE TX & GLINK resilience:**
  - Allow up to `CE_RX_COUNT - 2` in-flight descriptors in `wlan_htc_send()` instead of forcing `tx == hardware_read`.
  - Ignore/consume unknown non-fatal GLINK commands instead of killing `discovery.running`; sample SMEM item 421 (`live_crash_reason`) on `FOGONA_RADIO` builds when `modem_state` changes or GLINK stalls.

### 4.2 Scan, RSSI & Multi-BSSID Selection (`spikes/fogona-wifi-rfc/fogona_scan_roam.rs`)

- **RSSI/SNR capture:** In `modem_smem.c:926` (`tag == 44`), read `freq = word[0]` and `snr = word[1]` (`rssi_dbm = (int)snr - 95`), pass both into `fogona_station_beacon(data, len, freq, rssi_dbm)`, and store `rssi: i8` on `AccessPoint`.
- **Scan order, capacity, and eviction:**
  - Increase `MAX_APS` / `security[]` from 32 → 64.
  - Scan 5 GHz non-DFS + 2.4 GHz + 5 GHz DFS (with active probes on non-DFS channels for faster discovery and hidden SSIDs).
  - When full, evict the lowest-RSSI non-preferred BSSID instead of silently dropping new APs.
  - Separate modem-boot readiness from scan timeout (`wait_driver` starts the 12 s scan timer only once `wmi_scan_stage >= 3`) and treat `kind & 0x72` (`COMPLETED | DEQUEUED | PREEMPTED | START_FAILED`) as terminal scan events.
- **RSSI-aware multi-BSSID join:**
  - `select_candidates(results, ssid)` yields all joinable BSSIDs matching the SSID: 5 GHz with `rssi >= -72 dBm` (strongest first), then 2.4 GHz (strongest first), then weaker 5 GHz.
  - `join()` iterates candidates so a weak or busy AP automatically falls back to a stronger mesh AP or 2.4 GHz radio.
- **Connected scan:** Allow `EXECUTE RADIO 1` while `self.connected != 0` using a short off-channel WMI scan (`max_rest_time`, `min_rest_time` so the associated VDEV stays alive), updating `RESULTS` without disconnecting.

### 4.3 Open Runtime Wi-Fi Manager (`spikes/fogona-wifi-rfc/runtime_wifi_manager.rs`)

- **Preemptible `AutoConnector`:** When a user command (`scan`, `join`, `leave`, `radio off`) arrives while `self.auto_job` is true, mark the in-flight auto ticket as superseded/cancelled and enqueue the user's command next (or immediately once the current step finishes), never returning `"error busy"` to Settings for a background auto-scan.
- **Non-destructive network switch:**
  - When switching from A to B (`connected != 0 && connected != id_B`), do **not** blind-leave before verifying B: if connected scan is supported, keep `RESULTS` fresh; record `prev_ssid` + `prev_secret` so if joining B fails with `JOIN_NOT_FOUND` or `JOIN_NO_ANSWER`, Open Runtime can cleanly restore A (or immediately surface the failure while refreshing `wifi list`).
  - Pass SSID (or stable `(ssid, bssid)` candidate) so a re-scan never fails just because a BSSID hash wasn't the exact single AP heard on the second sweep.
- **Wire & `/dev/violet/sys` observability extensions (backwards-compatible):**
  - `GET SCAN i`: pack signed `rssi_dbm` (offset +128) in `arg` bits `8..15` (`0` = unknown), keeping channel in `0..7` and `SCAN_*` flags in `16..23`.
  - `wifi list`: append `rssi=-58` (optional field; old parsers ignore unknown keys).
  - `wifi state`: append `auto=0|1` (so Settings knows whether `busy` is user vs. auto-connector), `link=down|connecting|up|reconnecting|unavailable`, `rssi=-58`, `channel=132`, and keep `name` cached in Radio/Runtime even if a later scan omits the connected AP.
  - New `wifi info`: returns `ip=192.168.1.42 mask=255.255.255.0 gw=192.168.1.1 dns=192.168.1.1 bssid=aa:bb:cc:dd:ee:ff channel=132 rssi=-58 rekeys=4 deauth=0` for Settings › Wi-Fi › Details.
  - Avoid synchronous `request(GET, PROFILE, 0)` stalls in `wifi state`: cache Radio's state via async `Step::Check` or a shared read-only status page (like Audio's `audio_snapshot` in `runtime/process.rs:67`).

### 4.4 Settings & Home UX (`spikes/fogona-wifi-rfc/settings_wifi_ux.rs`)

- **Real signal bars:** Map `rssi_dbm` (`>= -55` → 3, `-67..-56` → 2, `-79..-68` → 1, `< -79` → 0; unknown → dim 2) in both `wifi_ui.rs` and Home's Wi-Fi badge.
- **Manage *any* saved network:**
  - Add an `(i)` info/details affordance on every saved row (and a **Saved networks** section below nearby networks for out-of-range saved SSIDs).
  - `Page::Details` works for both connected and disconnected saved networks: **Connect** (if disconnected & in range), **Disconnect** (if connected), **Change password**, and **Forget network**.
- **Transparent status & switching UX:**
  - Status card distinguishes `Connected`, `Reconnecting…`, `Connecting to <SSID>…` (including auto-connector!), `Scanning…`, `Wi-Fi off`, and `Wi-Fi unavailable`.
  - Add a **Wi-Fi On/Off toggle** in the header/status card.
  - Refresh `self.nets` after any join chain that ran a scan, and route errors to `self.message` on `Page::List` if the user pressed Back from `Page::Password` while joining.
  - Add a **Details diagnostics block** showing IPv4, Gateway, DNS, BSSID, Channel/Band, Signal (dBm), Security, and last error/deauth reason.
  - Home badge distinguishes `Connected` (with bars), `Reconnecting` (amber pulse), `Connecting` (cobalt pulse), and `Off`/`Unavailable`.

### 4.5 Fogona USB & Crash Observability (`FgWlanHandoff`)

Extend `struct FgWlanHandoff` (`targets/moto-g-play-2024/wlan/memory.h`) within its 4 KiB page:
- **16-entry circular event log** (`struct FgWlanEvent { uint32_t ms, code; uint64_t detail; }`) so auth status codes, WMI errors, scan aborts, deauth reasons, and key-install results survive routine TX traffic.
- **Structured counters:** `beacons_rx`, `scan_ok`, `scan_fail`, `auth_fail`, `assoc_fail`, `eapol_m1`, `eapol_ok`, `eapol_fail`, `gtk_rekeys`, `deauth_rx`, `last_deauth_reason`, `kickout_rx`, `tx_in_use_mask`, `tx_drops`, `rx_drops`, `leave_fail`, `glink_err`, `dhcp_ok`, `dhcp_fail`, `ipv4_addr`.
- **Modem crash capture:** Enable `live_crash_reason()` on `FOGONA_RADIO` builds and copy up to 128 bytes of SMEM item 421 into `FgWlanHandoff::crash_reason` so `fogona-host status` prints it directly.

---

## 5. Phased Plan & Verification

| Phase | Scope | Verification |
| --- | --- | --- |
| **Phase 1 (P0 Reliability)** | PTK-encrypted GTK EAPOL, stage-safe `fg_driver_leave()`, reset `station_tx_in_use`, Deauth/Disassoc RX, `JOIN_AUTH` (52) detection, HT/QoS alignment, DHCP lease check | Host unit tests for leave/EAPOL/deauth state; Moto G Play 30+ min soak across router-forced GTK rekeys & AP kicks |
| **Phase 2 (P0 Switchability)** | Connected scan on Fogona, RSSI-ranked 64-AP table + multi-BSSID fallback, preemptible Open Runtime auto-connector, Settings Forget/Edit on any saved network, Wi-Fi toggle, Back-during-join error fix | Host integration tests in `tests/integration/scenarios/wifi.rs` (switch A→B, failed switch rollback, stale-key forget, auto-connect preemption); handset multi-AP switch trials |
| **Phase 3 (P1 Observability)** | WMI `tag == 44` RSSI, `wifi state`/`wifi info` IP/BSSID/RSSI/rekeys, real signal bars in Settings & Home, `FgWlanHandoff` ring log + counters + SMEM 421 in `fogona-host status` | Host tests for `wifi list`/`state`/`info` parsing & UI previews (`WIFI_PREVIEW`); verify `fogona-host status` output on handset |
| **Phase 4 (Parity)** | Open networks (`SCAN_OPEN`), `WIFI_SECRET` + WPA3-SAE/PMF/802.1X, Null-Data keepalives, non-blocking Radio join/scan/DHCP | `make test-wpa`, host integration tests, handset trials against Open & WPA3 APs |

---

## 6. Open Questions

1. **Connected scan dwell budget on WCN3990:** Does `WMI_START_SCAN_CMDID` while `VDEV_UP` with `min_rest_time = 50 ms`, `max_rest_time = 500 ms` preserve audio/TCP latency on `fogona`, or should connected scans scan only non-DFS 5 GHz + 2.4 GHz first?
2. **HT20 + WMM on Fogona:** Earlier benchmarks (`targets/moto-g-play-2024/README.md`) saw lower throughput with HT20 than legacy OFDM. Should we strip HT/WMM from `fogona_station_request` immediately for spec compliance, and revisit HT/A-MPDU tuning separately once CE TX pipelining (`tx != hardware_read`) is fixed?
3. **Radio state snapshot page:** Should Radio publish a lock-free state page (like Audio's `audio_snapshot`) so `wifi state` and `wifi info` never block the Open Runtime even during a 16 s join or 30 s DHCP wait?
