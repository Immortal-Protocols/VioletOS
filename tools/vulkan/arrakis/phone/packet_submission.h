/* Opt-in two-packet SDK path. One producer, one service-owning worker. */
#include "frame_queue.h"
#include "display_phase.h"
extern int violet_frame_seal(unsigned) __attribute__((weak));
extern int violet_frame_submit(unsigned) __attribute__((weak));
extern int violet_frame_discard(unsigned) __attribute__((weak));
extern void violet_play_last_result(uint32_t *,uint32_t *);
static VFQueue packet_queue;
static VFPhase packet_phase;
static int packet_started,packet_ready=-1,packet_reserved=-1,phase_fd=-1,packet_latency;
static uint64_t packet_preparation_us=2000;
static uint64_t packet_committed_sequence;
static uint64_t packet_generation,packet_timing_lost;
static uint64_t packet_last_generation,packet_last_sequence;
static VioletFrameTiming packet_history[128];static size_t packet_history_count;
static uint64_t packet_now(void *context){(void)context;return microtime();}
static int packet_query(VFVsync *info){
 if(phase_fd<0)return -1;
 return ioctl(phase_fd,0x5605,info);
}
static int packet_wait_phase(void *context,VioletFrameTiming *timing,VFToken *token){
 (void)context;VFVsync v;uint64_t begin=microtime(),deadline;
 if(packet_query(&v)){errno=EIO;return -1;}
 // The hardware can cross a refresh while the ioctl executes.
 uint64_t now=microtime();
 pthread_mutex_lock(&packet_queue.lock);VFPhase phase=packet_phase;pthread_mutex_unlock(&packet_queue.lock);
 if(vf_phase_deadline(&phase,&v,now,&deadline)){errno=EIO;return -1;}
 timing->phase_deadline=deadline;
 int result=vf_wait_until(token,deadline);
 timing->phase_wait_us=microtime()-begin;return result;
}
static int packet_seal(void *context,unsigned slot){(void)context;return violet_frame_seal(slot);}
static void packet_discard(void *context,unsigned slot){(void)context;if(violet_frame_discard(slot))fprintf(stderr,"Frame packet discard failed\n");}
static int packet_submit(void *context,unsigned slot,VioletFrameTiming *timing){
 (void)context;VFVsync v;
 if(packet_query(&v)){errno=EIO;return -1;}
 uint64_t now=microtime();pthread_mutex_lock(&packet_queue.lock);
 int phase_result=vf_phase_commit(&packet_phase,&v,now);if(!phase_result)packet_committed_sequence=timing->sequence;pthread_mutex_unlock(&packet_queue.lock);
 if(phase_result){errno=EIO;return -1;}
 uint64_t upload_before=write_us,service_before=draw_us;
 int result=violet_frame_submit(slot);
 timing->upload_us=write_us-upload_before;timing->service_us=draw_us-service_before;
 if(!result)violet_play_last_result(&timing->fence,&timing->service_sample);
 return result?-1:0;
}
static int packet_present(void *context,unsigned y,VioletFrameTiming *timing,VFToken *token){
 (void)context;uint64_t begin=microtime();
 for(;;){
  if(vf_cancelled(token))return 1;
  int result=violet_gpu_present(fd,target,y,AR_HEIGHT);
  if(result>=0)return 0;
  if(errno!=EAGAIN)return -1;
  if(microtime()-begin>=100000){errno=ETIMEDOUT;return -1;}
  VFVsync v;if(packet_query(&v))return -1;
  uint64_t now=microtime(),deadline=v.start_us+v.period_us;
  if(v.period_us<1000||v.period_us>100000||v.start_us>now){errno=EIO;return -1;}
  if(deadline<=now)deadline+=((now-deadline)/v.period_us+1)*v.period_us;
  timing->present_retries++;int wait=vf_wait_until(token,deadline);if(wait)return wait;
 }
}
static int packet_start(void){
 if(packet_started)return 0;
 if(!violet_frame_seal||!violet_frame_submit||!violet_frame_discard){errno=ENOTSUP;return -1;}
 if(packet_generation==UINT64_MAX){errno=EOVERFLOW;return -1;}
 memset(&packet_phase,0,sizeof packet_phase);packet_ready=packet_reserved=-1;
 packet_committed_sequence=0;
 if(phase_fd<0)phase_fd=open("/dev/violet/screen",O_RDONLY);
 if(phase_fd<0)return -1;
 VFOps ops={NULL,packet_now,packet_seal,packet_submit,packet_present,packet_wait_phase,packet_discard};
 if(vf_init(&packet_queue,&ops,++packet_generation)){close(phase_fd);phase_fd=-1;return -1;}
 packet_started=1;return 0;
}
int violet_frame_last_ticket(uint64_t *generation,uint64_t *sequence){
 if(!generation||!sequence||!packet_last_sequence){errno=EINVAL;return -1;}
 *generation=packet_last_generation;*sequence=packet_last_sequence;return 0;
}
size_t violet_frame_timings(VioletFrameTiming *out,size_t capacity,uint64_t *lost){
 if(!out&&capacity){errno=EINVAL;return 0;}
 size_t n=packet_history_count<capacity?packet_history_count:capacity;
 if(n)memcpy(out,packet_history,n*sizeof *out);
 memmove(packet_history,packet_history+n,(packet_history_count-n)*sizeof *out);packet_history_count-=n;
 uint64_t current_lost=0;
 if(packet_started)n+=vf_timings(&packet_queue,out?out+n:NULL,capacity-n,&current_lost);
 if(lost)*lost=packet_timing_lost+current_lost;return n;
}
static void packet_stop(void){
 if(!packet_started)return;
 if(packet_reserved>=0){vf_cancel_preparing(&packet_queue,(unsigned)packet_reserved);packet_reserved=-1;}
 vf_stop(&packet_queue);
 VioletFrameTiming records[128];uint64_t lost=0;size_t n=vf_timings(&packet_queue,records,128,&lost);
 packet_timing_lost+=lost;
 for(size_t i=0;i<n;i++){
  if(packet_history_count==128){memmove(packet_history,packet_history+1,127*sizeof *packet_history);packet_history_count--;packet_timing_lost++;}
  packet_history[packet_history_count++]=records[i];
 }
 vf_destroy(&packet_queue);packet_started=0;packet_ready=-1;
 if(phase_fd>=0)close(phase_fd);phase_fd=-1;
}
static int packet_input_window(unsigned slot){
 uint64_t begin=microtime();
 if(packet_latency){
  VFVsync info;if(packet_query(&info))return -1;uint64_t now=microtime(),unused;
  pthread_mutex_lock(&packet_queue.lock);VFPhase phase=packet_phase;int prior_not_submitted=0;
  for(unsigned i=0;i<2;i++)if(i!=slot&&(packet_queue.slots[i].state==VF_PENDING||(packet_queue.slots[i].state==VF_WORKING&&packet_committed_sequence<packet_queue.slots[i].timing.sequence)))prior_not_submitted=1;
  VFToken token={&packet_queue,packet_queue.slots[slot].timing.generation,packet_queue.slots[slot].timing.sequence};pthread_mutex_unlock(&packet_queue.lock);
  if(vf_phase_deadline(&phase,&info,now,&unused)){errno=EIO;return -1;}
  uint64_t deadline=vf_input_deadline(&phase,&info,now,packet_preparation_us,prior_not_submitted);
  int result=vf_wait_until(&token,deadline);if(result)return -1;
 }
 pthread_mutex_lock(&packet_queue.lock);packet_queue.slots[slot].timing.input_ready=microtime();packet_queue.slots[slot].timing.latency_wait_us=packet_latency?packet_queue.slots[slot].timing.input_ready-begin:0;pthread_mutex_unlock(&packet_queue.lock);return 0;
}
