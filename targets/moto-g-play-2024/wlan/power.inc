/* Fogona's RPM transport uses the dedicated GLINK message RAM. */
enum {
    RPM_RAM = 0x045f0000,
    RPM_BYTES = 0x7000,
    RPM_TOC = RPM_RAM + RPM_BYTES - 256,
    RPM_DOORBELL = 0x0f111008,
    RPM_LOCAL_CHANNEL = 1,
};

struct RpmPipe { u64 tail, head, fifo; unsigned bytes; };
struct RpmLink { struct RpmPipe tx, rx; unsigned peer; };

static void rpm_print(const char *label, u64 value)
{
    live_modem_log(label, value);
}

static int rpm_pipes(struct RpmLink *link)
{
    unsigned count = rd32(RPM_TOC+4);
    if (rd32(RPM_TOC) != 0x67727430 || count > 20) return 0;
    for (unsigned i = 0; i < count; ++i) {
        u64 item = RPM_TOC + 8 + i*12;
        unsigned id = rd32(item), offset = rd32(item+4), bytes = rd32(item+8);
        if (bytes < 32 || (offset|bytes)&7 || offset > RPM_BYTES-256-8 ||
            bytes > RPM_BYTES-256-8-offset) continue;
        u64 location = RPM_RAM + offset;
        struct RpmPipe pipe = {location,location+4,location+8,bytes};
        if (id == 0x61703272) link->tx = pipe;
        if (id == 0x72326170) link->rx = pipe;
    }
    return link->tx.bytes != 0 && link->rx.bytes != 0;
}

static u32 rpm_word(struct RpmPipe pipe, unsigned offset)
{
    return rd32(pipe.fifo + offset % pipe.bytes);
}

static void rpm_notify(void)
{
    wr32(RPM_DOORBELL, 1);
}

static int rpm_send(struct RpmPipe pipe, unsigned command, unsigned channel, unsigned argument,
                    const u32 *body, unsigned words)
{
    unsigned head = rd32(pipe.head), tail = rd32(pipe.tail);
    unsigned len = 8 + 4*((words+1)&~1u);
    if ((head|tail)&7 || head >= pipe.bytes || tail >= pipe.bytes || len+16 > pipe.bytes)
        return 0;
    unsigned free = head < tail ? tail-head : pipe.bytes-head+tail;
    if (free < len+16) return 0;
    wr32(pipe.fifo+head, command | (channel<<16));
    wr32(pipe.fifo+head+4, argument);
    for (unsigned i = 0; i < (len-8)/4; ++i)
        wr32(pipe.fifo+(head+8+i*4)%pipe.bytes, i<words ? body[i] : 0);
    wr32(pipe.head,(head+len)%pipe.bytes);
    rpm_notify();
    return 1;
}

static unsigned rpm_unhandled_cmd;
static unsigned rpm_open_diag;
static u32 ipa_rpm_diag_word;

static int rpm_frame(struct RpmLink *link, unsigned *command, unsigned *channel,
                     unsigned *argument, u32 *payload, unsigned *body_bytes)
{
    struct RpmPipe pipe = link->rx;
    unsigned head=rd32(pipe.head), tail=rd32(pipe.tail);
    if ((head|tail)&7 || head>=pipe.bytes || tail>=pipe.bytes || head==tail) return 0;
    unsigned available=(head+pipe.bytes-tail)%pipe.bytes;
    unsigned header=rpm_word(pipe,tail);
    unsigned len=8, offset=8, body=0;
    *command=header&65535;
    *channel=header>>16;
    *argument=rpm_word(pipe,tail+4);
    if (*command==2) {
        body=*argument&65535;
        if (body==0 || body>32) return 0;
    } else if (*command==9 || *command==12) {
        if (available<16) return 0;
        offset=16;
        body=rpm_word(pipe,tail+8);
        if (body>128 || rpm_word(pipe,tail+12)!=0) return 0;
    } else if (*command!=0 && *command!=1 && *command!=3 && *command!=4 &&
               *command!=6 && *command!=11 && *command!=13 && *command!=15) {
        rpm_unhandled_cmd = *command;
        rpm_print("RPM GLINK unhandled command ", *command);
        return 0;
    }
    len=offset+((body+7)&~7u);
    if (len>available) return 0;
    for (unsigned i=0; i<(body+3)/4; ++i) payload[i]=rpm_word(pipe,tail+offset+4*i);
    *body_bytes=body;
    wr32(pipe.tail,(tail+len)%pipe.bytes);
    if (*command==13) rpm_notify();
    return 1;
}

static int rpm_open_ms(struct RpmLink *link, unsigned timeout_ms)
{
    const u32 channel_name[] = {0x5f6d7072u,0x75716572u,0x73747365u,0};
    if (link->peer) {
        rpm_open_diag = 1u;
        return 1;
    }
#ifdef FOGONA_RADIO
    if (((const volatile struct FgWlanHandoff *)(uintptr_t)FG_WLAN_HANDOFF)->ready == FG_WLAN_LEFT) {
        rpm_open_diag = 2u;
        return 0;
    }
#endif
    if (!rpm_pipes(link)) {
        rpm_open_diag = 2u;
        return 0;
    }
    if (!rpm_send(link->tx,0,1,0,0,0)) {
        rpm_open_diag = 3u;
        return 0;
    }
    unsigned opened=0, confirmed=0;
    u64 deadline=read_counter()+(read_cntfrq()*timeout_ms)/1000u;
    while (read_counter()<deadline) {
        live_usb_poll();
        unsigned cmd, channel, argument, length;
        u32 body[32];
        if (!rpm_frame(link,&cmd,&channel,&argument,body,&length)) continue;
        rpm_print("RPM GLINK control command/channel ", ((u64)channel<<32)|cmd);
        if (cmd==0 && channel==1) {
            if (!rpm_send(link->tx,1,1,0,0,0)) {
                rpm_open_diag = 3u;
                return 0;
            }
        } else if (cmd==1 && channel==1 && !opened) {
            opened=rpm_send(link->tx,2,RPM_LOCAL_CHANNEL,13,channel_name,4);
        } else if (cmd==2 && length==13 && body[0]==channel_name[0] &&
                   body[1]==channel_name[1] && body[2]==channel_name[2] && !(body[3]&255)) {
            if (!rpm_send(link->tx,4,channel,0,0,0)) {
                rpm_open_diag = 3u;
                return 0;
            }
            link->peer=channel;
        } else if (cmd==4 && channel==RPM_LOCAL_CHANNEL) {
            confirmed=1;
        }
        if (opened && confirmed && link->peer) {
            rpm_open_diag = 1u;
            return 1;
        }
    }
    link->peer = 0;
    rpm_open_diag = 3u;
    return 0;
}

static int rpm_open(struct RpmLink *link)
{
    return rpm_open_ms(link, 5000u);
}

/* Returns 1 on RPM ACK OK, 2 on RPM "err\0" NACK, 3 on TX error / timeout. */
static unsigned rpm_send_wait_status_unlocked(struct RpmLink *link, const u32 *packet, unsigned words,
                                     unsigned seq, unsigned timeout_ms)
{
    if (!rpm_send(link->tx, 9, RPM_LOCAL_CHANNEL, 0, packet, words)) return 3u;
    u64 freq = read_cntfrq();
    u64 deadline = read_counter() + (freq * timeout_ms) / 1000u;
    while (read_counter() < deadline) {
        live_usb_poll();
        unsigned cmd, channel, value, length;
        u32 response[32];
        if (!rpm_frame(link, &cmd, &channel, &value, response, &length)) continue;
        if (cmd != 9 || channel != link->peer || length < 20 || response[0] != 0x00716572 ||
            response[1] > length - 8 || (response[1] & 3)) continue;
        int seen = 0, error = 0;
        unsigned end = 2 + response[1] / 4;
        for (unsigned at = 2; at + 2 <= end;) {
            unsigned kind = response[at], bytes = response[at + 1];
            at += 2;
            if (bytes > 4 * (end - at)) return 3u;
            if (kind == 0x2367736d && bytes == 4 && response[at] == seq) seen = 1;
            if (kind == 0x00727265) error = 1;
            at += (bytes + 3) / 4;
        }
        if (seen) return error ? 2u : 1u;
    }
    return 3u;
}

#if defined(FOGONA_RADIO) && defined(FOGONA_GPU_GOVERNOR)
#include "gpu_votes.h"
#endif
static unsigned rpm_send_wait_status(struct RpmLink*l,const u32*p,unsigned words,unsigned seq,unsigned ms){
#if defined(FOGONA_RADIO) && defined(FOGONA_GPU_GOVERNOR)
    return fg_gv_send(l,p,words,seq,ms);
#else
    return rpm_send_wait_status_unlocked(l,p,words,seq,ms);
#endif
}

static int rpm_send_wait_ack(struct RpmLink *link, const u32 *packet, unsigned words, unsigned seq)
{
    return rpm_send_wait_status(link, packet, words, seq, 3000u) == 1u;
}

static int rpm_vote(struct RpmLink *link, unsigned id, unsigned microvolts, unsigned seq, unsigned enable)
{
    /* GLINK fragment count and remaining bytes, then standard RPM resource TLV packet. */
    const u32 packet[] = {
        52,0, 0x00716572,44, seq,0,0x616f646c,id,24,
        0x00007675,4,microvolts, 0x6e657773,4,enable,
    };
    return rpm_send_wait_ack(link, packet, sizeof(packet) / sizeof(packet[0]), seq);
}

#ifndef FOGONA_RADIO
int arm_ap_watchdog(void);
void disarm_ap_watchdog(void);

static int wlan_spmi_read(unsigned apid, unsigned offset, unsigned bytes, u32 *result)
{
    const unsigned observer=0x03e00000+0x80*apid;
    wr32(observer,(1u<<27)|(offset<<4)|(bytes-1));
    u64 deadline=read_counter()+read_cntfrq()/1000;
    do {
        unsigned status=rd32(observer+8)&15;
        if (status&1) {
            if (status!=1) return 0;
            *result=rd32(observer+0x18);
            return 1;
        }
    } while (read_counter()<deadline);
    return 0;
}

static void wlan_show_rails(unsigned phase)
{
    const unsigned version=rd32(0x01c40000);
    if (version<0x50000000 || version>=0x70000000) return;
    rpm_print("WLAN PM6125 observer phase ",phase);
    const unsigned ids[]={8,16,17,23};
    const unsigned subtypes[]={0x6a,0x71,0x6a,0x7d};
    for (unsigned i=0;i<4;++i) {
        unsigned channel=512;
        for (unsigned apid=0;apid<512;++apid) {
            unsigned info=rd32(0x01c40900+4*apid);
            unsigned ppid=(info>>8)&0xfff;
            if (ppid!=0x3f+ids[i] && ppid!=0x13f+ids[i]) continue;
            u32 type;
            if (wlan_spmi_read(apid,4,2,&type) && (type&0xffff)==(subtypes[i]<<8|4)) {
                channel=apid;
                break;
            }
        }
        u32 enable, mode, voltage;
        if (channel==512 || !wlan_spmi_read(channel,0x46,1,&enable) ||
            !wlan_spmi_read(channel,0x45,1,&mode) ||
            !wlan_spmi_read(channel,0x40,2,&voltage)) {
            rpm_print("WLAN PM6125 rail read unavailable ",ids[i]);
            continue;
        }
        rpm_print("WLAN PM6125 rail id, enable, mode, millivolts ",
                  ((u64)ids[i]<<32)|((enable&255)<<24)|((mode&255)<<16)|(voltage&65535));
    }
}
#endif

static unsigned rpm_clk_vote_status(struct RpmLink *link_arg, unsigned set, unsigned type,
                                      unsigned id, unsigned key, unsigned val, unsigned seq,
                                      unsigned timeout_ms)
{
    const u32 packet[] = {
        40u, 0u,
        0x00716572u, 32u,
        seq, set, type, id, 12u,
        key, 4u, val,
    };
    return rpm_send_wait_status(link_arg, packet, sizeof(packet) / sizeof(packet[0]), seq, timeout_ms);
}

/* SM6225 icc-rpm (qcom_icc_rpm_set) sends "bw\0\0" KVP as 8-byte uint64_t (lo32, hi32). */
static unsigned rpm_vote_u64_status(struct RpmLink *link_arg, unsigned set, unsigned type,
                                      unsigned id, unsigned key, u64 val, unsigned seq,
                                      unsigned timeout_ms)
{
    const u32 packet[] = {
        44u, 0u,
        0x00716572u, 36u,
        seq, set, type, id, 16u,
        key, 8u, (u32)(val & 0xffffffffu), (u32)(val >> 32),
    };
    return rpm_send_wait_status(link_arg, packet, sizeof(packet) / sizeof(packet[0]), seq, timeout_ms);
}

static struct RpmLink link;
#ifdef FOGONA_RADIO
u32 fg_ipa_rpm_diag(void)
{
    return ipa_rpm_diag_word |
           (link.peer ? (1u << 31) : 0u) |
           ((rpm_open_diag & 0x3u) << 28) |
           ((rpm_unhandled_cmd & 0xfu) << 24);
}

/* The GPU's supply votes, when the supervisor asks (gpu_votes.h). */
void fg_gpu_votes_tick(unsigned long now_ms)
{
#ifdef FOGONA_GPU_GOVERNOR
    fg_gv_tick(&link, (volatile void *)(uintptr_t)FG_WLAN_HANDOFF, now_ms);
#else
    (void)now_ms;
#endif
}

int fg_ipa_clock_vote(int enable)
{
    static unsigned sequence = 0x490000u;
    /* SM6225 qcom,ipa@0x5800000: core_clk <rpmcc 0x44> ("ipa") plus verified clk-smd-rpm +
     * qnoc-bengal interconnect hops (`bmas`/`bslv` use 8-byte "bw\0\0" uint64_t KVP).
     * Slots 0..8 map 1:1 into ipa_rpm_diag bits [23:6]; slots 9..12 set bit 30 on any != 1. */
    static const struct { u32 type, id, key; u64 val; } bus_votes[] = {
        { 0x316b6c63u, 0u,  0x007a484bu, 75000ull },     /* [0] clk1:0 snoc_periph_clk */
        { 0x316b6c63u, 1u,  0x007a484bu, 75000ull },     /* [1] clk1:1 cnoc_clk (apps->ipa CNOC) */
        { 0x316b6c63u, 2u,  0x007a484bu, 100000ull },    /* [2] clk1:2 snoc_clk (IPA AXI) */
        { 0x326b6c63u, 0u,  0x007a484bu, 200000ull },    /* [3] clk2:0 bimc_clk (EBI1) */
        { 0x73616d62u, 59u, 0x00007762u, 100000000ull }, /* [4] bmas:59 qxm_ipa */
        { 0x73616d62u, 0u,  0x00007762u, 80000000ull },  /* [5] bmas:0 apps_proc */
        { 0x766c7362u, 24u, 0x00007762u, 100000000ull }, /* [6] bslv:24 slv_snoc_bimc */
        { 0x766c7362u, 0u,  0x00007762u, 100000000ull }, /* [7] bslv:0 ebi */
        { 0x766c7362u, 26u, 0x00007762u, 80000000ull },  /* [8] bslv:26 qxs_imem */
        { 0x73616d62u, 3u,  0x00007762u, 100000000ull }, /* [9] bmas:3 mas_snoc_bimc */
        { 0x766c7362u, 25u, 0x00007762u, 80000000ull },  /* [10] bslv:25 slv_snoc_cnoc */
        { 0x73616d62u, 21u, 0x00007762u, 80000000ull },  /* [11] bmas:21 mas_bimc_snoc */
        { 0x766c7362u, 2u,  0x00007762u, 80000000ull },  /* [12] bslv:2 slv_bimc_snoc */
    };
    if (!rpm_open_ms(&link, 500u)) {
        ipa_rpm_diag_word = 0u;
        return 0;
    }

    if (enable) {
        u32 diag = 0u;
        u32 bridge_diag = 0u;
        u32 rate_khz = 100000u;
        unsigned st_100 = rpm_clk_vote_status(&link, 0u, 0x00617069u, 0u, 0x007a484bu,
                                              rate_khz, ++sequence, 500u);
        diag |= (st_100 & 3u);
        int ipa_ok = (st_100 == 1u);
        if (!ipa_ok) {
            rate_khz = 80000u;
            unsigned st_80 = rpm_clk_vote_status(&link, 0u, 0x00617069u, 0u, 0x007a484bu,
                                                 rate_khz, ++sequence, 500u);
            diag |= ((st_80 & 3u) << 2);
            ipa_ok = (st_80 == 1u);
        }
        if (ipa_ok) {
            unsigned st_slp = rpm_clk_vote_status(&link, 1u, 0x00617069u, 0u, 0x007a484bu,
                                                  rate_khz, ++sequence, 150u);
            diag |= ((st_slp & 3u) << 4);
            for (unsigned i = 0; i < sizeof(bus_votes) / sizeof(bus_votes[0]); ++i) {
                unsigned bs;
                if (bus_votes[i].key == 0x00007762u) {
                    bs = rpm_vote_u64_status(&link, 0u, bus_votes[i].type, bus_votes[i].id,
                                             bus_votes[i].key, bus_votes[i].val,
                                             ++sequence, 150u);
                } else {
                    bs = rpm_clk_vote_status(&link, 0u, bus_votes[i].type, bus_votes[i].id,
                                             bus_votes[i].key, (u32)bus_votes[i].val,
                                             ++sequence, 150u);
                }
                if (i < 9u) {
                    diag |= ((bs & 3u) << (6u + i * 2u));
                } else {
                    bridge_diag |= ((bs & 3u) << ((i - 9u) * 2u));
                    if (bs != 1u) diag |= (1u << 30);
                }
            }
        }
        ipa_rpm_diag_word = diag;
        rpm_print("RPM IPA bridge diag  ", bridge_diag);
        rpm_print("RPM IPA clk+bus diag ", fg_ipa_rpm_diag());
        return ipa_ok;
    }

    unsigned st_off = rpm_clk_vote_status(&link, 0u, 0x00617069u, 0u, 0x007a484bu, 0u, ++sequence, 150u);
    (void)rpm_clk_vote_status(&link, 1u, 0x00617069u, 0u, 0x007a484bu, 0u, ++sequence, 150u);
    for (unsigned i = 4u; i < sizeof(bus_votes) / sizeof(bus_votes[0]); ++i) {
        (void)rpm_vote_u64_status(&link, 0u, bus_votes[i].type, bus_votes[i].id,
                                  bus_votes[i].key, 0ull, ++sequence, 150u);
    }
    return st_off == 1u;
}
#endif
#if defined(FOGONA_RADIO) && defined(FOGONA_DAILY_AUDIO)
int fg_headphone_supply(int enable)
{
    static unsigned sequence = 0x480000;
    return link.peer && rpm_vote(&link, 14, enable ? 1800000 : 0, ++sequence, enable);
}
#endif
#ifdef FOGONA_RADIO
/* Bluetooth's supplies (bt.rs), the stock device tree's bt_wcn3990 node: L9 for
 * its I/O at 1.8 V, and L16, L17 and L23, which wlan_power_rails holds on for
 * Wi-Fi at voltages inside Bluetooth's ranges. L9 is voted on and stays on. */
int fg_bt_supply(void)
{
    static unsigned sequence = 0x4a0000u;
    static int on;
    if (!on) on = link.peer && rpm_vote(&link, 9, 1800000, ++sequence, 1);
    return on;
}
#endif
int wlan_power_rails(void)
{
    if (!rpm_open(&link)) {
        rpm_print("RPM GLINK open failed ", 0);
        return 0;
    }
    rpm_print("RPM GLINK rpm_requests opened ", link.peer);
#ifndef FOGONA_RADIO
    if (arm_ap_watchdog()) {
        wlan_show_rails(0);
        disarm_ap_watchdog();
    }
#endif
    const u32 rails[][2]={{8,704000},{16,1800000},{17,1304000},{23,3200000},{4,880000},{18,1232000}};
    for (unsigned i=0; i<sizeof(rails)/sizeof(rails[0]); ++i) {
        rpm_print("RPM WLAN rail vote ", ((u64)rails[i][0]<<32)|rails[i][1]);
        int ok=rpm_vote(&link,rails[i][0],rails[i][1],0x560001+i,1);
        rpm_print("RPM WLAN rail acknowledged ", ok);
        if (!ok) return 0;
    }
    rpm_print("RPM WLAN rail votes completed ", 1);
#ifndef FOGONA_RADIO
    if (arm_ap_watchdog()) {
        wlan_show_rails(1);
        disarm_ap_watchdog();
    }
#endif
    return 1;
}

#ifndef FOGONA_RADIO
enum { AP_WDT = 0x0f017000, AP_WDT_HZ = 32765 };
int arm_ap_watchdog(void)
{
    unsigned enabled = rd32(AP_WDT+8);
    rpm_print("AP watchdog previous enable ", enabled);
    if (enabled) return 0;
    wr32(AP_WDT+4,1);
    wr32(AP_WDT+0x10,8*AP_WDT_HZ);
    wr32(AP_WDT+0x14,12*AP_WDT_HZ);
    wr32(AP_WDT+8,1);
    return rd32(AP_WDT+8)&1;
}

void disarm_ap_watchdog(void) { wr32(AP_WDT+8, 0); }

void pet_ap_watchdog(void) { wr32(AP_WDT+4,1); }
#endif
