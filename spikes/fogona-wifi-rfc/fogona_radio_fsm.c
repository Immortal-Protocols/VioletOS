/* RFC SKELETON (non-compiling): Fogona WLAN driver reliability & observability
 * Covers: PTK-encrypted GTK EAPOL, stage-safe leave, TX bitmap reset, Deauth/Disassoc RX,
 * JOIN_AUTH (52) vs timeout (57), WMI tag 44 RSSI capture, and ring-log handoff telemetry.
 */
#include <stdint.h>
#include <stddef.h>

enum FgEventCode {
    FG_EV_SCAN_START = 1, FG_EV_SCAN_DONE, FG_EV_SCAN_FAIL,
    FG_EV_AUTH_FAIL, FG_EV_ASSOC_FAIL, FG_EV_EAPOL_M1, FG_EV_EAPOL_OK,
    FG_EV_EAPOL_FAIL, FG_EV_GTK_REKEY, FG_EV_DEAUTH_RX, FG_EV_KICKOUT,
    FG_EV_LEAVE_TIMEOUT, FG_EV_GLINK_ERR, FG_EV_DHCP_OK, FG_EV_DHCP_FAIL,
};

struct FgWlanEvent { uint32_t ms, code; uint64_t detail; };

struct FgWlanTelemetry {
    uint32_t ev_head;
    struct FgWlanEvent events[16];
    uint32_t beacons_rx, scan_ok, scan_fail, auth_fail, assoc_fail;
    uint32_t eapol_m1, eapol_ok, eapol_fail, gtk_rekeys;
    uint32_t deauth_rx, last_deauth_reason, kickout_rx;
    uint32_t tx_drops, rx_drops, leave_fail, glink_err;
    uint32_t ipv4_addr, gw_addr, dns_addr;
    int32_t  rssi_dbm;
    uint32_t channel;
    uint8_t  bssid[6], pad[2];
    char     crash_reason[128]; /* SMEM item 421 captured on modem fault */
};

static struct FgWlanTelemetry *fg_tel;
static unsigned vdev_started, peer_created, vdev_up;
static unsigned peer_authorized, supplicant_state, station_stage, station_selected;
static unsigned station_tx_in_use, eapol_length, eapol_m1_count, eapol_rejected;
static unsigned key_head, key_tail, key_installed, station_descriptor, station_tries;
static uint8_t  station_bssid[6], wmi_mac[6], eapol_out[768];

static void fg_record(enum FgEventCode code, uint64_t detail) {
    uint32_t slot = fg_tel->ev_head++ & 15u;
    fg_tel->events[slot] = (struct FgWlanEvent){ radio_monotonic_ms(), code, detail };
}

/* 1. Extract frequency + SNR/RSSI from WMI_MGMT_RX TLV tag 44 (wmi_mgmt_rx_hdr). */
static void wmi_mgmt_rx_parse(const volatile uint8_t *p, unsigned bytes) {
    unsigned frame_size = 0, freq_mhz = 0;
    int rssi_dbm = -127;
    for (unsigned off = 12; off + 4 <= bytes + 8; ) {
        unsigned len = p[off] | (p[off + 1] << 8), tag = p[off + 2] | (p[off + 3] << 8);
        off += 4;
        if (len > bytes + 8 - off) break;
        if (tag == 44 && len >= 24) {
            freq_mhz   = wlan_dma_load32(p + off + 0);
            unsigned snr = wlan_dma_load32(p + off + 4);
            rssi_dbm   = (int)snr - 95; /* Qualcomm WCN3990 SNR -> dBm estimate */
            frame_size = wlan_dma_load32(p + off + 16);
        } else if (tag == 17 && frame_size >= 24 && frame_size <= len) {
            station_accept_management(p + off, frame_size, freq_mhz, rssi_dbm);
        }
        off += len;
    }
}

/* 2. Handle Deauth (0xc0) & Disassoc (0xa0) instead of silently dropping them. */
static void station_accept_management(const uint8_t *f, unsigned n, unsigned freq, int rssi) {
    uint8_t subtype = f[0] & 0xfc;
    if (subtype == 0x80 || subtype == 0x50) {
        fg_tel->beacons_rx++;
        if (peer_authorized && memcmp(f + 16, station_bssid, 6) == 0)
            fg_tel->rssi_dbm = rssi;
        fogona_station_beacon(f, n, freq, rssi);
        return;
    }
    if ((subtype == 0xc0 || subtype == 0xa0) && n >= 26 &&
        memcmp(f + 16, station_bssid, 6) == 0 &&
        (memcmp(f + 4, wmi_mac, 6) == 0 || (f[4] & 1))) {
        uint16_t reason = f[24] | ((uint16_t)f[25] << 8);
        fg_tel->deauth_rx++;
        fg_tel->last_deauth_reason = reason;
        fg_record(FG_EV_DEAUTH_RX, ((uint64_t)subtype << 16) | reason);
        peer_authorized = 0;
        station_stage = JOIN_FAILED; /* Triggers relink() in service.rs */
        return;
    }
    /* ... existing auth/assoc response handling ... */
}

/* 3. Encrypt EAPOL once pairwise key is active (fixes WPA2 GTK group rekeys)
 *    and distinguish wrong password (JOIN_AUTH = 52) from timeout (57). */
static void station_wpa_tick_fixed(void) {
    /* ... open supplicant & poll timers ... */
    if (eapol_length) {
        /* PTK installed => GTK Message 2 MUST be encrypted (clear = 0). */
        unsigned clear = !peer_authorized;
        if (station_send_data(station_bssid, 0x888e, eapol_out, eapol_length, clear)) {
            if (peer_authorized) {
                fg_tel->gtk_rekeys++;
                fg_record(FG_EV_GTK_REKEY, fg_tel->gtk_rekeys);
            }
            station_wipe(eapol_out, eapol_length);
            eapol_length = 0;
        }
    }
}

int fg_driver_link_status(void) {
    if (peer_authorized) return 1;
    if (supplicant_state == 3)
        return (eapol_rejected || eapol_m1_count >= 3) ? -3 /* JOIN_AUTH */ : -2 /* TIMEOUT */;
    if (!discovery.running || station_stage == JOIN_FAILED) return -1;
    return 0;
}

/* 4. Stage-aware leave: send Deauth, tear down only active firmware state,
 *    always reset TX descriptor bitmap & local FSM (never bricks self.available). */
int fg_driver_leave_fixed(void) {
    if (!station_selected && !vdev_started && !peer_created && !vdev_up) return 1;
    if (vdev_up) {
        station_send_deauth(station_bssid, 3 /* DEAUTH_LEAVING */);
    }
    peer_authorized = 0;
    station_wpa_close();
    station_wipe(eapol_out, sizeof(eapol_out));
    eapol_length = eapol_m1_count = eapol_rejected = 0;
    key_head = key_tail = key_installed = 0;

    int clean = 1;
    if (vdev_up && !fg_station_command(0x5007 /* VDEV_DOWN */, 0x5e, 4)) clean = 0;
    if (peer_created && !fg_station_command(0x6002 /* PEER_DELETE */, 0x62, 12)) clean = 0;
    if (vdev_started) {
        station_stopped = 0;
        if (!fg_station_command(0x5006 /* VDEV_STOP */, 0x5d, 4) || !wait_stopped(1000)) {
            clean = 0;
            fg_tel->leave_fail++;
            fg_record(FG_EV_LEAVE_TIMEOUT, station_stage);
        }
    }
    /* Always reclaim local state so Wi-Fi remains usable after partial-join cleanup. */
    vdev_up = peer_created = vdev_started = 0;
    station_tx_in_use = 0;
    station_selected = supplicant_state = station_tries = station_descriptor = 0;
    station_stage = JOIN_IDLE;
    return clean; /* Caller logs warning but does NOT permanently clear self.available */
}
