// The Ellis kernel extension's power operations (the AArch64 handset kernel
// only): read-only questions to the secure monitor, and MediaTek's SPM system
// suspend, the CPU powered down and resumed. Behind the same root capability as the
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
// makes 0x22a(8, 1, 30), 0x220(flags, flags1, timer, resources), PSCI
// CPU_SUSPEND with its "suspend" idle state (mtk_enter_idle_state(7),
// arm_cpuidle_suspend), then 0x22a(8, 0). (With SPM_FLAG_DIS_CPU_PDN it makes
// MediaTek's LEGACY_SLEEP, 0x225, instead, which keeps the CPU powered: on
// the XT2163DL's monitor that call returns at once, without a sleep.) As a
// 64-bit caller VioletOS uses MediaTek's SMC64 IDs (bit 30), as for the
// Wi-Fi calls.
#ifndef ELLIS_POWER_H
#define ELLIS_POWER_H

enum {
    ELLIS_POWER_QUERY = 0x4d5, // (query 0..ELLIS_POWER_QUERIES-1): the monitor's four reply words
    ELLIS_POWER_FIRMWARE,      // (index 0-4): which SPM firmware image the monitor runs
    ELLIS_POWER_SLEEP,         // (seconds 1..ELLIS_SLEEP_MAX_S[, how]): SPM system suspend; replies below
    ELLIS_POWER_SPM_START,     // (step 0 or 1): start the SPM's resident firmware, as Linux's mtk_spmfw_init
    ELLIS_POWER_PARK,          // (0): every other core powered off (PSCI CPU_OFF) for a sleep; replies below
    ELLIS_POWER_UNPARK,        // (0): the parked cores back (PSCI CPU_ON into their saved state)
};
// The PSCI calls of a park and an unpark (power_invoke.h): each other core
// makes CPU_OFF itself, the caller asks AFFINITY_INFO(core, 0) until it
// answers OFF and later makes CPU_ON(core, the kernel's resume entry, the
// core's saved state). No caller supplies any of their arguments.
#define ELLIS_PSCI_CPU_OFF 0x84000002u
#define ELLIS_PSCI_CPU_ON 0xc4000003u
#define ELLIS_PSCI_AFFINITY_INFO 0xc4000004u
// MediaTek MT6765 CPU hotplug SiP calls (drivers/misc/mediatek/base/power/
// cpuhotplug/mtk_cpuhp_private.h): ATF's PSCI CPU_OFF leaves a core in WFI;
// the boot core powers down each dead core (and an emptied cluster) with these
// after AFFINITY_INFO reports OFF, so a later PSCI CPU_ON resets it cleanly.
#define ELLIS_SIP_POWER_DOWN_CLUSTER 0xc2000210u
#define ELLIS_SIP_POWER_DOWN_CORE 0xc2000212u
// A park's and an unpark's four reply words: the cores (a bit each) parked
// now, those that did not park because they were waiting for the kernel
// (they run on) or did not answer (CPU_OFF refused, no OFF within a
// second), and those an unpark did not get back.
enum { ELLIS_PARK_REPLY_PARKED, ELLIS_PARK_REPLY_BUSY, ELLIS_PARK_REPLY_STUCK, ELLIS_PARK_REPLY_LOST };
#define ELLIS_SIP(n) (0xc2000000u | (n))
enum {
    ELLIS_POWER_QUERIES = 9,
    // The SPM's wake timer counts at 32768 Hz. An hour bounds a request.
    ELLIS_SLEEP_MAX_S = 3600,
    ELLIS_SPM_FIRMWARES = 5,
    ELLIS_POWER_CALLS = 4,
    // The call the CPU powers down in (PSCI CPU_SUSPEND or SYSTEM_SUSPEND).
    ELLIS_SLEEP_CALL = 2,
};
// The factory kernel's suspend flags (spm_go_to_sleep: 0x80098; the CPU is
// powered down, SPM_FLAG_DIS_CPU_PDN clear), plus SPM_FLAG_DIS_INFRA_PDN (1<<1)
// and SPM_FLAG_DIS_VPROC_VSRAM_DVS (1<<9): VioletOS does not suspend/restore
// INFRA peripherals (USB, I2C, Audio) or run Linux's SPM VPROC/VSRAM DVS
// handshake, so powering INFRA down under live peripherals wedged ~1 in 10
// sleeps. All 8 CPUs, both clusters, and DDRPHY self-refresh still power down.
#define ELLIS_PCM_FLAGS 0x0008029au
// The flags Linux's mtk_spmfw_init starts the SPM's firmware with when
// Vcore DVFS is off (spm_dvfs_flag_init: SPM_FLAG_RUN_COMMON_SCENARIO,
// SPM_FLAG_DIS_VCORE_DVS, SPM_FLAG_DIS_VCORE_DFS): the firmware runs, the
// Vcore voltage and the DRAM's rate stay as LK left them.
#define ELLIS_SPM_RUN_FLAGS 0x00000418u
// The factory tree's "suspend" idle state (arm,psci-suspend-param): a power
// down of the cluster, MediaTek's state 5 (system suspend through the SPM).
#define ELLIS_SUSPEND_STATE 0x01010005u
#define ELLIS_CORE_DOWN_STATE 0x00010001u
#define ELLIS_PSCI_CPU_SUSPEND 0xc4000001u
#define ELLIS_PSCI_SYSTEM_SUSPEND 0xc400000eu
// The SPM's interrupt ("mediatek,sleep", SPI 181 in the factory tree): the
// only shared interrupt the kernel leaves enabled while asleep.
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
static inline unsigned ellis_power_calls(unsigned label, unsigned length, unsigned a, unsigned b,
                                         struct ellis_call c[ELLIS_POWER_CALLS])
{
    for (unsigned i = 0; i < ELLIS_POWER_CALLS; ++i) c[i] = (struct ellis_call){0, {0, 0, 0, 0}};
    if (length != 1 && !(label == ELLIS_POWER_SLEEP && length == 2)) return 0;
    if (length == 1) b = 0;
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
    if (label == ELLIS_POWER_SPM_START) {
        // The factory kernel's mtk_spmfw_init (an export its Vcore DVFS
        // module calls at boot; it skips both when SPM+0x13c is already
        // set): MTK_SIP_KERNEL_SPM_VCOREFS_ARGS (0x226) with command 0 (the
        // firmware's set-up: spm_dvfsfw_init), then command 1 with the run
        // flags (spm_go_to_vcorefs: the SPM's PCM kicked to run). Without it
        // the PCM is not running, and a suspend has nothing to power the SoC
        // down or wake it (services/power/README.md).
        if (a > 1) return 0;
        c[0] = (struct ellis_call){ELLIS_SIP(0x226), {a, a ? ELLIS_SPM_RUN_FLAGS : 0, 0, 0}};
        return 1;
    }
    if (label == ELLIS_POWER_SLEEP) {
        // (seconds, how): how 0 is the factory kernel's CPU_SUSPEND of its
        // suspend state, 1 PSCI SYSTEM_SUSPEND, 2 below. The CPU loses its state and
        // comes back at the kernel's resume entry (power_invoke.h).
        // how 2: the core alone powered down (the factory tree's MCDI_CPU
        // state), woken by the kernel's own timer after a few milliseconds,
        // no SPM sleep: a test of the resume path by itself.
        // how 3 and 4: as 0, but the resume path resets the SoC at its
        // EL2 entry (3) or just before its return to EL1 (4): bring-up of
        // the resume path, told apart by when the phone comes back.
        if (a < 1 || a > ELLIS_SLEEP_MAX_S || b > 4) return 0;
        c[0] = (struct ellis_call){ELLIS_SIP(0x22a), {8, 1, 30, 0}};                    // PCM watchdog: timer + 30 s
        c[1] = b == 2 ? ellis_power_query_calls[7]                                     // (only the firmware status)
                      : (struct ellis_call){ELLIS_SIP(0x220), {ELLIS_PCM_FLAGS, 0, a << 15, 0}}; // suspend arguments
        c[2] = b == 1   ? (struct ellis_call){ELLIS_PSCI_SYSTEM_SUSPEND, {0, 0, 0, 0}}
               : b == 2 ? (struct ellis_call){ELLIS_PSCI_CPU_SUSPEND, {ELLIS_CORE_DOWN_STATE, 0, 0, 0}}
                        : (struct ellis_call){ELLIS_PSCI_CPU_SUSPEND, {ELLIS_SUSPEND_STATE, 0, 0, 0}};
        c[3] = (struct ellis_call){ELLIS_SIP(0x22a), {8, 0, 0, 0}};                    // PCM watchdog off
        return ELLIS_POWER_CALLS;
    }
    return 0;
}

// A sleep's four reply words.
enum {
    ELLIS_SLEEP_REPLY_ARGS,    // the suspend-arguments call's x0
    ELLIS_SLEEP_REPLY_SLEEP,   // the PSCI call's x0 if it returned (it did not power down), 0 after a resume, or ELLIS_SMC_UNKNOWN when it was not made
    ELLIS_SLEEP_REPLY_PENDING, // ICC_HPPIR1_EL1 (the pending interrupt ID) before the sleep call, and after it above bit 16
    ELLIS_SLEEP_REPLY_FAILED,  // bit i: call i answered SMC_UNK (all ones); bit 8: the sleep was skipped; bit 9: resumed; bit 10: the counter went back
};
#define ELLIS_SMC_UNKNOWN 0xffffffffu
#endif
