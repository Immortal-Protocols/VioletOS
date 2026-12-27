#ifndef VIOLET_DISPLAY_PHASE_H
#define VIOLET_DISPLAY_PHASE_H
#include <stdint.h>
typedef struct {uint32_t sequence,period_us;uint64_t start_us;} VFVsync;
typedef struct {uint64_t next_us;unsigned initialized;} VFPhase;
/* Use the existing hardware vsync timestamp, never an assumed 60 Hz clock.
 * A missed period starts immediately. Only commit when a submit starts. */
static int vf_phase_deadline(const VFPhase *phase,const VFVsync *v,uint64_t now,uint64_t *deadline){
 if(v->period_us<1000||v->period_us>100000||v->start_us>now||now-v->start_us>4ull*v->period_us)return -1;
 *deadline=phase->initialized&&phase->next_us>now?phase->next_us:now;return 0;
}
static int vf_phase_commit(VFPhase *phase,const VFVsync *v,uint64_t now){
 uint64_t deadline;if(vf_phase_deadline(phase,v,now,&deadline))return -1;
 uint64_t next=v->start_us+v->period_us;
 if(next<=now)next+=((now-next)/v->period_us+1)*v->period_us;
 phase->next_us=next;phase->initialized=1;return 0;
}
/* Delay input sampling only when a fast producer would otherwise seal a
 * frame well ahead of its submission phase. Slow preparation starts now. */
static uint64_t vf_input_deadline(const VFPhase *phase,const VFVsync *v,uint64_t now,uint64_t preparation_us,int prior_not_submitted){
 if(!phase->initialized||preparation_us>=v->period_us*3ull/4)return now;
 uint64_t target=phase->next_us;
 if(prior_not_submitted)target+=v->period_us;
 if(target>now+2ull*v->period_us)target=v->start_us+v->period_us;
 uint64_t lead=preparation_us+preparation_us/4+300;if(lead<500)lead=500;
 return target>now+lead?target-lead:now;
}
#endif
