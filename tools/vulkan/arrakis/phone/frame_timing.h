#ifndef VIOLET_FRAME_TIMING_H
#define VIOLET_FRAME_TIMING_H
#include <stddef.h>
#include <stdint.h>
enum { VIOLET_FRAME_PRESENTED=1,VIOLET_FRAME_DROPPED=2,VIOLET_FRAME_ERROR=3 };
/* All timestamps use CLOCK_MONOTONIC microseconds. service_sample is the
 * unconverted service result, not a duration. No GPU timer units are assumed. */
typedef struct {
 uint64_t sequence,generation;
 uint64_t acquire_begin,record_begin,record_end,seal_begin,seal_end,queued;
 uint64_t capacity_ready,input_ready,input_sampled,latency_wait_us;
 uint64_t submit_begin,fence_complete,present_begin,present_end;
 uint64_t backpressure_us,phase_wait_us,phase_deadline,upload_us,service_us;
 uint32_t slot,fence,service_sample,present_retries,outcome;
} VioletFrameTiming;
/* Return completed records, oldest completion first. A generation/sequence
 * pair uniquely identifies a frame. A bounded ring retains the last 128.
 * records_lost counts overwritten timing records, never dropped GPU work. */
size_t violet_frame_timings(VioletFrameTiming *,size_t,uint64_t *records_lost);
int violet_frame_last_ticket(uint64_t *generation,uint64_t *sequence);
#endif
