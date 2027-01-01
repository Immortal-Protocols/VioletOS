/* Fogona station management over the WLAN firmware's WMI transport. */
#ifdef FOGONA_RADIO
extern void fogona_station_beacon(const uint8_t *, unsigned long, int, const uint8_t (*)[6]);
#else
extern void fogona_station_beacon(const uint8_t *, unsigned long);
#endif
#ifndef FOGONA_RADIO
extern unsigned fogona_station_select(const uint8_t *, unsigned long, uint8_t *, unsigned *);
#endif
/* Writes up to STATION_REQUEST_MAX bytes (station.rs REQUEST_MAX). */
enum { STATION_REQUEST_MAX = 192 };
extern unsigned long fogona_station_request(const uint8_t *, unsigned, uint8_t *);
extern unsigned fogona_station_response(const uint8_t *, unsigned long, const uint8_t *, unsigned);
extern unsigned long fogona_station_rates(uint8_t *);

enum JoinStage {
    JOIN_IDLE, JOIN_VDEV, JOIN_WAIT_VDEV, JOIN_PEER, JOIN_AUTH, JOIN_WAIT_AUTH,
    JOIN_ASSOC, JOIN_WAIT_ASSOC, JOIN_CONFIG_PEER, JOIN_UP, JOIN_ASSOCIATED, JOIN_FAILED,
    /* Before JOIN_VDEV, for a network whose address is not the interface's
       (station_address.h): delete it, wait for the firmware, make it again.
       After the others, so the numbers Radio reports for them stay. */
    JOIN_READDRESS, JOIN_WAIT_DELETE, JOIN_CREATE, JOIN_WAIT_CREATE,
};

static enum JoinStage station_stage;
#ifdef FOGONA_WPA
static unsigned peer_authorized;
#endif
static unsigned station_scan_done, station_freq, station_aid, station_caps, station_tries, station_descriptor;
static unsigned station_ssid_len;
static unsigned long station_due;
static uint8_t station_ssid[32], station_bssid[6];
#ifdef FOGONA_RADIO
static unsigned station_selected, vdev_started, peer_created, vdev_up;
static unsigned auth_refused, station_open;
#else
static unsigned station_written;

int fogona_usb_join_word(unsigned offset, unsigned data)
{
    if (station_ssid_len || station_stage!=JOIN_IDLE || offset!=station_written || offset>30)
        return 0;
    station_ssid[offset]=data;
    station_ssid[offset+1]=data>>8;
    station_written+=2;
    return 1;
}

int fogona_usb_join_commit(unsigned len)
{
    if (station_ssid_len || station_stage!=JOIN_IDLE || !len || len>32 ||
        (len+1)/2*2 != station_written) return 0;
    station_ssid_len=len;
    return 1;
}
#endif

#ifdef FOGONA_WPA
struct BeaconSecurity {
    uint8_t bssid[6], rsn[257], rsnxe[16];
    unsigned rsn_len, rsnxe_len;
};
#ifdef FOGONA_RADIO
static struct BeaconSecurity selected_security;
#else
static struct BeaconSecurity security[8];
#endif
static unsigned offered_assoc_len;
#ifndef FOGONA_RADIO
static unsigned security_count;
#endif
static uint8_t offered_assoc[32];

#ifndef FOGONA_RADIO
static void station_save_beacon_ies(const uint8_t *frame, unsigned count)
{
    const uint8_t *SSID=0,*rsn=0,*rsnxe=0;
    unsigned ssid_len=0,rsn_len=0,rsnxe_len=0;
    if (count<36) return;
    for (unsigned i=36;i+2<=count;) {
        unsigned tag=frame[i], size=frame[i+1];
        if (size>count-i-2) return;
        if (tag==0 && size<=32) { SSID=frame+i+2; ssid_len=size; }
        if (tag==48) { rsn=frame+i; rsn_len=size+2; }
        if (tag==244 && size+2<=16) { rsnxe=frame+i; rsnxe_len=size+2; }
        i+=2+size;
    }
    if (!SSID || !ssid_len || !rsn) return;
#ifndef FOGONA_RADIO
    if (ssid_len != station_ssid_len) return;
    for (unsigned i=0;i<ssid_len;++i) if (SSID[i]!=station_ssid[i]) return;
#endif
    unsigned slot=0;
    for (;slot<security_count;++slot) {
        unsigned i=0;
        for (;i<6 && security[slot].bssid[i]==frame[16+i];++i) {}
        if (i==6) break;
    }
    if (slot==sizeof(security)/sizeof(security[0])) return;
    struct BeaconSecurity *entry=&security[slot];
    for (unsigned i=0;i<6;++i) entry->bssid[i]=frame[16+i];
    for (unsigned i=0;i<rsn_len;++i) entry->rsn[i]=rsn[i];
    for (unsigned i=0;i<rsnxe_len;++i) entry->rsnxe[i]=rsnxe[i];
    entry->rsn_len=rsn_len;
    entry->rsnxe_len=rsnxe_len;
    if (slot==security_count) ++security_count;
}

#endif

static void station_save_assoc_ies(const uint8_t *frame, unsigned count)
{
    for (unsigned i=28;i+2<=count;) {
        unsigned size=frame[i+1]+2;
        if (size>count-i) return;
        if (frame[i]==48 && size<=sizeof(offered_assoc)) {
            for (unsigned j=0;j<size;++j) offered_assoc[j]=frame[i+j];
            offered_assoc_len=size;
            return;
        }
        i+=size;
    }
}
#endif

static void station_accept_management(const uint8_t *f, unsigned count, int rssi,
                                      void (*log_value)(const char *, unsigned long))
{
    if (f[0]==0x80 || f[0]==0x50) {
        if (f[0]==0x80) FG_WIFI_COUNT(beacons);
#ifdef FOGONA_RADIO
        if ((station_stage==JOIN_IDLE || station_stage==JOIN_ASSOCIATED) && wmi_scan_stage == 4 && !station_scan_done) {
#else
        if (station_ssid_len && station_stage==JOIN_IDLE) {
#endif
#ifdef FOGONA_RADIO
            fogona_station_beacon(f, count, rssi,
                station_stage == JOIN_ASSOCIATED && peer_authorized ? &station_bssid : 0);
#else
            (void)rssi;
            fogona_station_beacon(f,count);
#endif
#if defined(FOGONA_WPA) && !defined(FOGONA_RADIO)
            station_save_beacon_ies(f,count);
#endif
        }
        return;
    }
#ifdef FOGONA_RADIO
    if (station_stage == JOIN_ASSOCIATED && count >= 26 && (f[0] == 0xc0 || f[0] == 0xa0)) {
        unsigned broadcast = 1, local = 1;
        for (unsigned i = 0; i < 6; ++i) {
            if (f[10+i] != station_bssid[i] || f[16+i] != station_bssid[i]) return;
            broadcast &= f[4+i] == 255;
            local &= f[4+i] == wmi_mac[i];
        }
        if (local || broadcast) {
            FG_WIFI_COUNT(peer_disconnect);
            fg_wifi_event(FG_LINK_LOST, f[24] | (unsigned)f[25] << 8);
            log_value("wlan: AP disconnected station, reason ", f[24] | (unsigned)f[25] << 8);
            station_stage = JOIN_FAILED;
        }
        return;
    }
#endif
    if (station_stage!=JOIN_WAIT_AUTH && station_stage!=JOIN_WAIT_ASSOC) return;
    unsigned assoc=station_stage==JOIN_WAIT_ASSOC;
    unsigned outcome=fogona_station_response(f,count,wmi_mac,assoc);
    if (!outcome) return;
    log_value(assoc ? "wlan join: association accepted " : "wlan join: authentication accepted ",
              outcome!=~0u);
    if (outcome==~0u) {
        if (assoc) FG_WIFI_COUNT(assoc_fail);
        station_stage=JOIN_FAILED;
        return;
    }
    if (assoc) {
        station_caps=f[24]|(unsigned)f[25]<<8;
        station_aid=outcome-1;
        station_stage=JOIN_CONFIG_PEER;
    } else {
        station_tries=0;
        station_stage=JOIN_ASSOC;
    }
}

static int station_mgmt_tx(unsigned association, void (*log_value)(const char *, unsigned long))
{
    uint8_t frame[STATION_REQUEST_MAX]={0}, packet[104]={0};
    unsigned length;
    if (association) {
        length=fogona_station_request(wmi_mac,1,frame);
    } else {
        frame[0]=0xb0;
        frame[26]=1;
        for (unsigned i=0;i<6;++i) {
            frame[4+i]=station_bssid[i];
            frame[10+i]=wmi_mac[i];
            frame[16+i]=station_bssid[i];
        }
        length=30;
    }
    if (!length || length>sizeof(frame) || station_descriptor>=12) return 0;
#ifdef FOGONA_WPA
    if (association && !offered_assoc_len) station_save_assoc_ies(frame,length);
#endif
    static unsigned prepared;
    unsigned first=1u<<association;
    if (!(prepared&first)) log_value("wlan join: management frame bytes ",length);
    unsigned descriptor=station_descriptor+1;
    unsigned scratch=0x1b0000+256*descriptor;
    volatile uint8_t *buffer=(volatile uint8_t *)(unsigned long)(WLAN_DMA_PA+scratch);
    for (unsigned i=0;i<sizeof(frame);++i)
        buffer[i]=i<length?frame[i]:0;
    fence();
    if (!(prepared&first)) {
        log_value("wlan join: management frame staged ",association);
        prepared|=first;
    }
    unsigned prefix=length<64?(length+3)&~3u:64;
    wlfw_put(packet,0x7008,4);
    wlfw_put(packet+4,(0x1a6u<<16)|28,4);
    wlfw_put(packet+12,descriptor,4);
    wlfw_put(packet+20,WLAN_DMA_IOVA+scratch,8);
    wlfw_put(packet+28,length,4);
    wlfw_put(packet+32,prefix,4);
    wlfw_put(packet+36,(0x11u<<16)|prefix,4);
    for (unsigned i=0;i<prefix;++i) packet[40+i]=i<length?frame[i]:0;
    if (!wlan_htc_send(wmi_endpoint,packet,40+prefix)) return 0;
    station_descriptor=descriptor;
    return 1;
}

static void station_poll(void (*log_value)(const char *, unsigned long))
{
    unsigned long now=read_counter(), hz=read_cntfrq();
#ifndef FOGONA_RADIO
    if (station_stage==JOIN_IDLE && station_ssid_len && station_scan_done) {
        unsigned selected=fogona_station_select(station_ssid,station_ssid_len,station_bssid,&station_freq);
        log_value("wlan join: saved network match (0 absent, 1 WPA2, 2 other) ",selected);
        station_stage=selected==1?JOIN_VDEV:JOIN_FAILED;
    }
#endif
#ifdef FOGONA_RADIO
    if (station_stage==JOIN_READDRESS || station_stage==JOIN_CREATE) {
        /* Not while a scan runs on the interface. */
        if (station_stage==JOIN_READDRESS && wmi_scan_stage==4 && !station_scan_done && !wlan_scan_failed) return;
        unsigned words[FG_VDEV_CREATE_WORDS];
        unsigned n=station_stage==JOIN_READDRESS ? fg_vdev_delete(words) : fg_vdev_create(words, wmi_wanted);
        uint8_t command[4*FG_VDEV_CREATE_WORDS];
        for (unsigned i=0;i<n;++i) wlfw_put(command+4*i,words[i],4);
        if (!wlan_htc_send(wmi_endpoint,command,4*n)) return;
        if (station_stage==JOIN_CREATE) {
            for (unsigned i=0;i<6;++i) wmi_mac[i]=wmi_wanted[i];
            /* The new interface has none of the old one's settings. */
            save_delay_sent=power_save=0;
        }
        log_value("wlan join: interface readdressed, step ",station_stage);
        station_due=now+(station_stage==JOIN_READDRESS ? hz : hz/10);
        station_stage=station_stage==JOIN_READDRESS ? JOIN_WAIT_DELETE : JOIN_WAIT_CREATE;
        return;
    }
    if (station_stage==JOIN_WAIT_DELETE || station_stage==JOIN_WAIT_CREATE) {
        if (now<station_due) return;
        /* A firmware that does not answer a delete has still done it. */
        station_stage=station_stage==JOIN_WAIT_DELETE ? JOIN_CREATE : JOIN_VDEV;
        return;
    }
#endif
    if (station_stage==JOIN_WAIT_VDEV || station_stage==JOIN_WAIT_AUTH || station_stage==JOIN_WAIT_ASSOC) {
        if (now<station_due) return;
        if (station_stage==JOIN_WAIT_VDEV || station_tries>=3) {
            log_value("wlan join: timed out at stage ",station_stage);
            station_stage=JOIN_FAILED;
            return;
        }
        station_stage=station_stage==JOIN_WAIT_AUTH?JOIN_AUTH:JOIN_ASSOC;
    }
    if (station_stage==JOIN_AUTH || station_stage==JOIN_ASSOC) {
        unsigned assoc=station_stage==JOIN_ASSOC;
#ifdef FOGONA_WPA
        static unsigned logged;
        unsigned bit=1u<<assoc;
        if (!(logged&bit)) {
            log_value("wlan join: building station management frame ",assoc);
            logged|=bit;
        }
#endif
        if (station_mgmt_tx(assoc,log_value)) {
            station_stage=assoc?JOIN_WAIT_ASSOC:JOIN_WAIT_AUTH;
            station_due=now+hz/2;
            ++station_tries;
            log_value(assoc?"wlan join: association request sent ":"wlan join: authentication request sent ",
                      station_tries);
        }
        return;
    }
    uint8_t packet[128]={0};
    unsigned count=0;
    if (station_stage==JOIN_VDEV) {
        wlfw_put(packet,0x5003,4);
        wlfw_put(packet+4,(0x58u<<16)|72,4);
        wlfw_put(packet+16,100,4);
        wlfw_put(packet+20,1,4);
        wlfw_put(packet+80,(0x50u<<16)|24,4);
        wlfw_put(packet+84,station_freq,4);
        wlfw_put(packet+88,station_freq,4);
        wlfw_put(packet+96,station_freq<5000?1:0,4);
        wlfw_put(packet+100,(20u<<8)|(20u<<16),4);
        wlfw_put(packet+104,20u<<8,4);
        wlfw_put(packet+108,0x12u<<16,4);
        count=112;
    } else if (station_stage==JOIN_PEER) {
        wlfw_put(packet,0x6001,4);
        wlfw_put(packet+4,(0x61u<<16)|16,4);
        for (unsigned i=0;i<6;++i) packet[12+i]=station_bssid[i];
        count=24;
    } else if (station_stage==JOIN_CONFIG_PEER) {
        uint8_t rates[16];
        unsigned n=fogona_station_rates(rates);
        unsigned rate_bytes=(n+3)&~3u;
        wlfw_put(packet,0x6005,4);
        wlfw_put(packet+4,(0x65u<<16)|76,4);
        for (unsigned i=0;i<6;++i) packet[8+i]=station_bssid[i];
        wlfw_put(packet+20,1,4);
        wlfw_put(packet+24,station_aid,4);
#ifdef FOGONA_RADIO
        wlfw_put(packet+28,station_open ? 1 : 5,4);
#else
        wlfw_put(packet+28,5,4);
#endif
        wlfw_put(packet+32,station_caps,4);
        wlfw_put(packet+36,1,4);
        wlfw_put(packet+56,1,4); /* One spatial stream. */
        wlfw_put(packet+64,station_freq<5000?1:0,4);
        wlfw_put(packet+76,n,4);
        wlfw_put(packet+84,(0x11u<<16)|rate_bytes,4);
        for (unsigned i=0;i<n;++i) packet[88+i]=rates[i];
        wlfw_put(packet+88+rate_bytes,0x11u<<16,4);
        wlfw_put(packet+92+rate_bytes,(0x66u<<16)|16,4);
        count=112+rate_bytes;
    } else if (station_stage==JOIN_UP) {
        wlfw_put(packet,0x5005,4);
        wlfw_put(packet+4,(0x5cu<<16)|16,4);
        wlfw_put(packet+12,station_aid,4);
        for (unsigned i=0;i<6;++i) packet[16+i]=station_bssid[i];
        count=24;
    }
    if (!count || !wlan_htc_send(wmi_endpoint,packet,count)) return;
    log_value("wlan join: station command sent ",wlfw_get(packet,4));
    if (station_stage==JOIN_VDEV) station_due=now+2*hz;
#ifdef FOGONA_RADIO
    if (station_stage == JOIN_VDEV) vdev_started = 1;
    if (station_stage == JOIN_PEER) peer_created = 1;
    if (station_stage == JOIN_UP) vdev_up = 1;
#endif
    ++station_stage;
    if (station_stage==JOIN_ASSOCIATED) log_value("wlan join: associated, waiting for EAPOL ",1);
}
