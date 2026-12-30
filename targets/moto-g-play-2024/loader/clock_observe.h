/* Private one-shot W4 loader check, before seL4 or any other meter user.
 * Only diagnostic muxes/counter control are writable. Clock source selection,
 * gate votes, DDR and power controls are outside this adapter. */
#ifndef FG_PRIVATE_CLOCK_OBSERVER
#error private diagnostic only
#endif
#include "../gpu_handoff.h"
#include "obs_supply.h"
#include "ddr_period.h"
#define W4_KHAJE_METER_OPT_IN 1
#include "khaje_meter.h"
static int obs_counter_restored = 1;
static bool obs_begin(void *p) {
    (void)p;
    return obs_counter_restored && read_cntfrq()==19200000 &&
        (mmio_r32(0x01479004)&0x8000) &&
        mmio_r32(0x05991020)==0x101 && mmio_r32(0x05991124)==0x505 &&
        !(mmio_r32(0x0599101c)&1) && !(mmio_r32(0x05991120)&1) &&
        !(mmio_r32(0x01430004)&1) && !(mmio_r32(0x05991100)&1);
}
static void obs_end(void *p, bool ok) { (void)p; obs_counter_restored=ok; }
static unsigned obs_mask(enum w4_meter_region r,unsigned o) {
    if(r==W4_METER_GCC) {
        switch(o) {
        case 0x62000:return 0x3ff;
        case 0x30000:return 15;
        case 0x30004:case 0x28008:return 1;
        case 0x62038:return 0x3fffff;
        }
    } else if(r==W4_METER_GPUCC) {
        switch(o) {
        case 0x1568:return 255;
        case 0x10fc:return 15;
        case 0x1100:return 1;
        }
    }
    return 0;
}
static u64 obs_pa(enum w4_meter_region r,unsigned o) {
    return (r==W4_METER_GCC?0x01400000ul:0x05990000ul)+o;
}
static bool obs_read(void *p,enum w4_meter_region r,u32 o,u32*v){
    (void)p;
    if (!obs_mask(r,o) && !(r==W4_METER_GCC && o==0x6203c)) return false;
    *v=mmio_r32(obs_pa(r,o));
    if(o==0x6203c && ((*v&(1u<<25)) || !(mmio_r32(0x01462038)&(1u<<20))))
        logx("meter: raw ",*v);
    return true;
}
static bool obs_write(void *p,enum w4_meter_region r,u32 o,u32 v){
    (void)p;
    unsigned mask=obs_mask(r,o);
    if(!mask) return false;
    u64 a=obs_pa(r,o);
    mmio_w32(a,(mmio_r32(a)&~mask)|(v&mask));
    return true;
}
static void obs_delay(void *p,u32 us){(void)p;delay_us(us);}
static int obs_ddr(void*p,u32 o,u32*v) {
    (void)p;
    if(o!=DDR_MCCC_PERIOD_OFFSET)return 0;
    *v=mmio_r32(DDR_MCCC_PERIOD_PA);
    return 1;
}
static void obs_once(unsigned id){
    struct w4_meter_io io={0,obs_begin,obs_end,obs_read,obs_write,obs_delay};
    struct w4_meter_reading v={0};
    int status=w4_khaje_measure(&io,id,&v);
    logx("meter: target ",id);
    logx("meter: status ",status);
    logx("meter: short ",v.short_count);
    logx("meter: full ",v.full_count);
    logx("meter: hz ",v.hz);
    logx("meter: restored ",obs_counter_restored);
}
static void obs_loader(void){
    volatile struct FgGpuHandoff *h=(volatile struct FgGpuHandoff *)(uintptr_t)FG_GPU_HANDOFF_PA;
    if(h->magic!=FG_GPU_HANDOFF_MAGIC || h->gpu_err || !h->gpu_3d_ok ||
       h->gpu_chip_id!=FG_GPU_CHIP_ID || ((mmio_r32(0x01b46004ul)>>21)&255)!=235)return;
    logx("meter: gpll_vote ",mmio_r32(0x01479000)&1);
    logx("meter: gpll_mode ",mmio_r32(0x01400000));
    logx("meter: vote ",(mmio_r32(0x01479004)>>15)&3);
    logx("meter: gmu ",mmio_r32(0x05991124));
    logx("meter: gpll_l ",mmio_r32(0x01400004));
    logx("meter: gpll_a ",mmio_r32(0x01400040));
    logx("meter: freq ",read_cntfrq());
    DdrPeriod d=ddr_period_read(obs_ddr,0,1,4000000000ull);
    logx("meter: ddr_status ",d.status);
    logx("meter: ddr_ps ",d.period_ps);
    u32 version=mmio_r32(0x01c40000);
    logx("meter: arb_ver ",version);
    if(version>=0x50000000 && version<0x70000000){
        u32 n=mmio_r32(0x01c40004)&0x7ff;
        logx("meter: arb_n ",n);
        for(unsigned a=0; a<512 && a<n;a++){
            u32 id=(mmio_r32(0x01c40900+4*a)>>8)&0xfff;
            if(id==1||id==0x1a||id==0x11a||id==0x101)logx("meter: map ",(id<<16)|a);
        }
    }
    obs_rail();
    obs_once(W4_METER_GCC_GPU_GPLL0);
    obs_once(W4_METER_GX_GFX3D);
    obs_once(W4_METER_CX_GFX3D);
    DdrPeriod end=ddr_period_read(obs_ddr,0,1,4000000000ull);
    logx("meter: end_ddr_ps ",end.period_ps);
    logx("meter: end_gpll_vote ",mmio_r32(0x01479000)&1);
    logx("meter: end_gpll_mode ",mmio_r32(0x01400000));
    logx("meter: post_gfx ",mmio_r32(0x05991020));
    logx("meter: post_gmu ",mmio_r32(0x05991124));
}
