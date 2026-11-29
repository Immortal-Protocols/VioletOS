// Suspend to RAM on the handset: the supervisor's half (supervisor.c includes
// this on the AArch64 handset only). Power asks; the supervisor holds the
// kernel capability, so it makes the kernel's power operations
// (platform/sel4/board/wifi/power.h) and keeps its own bookkeeping straight
// across a sleep:
//  - TOPRGU, the SoC watchdog (LK leaves it on; Touch kicks it). For a sleep
//    it can cover (up to SUSPEND_WATCHDOG_S) it is set to 31 s and on, so a
//    sleep that does not come back resets the phone; for a longer one it is
//    off while asleep (the SPM's own watchdog, timer + 30 s, still runs).
//    Afterwards it is put back as it was and kicked.
//  - The power key's wake: the PMIC's interrupt line is EINT 144 (the
//    factory tree's main_pmic, level high). While asleep it is unmasked at
//    the EINT controller, so the SPM sees the event and wakes the SoC (Power
//    enables the PMIC's power key interrupt itself, targets/moto-g-pure/
//    suspend.rs); afterwards it is acknowledged and masked again. Only that
//    line's bit is written, through the set and clear registers.
//  - The stall checks: a lane or Runtime busy since before the sleep is not
//    counted as stalled for the time the system slept (suspend_since).
// The includer provides ellis_smc(), ticks64(), ticks_per_ms and maps TOPRGU
// at SUSPEND_TOPRGU. Host-tested in system/supervisor/tests/suspend_test.c.
#include "../../platform/sel4/board/wifi/power.h"

enum {
  SUSPEND_PLATFORM = 0x4072,  // Power's requests (badge POWER on the life endpoint)
  SUSPEND_FIRMWARE = 0x100,   // EXECUTE 0x100|index: which SPM firmware image
  SUSPEND_WATCHDOG_S = 25,
  WDT_MODE = 0, WDT_LENGTH = 1, WDT_RESTART = 2,
  WDT_MODE_KEY = 0x22000000u, WDT_LENGTH_KEY = 0x8u, WDT_RESTART_KEY = 0x1971u,
  WDT_ENABLE = 1u, WDT_IRQ_ONLY = 1u << 3,
};
// The EINT controller (mtk-eint.c's register map), one bit per line in each
// 32-line word.
enum {
  EINT_PMIC = 144,
  EINT_ACK = 0x040, EINT_MASK_SET = 0x0c0, EINT_MASK_CLR = 0x100, EINT_SENS_SET = 0x180,
  EINT_POL_SET = 0x340, EINT_DOM_EN = 0x400,
};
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
  __asm__ volatile("dsb sy" ::: "memory");
}
// The watchdog's length: 31 s in its 1/64 s units (bits 15:5).
#define WDT_LENGTH_31S ((31u * 64u) << 5 | WDT_LENGTH_KEY)

// When the last sleep ended (ticks), for the stall checks; 0: none yet.
static unsigned suspend_resumed;
static unsigned suspend_count;

// A busy-since stamp as the stall checks should see it: never earlier than
// the end of the last sleep.
static unsigned suspend_since(unsigned since) {
  if (!since || !suspend_resumed) return since;
  return (int)(since - suspend_resumed) < 0 ? suspend_resumed : since;
}

// One sleep of `seconds`: words[0-3] the kernel's reply (power.h
// ELLIS_SLEEP_REPLY_*), [4] milliseconds the counter advanced, [5] and [6]
// the watchdog's mode and length before, [7] the kernel's reply length (or
// -1 refused), [8] what the watchdog was set to while asleep (1 on at 31 s,
// 2 off, 0 left alone), [9] the number of sleeps so far.
static unsigned suspend_sleep(volatile unsigned *wdt, volatile unsigned *eint, unsigned seconds, unsigned how,
                              unsigned words[10]) {
  unsigned mode = wdt[WDT_MODE], length = wdt[WDT_LENGTH], armed = 0;
  words[5] = mode, words[6] = length;
  if (seconds <= SUSPEND_WATCHDOG_S) {
    // On with a reset (not only an interrupt), 31 s from now.
    wdt[WDT_LENGTH] = WDT_LENGTH_31S;
    wdt[WDT_MODE] = WDT_MODE_KEY | ((mode | WDT_ENABLE) & ~WDT_IRQ_ONLY & 0x00ffffffu);
    wdt[WDT_RESTART] = WDT_RESTART_KEY;
    armed = 1;
  } else if (mode & WDT_ENABLE) {
    wdt[WDT_MODE] = WDT_MODE_KEY | (mode & ~WDT_ENABLE & 0x00ffffffu);
    armed = 2;
  }
  suspend_eint(eint, true);
  __asm__ volatile("dsb sy" ::: "memory");
  unsigned long long before = ticks64();
  int n = how ? ellis_smc(ELLIS_POWER_SLEEP, 2, seconds, how, words) : ellis_smc(ELLIS_POWER_SLEEP, 1, seconds, 0, words);
  unsigned long long after = ticks64();
  suspend_eint(eint, false);
  if (n != 4) words[0] = words[1] = words[2] = words[3] = ELLIS_SMC_UNKNOWN;
  wdt[WDT_LENGTH] = (length & 0xffe0u) | WDT_LENGTH_KEY;
  wdt[WDT_MODE] = WDT_MODE_KEY | (mode & 0x00ffffffu);
  wdt[WDT_RESTART] = WDT_RESTART_KEY;
  __asm__ volatile("dsb sy" ::: "memory");
  suspend_resumed = (unsigned)after;
  if (!suspend_resumed) suspend_resumed = 1;
  words[4] = (unsigned)((after - before) / (ticks_per_ms ? ticks_per_ms : 1));
  words[7] = (unsigned)n;
  words[8] = armed;
  words[9] = ++suspend_count;
  return n == 4 ? 0 : 1;
}

// Power's request (op GET or EXECUTE, val, arg): 0 done, 1 refused; words[] as
// above for a sleep (arg 1: PSCI SYSTEM_SUSPEND instead of CPU_SUSPEND),
// the monitor's four reply words for a query or a firmware choice.
static unsigned suspend_request(volatile unsigned *wdt, volatile unsigned *eint, unsigned op, unsigned val,
                                unsigned arg, unsigned words[10]) {
  for (unsigned i = 0; i < 10; ++i) words[i] = 0;
  if (op == 2 /* GET */ && val < ELLIS_POWER_QUERIES)
    return ellis_smc(ELLIS_POWER_QUERY, 1, val, 0, words) == 4 ? 0 : 1;
  // The EINT controller's word k (GET 0x200|k): status, mask, sensitivity,
  // polarity, domain (bring-up of the power key's wake).
  if (op == 2 && eint && val >= 0x200 && val < 0x208) {
    unsigned k = val - 0x200;
    words[0] = eint[k], words[1] = eint[(0x080 + 4 * k) / 4], words[2] = eint[(0x140 + 4 * k) / 4];
    words[3] = eint[(0x300 + 4 * k) / 4], words[4] = eint[(EINT_DOM_EN + 4 * k) / 4];
    return 0;
  }
  // The watchdog's registers (GET 0x300): mode, length, status (why the
  // last reset), interval, and the two that keep their value across a reset.
  if (op == 2 && val == 0x300) {
    static const unsigned at[6] = {0x00, 0x04, 0x0c, 0x10, 0x20, 0x24};
    for (unsigned i = 0; i < 6; ++i) words[i] = wdt[at[i] / 4];
    return 0;
  }
  if (op == 3 /* EXECUTE */ && val >= SUSPEND_FIRMWARE && val < SUSPEND_FIRMWARE + ELLIS_SPM_FIRMWARES)
    return ellis_smc(ELLIS_POWER_FIRMWARE, 1, val - SUSPEND_FIRMWARE, 0, words) == 4 ? 0 : 1;
  if (op == 3 && val >= 1 && val <= ELLIS_SLEEP_MAX_S)
    return suspend_sleep(wdt, eint, val, arg & 7, words);
  return 1;
}
