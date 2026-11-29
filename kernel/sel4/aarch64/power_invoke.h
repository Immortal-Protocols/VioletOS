// The Ellis kernel extension's power operations, the kernel's half (the
// AArch64 kernels; reached from ellis-wifi.patch's dispatch for labels from
// ELLIS_POWER_QUERY). wifi/power.h fixes the monitor calls; this file makes
// them. A sleep is made with the kernel's interrupts as the factory kernel
// leaves them for its suspend (mtk_spm_irq_backup): every interrupt disabled
// at the GIC but the SPM's, and both generic timers masked, so the CPU waits
// in the monitor's WFI until the SPM has woken the system; then everything is
// put back as it was. The CPU is not powered down (ELLIS_PCM_FLAGS), so it
// returns from the monitor call with its state.
//
// The host test (targets/moto-g-pure/test_ellis_smc.c) compiles this file
// against a model of the GIC, the timers and the monitor.
#ifndef ELLIS_POWER_H
#include "power.h" // the kernel tree puts both in ellis_wifi/
#endif

extern void moto_power_smc(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]);
#ifdef CONFIG_ELLIS_WIFI_FIXTURE
// QEMU: no MediaTek monitor. Every call answers SMC_UNK, so no sleep is made.
void moto_power_smc(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4])
{
    (void)fid; (void)x1; (void)x2; (void)x3; (void)x4;
    for (unsigned i = 0; i < 4; ++i) out[i] = ELLIS_SMC_UNKNOWN;
}
#endif

#ifndef ELLIS_TIMER_CONTROLS
// CNTV_CTL_EL0 (the kernel's tick) and CNTP_CTL_EL0 (the supervisor's
// timekeeper): bit 1 is IMASK.
static inline void ellis_timers_read(uint64_t t[2])
{
    __asm__ volatile("mrs %0, cntv_ctl_el0" : "=r"(t[0]));
    __asm__ volatile("mrs %0, cntp_ctl_el0" : "=r"(t[1]));
}
static inline void ellis_timers_write(const uint64_t t[2])
{
    __asm__ volatile("msr cntv_ctl_el0, %0" :: "r"(t[0]));
    __asm__ volatile("msr cntp_ctl_el0, %0" :: "r"(t[1]));
    __asm__ volatile("isb" ::: "memory");
}
#endif

enum { ELLIS_GIC_WORDS = 32 };

static inline void ellis_gic_settle(void)
{
    // GICD_CTLR.RWP: the distributor has taken the enable changes.
    for (unsigned i = 0; i < 100000 && (gic_dist->ctlr & (1u << 31)); ++i) {
    }
    __asm__ volatile("dsb sy" ::: "memory");
}

static void ellis_sleep(const struct ellis_call c[ELLIS_POWER_CALLS], unsigned reply[4])
{
    uint64_t timers[2], masked[2];
    uint32_t spis[ELLIS_GIC_WORDS] = {0}, private_irqs;
    unsigned words = (gic_dist->typer & 0x1f) + 1, out[4];
    if (words > ELLIS_GIC_WORDS) words = ELLIS_GIC_WORDS;
    volatile struct gic_rdist_sgi_ppi_map *own = gic_rdist_sgi_ppi_map[0];

    ellis_timers_read(timers);
    masked[0] = timers[0] | 2;
    masked[1] = timers[1] | 2;
    ellis_timers_write(masked);
    private_irqs = own->isenabler0;
    own->icenabler0 = 0xffffffffu;
    for (unsigned w = 1; w < words; ++w) {
        spis[w] = gic_dist->isenablern[w];
        gic_dist->icenablern[w] = 0xffffffffu;
    }
    gic_dist->isenablern[ELLIS_SPM_INTID / 32] = 1u << (ELLIS_SPM_INTID % 32);
    ellis_gic_settle();

    reply[ELLIS_SLEEP_REPLY_ARGS] = reply[ELLIS_SLEEP_REPLY_SLEEP] = ELLIS_SMC_UNKNOWN;
    reply[ELLIS_SLEEP_REPLY_FAILED] = 0;
    for (unsigned i = 0; i < ELLIS_POWER_CALLS; ++i) {
        // Without the watchdog and the arguments the monitor accepted, no
        // sleep (and no finish): straight to the watchdog's off.
        if ((i == ELLIS_SLEEP_CALL || i == ELLIS_SLEEP_CALL + 1) && (reply[ELLIS_SLEEP_REPLY_FAILED] & 7)) {
            reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << 8;
            continue;
        }
        moto_power_smc(c[i].fid, c[i].x[0], c[i].x[1], c[i].x[2], c[i].x[3], out);
        if (out[0] == ELLIS_SMC_UNKNOWN) reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << i;
        if (i == 1) reply[ELLIS_SLEEP_REPLY_ARGS] = out[0];
        if (i == ELLIS_SLEEP_CALL) reply[ELLIS_SLEEP_REPLY_SLEEP] = out[0];
    }

    reply[ELLIS_SLEEP_REPLY_PENDING] = gic_dist->ispendrn[ELLIS_SPM_INTID / 32];
    gic_dist->icenablern[ELLIS_SPM_INTID / 32] = 1u << (ELLIS_SPM_INTID % 32);
    ellis_gic_settle();
    for (unsigned w = 1; w < words; ++w)
        gic_dist->isenablern[w] = spis[w];
    own->isenabler0 = private_irqs;
    ellis_gic_settle();
    ellis_timers_write(timers);
}

static exception_t ellisPowerInvocation(word_t label, word_t length, bool_t call)
{
    tcb_t *thread = NODE_STATE(ksCurThread);
    unsigned a = getSyscallArg(0, NULL), reply[4] = {0, 0, 0, 0};
    struct ellis_call c[ELLIS_POWER_CALLS];
    if (!call || !ellis_power_calls(label, length, a, c)) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
    if (label == ELLIS_POWER_SLEEP) {
        ellis_sleep(c, reply);
    } else {
        moto_power_smc(c[0].fid, c[0].x[0], c[0].x[1], c[0].x[2], c[0].x[3], reply);
    }
    setRegister(thread, badgeRegister, 0);
    for (unsigned i = 0; i < 4; ++i) setRegister(thread, msgRegisters[i], reply[i]);
    setRegister(thread, msgInfoRegister, wordFromMessageInfo(seL4_MessageInfo_new(0, 0, 0, 4)));
    setThreadState(thread, ThreadState_Running);
    return EXCEPTION_NONE;
}
