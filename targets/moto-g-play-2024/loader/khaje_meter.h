#ifndef W4_KHAJE_METER_H
#define W4_KHAJE_METER_H
#include <stdint.h>
#include <stdbool.h>
enum w4_meter_region { W4_METER_GCC, W4_METER_GPUCC };
enum w4_meter_target { W4_METER_GX_GFX3D=0xb, W4_METER_CX_GFX3D=0x1a, W4_METER_GCC_GPU_GPLL0=0xf1 };
enum w4_meter_result { W4_METER_REFUSED, W4_METER_OK, W4_METER_STOPPED, W4_METER_IO, W4_METER_TIMEOUT, W4_METER_INVALID, W4_METER_RESTORE_FAILED };
struct w4_meter_io {
 void *ctx;
 bool (*begin)(void*); /* exclusive debug facility + target power/XO19.2 held */
 void (*end)(void*,bool); /* false requires owner recovery; do not release blindly */
 bool (*read)(void*,enum w4_meter_region,uint32_t,uint32_t*);
 bool (*write)(void*,enum w4_meter_region,uint32_t,uint32_t);
 void (*delay_us)(void*,uint32_t);
};
struct w4_meter_reading {uint32_t short_count,full_count;uint64_t hz;};
struct w4_meter_saved {enum w4_meter_region region;uint32_t offset,mask,old;};
static inline bool w4_meter_rmw(struct w4_meter_io*i,enum w4_meter_region r,uint32_t o,uint32_t mask,uint32_t bits){uint32_t v;return i->read(i->ctx,r,o,&v)&&i->write(i->ctx,r,o,(v&~mask)|(bits&mask));}
static inline enum w4_meter_result w4_meter_run(struct w4_meter_io*i,uint32_t ticks,uint32_t*count){
 const uint32_t en=1u<<20,clear=1u<<21,done=1u<<25;uint32_t status;
 if(!w4_meter_rmw(i,W4_METER_GCC,0x62038,en,0)||!w4_meter_rmw(i,W4_METER_GCC,0x62038,clear,clear))return W4_METER_IO;
 i->delay_us(i->ctx,1);
 if(!w4_meter_rmw(i,W4_METER_GCC,0x62038,clear,0)||!w4_meter_rmw(i,W4_METER_GCC,0x62038,0xfffff,ticks)||!w4_meter_rmw(i,W4_METER_GCC,0x62038,en,en))return W4_METER_IO;
 bool complete=false;
 for(unsigned n=0;n<50000;n++){if(!i->read(i->ctx,W4_METER_GCC,0x6203c,&status))return W4_METER_IO;if(status&done){complete=true;break;}i->delay_us(i->ctx,1);}
 if(!complete)return W4_METER_TIMEOUT;
 uint32_t completed=status;
 if(!w4_meter_rmw(i,W4_METER_GCC,0x62038,en,0)||!i->read(i->ctx,W4_METER_GCC,0x6203c,&status))return W4_METER_IO;
 /* DONE was observed with the counter running. On disable it may clear.
  * Require counts from both reads to agree, irrespective of the flag. */
 if(((status^completed)&0x1ffffff)!=0)return W4_METER_INVALID;
 *count=status&0x1ffffff;
 return *count==0x1ffffff?W4_METER_INVALID:W4_METER_OK;
}
static inline enum w4_meter_result w4_khaje_measure(struct w4_meter_io*i,uint32_t gpu_selector,struct w4_meter_reading*out){
#if !defined(W4_KHAJE_METER_OPT_IN) || W4_KHAJE_METER_OPT_IN != 1
 (void)i;(void)gpu_selector;(void)out;return W4_METER_REFUSED;
#endif
 if(out)*out=(struct w4_meter_reading){0};
 if(!i||!out||!i->begin||!i->end||!i->read||!i->write||!i->delay_us||(gpu_selector!=0xb&&gpu_selector!=0x1a&&gpu_selector!=0xf1)||!i->begin(i->ctx))return W4_METER_REFUSED;
 struct w4_meter_saved saved[]={
 {W4_METER_GPUCC,0x1568,0xff,0},{W4_METER_GPUCC,0x10fc,0xf,0},{W4_METER_GPUCC,0x1100,1,0},
 {W4_METER_GCC,0x62000,0x3ff,0},{W4_METER_GCC,0x30000,0xf,0},{W4_METER_GCC,0x30004,1,0},
 {W4_METER_GCC,0x28008,1,0},{W4_METER_GCC,0x62038,0x3fffff,0}};
 unsigned first=gpu_selector==0xf1?3:0;
 for(unsigned n=first;n<8;n++)if(!i->read(i->ctx,saved[n].region,saved[n].offset,&saved[n].old)){i->end(i->ctx,true);return W4_METER_IO;}
 if(saved[7].old&((1u<<20)|(1u<<21))){i->end(i->ctx,true);return W4_METER_REFUSED;}
 enum w4_meter_result result=W4_METER_IO;
 uint32_t values[]={gpu_selector,1,1,gpu_selector==0xf1?0xf1:0xed,0,1,1};
 for(unsigned n=first;n<7;n++)if(!w4_meter_rmw(i,saved[n].region,saved[n].offset,saved[n].mask,values[n]))goto restore;
 for(unsigned n=first;n<7;n++){uint32_t value;if(!i->read(i->ctx,saved[n].region,saved[n].offset,&value)){result=W4_METER_IO;goto restore;}if((value&saved[n].mask)!=(values[n]&saved[n].mask)){result=W4_METER_INVALID;goto restore;}}
 result=w4_meter_run(i,0x1000,&out->short_count);if(result!=W4_METER_OK)goto restore;
 result=w4_meter_run(i,0x20000,&out->full_count);if(result!=W4_METER_OK)goto restore;
 if(out->full_count==out->short_count){result=W4_METER_STOPPED;goto restore;}
 if(!out->short_count||out->full_count<out->short_count){result=W4_METER_INVALID;goto restore;}
 /* Exact vendor corrected conversion, GPUCC/2 x GCC/1 divider compensation. */
 out->hz=(((uint64_t)out->full_count*10+15)*4800000ull/(0x20000ull*10+35))*(gpu_selector==0xf1?1:2);
 result=W4_METER_OK;
restore:;
 bool restored=w4_meter_rmw(i,W4_METER_GCC,0x62038,1u<<20,0);
 for(unsigned n=8;n>first;n--){struct w4_meter_saved*s=&saved[n-1];if(!w4_meter_rmw(i,s->region,s->offset,s->mask,s->old))restored=false;}
 for(unsigned n=first;n<8;n++){uint32_t value;struct w4_meter_saved*s=&saved[n];if(!i->read(i->ctx,s->region,s->offset,&value)||(value&s->mask)!=(s->old&s->mask))restored=false;}
 i->end(i->ctx,restored);
 if(!restored){out->hz=0;return W4_METER_RESTORE_FAILED;}
 if(result!=W4_METER_OK)out->hz=0;
 return result;
}
#endif
