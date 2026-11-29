// The Ellis kernel extension's power operations (the AArch64 handset kernel
// only): read-only questions to the secure monitor, and MediaTek's SPM system
// sleep with the CPU left powered. Behind the same root capability as the
// Wi-Fi operations (table.h). Like table.h, every monitor call is fixed here:
// a caller picks a query by number, an SPM firmware by number, or a sleep's
// length in seconds; no other value it supplies reaches the monitor.
// Shared by the kernel (kernel/sel4/aarch64/power_invoke.h), the supervisor
// (system/supervisor/suspend.h) and the host test
// (targets/moto-g-pure/test_ellis_smc.c). No dependencies.
//
// Where the calls come from: the factory kernel's SPM driver (Linux 4.19,
// drivers/misc/mediatek/base/power/spm/mt6765, read from the factory boot
// image's code; services/power/README.md, Suspend to RAM): spm_go_to_sleep
// makes 0x22a(8, 1, 30), 0x220(flags, flags1, timer, resources) and, when
// the flags keep the CPU powered (SPM_FLAG_DIS_CPU_PDN), 0x22a(2), 0x225 and
// 0x22a(3), then 0x22a(8, 0). As a 64-bit caller VioletOS uses MediaTek's
// SMC64 IDs (bit 30), as for the Wi-Fi calls.
#ifndef ELLIS_POWER_H
#define ELLIS_POWER_H

enum {
    ELLIS_POWER_QUERY = 0x4d5, // (query 0..ELLIS_POWER_QUERIES-1): the monitor's four reply words
    ELLIS_POWER_FIRMWARE,      // (index 0-4): which SPM firmware image the monitor runs
    ELLIS_POWER_SLEEP,         // (seconds 1..ELLIS_SLEEP_MAX_S): SPM system sleep; replies below
};
#define ELLIS_SIP(n) (0xc2000000u | (n))
enum {
    ELLIS_POWER_QUERIES = 9,
    // The SPM's wake timer counts at 32768 Hz. An hour bounds a request.
    ELLIS_SLEEP_MAX_S = 3600,
    ELLIS_SPM_FIRMWARES = 5,
    ELLIS_POWER_CALLS = 6,
    // The call the CPU sleeps in (LEGACY_SLEEP).
    ELLIS_SLEEP_CALL = 3,
};
// SPM_FLAG_DIS_CPU_PDN | the factory kernel's suspend flags (0x80098): the
// CPU is not powered down, so it comes back from the monitor call with its
// state, and no resume entry point is needed.
#define ELLIS_PCM_FLAGS 0x00080099u
// The SPM's interrupt ("mediatek,sleep", SPI 181 in the factory tree): the
// only interrupt the kernel leaves enabled while asleep, so the CPU leaves
// WFI only when the SPM has woken the system.
#define ELLIS_SPM_INTID (32u + 181u)

struct ellis_call { unsigned fid, x[4]; };

// The questions: none changes anything in the monitor.
static const struct ellis_call ellis_power_query_calls[ELLIS_POWER_QUERIES] = {
    {0x84000000u, {0, 0, 0, 0}},           // 0 PSCI_VERSION
    {0x8400000au, {0xc4000001u, 0, 0, 0}}, // 1 PSCI_FEATURES(CPU_SUSPEND, SMC64)
    {0x8400000au, {0xc400000eu, 0, 0, 0}}, // 2 PSCI_FEATURES(SYSTEM_SUSPEND, SMC64)
    {0x8400000au, {0x8400000bu, 0, 0, 0}}, // 3 PSCI_FEATURES(CPU_FREEZE)
    {0x8400000au, {0xc400000cu, 0, 0, 0}}, // 4 PSCI_FEATURES(CPU_DEFAULT_SUSPEND, SMC64)
    {0x8400000au, {0xc4000003u, 0, 0, 0}}, // 5 PSCI_FEATURES(CPU_ON, SMC64): a control
    {0x80000000u, {0, 0, 0, 0}},           // 6 SMCCC_VERSION
    {ELLIS_SIP(0x221), {0, 0, 0, 0}},      // 7 SPM firmware status (spm_load_firmware_status)
    {ELLIS_SIP(0x22b), {17, 12, 0, 0}},    // 8 the SPM's suspend wake sources (spm_get_sleep_wakesrc)
};

// The monitor calls an operation makes, in order, into c[]; how many (0 if
// the request is not permitted, and then the kernel makes none).
static inline unsigned ellis_power_calls(unsigned label, unsigned length, unsigned a,
                                         struct ellis_call c[ELLIS_POWER_CALLS])
{
    for (unsigned i = 0; i < ELLIS_POWER_CALLS; ++i) c[i] = (struct ellis_call){0, {0, 0, 0, 0}};
    if (length != 1) return 0;
    if (label == ELLIS_POWER_QUERY) {
        if (a >= ELLIS_POWER_QUERIES) return 0;
        c[0] = ellis_power_query_calls[a];
        return 1;
    }
    if (label == ELLIS_POWER_FIRMWARE) {
        // SPM_ARGS_SPMFW_IDX: the image for the DRAM type and rate (mtk_spm_init).
        if (a >= ELLIS_SPM_FIRMWARES) return 0;
        c[0] = (struct ellis_call){ELLIS_SIP(0x22a), {0, a, 0, 0}};
        return 1;
    }
    if (label == ELLIS_POWER_SLEEP) {
        if (a < 1 || a > ELLIS_SLEEP_MAX_S) return 0;
        c[0] = (struct ellis_call){ELLIS_SIP(0x22a), {8, 1, 30, 0}};                    // PCM watchdog: timer + 30 s
        c[1] = (struct ellis_call){ELLIS_SIP(0x220), {ELLIS_PCM_FLAGS, 0, a << 15, 0}}; // suspend arguments
        c[2] = (struct ellis_call){ELLIS_SIP(0x22a), {2, 0, 0, 0}};                    // SPM_ARGS_SUSPEND
        c[3] = (struct ellis_call){ELLIS_SIP(0x225), {0, 0, 0, 0}};                    // LEGACY_SLEEP: WFI in the monitor
        c[4] = (struct ellis_call){ELLIS_SIP(0x22a), {3, 0, 0, 0}};                    // SPM_ARGS_SUSPEND_FINISH
        c[5] = (struct ellis_call){ELLIS_SIP(0x22a), {8, 0, 0, 0}};                    // PCM watchdog off
        return ELLIS_POWER_CALLS;
    }
    return 0;
}

// A sleep's four reply words.
enum {
    ELLIS_SLEEP_REPLY_ARGS,    // the suspend-arguments call's x0
    ELLIS_SLEEP_REPLY_SLEEP,   // LEGACY_SLEEP's x0, or ELLIS_SMC_UNKNOWN when it was not made
    ELLIS_SLEEP_REPLY_PENDING, // GICD_ISPENDR's word for the SPM's interrupt, read on return
    ELLIS_SLEEP_REPLY_FAILED,  // bit i: call i answered SMC_UNK (all ones); bit 8: the sleep was skipped
};
#define ELLIS_SMC_UNKNOWN 0xffffffffu
#endif
