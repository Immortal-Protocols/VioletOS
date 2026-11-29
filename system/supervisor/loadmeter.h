// The CPU load meter (services/power/README.md, "Load"), handset only.
//
// Power's frequency governor needs to know how busy the CPU is, and seL4 (no
// benchmark build, one core) keeps no idle time. This thread measures it:
// it runs below every other thread (priority 1), so it gets the CPU only
// when nothing else wants it. Ten times a second the supervisor's health
// check kicks it; it then spins for LM_WINDOW_US reading the counter, and any
// gap between two reads longer than LM_GAP_US is time another thread (or the
// kernel) had the CPU. It adds the window's length and its busy time to two
// counters at the end of Power's own status page (0x09201000 in Power, the
// page USB Diagnostics also reads), under a sequence number, and waits for
// the next kick. While the system is saturated the
// meter does not run at all and the counters stop: Power reads that as full
// load. It never delays anyone (everything else preempts it); its cost is
// the spin, LM_WINDOW_US in every 100 ms, which keeps the core out of WFI for
// that long when it would otherwise idle.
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
struct load_meter_page {
  volatile unsigned seq;  // odd while the counters change
  volatile unsigned runs; // windows measured
  volatile unsigned long long window, busy; // counter ticks, cumulative
};
static seL4_CPtr lm_thread, lm_ntfn, lm_power_page;
static unsigned long long lm_kicked;
static char lm_stack[1024] __attribute__((aligned(16)));

static void lm_main(void) {
  struct load_meter_page *page = (struct load_meter_page *)(LM_VA + LM_OFFSET);
  unsigned long long per_us = vm_counter_frequency() / 1000000;
  if (!per_us) per_us = 1;
  unsigned long long window = LM_WINDOW_US * per_us, gap = LM_GAP_US * per_us;
  for (;;) {
    seL4_Wait(lm_ntfn, 0);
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

// A capability for a new object from the shared untyped, or 0.
static seL4_CPtr lm_make(unsigned type) {
  if (boot->empty.end - next_slot <= TK_SLOT_RESERVE) return 0;
  if (seL4_Untyped_Retype(ram, type, 0, seL4_CapInitThreadCNode, 0, 0, next_slot, 1)) return 0;
  return next_slot++;
}
// After Power exists (its status page is lm_power_page): the page in the
// supervisor, the notification and the thread. All or nothing; without it
// the counters stay zero and Power has no load figure (it then runs as fast
// as the temperature allows, as before).
static void loadmeter_start(void) {
  lm_thread = lm_ntfn = 0;
  if (!procs[POWER].package || !lm_power_page) return;
  seL4_CPtr ntfn = lm_make(seL4_NotificationObject);
  seL4_CPtr tcb = lm_make(seL4_TCBObject);
  if (!ntfn || !tcb || boot->empty.end - next_slot <= TK_SLOT_RESERVE + 2) return;
  map_shared(lm_power_page, &bootstrap, LM_VA, seL4_AllRights);
  struct load_meter_page *page = (struct load_meter_page *)(LM_VA + LM_OFFSET);
  page->seq = page->runs = 0;
  page->window = page->busy = 0;
  if (seL4_TCB_Configure(tcb, 0, seL4_CapInitThreadCNode, 0, seL4_CapInitThreadVSpace, 0, 0, 0) ||
      seL4_TCB_SetPriority(tcb, seL4_CapInitThreadTCB, LM_PRIORITY))
    return;
  lm_ntfn = ntfn;
  seL4_UserContext regs = {.pc = (seL4_Word)lm_main, .sp = (seL4_Word)(lm_stack + sizeof(lm_stack))};
  if (seL4_TCB_WriteRegisters(tcb, 1, 0, sizeof(regs) / sizeof(seL4_Word), &regs)) {
    lm_ntfn = 0;
    return;
  }
  lm_thread = tcb;
}
// From the health check: at most every LM_KICK_MS (without the timekeeper
// the supervisor polls, and every poll would kick).
static void loadmeter_kick(void) {
  unsigned long long now = vm_counter(), every = (unsigned long long)LM_KICK_MS * (vm_counter_frequency() / 1000);
  if (!lm_thread || now - lm_kicked < every) return;
  lm_kicked = now;
  seL4_Signal(lm_ntfn);
}
static void loadmeter_stop(void) {
  if (lm_thread) seL4_TCB_Suspend(lm_thread);
  lm_thread = lm_ntfn = lm_power_page = 0;
}
