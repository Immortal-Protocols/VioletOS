/* The hardware trial verifies a DHCP lease and a reply from its local router. */
enum DhcpStage { DHCP_IDLE, DHCP_DISCOVER, DHCP_REQUEST, DHCP_ROUTER, DHCP_DONE, DHCP_FAILED };
static enum DhcpStage dhcp_stage;
static uint8_t ip_offered[4], ip_server[4], ip_router[4];
static uint8_t dhcp_xid[4];
static unsigned long dhcp_due;
static unsigned dhcp_attempts;

static unsigned net_be16(const volatile uint8_t *p)
{
    return (unsigned)p[0]<<8|p[1];
}

static void net_put16(uint8_t *p, unsigned n)
{
    p[0]=n>>8; p[1]=n;
}

static int net_match(const volatile uint8_t *a, const uint8_t *b, unsigned n)
{
    for (unsigned i=0;i<n;++i) if (a[i]!=b[i]) return 0;
    return 1;
}

static int net_unicast(const volatile uint8_t *ip)
{
    return ip[0] && ip[0]<224 && ip[0]!=127;
}

static unsigned net_ip_checksum(const volatile uint8_t *p, unsigned n)
{
    unsigned sum=0;
    for (unsigned i=0;i<n;i+=2) sum+=net_be16(p+i);
    while (sum>>16) sum=(sum&65535)+(sum>>16);
    return 65535-sum;
}

static int dhcp_send(void)
{
    static const uint8_t broadcast[]={255,255,255,255,255,255};
    uint8_t ip[328]={0};
    uint8_t *dhcp=ip+28;
    ip[0]=0x45;
    net_put16(ip+2,sizeof(ip));
    ip[8]=64;
    ip[9]=17;
    for (unsigned i=16;i<20;++i) ip[i]=255;
    net_put16(ip+10,net_ip_checksum(ip,20));
    net_put16(ip+20,68);
    net_put16(ip+22,67);
    net_put16(ip+24,sizeof(ip)-20);
    dhcp[0]=1; dhcp[1]=1; dhcp[2]=6; dhcp[10]=0x80;
    for (unsigned i=0;i<4;++i) dhcp[4+i]=dhcp_xid[i];
    for (unsigned i=0;i<6;++i) dhcp[28+i]=wmi_mac[i];
    dhcp[236]=99; dhcp[237]=130; dhcp[238]=83; dhcp[239]=99;
    unsigned used=240;
    dhcp[used++]=53;
    dhcp[used++]=1;
    dhcp[used++]=dhcp_stage==DHCP_DISCOVER?1:3;
    if (dhcp_stage==DHCP_REQUEST) {
        dhcp[used++]=50; dhcp[used++]=4;
        for (unsigned i=0;i<4;++i) dhcp[used++]=ip_offered[i];
        dhcp[used++]=54; dhcp[used++]=4;
        for (unsigned i=0;i<4;++i) dhcp[used++]=ip_server[i];
    }
    dhcp[used++]=55; dhcp[used++]=2;
    dhcp[used++]=1; dhcp[used++]=3;
    dhcp[used]=255;
    return station_send_data(broadcast,0x0800,ip,sizeof(ip),0);
}

static int dhcp_probe_router(void)
{
    static const uint8_t broadcast[]={255,255,255,255,255,255};
    uint8_t arp[28]={0,1,8,0,6,4,0,1};
    for (unsigned i=0;i<6;++i) arp[8+i]=wmi_mac[i];
    for (unsigned i=0;i<4;++i) {
        arp[14+i]=ip_offered[i];
        arp[24+i]=ip_router[i];
    }
    return station_send_data(broadcast,0x0806,arp,sizeof(arp),0);
}

static void dhcp_poll(void (*log_value)(const char *, unsigned long))
{
    if (!peer_authorized || dhcp_stage==DHCP_DONE || dhcp_stage==DHCP_FAILED) return;
    unsigned long now=read_counter();
    if (dhcp_stage==DHCP_IDLE) {
        if (radio_random(dhcp_xid,sizeof(dhcp_xid))) {
            dhcp_stage=DHCP_FAILED;
            return;
        }
        dhcp_stage=DHCP_DISCOVER;
    }
    if (now<dhcp_due) return;
    if (dhcp_attempts==4) {
        log_value("wlan IP: timed out at DHCP or router stage ",dhcp_stage);
        dhcp_stage=DHCP_FAILED;
        return;
    }
    int sent=dhcp_stage==DHCP_ROUTER?dhcp_probe_router():dhcp_send();
    if (sent) {
        ++dhcp_attempts;
        dhcp_due=now+read_cntfrq()*2;
        log_value("wlan IP: sent DHCP or router stage ",dhcp_stage);
    }
}

static void dhcp_receive(unsigned ether_type, const volatile uint8_t *p, unsigned n,
                         void (*log_value)(const char *, unsigned long))
{
    if (ether_type==0x0806 && dhcp_stage==DHCP_ROUTER && n>=28 &&
        net_be16(p)==1 && net_be16(p+2)==0x0800 && p[4]==6 && p[5]==4 &&
        net_be16(p+6)==2 && net_match(p+14,ip_router,4) &&
        net_match(p+18,wmi_mac,6) && net_match(p+24,ip_offered,4)) {
        dhcp_stage=DHCP_DONE;
        log_value("wlan IP: router answered over Wi-Fi ",1);
        return;
    }
    if (ether_type!=0x0800 || (dhcp_stage!=DHCP_DISCOVER && dhcp_stage!=DHCP_REQUEST) || n<268)
        return;
    unsigned ihl=(p[0]&15)*4, total=net_be16(p+2);
    if (p[0]>>4!=4 || ihl<20 || total>n || total<ihl+248 || p[9]!=17 ||
        net_be16(p+6)&0x3fff || net_ip_checksum(p,ihl))
        return;
    const volatile uint8_t *udp=p+ihl;
    unsigned udp_len=net_be16(udp+4);
    if (net_be16(udp)!=67 || net_be16(udp+2)!=68 || udp_len<248 || udp_len>total-ihl)
        return;
    const volatile uint8_t *dhcp=udp+8;
    static const uint8_t vendor_cookie[]={99,130,83,99};
    if (dhcp[0]!=2 || dhcp[1]!=1 || dhcp[2]!=6 || !net_match(dhcp+4,dhcp_xid,4) ||
        !net_match(dhcp+28,wmi_mac,6) || !net_unicast(dhcp+16) ||
        !net_match(dhcp+236,vendor_cookie,4))
        return;
    unsigned type=0;
    const volatile uint8_t *server=0, *router=0;
    for (unsigned i=240;i<udp_len-8;) {
        unsigned code=dhcp[i++];
        if (code==255) break;
        if (!code) continue;
        if (i==udp_len-8) return;
        unsigned len=dhcp[i++];
        if (len>udp_len-8-i) return;
        if (code==53 && len==1) type=dhcp[i];
        if (code==54 && len==4) server=dhcp+i;
        if (code==3 && len>=4) router=dhcp+i;
        i+=len;
    }
    if (!server || !net_unicast(server)) return;
    if (dhcp_stage==DHCP_DISCOVER && type==2) {
        for (unsigned i=0;i<4;++i) {
            ip_offered[i]=dhcp[16+i];
            ip_server[i]=server[i];
            if (router && net_unicast(router)) ip_router[i]=router[i];
        }
        dhcp_stage=DHCP_REQUEST;
        dhcp_due=0;
        dhcp_attempts=0;
        log_value("wlan IP: DHCP offer received ",1);
    } else if (dhcp_stage==DHCP_REQUEST && type==5 && net_match(server,ip_server,4) &&
               net_match(dhcp+16,ip_offered,4)) {
        if (router && net_unicast(router))
            for (unsigned i=0;i<4;++i) ip_router[i]=router[i];
        dhcp_stage=net_unicast(ip_router)?DHCP_ROUTER:DHCP_DONE;
        dhcp_due=0;
        dhcp_attempts=0;
        log_value("wlan IP: DHCP lease obtained ",1);
    }
}
