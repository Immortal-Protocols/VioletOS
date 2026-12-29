#ifndef VIOLET_FRAME_QUEUE_H
#define VIOLET_FRAME_QUEUE_H
#include "frame_timing.h"
#include <errno.h>
#include <pthread.h>
#include <string.h>
#include <time.h>
#ifdef __APPLE__
/* Exposed by Darwin even when a strict POSIX feature level hides the header
 * declaration. Relative waits avoid CLOCK_REALTIME adjustments on the host. */
extern int pthread_cond_timedwait_relative_np(pthread_cond_t *,pthread_mutex_t *,const struct timespec *);
#endif
enum { VF_FREE,VF_PREPARING,VF_SEALED,VF_PENDING,VF_WORKING };
enum { VF_PHASE,VF_SUBMIT,VF_PRESENT };
typedef struct VFQueue VFQueue;
typedef struct {VFQueue *queue;uint64_t generation,sequence;} VFToken;
typedef struct {
 void *context;
 uint64_t (*now)(void *);
 int (*seal)(void *,unsigned);
 int (*submit)(void *,unsigned,VioletFrameTiming *);
 int (*present)(void *,unsigned,VioletFrameTiming *,VFToken *);
 int (*phase)(void *,VioletFrameTiming *,VFToken *);
 void (*discard)(void *,unsigned);
} VFOps;
typedef struct {unsigned state,origin,stage;VioletFrameTiming timing;} VFSlot;
struct VFQueue {
 pthread_mutex_t lock;pthread_cond_t changed;pthread_t worker;
 VFOps ops;VFSlot slots[2];
 uint64_t generation,next_sequence,lost;
 int closing,error;
 VioletFrameTiming completed[128];unsigned head,count;
};
static int vf_cancelled(VFToken *token){
 VFQueue *q=token->queue;pthread_mutex_lock(&q->lock);
 int result=q->closing||q->generation!=token->generation||q->error;
 pthread_mutex_unlock(&q->lock);return result;
}
static int vf_wait_until(VFToken *token,uint64_t deadline){
 VFQueue *q=token->queue;pthread_mutex_lock(&q->lock);int result=0;
 while(!q->closing&&q->generation==token->generation&&!q->error){
  uint64_t now=q->ops.now(q->ops.context);if(now>=deadline)break;
#ifdef __APPLE__
  uint64_t remaining=deadline-now;struct timespec time={(time_t)(remaining/1000000),(long)(remaining%1000000)*1000};
  int r=pthread_cond_timedwait_relative_np(&q->changed,&q->lock,&time);
#else
  struct timespec time={(time_t)(deadline/1000000),(long)(deadline%1000000)*1000};
  int r=pthread_cond_timedwait(&q->changed,&q->lock,&time);
#endif
  if(r&&r!=ETIMEDOUT&&r!=EINTR){result=-1;break;}
 }
 if(q->closing||q->generation!=token->generation||q->error)result=1;
 pthread_mutex_unlock(&q->lock);return result;
}
static void vf_complete_locked(VFQueue *q,unsigned slot,unsigned outcome){
 VFSlot *s=q->slots+slot;s->timing.outcome=outcome;
 if(q->count==128){q->head=(q->head+1)%128;q->count--;q->lost++;}
 q->completed[(q->head+q->count++)%128]=s->timing;s->state=VF_FREE;
 pthread_cond_broadcast(&q->changed);
}
static int vf_pending_locked(VFQueue *q){
 int result=-1;
 for(unsigned i=0;i<2;i++)if(q->slots[i].state==VF_PENDING&&(result<0||q->slots[i].timing.sequence<q->slots[result].timing.sequence))result=i;
 return result;
}
static void *vf_consume(void *argument){
 VFQueue *q=argument;pthread_mutex_lock(&q->lock);
 for(;;){
  int index;
  while((index=vf_pending_locked(q))<0&&!q->closing)pthread_cond_wait(&q->changed,&q->lock);
  if(q->closing)break;
  unsigned slot=(unsigned)index;VFSlot *s=q->slots+slot;s->state=VF_WORKING;s->stage=VF_PHASE;
  VFToken token={q,s->timing.generation,s->timing.sequence};
  pthread_mutex_unlock(&q->lock);
  int result=q->ops.phase?q->ops.phase(q->ops.context,&s->timing,&token):0;
  // FIFO is deterministic within an ownership generation. Only lifecycle
  // cancellation can drop a sealed frame before the service receives it.
  int dropped=result>0||vf_cancelled(&token);
  if(!result&&!dropped){
   pthread_mutex_lock(&q->lock);s->stage=VF_SUBMIT;pthread_mutex_unlock(&q->lock);
   s->timing.submit_begin=q->ops.now(q->ops.context);
   result=q->ops.submit(q->ops.context,slot,&s->timing);
   if(!result)s->timing.fence_complete=q->ops.now(q->ops.context);
  }
  if(!result&&!dropped&&!vf_cancelled(&token)){
   pthread_mutex_lock(&q->lock);s->stage=VF_PRESENT;pthread_mutex_unlock(&q->lock);
   s->timing.present_begin=q->ops.now(q->ops.context);
   result=q->ops.present(q->ops.context,s->origin,&s->timing,&token);
   s->timing.present_end=q->ops.now(q->ops.context);
   if(result>0)dropped=1;
  }else if(vf_cancelled(&token))dropped=1;
  q->ops.discard(q->ops.context,slot);
  pthread_mutex_lock(&q->lock);
  if(result<0&&!q->closing)q->error=1;
  vf_complete_locked(q,slot,result<0?VIOLET_FRAME_ERROR:dropped?VIOLET_FRAME_DROPPED:VIOLET_FRAME_PRESENTED);
 }
 pthread_mutex_unlock(&q->lock);return NULL;
}
static int vf_init(VFQueue *q,const VFOps *ops,uint64_t generation){
 if(!q||!ops||!ops->now||!ops->seal||!ops->submit||!ops->present||!ops->discard||!generation){errno=EINVAL;return -1;}
 memset(q,0,sizeof *q);q->ops=*ops;q->generation=generation;q->next_sequence=1;
 int r=pthread_mutex_init(&q->lock,NULL);if(r){errno=r;return -1;}
 pthread_condattr_t attr;pthread_condattr_init(&attr);
#ifndef __APPLE__
 pthread_condattr_setclock(&attr,CLOCK_MONOTONIC);
#endif
 r=pthread_cond_init(&q->changed,&attr);pthread_condattr_destroy(&attr);
 if(r){pthread_mutex_destroy(&q->lock);errno=r;return -1;}
 r=pthread_create(&q->worker,NULL,vf_consume,q);
 if(r){pthread_cond_destroy(&q->changed);pthread_mutex_destroy(&q->lock);errno=r;return -1;}return 0;
}
static int vf_acquire(VFQueue *q,unsigned *slot){
 uint64_t begin=q->ops.now(q->ops.context);pthread_mutex_lock(&q->lock);
 for(unsigned i=0;i<2;i++)if(q->slots[i].state==VF_PREPARING||q->slots[i].state==VF_SEALED){pthread_mutex_unlock(&q->lock);errno=EBUSY;return -1;}
 for(;;){
  if(q->closing||q->error){pthread_mutex_unlock(&q->lock);errno=EPIPE;return -1;}
  if(q->next_sequence==UINT64_MAX){pthread_mutex_unlock(&q->lock);errno=EOVERFLOW;return -1;}
  for(unsigned i=0;i<2;i++)if(q->slots[i].state==VF_FREE){
   VFSlot *s=q->slots+i;memset(&s->timing,0,sizeof s->timing);s->state=VF_PREPARING;
   s->timing.sequence=q->next_sequence++;s->timing.generation=q->generation;s->timing.slot=i;s->timing.acquire_begin=begin;
   s->timing.record_begin=q->ops.now(q->ops.context);s->timing.capacity_ready=s->timing.input_ready=s->timing.record_begin;s->timing.backpressure_us=s->timing.record_begin-begin;*slot=i;
   pthread_mutex_unlock(&q->lock);return 0;
  }
  pthread_cond_wait(&q->changed,&q->lock);
 }
}
/* An unsealed reservation has not consumed an input tick or service work.
 * Cancel it without changing generation or disturbing any sealed frame. */
static int vf_cancel_preparing(VFQueue *q,unsigned slot){
 pthread_mutex_lock(&q->lock);
 if(slot>=2||q->slots[slot].state!=VF_PREPARING||q->slots[slot].timing.sequence+1!=q->next_sequence){pthread_mutex_unlock(&q->lock);errno=EBUSY;return -1;}
 q->next_sequence--;q->slots[slot].state=VF_FREE;pthread_cond_broadcast(&q->changed);pthread_mutex_unlock(&q->lock);return 0;
}
static int vf_seal(VFQueue *q,unsigned slot){
 pthread_mutex_lock(&q->lock);
 if(slot>=2||q->closing||q->error||q->slots[slot].state!=VF_PREPARING){pthread_mutex_unlock(&q->lock);errno=EINVAL;return -1;}
 VFSlot *s=q->slots+slot;s->timing.record_end=q->ops.now(q->ops.context);s->timing.seal_begin=s->timing.record_end;
 pthread_mutex_unlock(&q->lock);
 int result=q->ops.seal(q->ops.context,slot);
 pthread_mutex_lock(&q->lock);s->timing.seal_end=q->ops.now(q->ops.context);
 if(result||q->closing){pthread_mutex_unlock(&q->lock);if(!result)q->ops.discard(q->ops.context,slot);pthread_mutex_lock(&q->lock);vf_complete_locked(q,slot,VIOLET_FRAME_ERROR);pthread_mutex_unlock(&q->lock);errno=EIO;return -1;}
 s->state=VF_SEALED;pthread_mutex_unlock(&q->lock);return 0;
}
static int vf_schedule(VFQueue *q,unsigned slot,unsigned origin){
 pthread_mutex_lock(&q->lock);
 if(slot>=2||q->closing||q->error||q->slots[slot].state!=VF_SEALED){pthread_mutex_unlock(&q->lock);errno=EINVAL;return -1;}
 VFSlot *s=q->slots+slot;s->origin=origin;s->timing.queued=q->ops.now(q->ops.context);s->state=VF_PENDING;
 pthread_cond_signal(&q->changed);pthread_mutex_unlock(&q->lock);return 0;
}
static int vf_abort(VFQueue *q,unsigned slot){
 pthread_mutex_lock(&q->lock);
 if(slot>=2||(q->slots[slot].state!=VF_PREPARING&&q->slots[slot].state!=VF_SEALED)){pthread_mutex_unlock(&q->lock);return -1;}
 int sealed=q->slots[slot].state==VF_SEALED;pthread_mutex_unlock(&q->lock);
 if(sealed)q->ops.discard(q->ops.context,slot);
 pthread_mutex_lock(&q->lock);vf_complete_locked(q,slot,VIOLET_FRAME_ERROR);pthread_mutex_unlock(&q->lock);return 0;
}
static int vf_drain(VFQueue *q){
 pthread_mutex_lock(&q->lock);
 for(;;){int busy=0;for(unsigned i=0;i<2;i++)busy|=q->slots[i].state!=VF_FREE;if(!busy)break;pthread_cond_wait(&q->changed,&q->lock);}
 int result=q->error;pthread_mutex_unlock(&q->lock);return result?-1:0;
}
static size_t vf_timings(VFQueue *q,VioletFrameTiming *out,size_t capacity,uint64_t *lost){
 pthread_mutex_lock(&q->lock);size_t n=q->count<capacity?q->count:capacity;
 for(size_t i=0;i<n;i++)out[i]=q->completed[(q->head+i)%128];q->head=(q->head+n)%128;q->count-=n;
 if(lost)*lost=q->lost;pthread_mutex_unlock(&q->lock);return n;
}
static void vf_stop(VFQueue *q){
 pthread_mutex_lock(&q->lock);q->closing=1;q->generation++;
 pthread_cond_broadcast(&q->changed);pthread_mutex_unlock(&q->lock);
 // The worker finishes a blocking submit before returning. It observes the
 // generation change before presenting and before any slot is recycled.
 pthread_join(q->worker,NULL);
 for(unsigned i=0;i<2;i++)if(q->slots[i].state!=VF_FREE){
  if(q->slots[i].state!=VF_PREPARING)q->ops.discard(q->ops.context,i);
  pthread_mutex_lock(&q->lock);vf_complete_locked(q,i,VIOLET_FRAME_DROPPED);pthread_mutex_unlock(&q->lock);
 }
}
static void vf_destroy(VFQueue *q){pthread_cond_destroy(&q->changed);pthread_mutex_destroy(&q->lock);}
#endif
