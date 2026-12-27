/* Read-only PM6125 S3 programmed-voltage observation, never a corner grant. */
#pragma once
#include <stdint.h>

struct SupplyRead {
    void *context;
    int (*core)(void*,unsigned,uint32_t*);
    int (*pmic)(void*,unsigned,unsigned,unsigned,uint32_t*);
};
struct SupplyObservation {
    unsigned identity_apid,s3_apid,pmic_revision,regulator_revision;
    uint32_t programmed_microvolts,mode_raw,enable_raw;
    int enabled,rpm_level_known,analog_voltage_measured;
};
enum {SUPPLY_OK=0,SUPPLY_MAP=1,SUPPLY_IDENTITY=2,SUPPLY_READ=3,SUPPLY_CHANGED=4,SUPPLY_RANGE=5};
static int supply_find(struct SupplyRead*r,unsigned ppid,unsigned*out){
    uint32_t version,features;
    if(!r->core(r->context,0,&version)||version<0x50000000||version>=0x70000000||!r->core(r->context,4,&features))return 0;
    unsigned count=features&0x7ff;if(!count||count>512)return 0;
    unsigned found=0;
    for(unsigned i=0;i<count;i++){uint32_t entry;if(!r->core(r->context,0x900+4*i,&entry))return 0;
        if(entry&&((entry>>8)&0xfff)==ppid){*out=i;found++;}}
    return found==1; /* refuse ambiguous routing; never guess an EE/APID */
}
static int supply_read(struct SupplyRead*r,struct SupplyObservation*out){
    if(!out)return SUPPLY_READ;*out=(struct SupplyObservation){0};
    if(!r||!r->core||!r->pmic)return SUPPLY_READ;
    struct SupplyObservation v={0};uint32_t identity,revision,type;
    if(!supply_find(r,0x001,&v.identity_apid)||!supply_find(r,0x11a,&v.s3_apid))return SUPPLY_MAP;
    if(v.identity_apid!=8 || v.s3_apid!=57) return SUPPLY_MAP;
    if(!r->pmic(r->context,v.identity_apid,4,2,&identity)||!r->pmic(r->context,v.identity_apid,3,1,&revision))return SUPPLY_READ;
    logx("meter: pm_type ",identity);
    if(identity!=0x2d51)return SUPPLY_IDENTITY;v.pmic_revision=revision;
    if(!r->pmic(r->context,v.s3_apid,4,2,&type)||!r->pmic(r->context,v.s3_apid,1,1,&revision))return SUPPLY_READ;
    logx("meter: s3_type ",type);
    if(type!=0x0b1c)return SUPPLY_IDENTITY;v.regulator_revision=revision;
    uint32_t before[3],after[3];
    for(unsigned sample=0;sample<2;sample++){
        uint32_t *a=sample?after:before;
        if(!r->pmic(r->context,v.s3_apid,0x40,2,&a[0])||!r->pmic(r->context,v.s3_apid,0x45,1,&a[1])||!r->pmic(r->context,v.s3_apid,0x46,1,&a[2]))return SUPPLY_READ;
    }
    if(memcmp(before,after,sizeof before))return SUPPLY_CHANGED;
    /* FTSMPS510 programmed range 300000..1372000 uV in 4000 uV steps.
     * Registers40/41 themselves encode millivolts, NOT RPM levels. */
    if(before[0]>65535)return SUPPLY_RANGE;
    logx("meter: s3_vset_raw ",before[0]);
    uint32_t uv=before[0]*1000;
    if(uv<300000||uv>1372000||(uv-300000)%4000)return SUPPLY_RANGE;
    v.programmed_microvolts=uv;v.mode_raw=before[1];v.enable_raw=before[2];v.enabled=!!(before[2]&0x80);
    *out=v;return SUPPLY_OK;
}

static int obs_core(void *ctx,unsigned off,uint32_t *v) {
    (void)ctx;
    if (off!=0 && off!=4 && (off<0x900 || off>0x10fc || (off&3)))return 0;
    *v=mmio_r32(0x01c40000ul+off);
    return 1;
}
static int obs_ext_read(unsigned apid, unsigned offset, unsigned bytes, u32 *result)
{
    const unsigned observer=0x03e00000+0x80*apid;
    mmio_w32(observer,(1u<<27)|(offset<<4)|(bytes-1));
    u64 deadline=read_counter()+read_cntfrq()/1000;
    do {
        unsigned status=mmio_r32(observer+8)&15;
        if (status&1) {
            if (status!=1) return 0;
            *result=mmio_r32(observer+0x18);
            return 1;
        }
    } while (read_counter()<deadline);
    return 0;
}

static int obs_pmic(void *ctx,unsigned apid,unsigned off,unsigned len,uint32_t *v) {
    (void)ctx;
    if (apid>=512 || !((len==2 && (off==4||off==0x40)) ||
        (len==1 && (off==3||off==1||off==0x45||off==0x46)))) return 0;
    if(!obs_ext_read(apid,off,len,v)) return 0;
    *v &= len==1?255:65535;
    return 1;
}
static void obs_rail(void){
    struct SupplyRead io={0,obs_core,obs_pmic};
    struct SupplyObservation v;
    int status=supply_read(&io,&v);
    logx("meter: pm_status ",status);
    if(status==0){
        logx("meter: s3_vset_uv ",v.programmed_microvolts);
        logx("meter: s3_mode ",v.mode_raw);
        logx("meter: s3_enabled ",v.enabled);
    }
}
