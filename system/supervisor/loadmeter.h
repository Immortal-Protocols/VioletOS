// The CPU load meter (services/power/README.md, "Load"), handset only.
//
// Power's frequency governor needs to know how busy the CPU is, and seL4 (no
// benchmark build) keeps no idle time. A thread on core 0 measures it there
// (the services and the Open Runtime), with more than one core a second on
// core 1 (the app in front, runtime/open/cores.rs), and with four or more
// one each on cores 2 and 3 (Storage and Radio, service_core.h, with the
// background apps placed there); Power follows the busiest. Each thread:
// it runs below every other thread (priority 1), so it gets the CPU only
// when nothing else wants it. Ten times a second the supervisor's health
// check kicks it; it then spins for LM_WINDOW_US reading the counter, and any
// gap between two reads longer than LM_GAP_US is time another thread (or the
// kernel) had the CPU. It adds the window's length and its busy time to two
// counters at the end of Power's own status page (0x09201000 in Power, the
// page USB Diagnostics also reads; core n's at LM_OFFSET + 0x20 n), under a
// sequence number, and waits for the next kick. While the system is saturated the
// meter does not run at all and the counters stop: Power reads that as full
// load. It never delays anyone (everything else preempts it); its cost is
// the spin, LM_WINDOW_US in every 100 ms, which keeps the core out of WFI for
// that long when it would otherwise idle.
//
// The threads share the supervisor's address space but have no IPC buffer
// (libsel4 keeps one buffer pointer per program, the root thread's): like
// the timekeeper they make register-only calls (tk_wait). A plain seL4_Wait
// would store the message registers into the root thread's buffer, and the
// meter on core 1 runs while the supervisor does.
#pragma once

enum {
  LM_PRIORITY = 1,
  LM_WINDOW_US = 2000,
  LM_GAP_US = 3,
  // Power's status page in the supervisor, and where the counters are in it.
  LM_VA = LANE_BASE + 0xa0000,
  LM_OFFSET = 0xf00,
  LM_KICK_MS = 100,
};
_Static_assert(LM_VA == TK_LOAD_METER_VA, "timekeeper_thread.h keeps its pages off this one");
struct load_meter_page {
  volatile unsigned seq;  // odd while the counters change
  volatile unsigned runs; // windows measured
  volatile unsigned long long window, busy; // counter ticks, cumulative
};
// Core 0's meter, core 1's with more than one core, and cores 2 and 3's
// with four or more (a kernel that starts fewer than it was built for
// refuses the affinity, and that meter is not made).
#if defined(CONFIG_ENABLE_SMP_SUPPORT) && CONFIG_MAX_NUM_NODES >= SERVICE_CORES_NEEDED && !defined(CONFIG_KERNEL_MCS)
#define LM_METERS 4
#elif defined(CONFIG_ENABLE_SMP_SUPPORT) && CONFIG_MAX_NUM_NODES > 1 && !defined(CONFIG_KERNEL_MCS)
#define LM_METERS 2
#else
#define LM_METERS 1
#endif
static seL4_CPtr lm_thread[LM_METERS], lm_ntfn[LM_METERS], lm_power_page;
static unsigned long long lm_kicked;
static char lm_stack[LM_METERS][1024] __attribute__((aligned(16)));

static void lm_run(unsigned core) {
  struct load_meter_page *page = (struct load_meter_page *)(LM_VA + LM_OFFSET + 0x20 * core);
  unsigned long long per_us = vm_counter_frequency() / 1000000;
  if (!per_us) per_us = 1;
  unsigned long long window = LM_WINDOW_US * per_us, gap = LM_GAP_US * per_us;
  for (;;) {
    tk_wait(lm_ntfn[core]);
    unsigned long long start = vm_counter(), last = start, now = start, busy = 0;
    while ((now = vm_counter()) - start < window) {
      if (now - last > gap) busy += now - last;
      last = now;
    }
    page->seq++;
    __sync_synchronize();
    page->window += now - start;
    page->busy += busy;
    page->runs++;
    __sync_synchronize();
    page->seq++;
  }
}
static void lm_main0(void) { lm_run(0); }
#if LM_METERS > 1
static void lm_main1(void) { lm_run(1); }
#endif
#if LM_METERS > 2
static void lm_main2(void) { lm_run(2); }
static void lm_main3(void) { lm_run(3); }
#endif

// A capability for a new object from the shared untyped, or 0.
static seL4_CPtr lm_make(unsigned type) {
  if (boot->empty.end - next_slot <= TK_SLOT_RESERVE) return 0;
  if (seL4_Untyped_Retype(ram, type, 0, seL4_CapInitThreadCNode, 0, 0, next_slot, 1)) return 0;
  return next_slot++;
}
// One meter's notification and thread on `core`, or nothing.
static void lm_start_one(unsigned core, void (*entry)(void)) {
  seL4_CPtr ntfn = lm_make(seL4_NotificationObject);
  seL4_CPtr tcb = lm_make(seL4_TCBObject);
  if (!ntfn || !tcb || boot->empty.end - next_slot <= TK_SLOT_RESERVE + 2) return;
  struct load_meter_page *page = (struct load_meter_page *)(LM_VA + LM_OFFSET + 0x20 * core);
  page->seq = page->runs = 0;
  page->window = page->busy = 0;
  if (seL4_TCB_Configure(tcb, 0, seL4_CapInitThreadCNode, 0, seL4_CapInitThreadVSpace, 0, 0, 0) ||
      seL4_TCB_SetPriority(tcb, seL4_CapInitThreadTCB, LM_PRIORITY))
    return;
#if LM_METERS > 1
  if (seL4_TCB_SetAffinity(tcb, core)) return;
#endif
  lm_ntfn[core] = ntfn;
  seL4_UserContext regs = {.pc = (seL4_Word)entry, .sp = (seL4_Word)(lm_stack[core] + sizeof(lm_stack[core]))};
  if (seL4_TCB_WriteRegisters(tcb, 1, 0, sizeof(regs) / sizeof(seL4_Word), &regs)) {
    lm_ntfn[core] = 0;
    return;
  }
  lm_thread[core] = tcb;
}
// After Power exists (its status page is lm_power_page): the page in the
// supervisor, then each meter's notification and thread. A meter that
// cannot be made leaves its counters zero: Power then has no figure from
// it (with neither, it runs as fast as the temperature allows, as before).
static void loadmeter_start(void) {
  for (unsigned i = 0; i < LM_METERS; i++) lm_thread[i] = lm_ntfn[i] = 0;
  if (!procs[POWER].package || !lm_power_page) return;
  map_shared(lm_power_page, &bootstrap, LM_VA, seL4_AllRights);
  lm_start_one(0, lm_main0);
#if LM_METERS > 1
  lm_start_one(1, lm_main1);
#endif
#if LM_METERS > 2
  if (boot->numNodes >= SERVICE_CORES_NEEDED) {
    lm_start_one(2, lm_main2);
    lm_start_one(3, lm_main3);
  }
#endif
}
// From the health check: at most every LM_KICK_MS (without the timekeeper
// the supervisor polls, and every poll would kick).
static void loadmeter_kick(void) {
  unsigned long long now = vm_counter(), every = (unsigned long long)LM_KICK_MS * (vm_counter_frequency() / 1000);
  if (now - lm_kicked < every) return;
  lm_kicked = now;
  for (unsigned i = 0; i < LM_METERS; i++)
    if (lm_thread[i]) seL4_Signal(lm_ntfn[i]);
}
static void loadmeter_stop(void) {
  for (unsigned i = 0; i < LM_METERS; i++) {
    if (lm_thread[i]) seL4_TCB_Suspend(lm_thread[i]);
    lm_thread[i] = lm_ntfn[i] = 0;
  }
  lm_power_page = 0;
}
