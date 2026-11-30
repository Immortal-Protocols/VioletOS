/*
 * Keep the modem's existing EFS state in the probe's private RAM. All UFS
 * requests here use SCSI READ(10). Radio writes continue to target the
 * in-memory mirrors, and only lengths and status are logged.
 */
extern int arm_ap_watchdog(void);
extern void disarm_ap_watchdog(void);
extern void live_usb_poll(void);

enum {
    EFS_UFS_HCI = 0x04804000,
    EFS_UFS_UTRLBA = 0x50,
    EFS_UFS_UTRLBAU = 0x54,
    EFS_UFS_UTRLDBR = 0x58,
    EFS_UFS_UTRLRSR = 0x60,
    EFS_UFS_TRD = 0xc50f0000,
    EFS_UFS_UCD = 0xc50f1000,
    EFS_UFS_DATA = 0xc50f2000,
    EFS_UFS_BLOCK = 4096,
    EFS_GPT_ENTRY = 128,
    EFS_GPT_MAX = 128,
};

static uint8_t efs_gpt[EFS_GPT_ENTRY*EFS_GPT_MAX];
static const volatile uint8_t *const efs_ufs_data = (const volatile uint8_t *)(uintptr_t)EFS_UFS_DATA;

static volatile uint32_t *efs_ufs_reg(unsigned offset)
{
    return (volatile uint32_t *)(uintptr_t)(EFS_UFS_HCI+offset);
}

static unsigned long efs_ticks(void)
{
    unsigned long ticks;
    __asm__ volatile("mrs %0, cntpct_el0" : "=r"(ticks));
    return ticks;
}

static unsigned long efs_frequency(void)
{
    unsigned long frequency;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(frequency));
    return frequency;
}

static void efs_fence(void)
{
    __asm__ volatile("dsb sy" ::: "memory");
}

static int efs_read_block(unsigned lun, uint32_t lba)
{
    volatile uint32_t *trd=(volatile uint32_t *)(uintptr_t)EFS_UFS_TRD;
    volatile uint8_t *ucd=(volatile uint8_t *)(uintptr_t)EFS_UFS_UCD;
    volatile uint32_t *prdt=(volatile uint32_t *)(uintptr_t)(EFS_UFS_UCD+1024);

    for (unsigned i=0;i<2*EFS_UFS_BLOCK/sizeof(*trd);++i)
        trd[i]=0;
    trd[0]=0x15000000;
    trd[2]=15;
    trd[4]=EFS_UFS_UCD;
    trd[6]=(128u<<16)|128u;
    trd[7]=(256u<<16)|1u;
    ucd[0]=1;
    ucd[1]=0x40;
    ucd[2]=lun;
    ucd[14]=0x10;
    ucd[16]=0x28; /* SCSI READ(10), one 4 KiB device block. */
    ucd[18]=lba>>24;
    ucd[19]=lba>>16;
    ucd[20]=lba>>8;
    ucd[21]=lba;
    ucd[24]=1;
    prdt[0]=EFS_UFS_DATA;
    prdt[3]=EFS_UFS_BLOCK-1;
    efs_fence();
    *efs_ufs_reg(EFS_UFS_UTRLDBR)=1;

    unsigned long deadline=efs_ticks()+efs_frequency()/2;
    while (*efs_ufs_reg(EFS_UFS_UTRLDBR)&1) {
        live_usb_poll();
        if (efs_ticks()>=deadline)
            return 0;
    }
    efs_fence();
    return (trd[2]&15)==0 && ucd[512]==0x21 && ucd[518]==0 && ucd[519]==0;
}

static uint64_t efs_le(const volatile uint8_t *p, unsigned num)
{
    uint64_t value=0;
    while (num) value=(value<<8)|p[--num];
    return value;
}

static uint32_t efs_crc(const volatile uint8_t *p, unsigned count, int header)
{
    uint32_t sum=~0u;
    for (unsigned i=0;i<count;++i) {
        sum^=header && i>=16 && i<20?0:p[i];
        for (unsigned bit=0;bit<8;++bit)
            sum=(sum>>1)^((0u-(sum&1u))&0xedb88320u);
    }
    return ~sum;
}

struct EfsPartition {
    const char *name;
    uint8_t *data;
    unsigned capacity;
    unsigned lun;
    unsigned length;
    uint32_t first;
};

static int efs_part_name(const uint8_t *entry, const char *name)
{
    for (;*name;++name,entry+=2) {
        if (entry[0]!=(uint8_t)*name || entry[1])
            return 0;
    }
    return !entry[0] && !entry[1];
}

static int efs_inventory(unsigned lun, struct EfsPartition *parts, unsigned num)
{
    if (!efs_read_block(lun,1) || efs_le(efs_ufs_data,8)!=0x5452415020494645ul)
        return 1; /* An unformatted LUN has no applicable partitions. */
    live_usb_poll();
    unsigned header=efs_le(efs_ufs_data+12,4);
    if (header<92 || header>EFS_UFS_BLOCK || efs_crc(efs_ufs_data,header,1)!=efs_le(efs_ufs_data+16,4))
        return 0;
    uint64_t first_usable=efs_le(efs_ufs_data+40,8);
    uint64_t last_usable=efs_le(efs_ufs_data+48,8);
    uint64_t table=efs_le(efs_ufs_data+72,8);
    unsigned count=efs_le(efs_ufs_data+80,4);
    unsigned size=efs_le(efs_ufs_data+84,4);
    uint32_t checksum=efs_le(efs_ufs_data+88,4);
    if (table<2 || table>UINT32_MAX || first_usable<table || last_usable>UINT32_MAX ||
        last_usable<first_usable || count>EFS_GPT_MAX || size!=EFS_GPT_ENTRY ||
        count*size>(first_usable-table)*EFS_UFS_BLOCK)
        return 0;
    unsigned total=count*size;
    for (unsigned copied=0;copied<total;copied+=EFS_UFS_BLOCK) {
        unsigned n=total-copied;
        if (n>EFS_UFS_BLOCK) n=EFS_UFS_BLOCK;
        uint64_t lba=table+copied/EFS_UFS_BLOCK;
        if (lba>UINT32_MAX || !efs_read_block(lun,(uint32_t)lba)) return 0;
        for (unsigned i=0;i<n;++i) efs_gpt[copied+i]=efs_ufs_data[i];
    }
    if (efs_crc(efs_gpt,total,0)!=checksum)
        return 0;
    for (unsigned i=0;i<count;++i) {
        const uint8_t *entry=efs_gpt+i*size;
        for (unsigned j=0;j<num;++j) {
            if (!efs_part_name(entry+56,parts[j].name)) continue;
            uint64_t first=efs_le(entry+32,8), last=efs_le(entry+40,8);
            if (parts[j].length || first<first_usable || last<first || last>last_usable ||
                last>UINT32_MAX || last-first+1>parts[j].capacity/EFS_UFS_BLOCK)
                return 0;
            parts[j].lun=lun;
            parts[j].first=first;
            parts[j].length=(last-first+1)*EFS_UFS_BLOCK;
        }
    }
    return 1;
}

static int snapshot_modem_efs(Logger log_value)
{
    if (((*efs_ufs_reg(0x30))&3)!=3 || *efs_ufs_reg(EFS_UFS_UTRLDBR) || !arm_ap_watchdog())
        return 0;

    uint32_t old_base=*efs_ufs_reg(EFS_UFS_UTRLBA);
    uint32_t old_high=*efs_ufs_reg(EFS_UFS_UTRLBAU);
    uint32_t old_run=*efs_ufs_reg(EFS_UFS_UTRLRSR);
    *efs_ufs_reg(EFS_UFS_UTRLRSR)=0;
    *efs_ufs_reg(EFS_UFS_UTRLBA)=EFS_UFS_TRD;
    *efs_ufs_reg(EFS_UFS_UTRLBAU)=0;
    *efs_ufs_reg(EFS_UFS_UTRLRSR)=1;
    efs_fence();

    struct EfsPartition parts[]={
        {.name="modemst1",.data=fs1,.capacity=FG_WLAN_FS_BYTES},
        {.name="modemst2",.data=fs2,.capacity=FG_WLAN_FS_BYTES},
        {.name="fsc",.data=fsc,.capacity=FG_WLAN_FSC_BYTES},
    };
    unsigned count=sizeof(parts)/sizeof(parts[0]);
    int ok=1;
    for (unsigned lun=0;lun<6 && ok;++lun) {
        log_value("modem: UFS inventory LUN ", lun);
        ok=efs_inventory(lun,parts,count);
    }
    log_value("modem: UFS inventory validity ", ok);
    for (unsigned i=0;i<count && ok;++i) {
        struct EfsPartition *part=&parts[i];
        if (!part->length) {
            ok=0;
            break;
        }
        log_value("modem: UFS reading EFS id/bytes ", ((unsigned long)(i+1)<<32)|part->length);
        for (unsigned pos=0;pos<part->length;pos+=EFS_UFS_BLOCK) {
            if (!efs_read_block(part->lun,part->first+pos/EFS_UFS_BLOCK)) {
                ok=0;
                break;
            }
            live_usb_poll();
            for (unsigned j=0;j<EFS_UFS_BLOCK;++j) part->data[pos+j]=efs_ufs_data[j];
        }
        if (ok) {
            rfs_sizes[i]=part->length;
            log_value("modem: stock EFS mirror id/bytes ",((unsigned long)(i+1)<<32)|part->length);
        }
    }

    /* A wedged transfer may still own the DMA command. Let the watchdog
       reset it rather than assigning the controller to another queue. */
    if (*efs_ufs_reg(EFS_UFS_UTRLDBR)) {
        log_value("modem: UFS snapshot timed out ",1);
        for (;;) __asm__ volatile("wfe");
    }
    *efs_ufs_reg(EFS_UFS_UTRLRSR)=0;
    *efs_ufs_reg(EFS_UFS_UTRLBA)=old_base;
    *efs_ufs_reg(EFS_UFS_UTRLBAU)=old_high;
    *efs_ufs_reg(EFS_UFS_UTRLRSR)=old_run;
    efs_fence();
    disarm_ap_watchdog();
    return ok;
}
