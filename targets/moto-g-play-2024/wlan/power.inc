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

static int rpm_open(struct RpmLink *link)
{
    const u32 channel_name[] = {0x5f6d7072u,0x75716572u,0x73747365u,0};
    if (!rpm_pipes(link)) return 0;
    if (!rpm_send(link->tx,0,1,0,0,0)) return 0;
    unsigned opened=0, confirmed=0;
    u64 deadline=read_counter()+5*read_cntfrq();
    while (read_counter()<deadline) {
        live_usb_poll();
        unsigned cmd, channel, argument, length;
        u32 body[32];
        if (!rpm_frame(link,&cmd,&channel,&argument,body,&length)) continue;
        rpm_print("RPM GLINK control command/channel ", ((u64)channel<<32)|cmd);
        if (cmd==0 && channel==1) {
            if (!rpm_send(link->tx,1,1,0,0,0)) return 0;
        } else if (cmd==1 && channel==1 && !opened) {
            opened=rpm_send(link->tx,2,RPM_LOCAL_CHANNEL,13,channel_name,4);
        } else if (cmd==2 && length==13 && body[0]==channel_name[0] &&
                   body[1]==channel_name[1] && body[2]==channel_name[2] && !(body[3]&255)) {
            if (!rpm_send(link->tx,4,channel,0,0,0)) return 0;
            link->peer=channel;
        } else if (cmd==4 && channel==RPM_LOCAL_CHANNEL) {
            confirmed=1;
        }
        if (opened && confirmed && link->peer) return 1;
    }
    return 0;
}

static int rpm_vote(struct RpmLink *link, unsigned id, unsigned microvolts, unsigned seq, unsigned enable)
{
    /* GLINK fragment count and remaining bytes, then standard RPM resource TLV packet. */
    const u32 packet[] = {
        52,0, 0x00716572,44, seq,0,0x616f646c,id,24,
        0x00007675,4,microvolts, 0x6e657773,4,enable,
    };
    if (!rpm_send(link->tx,9,RPM_LOCAL_CHANNEL,0,packet,sizeof(packet)/sizeof(packet[0]))) return 0;
    u64 deadline=read_counter()+3*read_cntfrq();
    while (read_counter()<deadline) {
        live_usb_poll();
        unsigned cmd, channel, value, length;
        u32 response[32];
        if (!rpm_frame(link,&cmd,&channel,&value,response,&length)) continue;
        if (cmd!=9 || channel!=link->peer || length<20 || response[0]!=0x00716572 ||
            response[1]>length-8 || (response[1]&3)) continue;
        int seen=0, error=0;
        unsigned end=2+response[1]/4;
        for (unsigned at=2; at+2<=end;) {
            unsigned kind=response[at], bytes=response[at+1];
            at+=2;
            if (bytes>4*(end-at)) return 0;
            if (kind==0x2367736d && bytes==4 && response[at]==seq) seen=1;
            if (kind==0x00727265) error=1;
            at+=(bytes+3)/4;
        }
        if (seen) return !error;
    }
    return 0;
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

static struct RpmLink link;
#if defined(FOGONA_RADIO) && defined(FOGONA_DAILY_AUDIO)
int fg_headphone_supply(int enable)
{
    static unsigned sequence = 0x480000;
    return link.peer && rpm_vote(&link, 14, enable ? 1800000 : 0, ++sequence, enable);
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
