// Host test of the supervisor's half of suspend to RAM (system/supervisor/
// suspend.h): make test-unit. The watchdog, the EINT controller and the
// SSPM's mailbox are plain memory, the kernel's sleep a function that looks at
// them, and time a number.
#include <stdbool.h>
#include <stdio.h>
#include <string.h>

static int failures;
#define EXPECT(what) \
  do { \
    if (!(what)) { \
      printf("FAILED %s:%d: %s\n", __FILE__, __LINE__, #what); \
      failures++; \
    } \
  } while (0)

#include "../../../platform/sel4/board/wifi/power.h"
#define SUSPEND_BARRIER() __sync_synchronize()
static unsigned ticks_per_ms = 13000; // the handset's 13 MHz
static unsigned long long clock_now = 1000;
static unsigned long long due_at;     // suspend_deadline()
static unsigned long long suspend_deadline(unsigned *who) {
  *who = 22;
  return due_at;
}

static unsigned wdt[16], eint[0x500 / 4], mbox[16], ctrl[4];
// The SPM's registers, channel A's DRAM controller and DDR PHY, the loader's
// DRAM hand-off.
static unsigned spm[0x1000 / 4], dramc[0x1000 / 4], ddrphy[0x2000 / 4], dram[4], mcdi_box[64], sram[0x1000 / 4];
// Every kernel call's label and first argument, in order.
static unsigned trace_label[16], trace_a[16];
// The SSPM: answers each command it is raised for (or not), recording it.
static bool sspm_answers = true;
static unsigned sspm_seen[8], sspm_count, sspm_words[8][8];
static unsigned long long ticks64(void) {
  if (ctrl[0] & (1u << 1)) {
    ctrl[0] = 0;
    if (sspm_count < 8) {
      sspm_seen[sspm_count] = mbox[2];
      for (unsigned i = 0; i < 8; ++i) sspm_words[sspm_count][i] = mbox[2 + i];
    }
    sspm_count++;
    mbox[2] = 0; // its answer
    ctrl[1] = sspm_answers ? 1u << 1 : 0;
  }
  return ++clock_now;
}
// The kernel: what the supervisor had set up when the sleep was made.
static struct {
  unsigned calls, label, length, a, b, wdt_mode, wdt_length, eint_unmasked, sspm_before;
} kernel;
// The kernel's park: refused (a kernel that cannot park), a core busy in
// the kernel, a core that does not answer; what each call saw of the SSPM.
static int park_refused;
static unsigned park_busy, park_stuck, park_silent, park_lost, trace_sspm[16], trace_wdt[16];
static int ellis_smc(unsigned label, unsigned length, unsigned a, unsigned b, unsigned out[4]) {
  if (kernel.calls < 16)
    trace_label[kernel.calls] = label, trace_a[kernel.calls] = a, trace_sspm[kernel.calls] = sspm_count,
    trace_wdt[kernel.calls] = wdt[0];
  kernel.calls++;
  kernel.label = label, kernel.length = length, kernel.a = a, kernel.b = b;
  kernel.wdt_mode = wdt[0], kernel.wdt_length = wdt[1];
  kernel.eint_unmasked = eint[(0x100 + 16) / 4];
  kernel.sspm_before = sspm_count;
  out[0] = 0x220, out[1] = 0, out[2] = 0x3ff, out[3] = 0;
  if (label == ELLIS_POWER_PARK || label == ELLIS_POWER_UNPARK) {
    if (park_refused) {
      kernel.calls--;
      return -1;
    }
    out[0] = label == ELLIS_POWER_PARK && !park_busy && !park_stuck ? 0xfe : 0;
    out[1] = label == ELLIS_POWER_PARK && (park_busy || park_stuck) ? park_busy | 0x80000000u : 0;
    out[2] = label == ELLIS_POWER_PARK ? park_stuck : 0;
    out[3] = label == ELLIS_POWER_UNPARK ? park_lost : park_silent; // a stuck core that never answered
    return 4;
  }
  // The firmware's run sets the word Linux's is_spm_enabled reads.
  if (label == ELLIS_POWER_SPM_START) out[0] = 0, spm[0x13c / 4] = a ? 0x1d : 0; // SPM_RUNNING
  if (label == ELLIS_POWER_FIRMWARE) out[0] = 0;
  if (label == ELLIS_POWER_SLEEP) {
    out[3] = 1u << 9; // resumed
    clock_now += (unsigned long long)a * 1000 * ticks_per_ms;
  }
  return 4;
}
#include "../suspend.h"

static const struct suspend_io io = {wdt, eint, mbox, ctrl, spm, dramc, ddrphy, dram, mcdi_box, sram};
static unsigned words[10];
static void fresh(void) {
  memset(wdt, 0, sizeof wdt), memset(eint, 0, sizeof eint), memset(mbox, 0, sizeof mbox), memset(ctrl, 0, sizeof ctrl);
  memset(&kernel, 0, sizeof kernel), memset(sspm_seen, 0, sizeof sspm_seen);
  memset(spm, 0, sizeof spm), memset(dramc, 0, sizeof dramc), memset(ddrphy, 0, sizeof ddrphy), memset(dram, 0, sizeof dram);
  sspm_count = 0, sspm_answers = true, due_at = 0;
  park_refused = 0, park_busy = park_stuck = park_silent = park_lost = 0;
  suspend_lost = 0;
  // As LK leaves it: on, in reset mode, about 15 s.
  wdt[0] = 0x5d, wdt[1] = (15u * 64u) << 5;
}
static unsigned request(unsigned op, unsigned val, unsigned arg) { return suspend_request(&io, op, val, arg, words); }

static void every_sleep_is_covered_by_the_watchdog(void) {
  fresh();
  wdt[0] = 0x5d | WDT_IRQ_ONLY; // even if it was left raising only an interrupt
  EXPECT(request(3, 20, 0) == SUSPEND_DONE && kernel.calls == 1);
  EXPECT(kernel.label == ELLIS_POWER_SLEEP && kernel.length == 1 && kernel.a == 20);
  EXPECT(kernel.wdt_mode == (WDT_MODE_KEY | ((0x5d | WDT_ENABLE) & ~WDT_IRQ_ONLY)));
  EXPECT(kernel.wdt_length == WDT_LENGTH_31S);
  // Put back as it was, and kicked.
  EXPECT(wdt[0] == (WDT_MODE_KEY | 0x5d | WDT_IRQ_ONLY) && wdt[1] == (((15u * 64u) << 5) | WDT_LENGTH_KEY));
  EXPECT(wdt[2] == WDT_RESTART_KEY);
  EXPECT(words[3] == 1u << 9 && words[7] == 4 && words[8] == 20 && words[9] == suspend_count);
  EXPECT(words[4] == 20000);
  // A watchdog that was off is on while asleep too.
  fresh();
  wdt[0] = 0;
  EXPECT(request(3, 1, 0) == SUSPEND_DONE && (kernel.wdt_mode & WDT_ENABLE) && wdt[0] == WDT_MODE_KEY);
}

static void a_sleep_longer_than_the_watchdog_or_an_unknown_one_is_refused(void) {
  fresh();
  EXPECT(request(3, SUSPEND_MAX_S + 1, 0) == SUSPEND_REFUSED);
  EXPECT(request(3, 300, 0) == SUSPEND_REFUSED);
  EXPECT(request(3, 0, 0) == SUSPEND_REFUSED);
  EXPECT(request(3, 5, SUSPEND_HOW_MAX + 1) == SUSPEND_REFUSED);
  EXPECT(request(3, 5, 8) == SUSPEND_REFUSED); // not taken as 0
  EXPECT(request(3, 5, 0x10000001u) == SUSPEND_REFUSED);
  EXPECT(kernel.calls == 0 && wdt[0] == 0x5d && sspm_count == 0);
  // The bring-up sleeps pass their `how` on.
  EXPECT(request(3, SUSPEND_MAX_S, 3) == SUSPEND_DONE && kernel.length == 2 && kernel.b == 3);
}

static void an_automatic_sleep_ends_by_the_next_deadline(void) {
  const unsigned automatic = SUSPEND_BY_DEADLINES;
  fresh();
  due_at = clock_now + 7500ull * ticks_per_ms;
  EXPECT(request(3, 20, automatic) == SUSPEND_DONE && kernel.a == 7 && kernel.length == 1 && words[8] == 7);
  // One due within a second: no sleep, nothing touched; when and whose.
  fresh();
  due_at = clock_now + 500ull * ticks_per_ms;
  EXPECT(request(3, 20, automatic) == SUSPEND_DEFERRED && kernel.calls == 0 && wdt[0] == 0x5d && sspm_count == 0);
  EXPECT(words[4] == 499 && words[8] == 22);
  due_at = clock_now - 1;
  EXPECT(request(3, 20, automatic) == SUSPEND_DEFERRED && kernel.calls == 0 && words[4] == 0);
  // Later than the sleep: the sleep as asked.
  due_at = clock_now + 60000ull * ticks_per_ms;
  EXPECT(request(3, 20, automatic) == SUSPEND_DONE && kernel.a == 20);
  // The cable's sleeps are made as asked, deadlines served late.
  fresh();
  due_at = clock_now + 500ull * ticks_per_ms;
  EXPECT(request(3, 5, 0) == SUSPEND_DONE && kernel.a == 5);
  EXPECT(request(3, 5, automatic | 3) == SUSPEND_DEFERRED);
  EXPECT(request(3, 5, 0x200) == SUSPEND_REFUSED);
}

static void the_sspm_is_told_around_the_sleep(void) {
  fresh();
  EXPECT(request(3, 5, 0) == SUSPEND_DONE);
  EXPECT(kernel.sspm_before == 1 && sspm_count == 2);
  EXPECT(sspm_seen[0] == SSPM_SPM_SUSPEND && sspm_seen[1] == SSPM_SPM_RESUME);
  EXPECT(words[5] == 0 && words[6] == 0);
  // With the time as the factory kernel sends it: ns since boot and the
  // counter, low words first (the counter read just before raising the pin).
  for (unsigned k = 0; k < 2; ++k) {
    unsigned long long count = sspm_words[k][3] | (unsigned long long)sspm_words[k][4] << 32;
    unsigned long long ns = sspm_words[k][1] | (unsigned long long)sspm_words[k][2] << 32;
    EXPECT(count > 1000 && ns == count * 1000000ull / 13000);
    EXPECT(sspm_words[k][5] == 0 && sspm_words[k][7] == 0);
  }
  EXPECT((sspm_words[1][3] | (unsigned long long)sspm_words[1][4] << 32) >
         (sspm_words[0][3] | (unsigned long long)sspm_words[0][4] << 32) + 5000ull * 13000);
  // Not for the core alone (how 2).
  fresh();
  EXPECT(request(3, 5, 2) == SUSPEND_DONE && sspm_count == 0 && words[5] == SSPM_NO_ANSWER && words[6] == SSPM_NO_ANSWER);
  // An SSPM that does not answer is waited for 20 ms, and the sleep is made.
  fresh();
  sspm_answers = false;
  unsigned long long start = clock_now;
  EXPECT(request(3, 1, 0) == SUSPEND_DONE && kernel.calls == 1 && words[5] == SSPM_NO_ANSWER);
  EXPECT(clock_now - start >= 2 * SSPM_WAIT_MS * 13000ull + 1000ull * 13000);
  // The two commands alone (bring-up).
  fresh();
  EXPECT(request(3, SUSPEND_SSPM, 0) == SUSPEND_DONE && kernel.calls == 0 && sspm_count == 2 && words[0] == 0);
}

static void the_power_key_line_is_unmasked_only_while_asleep(void) {
  fresh();
  EXPECT(request(3, 5, 0) == SUSPEND_DONE);
  EXPECT(kernel.eint_unmasked == 1u << (EINT_PMIC % 32));
  EXPECT(eint[(EINT_MASK_SET + 16) / 4] == 1u << (EINT_PMIC % 32));
  EXPECT(eint[(EINT_DOM_EN + 16) / 4] == 1u << (EINT_PMIC % 32));
}

static void the_stall_checks_do_not_count_a_sleep(void) {
  fresh();
  memset(suspend_slept, 0, sizeof suspend_slept);
  suspend_count = 0;
  unsigned long long s = 13000ull * 1000; // a second of ticks
  // Near the 32-bit wrap, so the stamps wrap during the sleep.
  clock_now = 0x100000000ull * 5 - 3 * s;
  unsigned busy = (unsigned)clock_now;          // busy since before the sleep
  EXPECT(suspend_since(busy, clock_now) == busy); // no sleep yet
  EXPECT(request(3, 10, 0) == SUSPEND_DONE);
  unsigned long long before = suspend_slept[0][0], after = suspend_slept[0][1], now = after + 2 * s;
  unsigned length = (unsigned)(after - before);
  EXPECT(length >= 10 * s && length < 11 * s);
  EXPECT(suspend_since(busy, now) == busy + length);
  // Busy for as long as it was awake: 2 s before the sleep and 2 s after it.
  EXPECT((unsigned)now - suspend_since(busy, now) == (unsigned)(before - busy) + 2 * s);
  EXPECT(suspend_since(0, now) == 0);
  // Stamped during the sleep: its end; after it: as it is.
  EXPECT(suspend_since((unsigned)before + 5, now) == (unsigned)after);
  EXPECT(suspend_since((unsigned)after + 7, now) == (unsigned)after + 7);
  // Long after the sleep, a fresh stamp is never taken for one before it
  // (the old comparison did that 165 s on), and an old one is as it is.
  now = after + 200 * s;
  EXPECT(suspend_since((unsigned)now - 5, now) == (unsigned)now - 5);
  EXPECT(suspend_since(busy, now) == busy);
  // Two sleeps since a stamp: both lengths.
  now = after + 8 * s;
  clock_now = now;
  EXPECT(request(3, 5, 0) == SUSPEND_DONE);
  unsigned long long after2 = suspend_slept[1][1], before2 = suspend_slept[1][0];
  EXPECT(suspend_since(busy, after2 + s) == busy + length + (unsigned)(after2 - before2));
  EXPECT(suspend_since((unsigned)after + s, after2 + s) == (unsigned)after + s + (unsigned)(after2 - before2));
}

static void the_other_requests(void) {
  fresh();
  EXPECT(request(2, 0, 0) == SUSPEND_DONE && kernel.label == ELLIS_POWER_QUERY && kernel.a == 0);
  EXPECT(request(2, ELLIS_POWER_QUERIES, 0) == SUSPEND_REFUSED);
  EXPECT(request(3, SUSPEND_FIRMWARE + 2, 0) == SUSPEND_DONE && kernel.label == ELLIS_POWER_FIRMWARE && kernel.a == 2);
  EXPECT(request(3, SUSPEND_FIRMWARE + ELLIS_SPM_FIRMWARES, 0) == SUSPEND_REFUSED);
  wdt[3] = 0x55;
  EXPECT(request(2, 0x300, 0) == SUSPEND_DONE && words[2] == 0x55);
  EXPECT(request(1, 5, 0) == SUSPEND_REFUSED);
}

static void the_other_cores_are_parked_around_a_sleep(void) {
  // Eight cores: the kernel parks the other seven before the SSPM hears of
  // the suspend, and unparks them after it heard of the resume, all under
  // the watchdog.
  fresh();
  suspend_cores = 8;
  EXPECT(request(3, 5, 0) == SUSPEND_DONE && kernel.calls == 3);
  EXPECT(trace_label[0] == ELLIS_POWER_PARK && trace_sspm[0] == 0 && (trace_wdt[0] & WDT_ENABLE));
  EXPECT(trace_label[1] == ELLIS_POWER_SLEEP && trace_sspm[1] == 1);
  EXPECT(trace_label[2] == ELLIS_POWER_UNPARK && trace_sspm[2] == 2 && (trace_wdt[2] & WDT_ENABLE));
  EXPECT(wdt[0] == (WDT_MODE_KEY | 0x5d) && words[3] == 1u << 9);
  EXPECT(request(2, SUSPEND_PARKED, 0) == SUSPEND_DONE && words[0] == 0xfe && words[4] == 0 && words[5] == 8);
  // A core that does not come back: no sleep that came back, though the
  // kernel resumed; the watchdog stays on in reset mode at 31 s (the kernel
  // would wait for that core at its next remote call), and every later
  // sleep and park is refused without a call.
  fresh();
  park_lost = 0x10;
  EXPECT(request(3, 5, 0) == SUSPEND_LOST && kernel.calls == 3 && words[3] == 1u << 9);
  EXPECT(wdt[0] == (WDT_MODE_KEY | 0x55) && wdt[1] == WDT_LENGTH_31S && wdt[2] == WDT_RESTART_KEY);
  EXPECT(request(2, SUSPEND_PARKED, 0) == SUSPEND_DONE && words[4] == 0x10 && words[6] == 0x10);
  kernel.calls = 0;
  EXPECT(request(3, 5, 0) == SUSPEND_REFUSED && request(3, SUSPEND_PARK_PROBE, 0) == SUSPEND_REFUSED);
  EXPECT(kernel.calls == 0 && wdt[0] == (WDT_MODE_KEY | 0x55));
  // A core that never answered the park may still turn off: lost too.
  fresh();
  park_stuck = park_silent = 0x4;
  EXPECT(request(3, 5, 0) == SUSPEND_LOST && kernel.calls == 1 && sspm_count == 0 && wdt[0] == (WDT_MODE_KEY | 0x55));
  EXPECT(request(3, 5, 0) == SUSPEND_REFUSED && kernel.calls == 1);
  // The probe (park and straight back): the watchdog put back, or left on
  // when a core is lost.
  fresh();
  EXPECT(request(3, SUSPEND_PARK_PROBE, 0) == SUSPEND_DONE && kernel.calls == 2 && trace_label[0] == ELLIS_POWER_PARK);
  EXPECT(trace_label[1] == ELLIS_POWER_UNPARK && (trace_wdt[1] & WDT_ENABLE) && wdt[0] == (WDT_MODE_KEY | 0x5d));
  fresh();
  park_lost = 0x80;
  EXPECT(request(3, SUSPEND_PARK_PROBE, 0) == SUSPEND_LOST && words[4 + ELLIS_PARK_REPLY_LOST] == 0x80);
  EXPECT(wdt[0] == (WDT_MODE_KEY | 0x55) && request(3, 5, 0) == SUSPEND_REFUSED && kernel.calls == 2);
  // A kernel that cannot park: refused, the SSPM and the EINT line untouched,
  // the watchdog put back.
  fresh();
  park_refused = 1;
  EXPECT(request(3, 5, 0) == SUSPEND_REFUSED && kernel.calls == 0 && sspm_count == 0);
  EXPECT(eint[(EINT_MASK_CLR + 16) / 4] == 0 && wdt[0] == (WDT_MODE_KEY | 0x5d));
  // A core busy in the kernel just then: deferred, no failure; one that did
  // not answer: refused. Neither tells the SSPM.
  fresh();
  park_busy = 0x8;
  EXPECT(request(3, 5, 0) == SUSPEND_DEFERRED && kernel.calls == 1 && sspm_count == 0);
  fresh();
  park_stuck = 0x4;
  EXPECT(request(3, 5, 0) == SUSPEND_REFUSED && kernel.calls == 1 && sspm_count == 0 && words[2] == 0x4);
  // The SSPM's commands alone park nothing, so they stay refused.
  fresh();
  EXPECT(request(3, SUSPEND_SSPM, 0) == SUSPEND_REFUSED && sspm_count == 0);
  EXPECT(request(2, 0x300, 0) == SUSPEND_DONE); // the questions still answer
  // One core: no park.
  suspend_cores = 1;
  fresh();
  EXPECT(request(3, 5, 0) == SUSPEND_DONE && kernel.calls == 1 && trace_label[0] == ELLIS_POWER_SLEEP);
}

// Channel A's registers for a data rate: PLL multiplier `n` (bits 31:24 of
// the PLL word), post divider bits 19:18 `p` and divider bits 2:0 `d` at the
// shuffle level `shu` and the register bank `bank` (0x510 bit 31), and the
// half-rate bit (0xd18 bit 27).
static void dram_at(unsigned shu, unsigned bank, unsigned n, unsigned p, unsigned d, unsigned half) {
  dramc[0xe4 / 4] = shu << 1 | 0x100;
  ddrphy[0x510 / 4] = bank << 31 | 0x1234;
  unsigned base = 0x500 * shu;
  ddrphy[((bank ? 0xd94 : 0xd9c) + base) / 4] = n << 24 | 0x5a5a;
  ddrphy[((bank ? 0xda0 : 0xda8) + base) / 4] = p << 18 | d | 0x40;
  ddrphy[(0xd18 + base) / 4] = half << 27;
}

static void the_dram_rate_picks_the_spm_firmware(void) {
  // The factory kernel's names: 52 MHz x n / 2^p >> d >> half.
  fresh();
  dram_at(0, 0, 123, 0, 1, 0); // 52 x 123 / 2 = 3198
  EXPECT(suspend_dram_rate(dramc, ddrphy, 3, (unsigned[4]){0}) == 3200);
  EXPECT(suspend_dram_rate(dramc, ddrphy, 2, (unsigned[4]){0}) == 3200);
  EXPECT(suspend_dram_rate(dramc, ddrphy, 1, (unsigned[4]){0}) == 0);
  dram_at(2, 1, 92, 0, 1, 0); // 2392, another level and bank
  EXPECT(suspend_dram_rate(dramc, ddrphy, 3, (unsigned[4]){0}) == 2400);
  dram_at(1, 0, 236, 1, 2, 0); // 26 x 236 >> 2 = 1534
  EXPECT(suspend_dram_rate(dramc, ddrphy, 3, (unsigned[4]){0}) == 1534);
  EXPECT(suspend_dram_rate(dramc, ddrphy, 1, (unsigned[4]){0}) == 1534);
  dram_at(0, 0, 123, 0, 0, 1); // the half-rate bit: 6396 / 2
  EXPECT(suspend_dram_rate(dramc, ddrphy, 3, (unsigned[4]){0}) == 3200);
  dram_at(0, 0, 124, 0, 1, 0); // 3224: not a rate it names
  EXPECT(suspend_dram_rate(dramc, ddrphy, 3, (unsigned[4]){0}) == 0);
  EXPECT(suspend_dram_rate(dramc, ddrphy, 0, (unsigned[4]){0}) == 0);
  // spm_get_spmfw_idx's table; nothing for what it does not name.
  EXPECT(suspend_spmfw_index(2, 3200) == 0 && suspend_spmfw_index(3, 3200) == 1);
  EXPECT(suspend_spmfw_index(1, 1866) == 2 && suspend_spmfw_index(2, 2400) == 3 && suspend_spmfw_index(3, 2400) == 4);
  EXPECT(suspend_spmfw_index(3, 1534) == -1 && suspend_spmfw_index(3, 0) == -1 && suspend_spmfw_index(0, 3200) == -1);
  // The request: the loader's type, the rate, the index, the registers.
  fresh();
  dram_at(0, 0, 123, 0, 1, 0);
  dram[0] = 0x53504d01u, dram[1] = 0x103; // LPDDR4X (the low four bits)
  EXPECT(request(2, SUSPEND_DRAM, 0) == SUSPEND_DONE && kernel.calls == 0);
  EXPECT(words[0] == 3 && words[1] == 3200 && words[2] == 1 && words[3] == 0x100 && words[4] == (123u << 24 | 0x5a5a));
  dram[0] = 0x53504d00u; // the loader found no type
  EXPECT(request(2, SUSPEND_DRAM, 0) == SUSPEND_DONE && words[0] == 0 && words[2] == 0xffffffffu);
}

static void the_spm_firmware_is_started_as_the_factory_kernel_does(void) {
  fresh();
  dram_at(0, 0, 123, 0, 1, 0);
  dram[0] = 0x53504d01u, dram[1] = 3;
  EXPECT(request(3, SUSPEND_SPM_START, 0) == SUSPEND_DONE && kernel.calls == 3);
  // The image for LPDDR4X at 3200, then mtk_spmfw_init's two calls.
  EXPECT(trace_label[0] == ELLIS_POWER_FIRMWARE && trace_a[0] == 1);
  EXPECT(trace_label[1] == ELLIS_POWER_SPM_START && trace_a[1] == 0);
  EXPECT(trace_label[2] == ELLIS_POWER_SPM_START && trace_a[2] == 1);
  EXPECT(words[7] == 0 && words[8] == 0 && words[9] == 0x1d);
  // Running already: nothing made.
  memset(&kernel, 0, sizeof kernel);
  EXPECT(request(3, SUSPEND_SPM_START, 0) == SUSPEND_DONE && kernel.calls == 0 && words[8] == 1u << 8);
  // A DRAM it cannot name: refused, nothing made; no watchdog, SSPM or EINT touched.
  fresh();
  dram_at(0, 0, 124, 0, 1, 0);
  dram[0] = 0x53504d01u, dram[1] = 3;
  EXPECT(request(3, SUSPEND_SPM_START, 0) == SUSPEND_REFUSED && kernel.calls == 0 && wdt[0] == 0x5d && sspm_count == 0);
  // It is no sleep: made with other cores online too.
  fresh();
  dram_at(0, 0, 123, 0, 1, 0);
  dram[0] = 0x53504d01u, dram[1] = 3;
  suspend_cores = 8;
  EXPECT(request(3, SUSPEND_SPM_START, 0) == SUSPEND_DONE && kernel.calls == 3);
  suspend_cores = 1;
}

static void the_mcdi_masks_are_written_as_linux_does(void) {
  fresh();
  memset(mcdi_box, 0, sizeof mcdi_box);
  mcdi_box[MCDI_ISO] = 0xfe, mcdi_box[33] = 0x1234;
  suspend_cores = 8;
  // Its start: nothing isolated, every core available; then the boot core alone.
  EXPECT(request(3, SUSPEND_MCDI, 0) == SUSPEND_DONE && mcdi_box[MCDI_ISO] == 0 && mcdi_box[MCDI_AVAIL] == 0xff);
  EXPECT(request(3, SUSPEND_MCDI + 1, 0) == SUSPEND_DONE && mcdi_box[MCDI_AVAIL] == 1 && words[0] == 1);
  EXPECT(request(3, SUSPEND_MCDI + 2, 0) == SUSPEND_DONE && mcdi_box[MCDI_AVAIL] == 0xff);
  EXPECT(request(3, SUSPEND_MCDI + 3, 0) == SUSPEND_REFUSED);
  // Its words, ten a page; no kernel call.
  EXPECT(request(2, SUSPEND_MCDI + 3, 0) == SUSPEND_DONE && words[3] == 0x1234 && kernel.calls == 0);
  EXPECT(request(2, SUSPEND_MCDI + 6, 0) == SUSPEND_DONE && words[4] == 0);
  // The probe in Linux's order: every core available before the park, the
  // power status read while they are off, every core available after.
  memset(mcdi_box, 0, sizeof mcdi_box);
  spm[0x180 / 4] = 0x1234, spm[0x2a4 / 4] = 0x5678;
  EXPECT(request(3, SUSPEND_PARK_PROBE + 2, 0) == SUSPEND_DONE && kernel.calls == 2);
  EXPECT(mcdi_box[MCDI_AVAIL] == 0xff && mcdi_box[MCDI_ISO] == 0 && words[1] == 0x1234 && words[2] == 0x5678);
  // The same after MCDI's SRAM is zeroed, its first words kept.
  sram[0x100 / 4] = 0xabcd, sram[0x8fc / 4] = 7, sram[0x900 / 4] = 9;
  EXPECT(request(3, SUSPEND_PARK_PROBE + 3, 0) == SUSPEND_DONE && kernel.calls == 4 && sram[0x100 / 4] == 0);
  EXPECT(sram[0x8fc / 4] == 0 && sram[0x900 / 4] == 9 && request(2, SUSPEND_MCDI + 7, 0) == SUSPEND_DONE && words[0] == 0xabcd);
  EXPECT(request(3, SUSPEND_PARK_PROBE + 4, 0) == SUSPEND_REFUSED);
  suspend_cores = 1;
}

int main(void) {
  every_sleep_is_covered_by_the_watchdog();
  a_sleep_longer_than_the_watchdog_or_an_unknown_one_is_refused();
  an_automatic_sleep_ends_by_the_next_deadline();
  the_sspm_is_told_around_the_sleep();
  the_power_key_line_is_unmasked_only_while_asleep();
  the_stall_checks_do_not_count_a_sleep();
  the_other_requests();
  the_other_cores_are_parked_around_a_sleep();
  the_dram_rate_picks_the_spm_firmware();
  the_spm_firmware_is_started_as_the_factory_kernel_does();
  the_mcdi_masks_are_written_as_linux_does();
  if (failures) return 1;
  puts("supervisor suspend to RAM: 11 tests passed");
  return 0;
}
