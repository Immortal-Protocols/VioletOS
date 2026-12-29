#ifndef FOGONA_DDR_PERIOD_H
#define FOGONA_DDR_PERIOD_H
#include <stdint.h>
/* Vendor Khaje qcom,mccc base + mc_cc_debug_mux.period_offset.
 * No enable/mux/counter/clock writes. No live device capability is supplied. */
#define DDR_MCCC_PERIOD_PA 0x0447d220u
#define DDR_MCCC_PERIOD_OFFSET 0x20u
enum DdrPeriodStatus {DDR_READ_FAILED,DDR_ZERO,DDR_UNSTABLE,DDR_IMPLAUSIBLE,DDR_STABLE_UNQUALIFIED};
typedef int (*DdrRead32)(void *,uint32_t offset,uint32_t *word);
typedef struct {enum DdrPeriodStatus status;uint32_t period_ps,reads;uint64_t rate_hz;} DdrPeriod;
static inline DdrPeriod ddr_period_read(DdrRead32 read,void *context,uint64_t min_hz,uint64_t max_hz){
 DdrPeriod out={DDR_READ_FAILED,0,0,0};
 if(!read||!min_hz||max_hz<min_hz)return out;
 for(unsigned n=0;n<4;n++){
  uint32_t a=0,b=0;
  out.reads++;if(!read(context,DDR_MCCC_PERIOD_OFFSET,&a))return out;
  out.reads++;if(!read(context,DDR_MCCC_PERIOD_OFFSET,&b))return out;
  out.period_ps=b;
  if(a!=b){out.status=DDR_UNSTABLE;continue;}
  if(!b){out.status=DDR_ZERO;return out;}
  out.rate_hz=1000000000000ull/b;
  if(out.rate_hz<min_hz||out.rate_hz>max_hz){out.status=DDR_IMPLAUSIBLE;return out;}
  /* Stable/plausible is NOT current-running/accepted/fresh/voltage-safe.
   * This register has no proven VALID/version/age indication in the source. */
  out.status=DDR_STABLE_UNQUALIFIED;return out;
 }
 return out;
}
#endif
