// Suspend to RAM on the handset: the supervisor's half (supervisor.c includes
// this on the AArch64 handset only). Power asks; the supervisor holds the
// kernel capability, makes the kernel's power operations
// (platform/sel4/board/wifi/power.h) and every other step of a sleep that
// reaches past Power's own hardware, each a fixed sequence: Power chooses
// only a sleep's length and, for bring-up, which of power.h's sleeps.
//  - The length: at most SUSPEND_MAX_S, which the SoC watchdog covers. An
//    automatic sleep (SUSPEND_BY_DEADLINES) also ends no later than the
//    earliest deadline any other process has asked the timekeeper for (Power
//    passes its own as the length), and one due within a second defers it
//    (SUSPEND_DEFERRED). The cable's run of sleeps (bring-up) is made as
//    asked, deadlines served late.
//  - TOPRGU, the SoC watchdog (LK leaves it on; Touch kicks it, while this
//    supervisor's heartbeat moves: watchdog_gate.h): for every
//    sleep it is set to 31 s, on, in reset mode, so a sleep that does not
//    come back resets the phone. Afterwards it is put back as it was and
//    kicked, unless the kernel lost a parked core (suspend_lost): then it
//    stays in reset mode.
//  - The SSPM, the power co-processor: told SPM_SUSPEND before the sleep and
//    SPM_RESUME after it, as the factory kernel does (spm_suspend_pre_process
//    and post_process: spm_to_sspm_command, IPI 6, which is mailbox 1's pin 1
//    with eight words at word 2; the answer is flagged in the control's
//    second word, which the sender clears). Not for the core-only test
//    (how 2), which is no system suspend.
//  - The power key's wake: the PMIC's interrupt line is EINT 144 (the
//    factory tree's main_pmic, level high). While asleep it is unmasked at
//    the EINT controller, so the SPM sees the event and wakes the SoC (Power
//    enables the PMIC's power key interrupt itself, targets/moto-g-pure/
//    suspend.rs); afterwards it is acknowledged and masked again. Only that
//    line's bit is written, through the set and clear registers.
//  - The stall checks: a lane or Runtime busy since before a sleep is not
//    counted as stalled for the time the system slept (suspend_since).
// The includer provides ellis_smc(), ticks64(), ticks_per_ms and
// suspend_deadline(&who) (the timekeeper's earliest deadline but the
// supervisor's and Power's, in counter ticks, 0 none; and whose), and passes the
// windows in struct suspend_io. Host-tested in
// system/supervisor/tests/suspend_test.c (make test-unit).
#include "../../platform/sel4/board/wifi/power.h"

#ifndef SUSPEND_BARRIER
#define SUSPEND_BARRIER() __asm__ volatile("dsb sy" ::: "memory")
#endif

enum {
  SUSPEND_PLATFORM = 0x4072,  // Power's requests (badge POWER on the life endpoint)
  SUSPEND_FIRMWARE = 0x100,   // EXECUTE 0x100|index: which SPM firmware image
  SUSPEND_SSPM = 0x200,       // EXECUTE: the SSPM's two commands alone, no sleep (bring-up)
  SUSPEND_SPM_START = 0x300,  // EXECUTE: start the SPM's firmware (suspend_spm_start)
  SUSPEND_DRAM = 0x400,       // GET: the DRAM's data rate and the SPM firmware it takes
  SUSPEND_PARKED = 0x500,     // GET: how the last park of the other cores went
  SUSPEND_PARK_PROBE = 0x600, // EXECUTE: park and unpark the other cores, no sleep (bring-up)
  // The longest sleep: the watchdog's 31 s less time to resume and kick it.
  SUSPEND_MAX_S = 25,
  SUSPEND_HOW_MAX = 4,        // power.h's sleeps: 0-4, the request's arg
  SUSPEND_BY_DEADLINES = 0x100, // in arg: an automatic sleep, ended by the deadlines
  // _LOST: a core the kernel parked did not come back (or never answered
  // the park); it counts as a failure, and every later sleep is refused.
  SUSPEND_DONE = 0, SUSPEND_REFUSED = 1, SUSPEND_DEFERRED = 2, SUSPEND_LOST = 3,
  WDT_MODE = 0, WDT_LENGTH = 1, WDT_RESTART = 2,
  WDT_MODE_KEY = 0x22000000u, WDT_LENGTH_KEY = 0x8u, WDT_RESTART_KEY = 0x1971u,
  WDT_ENABLE = 1u, WDT_IRQ_ONLY = 1u << 3,
  SSPM_SPM_PIN = 1u << 1, SSPM_SPM_SLOT = 2, SSPM_SPM_SUSPEND = 0, SSPM_SPM_RESUME = 1, SSPM_WAIT_MS = 20,
  SSPM_NO_ANSWER = 0xffffffffu,
};
// The EINT controller (mtk-eint.c's register map), one bit per line in each
// 32-line word.
enum {
  EINT_PMIC = 144,
  EINT_ACK = 0x040, EINT_MASK_SET = 0x0c0, EINT_MASK_CLR = 0x100, EINT_SENS_SET = 0x180,
  EINT_POL_SET = 0x340, EINT_DOM_EN = 0x400,
};
// The supervisor's windows: TOPRGU, the EINT controller, the SSPM's mailbox
// 1 (its words) and its control; the SPM's registers, channel A's DRAM
// controller and DDR PHY (read only), and the loader's DRAM hand-off
// (boot/loader/loader.c dram_handoff: "SPM\x01", the type, channels, ranks).
struct suspend_io {
  volatile unsigned *wdt, *eint, *mbox, *ctrl;
  volatile unsigned *spm, *dramc, *ddrphy, *dram;
  volatile unsigned *mcdi; // the SSPM's mailbox 3 (MCDI's words)
  volatile unsigned *sram; // MCDI's SRAM (0x110000's page; the factory tree's mcdi@110100, 0x800 bytes)
};
// MCDI's words in the SSPM's mailbox 3, as Linux's MCDI driver writes them
// (mcdi_avail_cpu_mask: slot 7, the CPUs online; mcdi_set_cpu_iso_mbox:
// slot 12, the CPUs isolated, 0 at its start).
enum { MCDI_AVAIL = 7, MCDI_ISO = 12, SUSPEND_MCDI = 0x700 };
// The SPM's register Linux's is_spm_enabled reads: not zero once its
// firmware runs.
enum { SPM_RUNNING = 0x13c };

// The DRAM's data rate as the factory kernel's get_dram_data_rate computes
// it from channel A's registers (the DRAM controller's shuffle level, DRAMC
// 0xe4 bits 2:1; the DDR PHY's PLL of that level, 0x500 apart, whose
// registers 0x510 bit 31 chooses), rounded to the rates it names for the
// type (1 LPDDR3, 2 LPDDR4, 3 LPDDR4X); 0 for one it does not.
static unsigned suspend_dram_rate(volatile unsigned *dramc, volatile unsigned *ddrphy, unsigned type,
                                  unsigned raw[4]) {
  static const unsigned pll[2] = {0xd9c, 0xd94}, div[2] = {0xda8, 0xda0};
  unsigned shu = 0x500 * ((dramc[0xe4 / 4] >> 1) & 3), which = ddrphy[0x510 / 4] >> 31;
  unsigned a = ddrphy[(pll[which] + shu) / 4], d = ddrphy[(div[which] + shu) / 4], e = ddrphy[(0xd18 + shu) / 4];
  raw[0] = dramc[0xe4 / 4], raw[1] = a, raw[2] = d, raw[3] = e;
  unsigned r = ((52u >> ((d >> 18) & 3)) * (a >> 24)) >> (d & 7) >> ((e >> 27) & 1);
  if (type == 1) {
    if (r == 1859) return 1866;
    if (r == 1196) return 1200;
    if (r == 1534) return 1534;
    return r == 1599 ? 1600 : 0;
  }
  if (type != 2 && type != 3) return 0;
  if (r == 2392) return 2400;
  if (r == 3198) return 3200;
  if (r == 3068 || r == 1534) return r;
  return r == 1599 ? 1600 : 0;
}
// The SPM firmware for that DRAM, as the factory kernel's spm_get_spmfw_idx
// chooses (the image LK loaded for each); -1 for none (the factory kernel
// would take 0; the supervisor starts no firmware then).
static int suspend_spmfw_index(unsigned type, unsigned rate) {
  if (type == 2 && rate == 3200) return 0;
  if (type == 3 && rate == 3200) return 1;
  if (type == 1) return 2;
  if (type == 2 && rate == 2400) return 3;
  if (type == 3 && rate == 2400) return 4;
  return -1;
}
// words[]: the DRAM's type (the loader's word, 0 without one), the rate,
// the firmware index (or -1), channel A's four registers, SPM_RUNNING.
static int suspend_dram(const struct suspend_io *io, unsigned words[10]) {
  unsigned type = io->dram && io->dram[0] == 0x53504d01u ? io->dram[1] & 0xf : 0, raw[4] = {0, 0, 0, 0};
  unsigned rate = io->dramc && io->ddrphy ? suspend_dram_rate(io->dramc, io->ddrphy, type, raw) : 0;
  int index = suspend_spmfw_index(type, rate);
  words[0] = type, words[1] = rate, words[2] = (unsigned)index;
  for (unsigned i = 0; i < 4; ++i) words[3 + i] = raw[i];
  words[7] = io->spm ? io->spm[SPM_RUNNING / 4] : 0;
  return index;
}
// Start the SPM's firmware as the factory kernel does at boot: its index
// for the DRAM (mtk_spm_init: SPM_ARGS_SPMFW_IDX), then mtk_spmfw_init's
// two calls (power.h ELLIS_POWER_SPM_START), unless it runs already.
// words[] as suspend_dram's, then [8] bit i: call i's x0 was not 0, bit 8
// already running, bit 9 the kernel refused one; [9] SPM_RUNNING after.
static unsigned suspend_spm_start(const struct suspend_io *io, unsigned words[10]) {
  int index = suspend_dram(io, words);
  if (!io->spm) return SUSPEND_REFUSED;
  if (words[7]) {
    words[8] = 1u << 8, words[9] = words[7];
    return SUSPEND_DONE;
  }
  if (index < 0) return SUSPEND_REFUSED;
  unsigned out[4];
  const unsigned label[3] = {ELLIS_POWER_FIRMWARE, ELLIS_POWER_SPM_START, ELLIS_POWER_SPM_START};
  const unsigned arg[3] = {(unsigned)index, 0, 1};
  for (unsigned i = 0; i < 3; ++i) {
    out[0] = 0;
    if (ellis_smc(label[i], 1, arg[i], 0, out) != 4) {
      words[8] |= 1u << 9;
      break;
    }
    if (out[0]) words[8] |= 1u << i;
  }
  SUSPEND_BARRIER();
  words[9] = io->spm[SPM_RUNNING / 4];
  return words[8] & (1u << 9) ? SUSPEND_REFUSED : SUSPEND_DONE;
}

static void eint_write(volatile unsigned *eint, unsigned reg, unsigned line) {
  eint[(reg + 4 * (line / 32)) / 4] = 1u << (line % 32);
}
// The PMIC's line as a level-high wake (unmasked), or masked again.
static void suspend_eint(volatile unsigned *eint, bool wake) {
  if (!eint) return;
  eint_write(eint, EINT_ACK, EINT_PMIC);
  if (wake) {
    volatile unsigned *dom = &eint[(EINT_DOM_EN + 4 * (EINT_PMIC / 32)) / 4];
    *dom |= 1u << (EINT_PMIC % 32);
    eint_write(eint, EINT_SENS_SET, EINT_PMIC);
    eint_write(eint, EINT_POL_SET, EINT_PMIC);
    eint_write(eint, EINT_MASK_CLR, EINT_PMIC);
  } else {
    eint_write(eint, EINT_MASK_SET, EINT_PMIC);
  }
  SUSPEND_BARRIER();
}
// One command to the SSPM: its one-word answer, or SSPM_NO_ANSWER after
// SSPM_WAIT_MS. Its words as the factory kernel's spm_suspend_pre_process
// and post_process fill them: the command, the time since boot in ns
// (sspm_timesync_ts_get, sched_clock) and the counter (sspm_timesync_clk_get),
// each low word first.
static unsigned suspend_sspm(const struct suspend_io *io, unsigned cmd) {
  if (!io->mbox || !io->ctrl) return SSPM_NO_ANSWER;
  volatile unsigned *words = io->mbox + SSPM_SPM_SLOT;
  // A stale answer to a command no one waited for: cleared first.
  if (io->ctrl[1] & SSPM_SPM_PIN) io->ctrl[1] = SSPM_SPM_PIN;
  unsigned long long count = ticks64(), per = ticks_per_ms ? ticks_per_ms : 1;
  unsigned long long ns = count / per * 1000000ull + count % per * 1000000ull / per;
  const unsigned fill[8] = {cmd, (unsigned)ns, (unsigned)(ns >> 32), (unsigned)count, (unsigned)(count >> 32), 0, 0, 0};
  for (unsigned i = 0; i < 8; ++i) words[i] = fill[i];
  SUSPEND_BARRIER();
  io->ctrl[0] = SSPM_SPM_PIN;
  unsigned long long start = ticks64(), wait = (unsigned long long)SSPM_WAIT_MS * ticks_per_ms;
  while (ticks64() - start < wait) {
    if (io->ctrl[1] & SSPM_SPM_PIN) {
      unsigned answer = words[0];
      io->ctrl[1] = SSPM_SPM_PIN;
      return answer;
    }
  }
  return SSPM_NO_ANSWER;
}
static unsigned suspend_sram_seen[10];
// A busy wait of ms milliseconds by the counter (bring-up probes only).
static void suspend_spin_ms(unsigned ms) {
  unsigned long long start = ticks64(), wait = (unsigned long long)ms * ticks_per_ms;
  while (ticks64() - start < wait) {
  }
}
// The watchdog's length: 31 s in its 1/64 s units (bits 15:5).
#define WDT_LENGTH_31S ((31u * 64u) << 5 | WDT_LENGTH_KEY)

// The last sleeps (when each began and ended, in counter ticks), for the
// stall checks; the newest is number suspend_count - 1.
enum { SUSPEND_KEPT = 8, SUSPEND_WINDOW_S = 90 };
static unsigned long long suspend_slept[SUSPEND_KEPT][2];
static unsigned suspend_count;
// The cores the kernel started (seL4_BootInfo numNodes, set in root_main). A
// sleep powers the cluster down with every shared interrupt disabled, so with
// other cores online the kernel parks them first (power.h ELLIS_POWER_PARK:
// each powered off, its state kept), as Linux takes its non-boot CPUs offline
// before it tells the SSPM: telling the SSPM of a suspend with eight cores
// running hung the phone until the watchdog reset it. A kernel that cannot
// park refuses ELLIS_POWER_PARK, and then the sleep is refused with the SSPM
// and the EINT controller untouched. Between the park and the unpark the
// supervisor makes nothing but the sleep's own steps.
static unsigned suspend_cores = 1;
// How the last park went: the kernel's four words (power.h
// ELLIS_PARK_REPLY_*) and the unpark's lost cores, for GET SUSPEND_PARKED.
static unsigned suspend_park_words[5];
// The cores lost so far (a park or an unpark said LOST, or the unpark gave
// no answer). The kernel still counts a lost core as online, and its next
// blocking remote call (a page unmapped, say) waits for that core forever,
// with the kernel lock held. So the watchdog is not put back to LK's mode
// (interrupt only): it stays on in reset mode at 31 s, the last sleep's
// setting, and kicked as usual it resets the phone once the system hangs.
// From then on every park and every sleep is refused.
static unsigned suspend_lost;

// The watchdog back as it was before a sleep, unless cores are lost: then
// it stays in reset mode (above). Kicked either way.
static void suspend_watchdog_back(volatile unsigned *wdt, unsigned mode, unsigned length) {
  if (!suspend_lost) {
    wdt[WDT_LENGTH] = (length & 0xffe0u) | WDT_LENGTH_KEY;
    wdt[WDT_MODE] = WDT_MODE_KEY | (mode & 0x00ffffffu);
  }
  wdt[WDT_RESTART] = WDT_RESTART_KEY;
  SUSPEND_BARRIER();
}
// The watchdog on, in reset mode, 31 s from now (for every sleep and park).
static void suspend_watchdog_arm(volatile unsigned *wdt, unsigned mode) {
  wdt[WDT_LENGTH] = WDT_LENGTH_31S;
  wdt[WDT_MODE] = WDT_MODE_KEY | ((mode | WDT_ENABLE) & ~WDT_IRQ_ONLY & 0x00ffffffu);
  wdt[WDT_RESTART] = WDT_RESTART_KEY;
  SUSPEND_BARRIER();
}

// A busy-since stamp (the low 32 bits of the counter) as the stall checks at
// `now` should see it: moved on by the length of every sleep since it, and
// one made during a sleep to that sleep's end. Only sleeps that ended within
// SUSPEND_WINDOW_S count, so every comparison is well inside the 32-bit
// stamps' range (165 s at 13 MHz); a lane busy since before an older sleep
// has been busy longer than any stall limit (60 s at most) either way.
static unsigned suspend_since(unsigned since, unsigned long long now) {
  if (!since) return 0;
  unsigned long long window = (unsigned long long)SUSPEND_WINDOW_S * 1000u * ticks_per_ms;
  unsigned shift = 0, kept = suspend_count < SUSPEND_KEPT ? suspend_count : SUSPEND_KEPT;
  for (unsigned i = 0; i < kept; ++i) {
    const unsigned long long *s = suspend_slept[(suspend_count - 1 - i) % SUSPEND_KEPT];
    if (now < s[1] || now - s[1] > window) break;
    unsigned before = (unsigned)s[0], after = (unsigned)s[1];
    if ((int)(since - after) >= 0) break; // stamped after this sleep
    if ((int)(since - before) >= 0) {     // during it
      shift += after - since;
      break;
    }
    shift += after - before;
  }
  return since + shift;
}

// One sleep of up to `seconds`. words[0-3] the kernel's reply (power.h
// ELLIS_SLEEP_REPLY_*), [4] milliseconds the counter advanced, [5] and [6]
// the SSPM's answers to SPM_SUSPEND and SPM_RESUME (SSPM_NO_ANSWER: none,
// or not told), [7] the kernel's reply length (or -1 refused), [8] the
// seconds asked of the kernel after the deadline cap, [9] the sleeps so far.
// Deferred: [4] the milliseconds to the deadline, [8] whose (the process id).
static unsigned suspend_sleep(const struct suspend_io *io, unsigned seconds, unsigned how, bool by_deadlines,
                              unsigned words[10]) {
  unsigned long long now = ticks64(), second = 1000ull * ticks_per_ms;
  unsigned who = 0;
  unsigned long long due = by_deadlines ? suspend_deadline(&who) : 0;
  if (due) {
    if (due < now + second) {
      words[4] = due > now ? (unsigned)((due - now) / (ticks_per_ms ? ticks_per_ms : 1)) : 0;
      words[8] = who;
      return SUSPEND_DEFERRED;
    }
    if ((due - now) / second < seconds) seconds = (unsigned)((due - now) / second);
  }
  bool park = suspend_cores > 1;
  if (park && suspend_lost) return SUSPEND_REFUSED;
  volatile unsigned *wdt = io->wdt;
  unsigned mode = wdt[WDT_MODE], length = wdt[WDT_LENGTH];
  // On with a reset (not only an interrupt), 31 s from now.
  suspend_watchdog_arm(wdt, mode);
  // The other cores off first (with one core there is nothing to park). A
  // core that was itself in the kernel just then defers the sleep (no
  // failure: the next one parks it); one that did not answer refuses it,
  // and one the kernel lost on the way leaves the watchdog in reset mode.
  if (park) {
    unsigned p[4] = {0, 0, 0, 0};
    int n = ellis_smc(ELLIS_POWER_PARK, 1, 0, 0, p);
    for (unsigned i = 0; i < 4; ++i) suspend_park_words[i] = p[i];
    suspend_park_words[4] = 0;
    if (n != 4 || (p[ELLIS_PARK_REPLY_BUSY] & 0x80000000u)) {
      if (n == 4) suspend_lost |= p[ELLIS_PARK_REPLY_LOST];
      suspend_watchdog_back(wdt, mode, length);
      for (unsigned i = 0; i < 4; ++i) words[i] = p[i];
      words[7] = (unsigned)n;
      if (n == 4 && p[ELLIS_PARK_REPLY_LOST]) return SUSPEND_LOST;
      if (n == 4 && !p[ELLIS_PARK_REPLY_STUCK]) {
        words[4] = 0, words[8] = 0;
        return SUSPEND_DEFERRED;
      }
      return SUSPEND_REFUSED;
    }
  }
  bool tell = how != 2;
  words[5] = words[6] = SSPM_NO_ANSWER;
  if (tell) words[5] = suspend_sspm(io, SSPM_SPM_SUSPEND);
  suspend_eint(io->eint, true);
  unsigned long long before = ticks64();
  int n = how ? ellis_smc(ELLIS_POWER_SLEEP, 2, seconds, how, words) : ellis_smc(ELLIS_POWER_SLEEP, 1, seconds, 0, words);
  unsigned long long after = ticks64();
  suspend_eint(io->eint, false);
  if (tell) words[6] = suspend_sspm(io, SSPM_SPM_RESUME);
  unsigned lost = 0;
  if (park) {
    unsigned u[4] = {0, 0, 0, 0};
    if (ellis_smc(ELLIS_POWER_UNPARK, 1, 0, 0, u) != 4) u[ELLIS_PARK_REPLY_LOST] = 0xffffffffu;
    suspend_park_words[4] = lost = u[ELLIS_PARK_REPLY_LOST];
    suspend_lost |= lost;
  }
  if (n != 4) words[0] = words[1] = words[2] = words[3] = ELLIS_SMC_UNKNOWN;
  suspend_watchdog_back(wdt, mode, length);
  suspend_slept[suspend_count % SUSPEND_KEPT][0] = before;
  suspend_slept[suspend_count % SUSPEND_KEPT][1] = after;
  words[4] = (unsigned)((after - before) / (ticks_per_ms ? ticks_per_ms : 1));
  words[7] = (unsigned)n;
  words[8] = seconds;
  words[9] = ++suspend_count;
  // A sleep that came back without every core is no sleep that came back.
  return lost ? SUSPEND_LOST : n == 4 ? SUSPEND_DONE : SUSPEND_REFUSED;
}

// Power's request (op GET or EXECUTE, val, arg): SUSPEND_DONE, _REFUSED or
// _DEFERRED; words[] as above for a sleep (arg: power.h's `how`, with
// SUSPEND_BY_DEADLINES for an automatic one), the
// monitor's four reply words for a query or a firmware choice.
static unsigned suspend_request(const struct suspend_io *io, unsigned op, unsigned val, unsigned arg,
                                unsigned words[10]) {
  for (unsigned i = 0; i < 10; ++i) words[i] = 0;
  if (op == 2 /* GET */ && val < ELLIS_POWER_QUERIES)
    return ellis_smc(ELLIS_POWER_QUERY, 1, val, 0, words) == 4 ? SUSPEND_DONE : SUSPEND_REFUSED;
  // The EINT controller's word k (GET 0x200|k): status, mask, sensitivity,
  // polarity, domain (bring-up of the power key's wake).
  if (op == 2 && io->eint && val >= 0x200 && val < 0x208) {
    unsigned k = val - 0x200;
    words[0] = io->eint[k], words[1] = io->eint[(0x080 + 4 * k) / 4], words[2] = io->eint[(0x140 + 4 * k) / 4];
    words[3] = io->eint[(0x300 + 4 * k) / 4], words[4] = io->eint[(EINT_DOM_EN + 4 * k) / 4];
    return SUSPEND_DONE;
  }
  // The watchdog's registers (GET 0x300): mode, length, status (why the
  // last reset), interval, and the two that keep their value across a reset.
  if (op == 2 && val == 0x300) {
    static const unsigned at[6] = {0x00, 0x04, 0x0c, 0x10, 0x20, 0x24};
    for (unsigned i = 0; i < 6; ++i) words[i] = io->wdt[at[i] / 4];
    return SUSPEND_DONE;
  }
  if (op == 2 && val == SUSPEND_DRAM) {
    suspend_dram(io, words);
    return SUSPEND_DONE;
  }
  if (op == 3 && val == SUSPEND_SPM_START) return suspend_spm_start(io, words);
  if (op == 3 /* EXECUTE */ && val >= SUSPEND_FIRMWARE && val < SUSPEND_FIRMWARE + ELLIS_SPM_FIRMWARES)
    return ellis_smc(ELLIS_POWER_FIRMWARE, 1, val - SUSPEND_FIRMWARE, 0, words) == 4 ? SUSPEND_DONE : SUSPEND_REFUSED;
  // Bring-up of the CPUs' power controller (MCDI, in the SSPM): its
  // mailbox's words (GET 0x700|k: ten from 10k), and the two masks Linux's
  // MCDI driver writes (EXECUTE 0x700: isolation 0 and every started core
  // available; 0x701: only this one available; 0x702: every one available).
  if (op == 2 && io->mcdi && val >= SUSPEND_MCDI && val < SUSPEND_MCDI + 7) {
    for (unsigned i = 0; i < 10; ++i) {
      unsigned k = 10 * (val - SUSPEND_MCDI) + i;
      words[i] = k < 64 ? io->mcdi[k] : 0;
    }
    return SUSPEND_DONE;
  }
  if (op == 3 && io->mcdi && val >= SUSPEND_MCDI && val <= SUSPEND_MCDI + 2) {
    unsigned all = suspend_cores >= 32 ? 0xffffffffu : (1u << suspend_cores) - 1;
    if (val == SUSPEND_MCDI) io->mcdi[MCDI_ISO] = 0;
    io->mcdi[MCDI_AVAIL] = val == SUSPEND_MCDI + 1 ? 1u : all;
    SUSPEND_BARRIER();
    words[0] = io->mcdi[MCDI_AVAIL], words[1] = io->mcdi[MCDI_ISO];
    return SUSPEND_DONE;
  }
  // The last park's words (GET SUSPEND_PARKED).
  if (op == 2 && val == SUSPEND_PARKED) {
    for (unsigned i = 0; i < 5; ++i) words[i] = suspend_park_words[i];
    words[5] = suspend_cores;
    words[6] = suspend_lost;
    return SUSPEND_DONE;
  }
  // Bring-up: the other cores parked and straight back, under the watchdog
  // (words: the park's four, then the unpark's four).
  // MCDI's SRAM's first ten words as the last `spm-park sram` found them.
  if (op == 2 && val == SUSPEND_MCDI + 7) {
    for (unsigned i = 0; i < 10; ++i) words[i] = suspend_sram_seen[i];
    return SUSPEND_DONE;
  }
  // +3: as +2, after MCDI's SRAM is zeroed as Linux's MCDI driver does at
  // its start (its first ten words kept for GET SUSPEND_MCDI + 7).
  if (op == 3 && val == SUSPEND_PARK_PROBE + 3) {
    if (!io->sram || !io->mcdi || suspend_lost) return SUSPEND_REFUSED;
    for (unsigned i = 0; i < 10; ++i) suspend_sram_seen[i] = io->sram[0x100 / 4 + i];
    for (unsigned i = 0; i < 0x800 / 4; ++i) io->sram[0x100 / 4 + i] = 0;
    SUSPEND_BARRIER();
    val = SUSPEND_PARK_PROBE + 2;
  }
  if (op == 3 && val >= SUSPEND_PARK_PROBE && val <= SUSPEND_PARK_PROBE + 2) {
    // +1: MCDI told, as Linux's hotplug does, which cores are online: the
    // boot core alone while the others are off, every core after.
    // +2: in Linux's order: every core available (MCDI's start) 10 ms
    // before, the boot core alone before the others' CPU_OFF (a core leaves
    // the mask before it dies), 50 ms off, every core again before CPU_ON;
    // the SPM's power status (0x180) and core 1's power control (0x2a4)
    // while they are off replace the park's busy and stuck words when those
    // are 0.
    bool tell_mcdi = val != SUSPEND_PARK_PROBE && io->mcdi, linux_order = val == SUSPEND_PARK_PROBE + 2;
    unsigned all = suspend_cores >= 32 ? 0xffffffffu : (1u << suspend_cores) - 1;
    if (suspend_lost) return SUSPEND_REFUSED;
    volatile unsigned *wdt = io->wdt;
    unsigned mode = wdt[WDT_MODE], length = wdt[WDT_LENGTH];
    suspend_watchdog_arm(wdt, mode);
    if (tell_mcdi) {
      io->mcdi[MCDI_ISO] = 0;
      SUSPEND_BARRIER();
    }
    if (tell_mcdi && linux_order) {
      io->mcdi[MCDI_AVAIL] = all;
      SUSPEND_BARRIER();
      suspend_spin_ms(10);
      io->mcdi[MCDI_AVAIL] = 1;
      SUSPEND_BARRIER();
      suspend_spin_ms(1);
    }
    int n = ellis_smc(ELLIS_POWER_PARK, 1, 0, 0, words);
    if (n == 4 && io->spm && words[1] == 0 && words[2] == 0) {
      suspend_spin_ms(50);
      words[1] = io->spm[0x180 / 4], words[2] = io->spm[0x2a4 / 4];
    }
    if (tell_mcdi && linux_order) {
      io->mcdi[MCDI_AVAIL] = all;
      SUSPEND_BARRIER();
      suspend_spin_ms(1);
    } else if (tell_mcdi) {
      io->mcdi[MCDI_AVAIL] = 1;
      SUSPEND_BARRIER();
      io->mcdi[MCDI_AVAIL] = all;
      SUSPEND_BARRIER();
    }
    int m = ellis_smc(ELLIS_POWER_UNPARK, 1, 0, 0, words + 4);
    if (n == 4) suspend_lost |= words[ELLIS_PARK_REPLY_LOST];
    suspend_lost |= m == 4 ? words[4 + ELLIS_PARK_REPLY_LOST] : 0xffffffffu;
    suspend_watchdog_back(wdt, mode, length);
    words[8] = (unsigned)n, words[9] = (unsigned)m;
    return suspend_lost ? SUSPEND_LOST : n == 4 && m == 4 ? SUSPEND_DONE : SUSPEND_REFUSED;
  }
  // The SSPM's commands alone are no sleep: nothing would park the cores.
  if (op == 3 && suspend_cores > 1 && val == SUSPEND_SSPM) return SUSPEND_REFUSED;
  if (op == 3 && val == SUSPEND_SSPM) {
    words[0] = suspend_sspm(io, SSPM_SPM_SUSPEND);
    words[1] = suspend_sspm(io, SSPM_SPM_RESUME);
    return SUSPEND_DONE;
  }
  if (op == 3 && val >= 1 && val <= SUSPEND_MAX_S && (arg & ~(SUSPEND_BY_DEADLINES | 0xffu)) == 0 &&
      (arg & 0xff) <= SUSPEND_HOW_MAX)
    return suspend_sleep(io, val, arg & 0xff, arg & SUSPEND_BY_DEADLINES, words);
  return SUSPEND_REFUSED;
}
