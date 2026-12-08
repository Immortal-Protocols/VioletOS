#include "htt_tx.h"
#include <stddef.h>

extern int station_wpa_open(void *,const uint8_t *,const uint8_t *,const uint8_t *,size_t,
                            const uint8_t *,size_t,const uint8_t *,size_t,const uint8_t *,
                            int,int,const uint8_t *,int,const uint8_t *,size_t,const uint8_t *,size_t);
extern int station_wpa_rx(const uint8_t *,size_t);
extern void station_wpa_poll(void);

enum { STATION_PMK_BYTES=32, STATION_ENTROPY_BYTES=96 };
#ifdef FOGONA_RADIO
static uint8_t station_secret[STATION_PMK_BYTES];
static unsigned secret_ready;
#else
static uint8_t station_secret[STATION_PMK_BYTES+STATION_ENTROPY_BYTES];
static unsigned secret_n, secret_ready, entropy_pos;
#endif
static unsigned supplicant_state, key_head, key_tail, key_installed;
static unsigned station_rx_producer=HTT_RX_COUNT-1, station_tx_in_use;
static unsigned station_tx_base; /* 16-slot window in the 1056-entry HTT bank */
static uint8_t driver_key[4][120];
static uint8_t eapol_out[768];
static unsigned eapol_length;
#ifdef FOGONA_RADIO
#include "gtk_witness.h"
static struct FgGtkWitness gtk_witness;
static unsigned eapol_m1_count;
#endif
static unsigned long eapol_deadline;
#ifdef FOGONA_RADIO
extern unsigned ticks_per_ms;
#else
unsigned ticks_per_ms=19200;

unsigned ticks(void) { return (unsigned)read_counter(); }
#endif

static void station_wipe(void *p, unsigned length)
{
    volatile uint8_t *bytes=p;
    for (unsigned i=0;i<length;++i) bytes[i]=0;
}

#ifndef FOGONA_RADIO
int fogona_usb_secret_word(unsigned offset, unsigned data)
{
    if (secret_ready || offset!=secret_n || offset+1>=sizeof(station_secret)) return 0;
    station_secret[offset]=data;
    station_secret[offset+1]=data>>8;
    secret_n+=2;
    return 1;
}

int fogona_usb_secret_commit(void)
{
    if (!station_ssid_len || secret_ready || secret_n!=sizeof(station_secret)) return 0;
    secret_ready=1;
    entropy_pos=STATION_PMK_BYTES;
    return 1;
}

int radio_random(uint8_t *bytes, size_t length)
{
    if (!secret_ready || length>sizeof(station_secret)-entropy_pos) return -1;
    for (size_t i=0;i<length;++i) bytes[i]=station_secret[entropy_pos+i];
    station_wipe(station_secret+entropy_pos,length);
    entropy_pos+=length;
    return 0;
}

#endif

int radio_send_eapol(void *ctx, const uint8_t *data, size_t count)
{
    (void)ctx;
    if (eapol_length || count<4 || count>sizeof(eapol_out)) return -1;
    for (size_t i=0;i<count;++i) eapol_out[i]=data[i];
    eapol_length=count;
    return 0;
}

int radio_set_ccmp(void *ctx, int pair, int idx, const uint8_t *key,
                   const uint8_t *seq, size_t n)
{
    (void)ctx;
    if (idx<0 || idx>3 || n>8 || key_tail-key_head>=4) return -1;
    uint8_t *p=driver_key[key_tail++%4];
    station_wipe(p,120);
    wlfw_put(p,0x5009,4);
    wlfw_put(p+4,(0x60u<<16)|92,4);
    for (unsigned i=0;i<6;++i) p[12+i]=station_bssid[i];
    wlfw_put(p+20,idx,4);
    wlfw_put(p+24,pair?0:1,4);
    wlfw_put(p+28,4,4);
    for (size_t i=0;i<n;++i) p[32+i]=seq[i];
    wlfw_put(p+88,16,4);
    wlfw_put(p+100,(0x11u<<16)|16,4);
    for (unsigned i=0;i<16;++i) p[104+i]=key[i];
    return 0;
}

int radio_set_igtk(void *ctx, int idx, const uint8_t *key, const uint8_t *pn)
{
    (void)ctx; (void)idx; (void)key; (void)pn;
    return -1;
}

static int station_send_data(const uint8_t *destination, unsigned ether_type,
                             const uint8_t *data, unsigned count, unsigned clear)
{
    enum { TX_ARENA=0x1c0000, TX_COUNT=16, TX_LEN=2048 };
    if (count>TX_LEN-32) return 0;
    unsigned id=0;
    while (id<TX_COUNT && (station_tx_in_use&(1u<<id))) ++id;
    if (id==TX_COUNT) { FG_WIFI_COUNT(tx_busy); return 0; }
    unsigned offset=TX_ARENA+id*TX_LEN, frame_io=WLAN_DMA_IOVA+offset;
    unsigned cookie=station_tx_base+id;
    unsigned desc=HTT_TX_BANK+cookie*FG_HTT_TX_DESC_WORDS*sizeof(uint32_t);
    volatile uint8_t *frame=(volatile uint8_t *)(unsigned long)(WLAN_DMA_PA+offset);
    for (unsigned i=0;i<32;++i) frame[i]=0;
    frame[0]=8;
    frame[1]=clear?1:0x41;
    for (unsigned i=0;i<6;++i) {
        frame[4+i]=station_bssid[i];
        frame[10+i]=wmi_mac[i];
        frame[16+i]=destination[i];
    }
    frame[24]=0xaa; frame[25]=0xaa; frame[26]=3;
    frame[30]=ether_type>>8; frame[31]=ether_type;
    for (unsigned i=0;i<count;++i) frame[32+i]=data[i];
    unsigned frame_size=32+count;
    fg_htt_tx_fragment(word(WLAN_DMA_PA+desc), frame_io, frame_size);
    fence();
    uint8_t p[72]={1,0x21};
    if (clear) p[1]|=4;
    wlfw_put(p+2,(16u<<6)|(1u<<11),2);
    wlfw_put(p+4,frame_size,2);
    wlfw_put(p+6,cookie,2);
    wlfw_put(p+8,WLAN_DMA_IOVA+desc,8);
    wlfw_put(p+16,0xffff,4);
    unsigned prefetch=frame_size<50?frame_size:50;
    for (unsigned i=0;i<prefetch;++i) p[20+i]=frame[i];
    if (!wlan_htc_send(htt_endpoint,p,20+((prefetch+3)&~3u))) { FG_WIFI_COUNT(tx_busy); return 0; }
    station_tx_in_use|=1u<<id;
    FG_WIFI_COUNT(tx_submitted);
#ifdef FOGONA_RADIO
    FG_WIFI_METRICS->tx_slots = station_tx_in_use;
#endif
    return 1;
}

struct FgRxDescriptor {
    const volatile uint32_t *words;
    uint32_t attention;
    int normal_indication;
};

#ifdef FOGONA_RADIO
#include "htt_rx.h"

/* Received Ethernet frames waiting for lwIP. One HTT indication can carry
   many; past the queue they are dropped (and TCP resends them), which held
   downloads to about 14 Mbps with 8. 32 fit Radio's 256 KiB of RAM. */
#define FG_RX_DEPTH 32
static struct { unsigned len; uint8_t data[1518]; } ethernet_rx[FG_RX_DEPTH];
static unsigned ethernet_head, ethernet_tail;

static enum FgRxProtection station_rx_protection(const struct FgRxDescriptor *rx)
{
    // Offload/fragment indications and unfinished buffers may not contain
    // the ordinary descriptor fields. Leave them on the existing path.
    enum FgRxProtection result = FG_RX_UNCLASSIFIED;
    if (rx->normal_indication && (rx->attention & FG_RX_MSDU_DONE)) {
        // rx_msdu_start_common.info1 and rx_msdu_end_common.info0.
        result = fg_rx_protection(rx->normal_indication, rx->attention, rx->words[FG_RX_MPDU_START],
                                  rx->words[FG_RX_MSDU_START + 2], rx->words[FG_RX_MSDU_END + 4]);
    }
    volatile uint32_t *count = &FG_WIFI_METRICS->rx_wpa2_unclassified;
    if (result == FG_RX_CONFIRMED) count = &FG_WIFI_METRICS->rx_wpa2_ccmp_confirmed;
    if (result == FG_RX_REJECTED) count = &FG_WIFI_METRICS->rx_wpa2_rejected;
    if (*count != UINT32_MAX) ++*count;
    return result;
}

static void station_ether_rx(const volatile uint8_t *frame, unsigned hdr, unsigned n,
                             const struct FgRxDescriptor *rx)
{
    if (ethernet_tail - ethernet_head >= FG_RX_DEPTH) { FG_WIFI_COUNT(rx_queue_full); return; }
    if ((frame[4] & 1) == 0) {
        unsigned i = 0;
        while (i < 6 && frame[4 + i] == wmi_mac[i]) ++i;
        if (i < 6) return;
    }
    unsigned len = 14 + n - hdr - 8;
    if (len > sizeof(ethernet_rx[0].data)) return;
    if (!station_open && station_rx_protection(rx) == FG_RX_REJECTED) return;
    unsigned slot = ethernet_tail % FG_RX_DEPTH;
    uint8_t *out = ethernet_rx[slot].data;
    for (unsigned i = 0; i < 6; ++i) {
        out[i] = frame[4 + i];
        out[6 + i] = frame[16 + i];
    }
    fg_htt_copy_rx(out + 12, frame + hdr + 6, len - 12);
    ethernet_rx[slot].len = len;
    ++ethernet_tail;
    FG_WIFI_COUNT(rx_delivered);
}
#else
#include "fogona-dhcp.inc"
#endif

static void station_data_rx(const struct FgRxDescriptor *rx, unsigned n,
                            void (*log_value)(const char *, unsigned long))
{
    const volatile uint8_t *p = (const volatile uint8_t *)(rx->words + FG_RX_PAYLOAD);
    if (n<32 || (p[0]&0x0c)!=8 || (p[1]&3)!=2 || !supplicant_state) return;
    for (unsigned i=0;i<6;++i)
        if (p[10+i]!=station_bssid[i]) return;
    unsigned hdr=(p[0]&0x80)?26:24;
    if (n<hdr+8 || p[hdr]!=0xaa || p[hdr+1]!=0xaa || p[hdr+2]!=3 ||
        p[hdr+3] || p[hdr+4] || p[hdr+5]) return;
    unsigned type=(unsigned)p[hdr+6]<<8|p[hdr+7];
    if (type!=0x888e) {
#ifdef FOGONA_RADIO
        if (peer_authorized) station_ether_rx(p, hdr, n, rx);
#else
        if (peer_authorized && (p[4]&1 || net_match(p+4,wmi_mac,6)))
            dhcp_receive(type,p+hdr+8,n-hdr-8,log_value);
#endif
        return;
    }
#ifdef FOGONA_RADIO
    if (station_open) return;
#endif
    for (unsigned i=0;i<6;++i)
        if (p[4+i]!=wmi_mac[i] || p[16+i]!=station_bssid[i]) return;
    unsigned count=n-hdr-8;
    uint8_t data[768];
    if (count<4 || count>sizeof(data)) return;
    for (unsigned i=0;i<count;++i) data[i]=p[hdr+8+i];
    if (count>=7 && data[1]==3)
        log_value("wlan WPA2: received key-info flags ",(unsigned)data[5]<<8|data[6]);
    int result=station_wpa_rx(data,count);
    log_value("wlan WPA2: EAPOL RX result plus two ",(unsigned)(result+2));
#ifdef FOGONA_RADIO
    if (supplicant_state == 1 && result == -1) {
        if (!auth_refused) FG_WIFI_COUNT(eapol_fail);
        auth_refused = 1;
    }
    if (supplicant_state == 1 && result == 0 && count >= 99 && data[1] == 3 &&
        ((((unsigned)data[5] << 8 | data[6]) & 0x03c8) == 0x0088)) {
        ++eapol_m1_count;
        FG_WIFI_COUNT(eapol_m1);
    }
#endif
    if (result==1) supplicant_state=2;
    else if (result==-1) supplicant_state=3;
}

static void station_htt_event(const volatile uint8_t *p, unsigned n,
                              void (*log_value)(const char *, unsigned long))
{
    if (n<4) return;
    if (p[0]==7) {
        unsigned count=p[2];
        if (count>(n-4)/2) return;
        for (unsigned i=0;i<count;++i) {
            unsigned id=p[4+2*i]|(unsigned)p[5+2*i]<<8;
            unsigned slot = id - station_tx_base;
            if (slot >= 16 || !(station_tx_in_use & (1u << slot))) continue;
            station_tx_in_use &= ~(1u << slot);
#ifdef FOGONA_RADIO
            FG_WIFI_METRICS->tx_slots = station_tx_in_use;
            unsigned status = p[1] & 7;
            if (status == 2) FG_WIFI_COUNT(tx_no_ack); // HTT_DATA_TX_STATUS_NO_ACK
            if (peer_authorized && station_stage == JOIN_ASSOCIATED) {
                if (status == 0) no_ack_streak = 0;
                else if (status == 2 && ++no_ack_streak == 16) {
                    fg_wifi_event(FG_LINK_LOST, 0);
                    station_stage = JOIN_FAILED;
                }
            }
#endif
        }
        log_value("wlan WPA2: HTT TX status ",p[1]&7);
        return;
    }
    if (p[0]!=0x12 || n<8 || !htt_rx_posted) return;
#ifndef FOGONA_RADIO
    if (station_stage!=JOIN_ASSOCIATED) return;
#endif
    /* Firmware can complete RX buffers during a passive scan. Return them
       even when there is no station link to deliver them to. */
    unsigned count=p[6]|(unsigned)p[7]<<8;
    if (count>(n-8)/12 || count>HTT_RX_COUNT) return;
    static unsigned logged;
    int normal_indication = fg_rx_normal_indication(p[1], p[4]); // info and vdev in htt_rx_in_ord_ind
    volatile unsigned long *ring=(volatile unsigned long *)(unsigned long)(WLAN_DMA_PA+HTT_PTRS);
    for (unsigned i=0;i<count;++i) {
        unsigned offset=8+12*i;
        unsigned addr=wlan_dma_load32(p+offset);
        if (wlan_dma_load32(p+offset+4) || addr<WLAN_DMA_IOVA+HTT_FRAME) continue;
        unsigned index=addr-(WLAN_DMA_IOVA+HTT_FRAME);
        if (index%HTT_FRAME_SIZE || index>=HTT_RX_COUNT*HTT_FRAME_SIZE) continue;
        unsigned length=p[offset+8]|(unsigned)p[offset+9]<<8;
        if (station_stage==JOIN_ASSOCIATED && length>=32 && length<=HTT_FRAME_SIZE-4*FG_RX_PAYLOAD) {
            if (logged++<4) log_value("wlan WPA2: HTT data candidate bytes ",length);
            const volatile uint32_t *desc = word(WLAN_DMA_PA+HTT_FRAME+index);
            struct FgRxDescriptor rx = {desc, desc[FG_RX_ATTENTION], normal_indication};
            if (!(rx.attention & 0x60010000u))
                station_data_rx(&rx, length, log_value);
        }
        dma_write(WLAN_DMA_PA+HTT_FRAME+index+4*FG_RX_ATTENTION,0);
        ring[station_rx_producer]=addr;
        station_rx_producer=(station_rx_producer+1)%HTT_RX_COUNT;
    }
    fence();
    dma_write(WLAN_DMA_PA+HTT_INDEX,station_rx_producer);
}

static void station_wpa_tick(void (*log_value)(const char *, unsigned long))
{
    if (station_stage!=JOIN_ASSOCIATED || !secret_ready || supplicant_state==3) return;
#ifdef FOGONA_RADIO
    if (station_open) supplicant_state = 2;
#endif
    if (!supplicant_state) {
#ifdef FOGONA_RADIO
        extern unsigned fg_station_security(uint8_t *, uint8_t *, unsigned *);
        struct BeaconSecurity *entry = &selected_security;
        entry->rsn_len = fg_station_security(entry->rsn, entry->rsnxe, &entry->rsnxe_len);
        if (!entry->rsn_len || !offered_assoc_len) {
            supplicant_state = 3;
            return;
        }
#else
        unsigned idx=0;
        while (idx<security_count) {
            unsigned i = 0;
            while (i < 6 && security[idx].bssid[i] == station_bssid[i]) ++i;
            if (i == 6) break;
            ++idx;
        }
        if (idx==security_count || !offered_assoc_len) {
            log_value("wlan WPA2: missing selected network security information ",1);
            supplicant_state=3;
            return;
        }
        struct BeaconSecurity *entry=&security[idx];
#endif
        log_value("wlan WPA2: opening supplicant ",entry->rsn_len);
        ticks_per_ms=read_cntfrq()/1000;
        int rc=station_wpa_open(&supplicant_state,wmi_mac,station_bssid,station_ssid,station_ssid_len,
                               entry->rsn,entry->rsn_len,offered_assoc,offered_assoc_len,
                               station_secret,2,0,0,0,entry->rsnxe,entry->rsnxe_len,0,0);
        station_wipe(station_secret,STATION_PMK_BYTES);
        supplicant_state=rc?3:1;
        eapol_deadline=read_counter()+8*read_cntfrq();
        log_value("wlan WPA2: supplicant initialized ",!rc);
    }
    if (supplicant_state==1 && read_counter()>=eapol_deadline) {
        supplicant_state=3;
#ifdef FOGONA_RADIO
        if (!auth_refused) FG_WIFI_COUNT(eapol_fail);
#endif
        log_value("wlan WPA2: key exchange timed out ",1);
        return;
    }
#ifdef FOGONA_RADIO
    if (!station_open)
#endif
        station_wpa_poll();
    if (eapol_length && station_send_data(station_bssid,0x888e,eapol_out,eapol_length,!peer_authorized)) {
#ifdef FOGONA_RADIO
        if (peer_authorized && eapol_length >= 7 && eapol_out[1] == 3 && !(eapol_out[6] & 8))
            fg_wifi_event(FG_GROUP_REPLY_SUBMITTED, 0);
#endif
        station_wipe(eapol_out,eapol_length);
        eapol_length=0;
        log_value("wlan WPA2: EAPOL sent ",1);
    }
    if (key_head<key_tail && wlan_htc_send(wmi_endpoint,driver_key[key_head%4],120)) {
#ifdef FOGONA_RADIO
        // These single-byte values were written as little-endian u32s in radio_set_ccmp.
        const uint8_t *cmd = driver_key[key_head % 4];
        fg_gtk_submitted(&gtk_witness, cmd[20], cmd[24], peer_authorized);
#endif
        station_wipe(driver_key[key_head%4],120);
        ++key_head;
        log_value("wlan WPA2: key install sent ",key_head);
    }
    unsigned keys_ready = key_head >= 2 && key_head == key_tail && key_installed == key_head;
#ifdef FOGONA_RADIO
    keys_ready |= station_open;
#endif
    if (supplicant_state==2 && !peer_authorized && !eapol_length && keys_ready) {
        uint8_t p[28]={0};
        wlfw_put(p,0x6004,4);
        wlfw_put(p+4,(0x64u<<16)|20,4);
        for (unsigned i=0;i<6;++i) p[12+i]=station_bssid[i];
        wlfw_put(p+20,3,4);
        wlfw_put(p+24,1,4);
        peer_authorized=wlan_htc_send(wmi_endpoint,p,sizeof(p));
#ifdef FOGONA_RADIO
        if (!station_open && peer_authorized) FG_WIFI_COUNT(eapol_ok);
#endif
        if (peer_authorized) log_value("wlan WPA2: key exchange complete and peer authorized ",1);
    }
#ifndef FOGONA_RADIO
    dhcp_poll(log_value);
#endif
}
