// Host test for the Ellis kernel extension after its policy moved to user
// level. It compiles the kernel's real invocation code (wifi/invoke.h, with
// the few kernel names it uses defined here) and the supervisor's real
// user-level half (wifi/user.h, wifi/windows.h) against a model of the
// MediaTek monitor, and checks
//  - the kernel accepts exactly the four operations of wifi/table.h, makes no
//    monitor call for anything else, and every monitor call it can make has
//    one of the fixed argument sets;
//  - over 1536 monitor states and requests, the new path issues the same
//    monitor calls in the same order, and gives the same result and raw
//    replies, as windows.h calling the monitor directly (test_ellis_reference.c).
// Built and run by `make test-unit`; under a second.
#include <assert.h>
#include <stdio.h>
#include <string.h>

// --- A model of the monitor, recording every call. ---
struct entry { unsigned sa, ea, apc[2]; };
static struct entry slots[32];
static int deny, primary_unavailable, offset_available, stale;
static unsigned random_reply[4];
struct call { unsigned function, x, y, z, w; };
static struct call trace[64];
static unsigned calls;
static void record(unsigned function, unsigned x, unsigned y, unsigned z, unsigned w) {
  assert(calls < 64);
  trace[calls++] = (struct call){function, x, y, z, w};
}
static unsigned set_region(unsigned start, unsigned end, unsigned permissions) {
  if (deny) return ~0u;
  struct entry *e = &slots[(start >> 24) & 31];
  if (e->apc[0] >> 31) return ~0u;  // locked
  e->sa = (start & 0xffff) - 0x4000;
  e->ea = (end & 0xffff) - 0x4000;
  e->apc[(end >> 24) & 1] = permissions;
  return 0;
}
unsigned monitor_call(unsigned operation, unsigned x, unsigned y, unsigned z) {
  record(1, operation, x, y, z);
  if (primary_unavailable) return ~0u;
  if (operation == 2) {
    const struct entry *e = &slots[y & 31];
    return x == 0 ? e->sa : x == 1 ? e->ea : e->apc[z & 1];
  }
  return operation == 0 ? set_region(x, y, z) : ~0u;
}
unsigned monitor_read_offset(unsigned offset) {
  record(2, offset, 0, 0, 0);
  if (!offset_available) return ~0u;
  if (stale) return 0;
  const struct entry *e = &slots[((offset & 0xff) / 4) & 31];
  return offset < 0x200 ? e->sa : offset < 0x300 ? e->ea : e->apc[((offset >> 8) - 3) & 1];
}
unsigned monitor_set_window(unsigned start, unsigned end, unsigned permissions) {
  record(3, start, end, permissions, 0);
  return offset_available ? set_region(start, end, permissions) : ~0u;
}
void monitor_random(unsigned words[4]) {
  record(4, 0, 0, 0, 0);
  memcpy(words, random_reply, sizeof random_reply);
}

// --- The kernel's side: invoke.h, with the kernel names it uses. ---
typedef unsigned word_t;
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
#define moto_emi_call monitor_call
#define moto_emi_read_offset monitor_read_offset
#define moto_emi_set_window monitor_set_window
#define moto_random_words monitor_random
#include "../../platform/sel4/board/wifi/invoke.h"
#undef moto_emi_call
#undef moto_emi_read_offset
#undef moto_emi_set_window
#undef moto_random_words

// One capability invocation, as the supervisor's seL4_Call sees it.
static int invoke(unsigned label, unsigned length, unsigned a, unsigned b, unsigned reply[4], int call) {
  current = (tcb_t){{a, b, 0xdead, 0xbeef, 0x77, 0}, 0};
  current_syscall_error.type = 0;
  if (ellisWifiInvocation(label, length, call) != EXCEPTION_NONE) {
    assert(current_syscall_error.type == seL4_IllegalOperation && !current.running);
    return -1;
  }
  assert(current.running == ThreadState_Running && current.reg[badgeRegister] == 0);
  assert(current.reg[msgInfoRegister] >> 12 == 0);
  unsigned count = current.reg[msgInfoRegister] & 0x7f;
  assert(count <= 4);
  for (unsigned i = 0; i < count; ++i) reply[i] = current.reg[i];
  return (int)count;
}

// --- The supervisor's side: user.h over that invocation. ---
static int ellis_smc(unsigned label, unsigned length, unsigned a, unsigned b, unsigned reply[4]) {
  return invoke(label, length, a, b, reply, 1);
}
#include "../../platform/sel4/board/wifi/user.h"

unsigned reference_request(int prepare, unsigned reader, unsigned raw[8]);
unsigned reference_permissions(unsigned group);

static int permitted_monitor_call(const struct call *c) {
  const unsigned end = (0x42000000u + 0x700000u - 1) >> 16, start = (25u << 24) | 0x4200;
  const unsigned high = reference_permissions(1), low = reference_permissions(0) | 1u << 31;
  int set = c->x == start && ((c->y == (end | 1u << 24) && c->z == high) || (c->y == end && c->z == low));
  switch (c->function) {
  case 1:
    if (c->x == 2) return c->y <= 2 && (c->z == 25 || c->z == 29) && c->w <= 1 && (c->y == 2 || !c->w);
    return c->x == 0 && c->y == start &&
           ((c->z == (end | 1u << 24) && c->w == high) || (c->z == end && c->w == low));
  case 2:
    return c->x >= 0x100 && c->x < 0x500 && ((c->x & 0xff) == 25 * 4 || (c->x & 0xff) == 29 * 4);
  case 3: return set;
  default: return c->function == 4;
  }
}

static void kernel_accepts_exactly_the_table(void) {
  assert(ELLIS_PERMISSIONS_HIGH == reference_permissions(1) && ELLIS_PERMISSIONS_LOW == reference_permissions(0));
  static const unsigned values[] = {0, 1, 2, 3, 4, 5, 24, 25, 26, 28, 29, 30, 31, 0x64, 0x74, 0x100, 0x4200,
                                    0x42000000, 0x7fffffff, 0x80000000, 0xffffffff};
  enum { N = sizeof values / sizeof values[0] };
  unsigned accepted = 0, refused = 0, reply[4];
  for (unsigned label = 0; label < 0x1000; ++label)
    for (unsigned length = 0; length < 6; ++length)
      for (unsigned i = 0; i < N; ++i)
        for (unsigned j = 0; j < N; ++j) {
          unsigned a = values[i], b = values[j];
          int expected = label == ELLIS_RANDOM ? length == 0
                       : length != 2 ? 0
                       : label == ELLIS_EMI_READ || label == ELLIS_EMI_READ_OFFSET ? a <= 3 && (b == 25 || b == 29)
                       : label == ELLIS_EMI_SET ? a <= 1 && b <= 1 : 0;
          calls = 0;
          int count = invoke(label, length, a, b, reply, 1);
          if (!expected) {
            assert(count == -1 && calls == 0);
            refused++;
            continue;
          }
          accepted++;
          assert(count == (label == ELLIS_RANDOM ? 4 : 1) && calls == 1 && permitted_monitor_call(&trace[0]));
          // The same request sent without a reply (not a Call) is refused and reaches no monitor.
          calls = 0;
          assert(invoke(label, length, a, b, reply, 0) == -1 && calls == 0);
        }
  // 8 reads by each reader, 4 sets, and the random call whatever its registers hold.
  assert(accepted == 8 + 8 + 4 + N * N);
  assert(refused == 0x1000 * 6 * N * N - accepted);
  // Label numbers outside the 12 bits swept above, including the old interface's 1, 2 and 3.
  for (unsigned label = 1; label; label <<= 1)
    if (label < ELLIS_EMI_READ || label > ELLIS_RANDOM) assert(invoke(label, 2, 0, 25, reply, 1) == -1);
}

static void set_slots(unsigned radio, unsigned secure) {
  static const struct entry programmed = {0x200, 0x26f, {0x00b6da28u | 1u << 31, 0x00b6db6d}};
  static const struct entry tee = {0x3fc0, 0x3fdf, {0xb69b69, 0xb69d6d}};
  memset(slots, 0, sizeof slots);
  if (radio == 1) slots[25] = programmed;
  if (radio == 2) slots[25].apc[0] = 0x123;
  if (radio == 3) memset(&slots[25], 0xff, sizeof slots[25]);
  if (secure == 1) slots[29] = tee;
  if (secure == 2) slots[29] = (struct entry){0x245, 0x245, {1, 1}};
  if (secure == 3) slots[29] = (struct entry){0x400, 0x3ff, {1, 1}};
}

static void same_monitor_calls_as_before(void) {
  unsigned scenarios = 0, programmed = 0, writes = 0;
  for (unsigned n = 0; n < 4 * 4 * 2 * 2 * 2 * 2 * 2 * 3; ++n) {
    unsigned v = n, radio = v % 4, secure = (v /= 4) % 4;
    deny = (v /= 4) % 2, primary_unavailable = (v /= 2) % 2, offset_available = (v /= 2) % 2, stale = (v /= 2) % 2;
    int prepare = (v /= 2) % 2;
    unsigned reader = (v /= 2) % 3;
    struct call before[64];
    struct entry after[32];
    unsigned raw_before[8], raw[8];
    set_slots(radio, secure);
    calls = 0;
    unsigned expected = reference_request(prepare, reader, raw_before);
    unsigned expected_calls = calls;
    memcpy(before, trace, sizeof before);
    memcpy(after, slots, sizeof after);

    set_slots(radio, secure);
    calls = 0;
    ellis_smc_refused = 0;
    unsigned result = radio_windows_request(prepare, reader);
    for (unsigned i = 0; i < 8; ++i) raw[i] = radio_window_raw[i / 4][i % 4];
    if (result != expected || calls != expected_calls || memcmp(before, trace, calls * sizeof trace[0]) ||
        memcmp(raw, raw_before, sizeof raw) || memcmp(after, slots, sizeof after) || ellis_smc_refused) {
      printf("scenario %u: result %#x (reference %#x), %u calls (reference %u), %u refused\n", n, result, expected,
             calls, expected_calls, ellis_smc_refused);
      assert(0);
    }
    for (unsigned i = 0; i < calls; ++i) {
      assert(permitted_monitor_call(&trace[i]));
      writes += trace[i].function == 3 || (trace[i].function == 1 && trace[i].x == 0);
    }
    scenarios++;
    programmed += result == 1 && radio == 0;
  }
  // The sweep reached the programming path, not only refusals.
  assert(scenarios == 1536 && programmed > 0 && writes > 0);
}

static void user_side_refuses_what_the_kernel_would_not_do(void) {
  // windows.h asking for anything but the kernel's own two steps is an error
  // here, not a silently different monitor call.
  calls = 0, ellis_smc_refused = 0;
  assert(moto_emi_set_window(ELLIS_SET_START, ELLIS_SET_END, ELLIS_PERMISSIONS_HIGH) == ~0u);
  assert(moto_emi_set_window(ELLIS_SET_START + 1, ELLIS_SET_END, ELLIS_PERMISSIONS_LOW | 1u << 31) == ~0u);
  assert(moto_emi_call(EMI_SET, (26u << 24) | 0x4200, ELLIS_SET_END, ELLIS_PERMISSIONS_LOW | 1u << 31) == ~0u);
  assert(moto_emi_call(EMI_READ, 0, 25, 1) == ~0u && moto_emi_call(EMI_READ, 3, 25, 0) == ~0u);
  assert(moto_emi_call(1, 0, 25, 0) == ~0u && moto_emi_read_offset(0x500 + 25 * 4) == ~0u);
  assert(moto_emi_read_offset(0x100 + 25 * 4 + 1) == ~0u && moto_emi_read_offset(25 * 4) == ~0u);
  assert(calls == 0 && ellis_smc_refused == 9);
  // A region the kernel does not serve: the kernel refuses, and that is counted.
  assert(moto_emi_call(EMI_READ, 0, 26, 0) == ~0u && moto_emi_read_offset(0x100 + 24 * 4) == ~0u);
  assert(calls == 0 && ellis_smc_refused == 11);
}

static void random_words_are_filtered_at_user_level(void) {
  static const struct { unsigned reply[4]; int usable; } cases[] = {
      {{0x11111111, 0x22222222, 0x33333333, 0x44444444}, 1},
      {{0, 0x22222222, 0x33333333, 0x44444444}, 1},
      {{0xffffffff, 0x74726e67, 0, 0}, 0},  // an error status and the untouched arguments
      {{0, 0, 0, 0}, 0},                    // the QEMU fixture
      {{5, 7, 7, 7}, 0},
      {{5, 7, 0, 9}, 0},
  };
  for (unsigned i = 0; i < sizeof cases / sizeof cases[0]; ++i) {
    unsigned words[4] = {0};
    memcpy(random_reply, cases[i].reply, sizeof random_reply);
    calls = 0;
    assert(ellis_random(words) == cases[i].usable && calls == 1 && trace[0].function == 4);
    assert(!memcmp(words, cases[i].reply, sizeof words));
  }
}

// --- The power operations: power_invoke.h against a model of the GIC, the
// two generic timers and the monitor (which powers the core down and
// resumes it, losing the GIC's configuration and the timers'). ---
#include <stdint.h>
#include "../../platform/sel4/board/wifi/power.h"
struct gic_dist_map {
  uint32_t ctlr, typer, igrouprn[32], isenablern[32], icenablern[32], ispendrn[32], icfgrn[64], ipriorityrn[255];
  uint64_t iroutern[960];
};
struct gic_rdist_sgi_ppi_map { uint32_t igroupr0, isenabler0, icenabler0, icfgr0, icfgr1, ipriorityrn[8]; };
static struct gic_dist_map dist_model;
static struct gic_rdist_sgi_ppi_map rdist_model;
static struct gic_dist_map *const gic_dist = &dist_model;
static struct gic_rdist_sgi_ppi_map *gic_rdist_sgi_ppi_map[1] = {&rdist_model};
static uint32_t dist_enabled[32], rdist_enabled;
static uint64_t timer_model[4];
#define CURRENT_CPU_INDEX() 0u
#define ELLIS_TIMER_CONTROLS
#define ELLIS_CRUMBS
#define ELLIS_DSB() __atomic_thread_fence(__ATOMIC_SEQ_CST)
static void ellis_crumbs(unsigned step) { (void)step; }
#define ELLIS_PTR(p) ((uint64_t)(uintptr_t)(p))
static void ellis_timers_read(uint64_t t[4]) { memcpy(t, timer_model, sizeof timer_model); }
static void ellis_timers_write(const uint64_t t[4]) { memcpy(timer_model, t, sizeof timer_model); }
static unsigned pending_model = 1023;
static uint64_t ellis_counter(void) { return 1000; }
static unsigned ellis_pending_irq(void) { return pending_model; }
static uint64_t ellis_kernel_pa(const void *p) { return (uint64_t)(uintptr_t)p - 0x1000; }
// The enable registers: set and clear write-one, and a set register reads
// back the state. A write since the last look is a value that differs from
// what the register last read (a set of bits already set changes nothing);
// taken together, a clear before a set (the order power_invoke.h uses).
static void gic_sync(void) {
  for (unsigned w = 0; w < 32; ++w) {
    uint32_t set = dist_model.isenablern[w] != dist_enabled[w] ? dist_model.isenablern[w] : 0;
    dist_enabled[w] = (dist_enabled[w] & ~dist_model.icenablern[w]) | set;
    dist_model.isenablern[w] = dist_enabled[w];
    dist_model.icenablern[w] = 0;
  }
  uint32_t set = rdist_model.isenabler0 != rdist_enabled ? rdist_model.isenabler0 : 0;
  rdist_enabled = (rdist_enabled & ~rdist_model.icenabler0) | set;
  rdist_model.isenabler0 = rdist_enabled;
  rdist_model.icenabler0 = 0;
}
static struct ellis_call power_trace[16];
static unsigned power_calls, sleeps_seen, refuse_args, stay_up;
static void power_monitor(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]);
static unsigned long power_down(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa, uint64_t entry_pa);
#define moto_power_smc power_monitor
#define moto_power_suspend power_down
char moto_power_resume[4], moto_power_resume_el1[4];
#include "../../kernel/sel4/aarch64/power_invoke.h"
#undef moto_power_smc
#undef moto_power_suspend
static void power_monitor(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]) {
  assert(power_calls < 16);
  power_trace[power_calls++] = (struct ellis_call){fid, {x1, x2, x3, x4}};
  gic_sync();
  out[0] = fid == ELLIS_SIP(0x220) && refuse_args ? ELLIS_SMC_UNKNOWN : fid & 0xfff;
  out[1] = out[2] = out[3] = 0;
}
// The monitor's power-down: the state the kernel left is checked, then the
// GIC's configuration and the timers are lost, and the core resumes.
static unsigned long power_down(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa, uint64_t entry_pa) {
  assert(power_calls < 16);
  power_trace[power_calls++] = (struct ellis_call){fid, {state, 0, 0, 0}};
  gic_sync();
  assert(ctx_pa == ellis_kernel_pa(ctx) && entry_pa == ellis_kernel_pa(moto_power_resume));
  assert(ctx[ELLIS_CTX_RESUMED] == 0 && ctx[ELLIS_CTX_SELF_VA] == (uint64_t)(uintptr_t)ctx &&
         ctx[ELLIS_CTX_RESUME_VA] == (uint64_t)(uintptr_t)moto_power_resume_el1);
  sleeps_seen++;
  // Asleep: nothing but the SPM's interrupt is enabled, both timers masked.
  for (unsigned w = 0; w < 32; ++w)
    assert(dist_enabled[w] == (w == ELLIS_SPM_INTID / 32 ? 1u << (ELLIS_SPM_INTID % 32) : 0));
  if (state == ELLIS_CORE_DOWN_STATE)
    assert(rdist_enabled == 1u << 27 && timer_model[0] == 1 && timer_model[2] == 1000 + 65000 && (timer_model[1] & 2));
  else
    assert(rdist_enabled == 0 && (timer_model[0] & 2) && (timer_model[1] & 2));
  if (stay_up) return 0xfffffffeu; // PSCI DENIED: no power-down
  memset(&dist_model, 0, sizeof dist_model);
  dist_model.typer = 9;
  memset(&rdist_model, 0, sizeof rdist_model);
  memset(dist_enabled, 0, sizeof dist_enabled);
  rdist_enabled = 0;
  memset(timer_model, 0, sizeof timer_model);
  ctx[ELLIS_CTX_RESUMED] = 1;
  pending_model = ELLIS_SPM_INTID;
  return 0;
}
static int power_invoke(unsigned label, unsigned length, unsigned a, unsigned b, unsigned reply[4], int call) {
  current = (tcb_t){{a, b, 0xdead, 0xbeef, 0x77, 0}, 0};
  current_syscall_error.type = 0;
  exception_t e = ellisPowerInvocation(label, length, call);
  gic_sync();
  if (e != EXCEPTION_NONE) {
    assert(current_syscall_error.type == seL4_IllegalOperation && !current.running);
    return -1;
  }
  for (unsigned i = 0; i < 4; ++i) reply[i] = current.reg[i];
  return (int)(current.reg[msgInfoRegister] & 0x7f);
}

static void gic_configure(void) {
  memset(&dist_model, 0, sizeof dist_model);
  memset(&rdist_model, 0, sizeof rdist_model);
  dist_model.typer = 9; // 320 interrupt IDs
  dist_model.ctlr = 0x13;
  for (unsigned w = 1; w < 10; ++w) {
    dist_model.igrouprn[w] = 0xffffffffu;
    dist_enabled[w] = 0x01234567u * (w + 1);
  }
  // Word 0 (SGIs and PPIs) is the redistributor's under affinity routing (RAZ/WI here).
  dist_enabled[0] = 0;
  dist_enabled[ELLIS_SPM_INTID / 32] &= ~(1u << (ELLIS_SPM_INTID % 32));
  for (unsigned i = 2; i < 20; ++i) dist_model.icfgrn[i] = 0x55550000u + i;
  for (unsigned i = 8; i < 80; ++i) dist_model.ipriorityrn[i] = 0xa0a0a0a0u + i;
  for (unsigned i = 0; i < 288; ++i) dist_model.iroutern[i] = i & 1;
  rdist_model.igroupr0 = 0xffffffffu, rdist_model.icfgr1 = 0x2000, rdist_model.ipriorityrn[6] = 0x80;
  rdist_enabled = 0x08000001u; // the kernel's tick (PPI 27) and an SGI
  for (unsigned w = 0; w < 32; ++w) dist_model.isenablern[w] = dist_enabled[w];
  rdist_model.isenabler0 = rdist_enabled;
  timer_model[0] = 1, timer_model[1] = 5, timer_model[2] = 123456, timer_model[3] = 654321;
}

static void power_operations(void) {
  unsigned reply[4];
  // Exactly the listed requests are made, and nothing else reaches the monitor.
  static const unsigned values[] = {0, 1, 2, 4, 5, 8, 9, 3599, 3600, 3601, 0x7fffffff, 0xffffffff};
  enum { N = sizeof values / sizeof values[0] };
  stay_up = 1;
  for (unsigned label = ELLIS_POWER_QUERY - 2; label < ELLIS_POWER_UNPARK + 3; ++label)
    for (unsigned length = 0; length < 4; ++length)
      for (unsigned i = 0; i < N; ++i)
        for (unsigned j = 0; j < 6; ++j) {
          unsigned a = values[i], b = j;
          int sleep = label == ELLIS_POWER_SLEEP && a >= 1 && a <= ELLIS_SLEEP_MAX_S &&
                      (length == 1 || (length == 2 && b <= 4));
          // Park and unpark: (0) only; nothing to park on a kernel built
          // for one core (this one), so no monitor call.
          int park = (label == ELLIS_POWER_PARK || label == ELLIS_POWER_UNPARK) && length == 1 && a == 0;
          int ok = sleep || park || (length == 1 && ((label == ELLIS_POWER_QUERY && a < ELLIS_POWER_QUERIES) ||
                                             (label == ELLIS_POWER_FIRMWARE && a < ELLIS_SPM_FIRMWARES) ||
                                             (label == ELLIS_POWER_SPM_START && a < 2)));
          power_calls = 0;
          int n = power_invoke(label, length, a, b, reply, 1);
          assert((n == 4) == ok && (n == -1) == !ok);
          assert(ok ? power_calls == (sleep ? 4u : park ? 0u : 1u) : power_calls == 0);
          if (park) assert(reply[0] == 0 && reply[1] == 0 && reply[2] == 0 && reply[3] == 0);
          if (ok && label == ELLIS_POWER_QUERY)
            assert(!memcmp(&power_trace[0], &ellis_power_query_calls[a], sizeof power_trace[0]));
          if (ok && label == ELLIS_POWER_FIRMWARE)
            assert(power_trace[0].fid == 0xc200022au && power_trace[0].x[0] == 0 && power_trace[0].x[1] == a);
          // The SPM firmware's start: 0x226 with command 0, then 1 with
          // the flags that keep Vcore DVFS off.
          if (ok && label == ELLIS_POWER_SPM_START)
            assert(power_trace[0].fid == 0xc2000226u && power_trace[0].x[0] == a &&
                   power_trace[0].x[1] == (a ? 0x418u : 0) && power_trace[0].x[2] == 0 && power_trace[0].x[3] == 0);
          if (sleep)
            assert(power_trace[2].fid == (length == 2 && b == 1 ? ELLIS_PSCI_SYSTEM_SUSPEND : ELLIS_PSCI_CPU_SUSPEND));
          if (sleep && length == 2 && b == 2)
            assert(power_trace[2].x[0] == ELLIS_CORE_DOWN_STATE && power_trace[1].fid == ELLIS_SIP(0x221));
          power_calls = 0;
          assert(power_invoke(label, length, a, b, reply, 0) == -1 && power_calls == 0);
        }
  stay_up = 0;
  // Every question is a query by its function ID: PSCI's version and feature
  // calls, SMCCC_VERSION, and the SPM's two read-only getters.
  for (unsigned q = 0; q < ELLIS_POWER_QUERIES; ++q) {
    unsigned f = ellis_power_query_calls[q].fid;
    assert(f == 0x84000000u || f == 0x8400000au || f == 0x80000000u || f == 0xc2000221u || f == 0xc200022bu);
  }

  // A sleep: the factory kernel's calls in its order; after the resume the
  // GIC and the timers exactly as they were, though the power-down lost them.
  gic_configure();
  struct gic_dist_map dist_before = dist_model;
  struct gic_rdist_sgi_ppi_map rdist_before = rdist_model;
  uint32_t before[32];
  memcpy(before, dist_enabled, sizeof before);
  power_calls = sleeps_seen = 0;
  pending_model = 1023;
  assert(power_invoke(ELLIS_POWER_SLEEP, 1, 20, 0, reply, 1) == 4);
  static const unsigned order[4][5] = {{ELLIS_SIP(0x22a), 8, 1, 30, 0},
                                       {ELLIS_SIP(0x220), ELLIS_PCM_FLAGS, 0, 20u << 15, 0},
                                       {ELLIS_PSCI_CPU_SUSPEND, ELLIS_SUSPEND_STATE, 0, 0, 0},
                                       {ELLIS_SIP(0x22a), 8, 0, 0, 0}};
  assert(power_calls == 4 && sleeps_seen == 1);
  for (unsigned i = 0; i < 4; ++i) {
    assert(power_trace[i].fid == order[i][0]);
    for (unsigned k = 0; k < 4; ++k) assert(power_trace[i].x[k] == order[i][k + 1]);
  }
  assert(!memcmp(before, dist_enabled, sizeof before) && rdist_enabled == 0x08000001u);
  assert(dist_model.ctlr == dist_before.ctlr && !memcmp(dist_model.igrouprn, dist_before.igrouprn, sizeof dist_model.igrouprn));
  assert(!memcmp(dist_model.icfgrn, dist_before.icfgrn, sizeof dist_model.icfgrn));
  assert(!memcmp(dist_model.ipriorityrn, dist_before.ipriorityrn, sizeof dist_model.ipriorityrn));
  assert(!memcmp(dist_model.iroutern, dist_before.iroutern, sizeof dist_model.iroutern));
  assert(rdist_model.igroupr0 == rdist_before.igroupr0 && rdist_model.icfgr1 == rdist_before.icfgr1 &&
         !memcmp(rdist_model.ipriorityrn, rdist_before.ipriorityrn, sizeof rdist_model.ipriorityrn));
  assert(timer_model[0] == 1 && timer_model[1] == 5 && timer_model[2] == 123456 && timer_model[3] == 654321);
  assert(reply[ELLIS_SLEEP_REPLY_ARGS] == 0x220 && reply[ELLIS_SLEEP_REPLY_SLEEP] == 0 &&
         reply[ELLIS_SLEEP_REPLY_FAILED] == 1u << 9 &&
         reply[ELLIS_SLEEP_REPLY_PENDING] == (1023u | ELLIS_SPM_INTID << 16));
  pending_model = 1023;
  // A monitor that refuses the arguments gets no power-down, but the
  // watchdog is turned off again; the interrupts come back all the same.
  gic_configure();
  memcpy(before, dist_enabled, sizeof before);
  refuse_args = 1;
  power_calls = sleeps_seen = 0;
  assert(power_invoke(ELLIS_POWER_SLEEP, 1, 5, 0, reply, 1) == 4);
  refuse_args = 0;
  assert(power_calls == 3 && sleeps_seen == 0 && power_trace[2].fid == ELLIS_SIP(0x22a) && power_trace[2].x[0] == 8 &&
         power_trace[2].x[1] == 0);
  assert(reply[ELLIS_SLEEP_REPLY_FAILED] == (1u << 1 | 1u << 8) && reply[ELLIS_SLEEP_REPLY_SLEEP] == ELLIS_SMC_UNKNOWN);
  assert(!memcmp(before, dist_enabled, sizeof before) && rdist_enabled == 0x08000001u && timer_model[1] == 5);
  // A monitor that answers the power-down without one: its answer, no resume.
  gic_configure();
  stay_up = 1;
  power_calls = 0;
  assert(power_invoke(ELLIS_POWER_SLEEP, 2, 5, 1, reply, 1) == 4);
  stay_up = 0;
  assert(power_trace[2].fid == ELLIS_PSCI_SYSTEM_SUSPEND && reply[ELLIS_SLEEP_REPLY_SLEEP] == 0xfffffffeu &&
         !(reply[ELLIS_SLEEP_REPLY_FAILED] & 1u << 9) && rdist_enabled == 0x08000001u);
}

int main(void) {
  kernel_accepts_exactly_the_table();
  same_monitor_calls_as_before();
  user_side_refuses_what_the_kernel_would_not_do();
  random_words_are_filtered_at_user_level();
  power_operations();
  puts("ellis kernel extension: table, 1536 monitor scenarios, user-level checks, entropy filter and power operations ok");
  return 0;
}
