#define _POSIX_C_SOURCE 200809L
#include "frame_queue.h"
#include "display_phase.h"
#include <assert.h>
#include <stdio.h>
#include <time.h>
typedef struct {
 pthread_mutex_t lock;pthread_cond_t changed;
 unsigned char staging[1024],packets[2][1024];unsigned busy[2];
 unsigned submitted,presented,discarded,entered,phase_entered;
 int hold_submit,hold_phase,submit_fail;
} Fake;
static uint64_t now_us(void *unused){(void)unused;struct timespec t;clock_gettime(CLOCK_MONOTONIC,&t);return(uint64_t)t.tv_sec*1000000+t.tv_nsec/1000;}
static void pause_us(unsigned us){struct timespec t={us/1000000,(long)(us%1000000)*1000};nanosleep(&t,NULL);}
static void fake_init(Fake *f){memset(f,0,sizeof *f);assert(!pthread_mutex_init(&f->lock,NULL));assert(!pthread_cond_init(&f->changed,NULL));}
static void fake_destroy(Fake *f){pthread_cond_destroy(&f->changed);pthread_mutex_destroy(&f->lock);}
static int seal(void *context,unsigned slot){Fake *f=context;pthread_mutex_lock(&f->lock);assert(!f->busy[slot]);memcpy(f->packets[slot],f->staging,1024);f->busy[slot]=1;pthread_mutex_unlock(&f->lock);return 0;}
static int submit(void *context,unsigned slot,VioletFrameTiming *t){
 Fake *f=context;pthread_mutex_lock(&f->lock);assert(f->busy[slot]);unsigned char expected=f->packets[slot][0];
 f->entered++;pthread_cond_broadcast(&f->changed);
 while(f->hold_submit)pthread_cond_wait(&f->changed,&f->lock);
 for(unsigned i=0;i<1024;i++)assert(f->packets[slot][i]==expected);
 assert(t->sequence==f->submitted+1);f->submitted++;t->fence=f->submitted;t->service_sample=77;int result=f->submit_fail;
 pthread_mutex_unlock(&f->lock);return result?-1:0;
}
static int present(void *context,unsigned y,VioletFrameTiming *t,VFToken *token){
 Fake *f=context;assert(y==72);assert(t->fence&&t->fence_complete>=t->submit_begin);
 if(vf_cancelled(token))return 1;
 pthread_mutex_lock(&f->lock);f->presented++;pthread_mutex_unlock(&f->lock);return 0;
}
static int phase(void *context,VioletFrameTiming *t,VFToken *token){
 Fake *f=context;pthread_mutex_lock(&f->lock);f->phase_entered++;pthread_cond_broadcast(&f->changed);pthread_mutex_unlock(&f->lock);
 uint64_t start=now_us(NULL);
 for(;;){pthread_mutex_lock(&f->lock);int hold=f->hold_phase;pthread_mutex_unlock(&f->lock);if(!hold)break;if(vf_cancelled(token))return 1;pause_us(100);}
 t->phase_wait_us=now_us(NULL)-start;return 0;
}
static void discard(void *context,unsigned slot){Fake *f=context;pthread_mutex_lock(&f->lock);assert(f->busy[slot]);f->busy[slot]=0;f->discarded++;pthread_cond_broadcast(&f->changed);pthread_mutex_unlock(&f->lock);}
static void start(VFQueue *q,Fake *f,uint64_t generation){VFOps ops={f,now_us,seal,submit,present,phase,discard};assert(!vf_init(q,&ops,generation));}
static unsigned prepare(VFQueue *q,Fake *f,unsigned char value){unsigned slot;assert(!vf_acquire(q,&slot));memset(f->staging,value,1024);assert(!vf_seal(q,slot));return slot;}
static void queue(VFQueue *q,Fake *f,unsigned char value){unsigned slot=prepare(q,f,value);assert(!vf_schedule(q,slot,72));}
static void wait_entered(Fake *f,unsigned n,int phase_wait){pthread_mutex_lock(&f->lock);while((phase_wait?f->phase_entered:f->entered)<n)pthread_cond_wait(&f->changed,&f->lock);pthread_mutex_unlock(&f->lock);}
static void unblock(Fake *f){pthread_mutex_lock(&f->lock);f->hold_submit=f->hold_phase=0;pthread_cond_broadcast(&f->changed);pthread_mutex_unlock(&f->lock);}
typedef struct {VFQueue *q;Fake *f;int done;pthread_mutex_t lock;} Acquirer;
static void *acquire_third(void *arg){Acquirer *a=arg;unsigned slot;assert(!vf_acquire(a->q,&slot));assert(!vf_abort(a->q,slot));pthread_mutex_lock(&a->lock);a->done=1;pthread_mutex_unlock(&a->lock);return NULL;}
static void *delayed_unblock(void *arg){pause_us(12000);unblock(arg);return NULL;}
int main(void){
 VFPhase pacing={0};VFVsync v={1,16667,100000};uint64_t deadline;
 assert(!vf_phase_deadline(&pacing,&v,102000,&deadline)&&deadline==102000);assert(!vf_phase_commit(&pacing,&v,102000));
 assert(!vf_phase_deadline(&pacing,&v,110000,&deadline)&&deadline==116667);
 v.sequence=3;v.start_us=133334;assert(!vf_phase_deadline(&pacing,&v,140000,&deadline)&&deadline==140000);assert(!vf_phase_commit(&pacing,&v,140000)&&pacing.next_us==150001);
 // A refresh occurs during the query: compare against the post-query time.
 v.sequence=4;v.start_us=150001;assert(!vf_phase_deadline(&pacing,&v,150002,&deadline)&&deadline==150002);
 assert(vf_phase_deadline(&pacing,&v,100000,&deadline));assert(vf_phase_deadline(&pacing,&v,300000,&deadline));
 v=(VFVsync){1,16667,100000};pacing=(VFPhase){116667,1};
 assert(vf_input_deadline(&pacing,&v,103000,2000,0)==113867);
 assert(vf_input_deadline(&pacing,&v,103000,2000,1)==130534);
 assert(vf_input_deadline(&pacing,&v,140000,2000,0)==140000);
 assert(vf_input_deadline(&pacing,&v,103000,15000,0)==103000);
 // Alternate preparation and sealing complete while the first GPU blocks.
 Fake f;VFQueue q;fake_init(&f);f.hold_submit=1;start(&q,&f,10);queue(&q,&f,1);wait_entered(&f,1,0);
 unsigned second=prepare(&q,&f,2);assert(!vf_schedule(&q,second,72));
 assert(f.busy[0]&&f.busy[1]&&f.packets[0][0]==1&&f.packets[1][0]==2);
 Acquirer a={&q,&f,0,PTHREAD_MUTEX_INITIALIZER};pthread_t producer;assert(!pthread_create(&producer,NULL,acquire_third,&a));pause_us(5000);
 pthread_mutex_lock(&a.lock);assert(!a.done);pthread_mutex_unlock(&a.lock);unblock(&f);pthread_join(producer,NULL);assert(!vf_drain(&q));
 VioletFrameTiming timings[128];uint64_t lost=0;size_t n=vf_timings(&q,timings,128,&lost);assert(n==3&&!lost);
 int backpressure=0;for(size_t i=0;i<n;i++)if(timings[i].backpressure_us>=4000)backpressure=1;assert(backpressure);
 assert(f.submitted==2&&f.presented==2);vf_stop(&q);vf_destroy(&q);pthread_mutex_destroy(&a.lock);fake_destroy(&f);
 // Cancel an unsealed pre-input reservation without cancelling the active
 // sealed frame, advancing generation, or consuming an input sequence.
 fake_init(&f);f.hold_submit=1;start(&q,&f,17);queue(&q,&f,12);wait_entered(&f,1,0);
 unsigned reservation;assert(!vf_acquire(&q,&reservation));assert(!vf_cancel_preparing(&q,reservation)&&q.generation==17);assert(vf_cancel_preparing(&q,reservation));
 queue(&q,&f,13);unblock(&f);assert(!vf_drain(&q));assert(f.submitted==2&&f.presented==2);vf_stop(&q);vf_destroy(&q);fake_destroy(&f);
 // Synchronous release waits for the active fence, cancels its display, and
 // drops a sealed pending frame without submitting or recycling it early.
 fake_init(&f);f.hold_submit=1;start(&q,&f,11);queue(&q,&f,3);wait_entered(&f,1,0);queue(&q,&f,4);
 pthread_t delayed;assert(!pthread_create(&delayed,NULL,delayed_unblock,&f));uint64_t begin=now_us(NULL);vf_stop(&q);assert(now_us(NULL)-begin>=10000);pthread_join(delayed,NULL);
 assert(f.submitted==1&&!f.presented&&!f.busy[0]&&!f.busy[1]);n=vf_timings(&q,timings,128,&lost);assert(n==2);for(size_t i=0;i<n;i++)assert(timings[i].outcome==VIOLET_FRAME_DROPPED);vf_destroy(&q);fake_destroy(&f);
 // Generation loss also interrupts phase waiting; no extra vsync is forced.
 fake_init(&f);f.hold_phase=1;start(&q,&f,12);queue(&q,&f,5);wait_entered(&f,1,1);vf_stop(&q);assert(!f.submitted&&!f.presented);vf_destroy(&q);fake_destroy(&f);
 // Newer work never skips an older tick in the same foreground generation.
 fake_init(&f);f.hold_phase=1;start(&q,&f,13);queue(&q,&f,6);wait_entered(&f,1,1);queue(&q,&f,7);unblock(&f);assert(!vf_drain(&q));assert(f.submitted==2&&f.presented==2);vf_stop(&q);vf_destroy(&q);fake_destroy(&f);
 fake_init(&f);start(&q,&f,14);for(unsigned i=0;i<2092;i++)queue(&q,&f,(unsigned char)i);assert(!vf_drain(&q));assert(f.submitted==2092&&f.presented==2092);vf_stop(&q);vf_destroy(&q);fake_destroy(&f);
 // Service failure is sticky until release. All ownership still drains.
 fake_init(&f);f.submit_fail=1;start(&q,&f,15);queue(&q,&f,10);assert(vf_drain(&q));unsigned unused;assert(vf_acquire(&q,&unused));vf_stop(&q);vf_destroy(&q);fake_destroy(&f);
 // Bounded timing history reports lost timing entries explicitly.
 fake_init(&f);start(&q,&f,16);for(unsigned i=0;i<140;i++){queue(&q,&f,11);assert(!vf_drain(&q));}
 n=vf_timings(&q,timings,128,&lost);assert(n==128&&lost==12);vf_stop(&q);vf_destroy(&q);fake_destroy(&f);
 puts("PASS immutable alternate prep while GPU blocked; backpressure; 2092 FIFO ticks presented; fence-before-present; ownership-loss drops; phase rollover; errors; timing ring");return 0;
}
