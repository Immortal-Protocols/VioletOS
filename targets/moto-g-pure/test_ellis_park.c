// Host test for the kernel's park of the other cores before a sleep to RAM
// (kernel/sel4/aarch64/power_invoke.h, built here for eight cores). Each
// other core is a thread that runs the kernel's own half of the remote call
// (ellisParkLocal); a model of the monitor answers PSCI CPU_OFF (the core's
// thread then waits, its redistributor and timers lost), AFFINITY_INFO and
// CPU_ON (the thread goes on from its CPU_OFF). Checks
//  - a park turns every other core off and an unpark brings each back with
//    its redistributor and timers as they were; a sleep is refused until
//    every other core is parked;
//  - a core waiting for the kernel lock declines (busy), one whose CPU_OFF is
//    refused or that never turns off is stuck, and either way the cores that
//    did park are brought back at once;
//  - a core that does not come back after CPU_ON, or never answered, is
//    lost: from then on no park asks any core (the remote call would wait
//    for it) and every sleep is refused.
// Built and run by `make test-unit`; well under a second.
#include <assert.h>
#include <pthread.h>
#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

typedef unsigned long word_t;
typedef int bool_t;
typedef int exception_t;
typedef struct { word_t reg[8]; int running; } tcb_t;
enum { EXCEPTION_NONE, EXCEPTION_SYSCALL_ERROR };
enum { seL4_IllegalOperation = 3 };
enum { badgeRegister = 4, msgInfoRegister = 5 };
enum { ThreadState_Running = 1 };
static const unsigned msgRegisters[] = {0, 1, 2, 3};
static struct { word_t type; } current_syscall_error;
static tcb_t current;
#define NODE_STATE(x) (&current)
static word_t getSyscallArg(word_t i, word_t *buffer) { (void)buffer; assert(i < 4); return current.reg[i]; }
static void setRegister(tcb_t *t, unsigned r, word_t v) { t->reg[r] = v; }
static void setThreadState(tcb_t *t, int s) { t->running = s; }
typedef struct { word_t words[1]; } seL4_MessageInfo_t;
static seL4_MessageInfo_t seL4_MessageInfo_new(word_t label, word_t caps, word_t extra, word_t length) {
  (void)caps; (void)extra;
  return (seL4_MessageInfo_t){{label << 12 | length}};
}
static word_t wordFromMessageInfo(seL4_MessageInfo_t info) { return info.words[0]; }

// --- Eight cores: the kernel's SMP names. ---
#define CONFIG_MAX_NUM_NODES 8
#define ELLIS_PARK_HOST
#define BIT(n) (1ul << (n))
enum { CORES = CONFIG_MAX_NUM_NODES };
static const word_t ksNumCPUs = CORES;
static __thread word_t cpu_now; // the main thread is core 0
static word_t getCurrentCPUIndex(void) { return cpu_now; }
#define CURRENT_CPU_INDEX() getCurrentCPUIndex()
typedef struct { volatile word_t ipi; } clh_node_t;
static struct { clh_node_t node[CORES]; } big_kernel_lock;
static word_t waiting_for_lock; // cores queued for the kernel lock
static bool_t clh_is_self_in_queue(void) { return (waiting_for_lock & BIT(cpu_now)) != 0; }
static void ipi_wait(void) {}
enum { IpiRemoteCall_EllisPark = 7 };
static void doRemoteMaskOp(int func, word_t d0, word_t d1, word_t d2, word_t mask);

// --- The GIC, the timers and the monitor. ---
#include "../../platform/sel4/board/wifi/power.h"
struct gic_dist_map {
  uint32_t ctlr, typer, igrouprn[32], isenablern[32], icenablern[32], ispendrn[32], icfgrn[64], ipriorityrn[255];
  uint64_t iroutern[960];
};
struct gic_rdist_sgi_ppi_map { uint32_t igroupr0, isenabler0, icenabler0, icpendr0, isactiver0, icactiver0, icfgr0, icfgr1, ipriorityrn[8]; };
static struct gic_dist_map dist_model;
static struct gic_rdist_sgi_ppi_map rdist_model[CORES];
static struct gic_dist_map *const gic_dist = &dist_model;
static struct gic_rdist_sgi_ppi_map *gic_rdist_sgi_ppi_map[CORES];
static uint64_t timer_model[CORES][4];
#define ELLIS_TIMER_CONTROLS
#define ELLIS_CRUMBS
#define ELLIS_DSB() __atomic_thread_fence(__ATOMIC_SEQ_CST)
static void ellis_crumbs(unsigned step) { (void)step; }
#define ELLIS_PTR(p) ((uint64_t)(uintptr_t)(p))
static void ellis_timers_read(uint64_t t[4]) { memcpy(t, timer_model[cpu_now], sizeof timer_model[0]); }
static void ellis_timers_write(const uint64_t t[4]) { memcpy(timer_model[cpu_now], t, sizeof timer_model[0]); }
// The counter moves on at every look, so a wait of a second ends at once.
static uint64_t counter_model;
static uint64_t ellis_counter(void) { return __atomic_add_fetch(&counter_model, 100000, __ATOMIC_SEQ_CST); }
static unsigned ellis_pending_irq(void) { return 1023; }
static uint64_t ellis_kernel_pa(const void *p) { return (uint64_t)(uintptr_t)p - 0x1000; }
// Core i's MPIDR: cluster 0's 0x0-0x3, cluster 1's 0x100-0x103.
static uint64_t mpidr_of(word_t i) { return i < 4 ? i : 0x100 + (i - 4); }
static uint64_t ellis_mpidr(void) { return 0x81000000ull | mpidr_of(cpu_now); }
static word_t core_of(unsigned mpidr) { return mpidr < 4 ? mpidr : 4 + (mpidr - 0x100); }

static void park_monitor(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]);
static unsigned long park_down(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa, uint64_t entry_pa);
#define moto_power_smc park_monitor
#define moto_power_suspend park_down
char moto_power_resume[4], moto_power_resume_el1[4], moto_power_resume_core[4];
#include "../../kernel/sel4/aarch64/power_invoke.h"
#undef moto_power_smc
#undef moto_power_suspend

// --- The cores. ---
static pthread_mutex_t mu = PTHREAD_MUTEX_INITIALIZER;
static pthread_cond_t cv = PTHREAD_COND_INITIALIZER;
static struct { int run, settled, woken; } core[CORES];
static unsigned affinity[CORES]; // PSCI AFFINITY_INFO: 0 on, 1 off, 2 on pending
static word_t refuse_off, never_off, never_on; // the monitor's misbehaviour, per core
static word_t powered_down_cores, powered_down_clusters;
static unsigned remote_calls, cpu_on_calls;

static void *core_main(void *arg) {
  cpu_now = (word_t)(uintptr_t)arg;
  pthread_mutex_lock(&mu);
  for (;;) {
    while (!core[cpu_now].run) pthread_cond_wait(&cv, &mu);
    core[cpu_now].run = 0;
    pthread_mutex_unlock(&mu);
    ellisParkLocal(); // the remote call's handler (ellis-park.patch)
    pthread_mutex_lock(&mu);
    core[cpu_now].settled = 1;
    pthread_cond_broadcast(&cv);
  }
  return NULL;
}
// The remote call: each core in the mask runs its half; it returns once each
// has met the barrier (and is off, or has gone on).
static void doRemoteMaskOp(int func, word_t d0, word_t d1, word_t d2, word_t mask) {
  (void)d0, (void)d1, (void)d2;
  assert(func == IpiRemoteCall_EllisPark && cpu_now == 0 && !(mask & 1));
  remote_calls++;
  pthread_mutex_lock(&mu);
  for (word_t i = 0; i < CORES; ++i)
    if (mask & BIT(i)) big_kernel_lock.node[i].ipi = 1, core[i].settled = 0, core[i].run = 1;
  pthread_cond_broadcast(&cv);
  for (word_t i = 0; i < CORES; ++i)
    while ((mask & BIT(i)) && !core[i].settled) pthread_cond_wait(&cv, &mu);
  pthread_mutex_unlock(&mu);
}
// PSCI CPU_OFF from a parking core: off until CPU_ON, its redistributor and
// timers lost. Core 0's sleep (CPU_SUSPEND) is denied: no power-down.
static unsigned long park_down(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa, uint64_t entry_pa) {
  (void)state;
  word_t c = cpu_now;
  if (c == 0) return 0xfffffffeu;
  assert(fid == ELLIS_PSCI_CPU_OFF && ctx == ellis_park_ctx[c] && ctx_pa == ellis_kernel_pa(ctx) && entry_pa == 0);
  assert(big_kernel_lock.node[c].ipi == 0 && ctx[ELLIS_CTX_RESUMED] == 0); // the barrier met first
  if (refuse_off & BIT(c)) return 0xfffffffeu;
  pthread_mutex_lock(&mu);
  if (!(never_off & BIT(c))) {
    affinity[c] = 1;
    memset(&rdist_model[c], 0, sizeof rdist_model[c]);
    memset(timer_model[c], 0, sizeof timer_model[c]);
  }
  core[c].settled = 1;
  pthread_cond_broadcast(&cv);
  while (!core[c].woken) pthread_cond_wait(&cv, &mu);
  core[c].woken = 0;
  pthread_mutex_unlock(&mu);
  ctx[ELLIS_CTX_RESUMED] = 1;
  return 0;
}
static void park_monitor(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]) {
  (void)x4;
  out[0] = fid & 0xfff, out[1] = out[2] = out[3] = 0;
  if (fid == ELLIS_PSCI_AFFINITY_INFO) {
    assert(x2 == 0);
    out[0] = affinity[core_of(x1)];
  } else if (fid == ELLIS_SIP_POWER_DOWN_CORE) {
    assert(x1 >= 1 && x1 < CORES && affinity[x1] == 1);
    powered_down_cores |= BIT(x1);
    out[0] = 0;
  } else if (fid == ELLIS_SIP_POWER_DOWN_CLUSTER) {
    assert(x1 == 1); // cluster 0 still has core 0 online
    powered_down_clusters |= BIT(x1);
    out[0] = 0;
  } else if (fid == ELLIS_PSCI_CPU_ON) {
    word_t c = core_of(x1);
    cpu_on_calls++;
    // (32-bit arguments: the kernel's physical addresses fit.)
    assert(c && x2 == (unsigned)ellis_kernel_pa(moto_power_resume_core) && x3 == (unsigned)ellis_kernel_pa(ellis_park_ctx[c]));
    if (affinity[c] != 1) {
      out[0] = affinity[c] == 2 ? (unsigned)-5 : (unsigned)-4; // ON_PENDING, ALREADY_ON
      return;
    }
    out[0] = 0;
    if (never_on & BIT(c)) {
      affinity[c] = 2; // as on the phone: accepted, and never up
      return;
    }
    affinity[c] = 0;
    pthread_mutex_lock(&mu);
    core[c].settled = 0, core[c].woken = 1;
    pthread_cond_broadcast(&cv);
    while (!core[c].settled) pthread_cond_wait(&cv, &mu);
    pthread_mutex_unlock(&mu);
  }
}

static int invoke(word_t label, word_t length, word_t a, word_t b, unsigned reply[4]) {
  current = (tcb_t){{a, b, 0, 0, 0, 0}, 0};
  current_syscall_error.type = 0;
  if (ellisPowerInvocation(label, length, 1) != EXCEPTION_NONE) {
    assert(current_syscall_error.type == seL4_IllegalOperation && !current.running);
    return -1;
  }
  for (unsigned i = 0; i < 4; ++i) reply[i] = (unsigned)current.reg[i];
  return (int)(current.reg[msgInfoRegister] & 0x7f);
}
static void cores_configured(void) {
  for (word_t i = 0; i < CORES; ++i) {
    rdist_model[i] = (struct gic_rdist_sgi_ppi_map){0xffffffffu, 0x08000001u | (uint32_t)i << 8, 0, 0, 1u, 0, 0, 0x2000, {0x80}};
    rdist_model[i].ipriorityrn[6] = 0xa0 + (uint32_t)i;
    for (unsigned k = 0; k < 4; ++k) timer_model[i][k] = 1000 * i + k;
  }
}
static void cores_as_configured(word_t which) {
  for (word_t i = 1; i < CORES; ++i) {
    if (!(which & BIT(i))) continue;
    // Enables written last, after a clear of every one.
    assert(rdist_model[i].igroupr0 == 0xffffffffu && rdist_model[i].icfgr1 == 0x2000);
    assert(rdist_model[i].ipriorityrn[0] == 0x80 && rdist_model[i].ipriorityrn[6] == 0xa0 + i);
    assert(rdist_model[i].isenabler0 == (0x08000001u | (uint32_t)i << 8) && rdist_model[i].icenabler0 == 0xffffffffu);
    for (unsigned k = 0; k < 4; ++k) assert(timer_model[i][k] == 1000 * i + k);
  }
}
static void fresh(void) {
  waiting_for_lock = refuse_off = never_off = never_on = 0;
  powered_down_cores = powered_down_clusters = 0;
  remote_calls = cpu_on_calls = 0;
  cores_configured();
}

int main(void) {
  unsigned r[4];
  for (word_t i = 0; i < CORES; ++i) gic_rdist_sgi_ppi_map[i] = &rdist_model[i];
  dist_model.typer = 9;
  pthread_t t[CORES];
  for (word_t i = 1; i < CORES; ++i) assert(!pthread_create(&t[i], NULL, core_main, (void *)(uintptr_t)i));
  const word_t others = 0xfe;

  // A sleep is refused while the other cores run.
  fresh();
  assert(invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
  if (sizeof(word_t) > 4) {
    word_t high = (word_t)1 << (sizeof(word_t) > 4 ? 32 : 0);
    assert(invoke(high | ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
    assert(invoke(ELLIS_POWER_SLEEP, 1, high | 5, 0, r) == -1);
  }
  // A park: every other core off; then the sleep goes ahead.
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4 && remote_calls == 1);
  assert(r[ELLIS_PARK_REPLY_PARKED] == others && !r[ELLIS_PARK_REPLY_BUSY] && !r[ELLIS_PARK_REPLY_STUCK] &&
         !r[ELLIS_PARK_REPLY_LOST]);
  for (word_t i = 1; i < CORES; ++i) assert(affinity[i] == 1 && ellis_park_mpidr[i] == mpidr_of(i));
  assert(powered_down_cores == others && powered_down_clusters == BIT(1));
  assert(invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == 4);
  // A second park asks no one: they are parked already.
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4 && remote_calls == 1 && r[ELLIS_PARK_REPLY_PARKED] == others);
  // The unpark: each back with its redistributor and timers as they were.
  assert(invoke(ELLIS_POWER_UNPARK, 1, 0, 0, r) == 4 && cpu_on_calls == 7);
  assert(!r[ELLIS_PARK_REPLY_PARKED] && !r[ELLIS_PARK_REPLY_LOST]);
  for (word_t i = 1; i < CORES; ++i) assert(affinity[i] == 0 && ellis_park_state[i] == ELLIS_PARK_BACK);
  cores_as_configured(others);
  assert(invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
  // An unpark with nothing parked makes no call.
  assert(invoke(ELLIS_POWER_UNPARK, 1, 0, 0, r) == 4 && cpu_on_calls == 7 && !r[ELLIS_PARK_REPLY_LOST]);

  // A core waiting for the kernel lock declines: busy, and the six that
  // parked are back at once (BUSY's top bit: the park failed).
  fresh();
  waiting_for_lock = BIT(3);
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4);
  assert(r[ELLIS_PARK_REPLY_BUSY] == (BIT(3) | 0x80000000u) && !r[ELLIS_PARK_REPLY_STUCK] &&
         !r[ELLIS_PARK_REPLY_PARKED] && !r[ELLIS_PARK_REPLY_LOST] && cpu_on_calls == 6);
  assert(powered_down_clusters == 0);
  cores_as_configured(others & ~BIT(3));
  assert(affinity[3] == 0 && ellis_park_state[3] == ELLIS_PARK_DECLINED);
  assert(invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
  // A core whose CPU_OFF the monitor refuses: stuck, not lost (it runs on).
  fresh();
  refuse_off = BIT(5);
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4);
  assert(r[ELLIS_PARK_REPLY_STUCK] == BIT(5) && (r[ELLIS_PARK_REPLY_BUSY] & 0x80000000u) &&
         !r[ELLIS_PARK_REPLY_PARKED] && !r[ELLIS_PARK_REPLY_LOST] && ellis_park_state[5] == ELLIS_PARK_OFF_REFUSED);
  cores_as_configured(others);
  assert(!ellis_lost);

  // A core that CPU_ON does not bring back (as on the phone: accepted, and
  // AFFINITY_INFO stays ON_PENDING): lost, and from then on no park asks
  // anyone and every sleep is refused.
  fresh();
  never_on = BIT(6);
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4 && r[ELLIS_PARK_REPLY_PARKED] == others);
  assert(invoke(ELLIS_POWER_UNPARK, 1, 0, 0, r) == 4);
  assert(r[ELLIS_PARK_REPLY_LOST] == BIT(6) && r[ELLIS_PARK_REPLY_PARKED] == BIT(6) && affinity[6] == 2);
  cores_as_configured(others & ~BIT(6));
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4 && remote_calls == 1);
  assert((r[ELLIS_PARK_REPLY_BUSY] & 0x80000000u) && r[ELLIS_PARK_REPLY_LOST] == BIT(6));
  assert(invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
  // A second unpark tries it again; the monitor says ON_PENDING.
  cpu_on_calls = 0;
  assert(invoke(ELLIS_POWER_UNPARK, 1, 0, 0, r) == 4 && cpu_on_calls == 1 && r[ELLIS_PARK_REPLY_LOST] == BIT(6));
  // (A fresh kernel for the last case, core 6 let go.)
  ellis_lost = ellis_parked = 0;
  affinity[6] = 0;
  pthread_mutex_lock(&mu);
  core[6].settled = 0, core[6].woken = 1;
  pthread_cond_broadcast(&cv);
  while (!core[6].settled) pthread_cond_wait(&cv, &mu);
  pthread_mutex_unlock(&mu);

  // A core that met the barrier but never turned off: stuck after a
  // second, and lost, since it may still turn off; the others are back.
  fresh();
  never_off = BIT(2);
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4);
  assert(r[ELLIS_PARK_REPLY_STUCK] == BIT(2) && r[ELLIS_PARK_REPLY_LOST] == BIT(2) && !r[ELLIS_PARK_REPLY_PARKED]);
  cores_as_configured(others & ~BIT(2));
  assert(ellis_lost == BIT(2) && invoke(ELLIS_POWER_SLEEP, 1, 5, 0, r) == -1);
  remote_calls = 0;
  assert(invoke(ELLIS_POWER_PARK, 1, 0, 0, r) == 4 && remote_calls == 0);

  puts("ellis kernel park: park, unpark, busy, refused, never on, never off and the sleep's gate ok");
  return 0;
}
