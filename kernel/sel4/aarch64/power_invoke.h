// The Ellis kernel extension's power operations, the kernel's half (the
// AArch64 kernels; reached from ellis-wifi.patch's dispatch for labels from
// ELLIS_POWER_QUERY). wifi/power.h fixes the monitor calls; this file makes
// them.
//
// A sleep is the factory kernel's suspend: the SPM's arguments, then PSCI
// CPU_SUSPEND of the cluster with MediaTek's suspend state, from which the
// CPU comes back at a resume entry with its state lost. Around it:
//  - the interrupts as the factory kernel leaves them for its suspend
//    (mtk_spm_irq_backup): every one disabled at the GIC but the SPM's, and
//    both generic timers masked; the distributor's and this core's
//    redistributor's configuration saved, and all of it put back after;
//  - the CPU's state (monitor.S moto_power_suspend): the callee-saved
//    registers, the stack, EL1's system registers, the GIC CPU interface's
//    and the FP/SIMD registers (a thread's may be live in them), cleaned to
//    memory. The monitor resumes the core at EL2 with its MMU off;
//    moto_power_resume sets EL2 up as the loader does for a core (HCR_EL2,
//    the timers, the GIC's system registers for EL1) and, from EL2, EL1's
//    MMU with the kernel's own tables (a core entered at EL1 with its MMU off
//    does not run there on this phone: targets/moto-g-pure/README.md, SMP),
//    then returns to EL1 at the kernel's virtual address, restores the rest
//    and returns from moto_power_suspend.
// One core only: the GIC state saved is the calling core's redistributor
// and every shared interrupt is disabled while asleep, so a kernel built for
// more than one core (CONFIG_MAX_NUM_NODES > 1) refuses a sleep until it
// parks the others first.
//
// The host test (targets/moto-g-pure/test_ellis_smc.c) compiles this file
// against a model of the GIC, the timers and the monitor.
#ifndef ELLIS_POWER_H
#include "power.h" // the kernel tree puts both in ellis_wifi/
#endif

extern void moto_power_smc(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4]);
// The CPU's state into ctx (ELLIS_CTX_WORDS words, at physical ctx_pa),
// then the PSCI call: CPU_SUSPEND(state, entry, ctx_pa) or
// SYSTEM_SUSPEND(entry, ctx_pa). PSCI's answer if it returned; 0 after a
// resume (ctx[ELLIS_CTX_RESUMED] is then 1).
extern unsigned long moto_power_suspend(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa,
                                        uint64_t entry_pa);
extern char moto_power_resume[], moto_power_resume_el1[];
// The context's layout, as monitor.S uses it (words).
enum {
    ELLIS_CTX_RESUMED = 35,
    ELLIS_CTX_RESUME_VA = 36,
    ELLIS_CTX_SELF_VA = 37,
    ELLIS_CTX_CRUMBS_VA = 38,
    ELLIS_CTX_RESET_AT = 39,
    ELLIS_CTX_WORDS = 104,
};
#ifdef CONFIG_ELLIS_WIFI_FIXTURE
// QEMU: no MediaTek monitor. Every call answers SMC_UNK, so no sleep is made.
void moto_power_smc(unsigned fid, unsigned x1, unsigned x2, unsigned x3, unsigned x4, unsigned out[4])
{
    (void)fid; (void)x1; (void)x2; (void)x3; (void)x4;
    for (unsigned i = 0; i < 4; ++i) out[i] = ELLIS_SMC_UNKNOWN;
}
unsigned long moto_power_suspend(unsigned fid, unsigned state, uint64_t *ctx, uint64_t ctx_pa, uint64_t entry_pa)
{
    (void)fid; (void)state; (void)ctx; (void)ctx_pa; (void)entry_pa;
    return ELLIS_SMC_UNKNOWN;
}
char moto_power_resume[1], moto_power_resume_el1[1];
#endif

#ifndef ELLIS_TIMER_CONTROLS
// CNTV (the kernel's tick) and CNTP (the supervisor's timekeeper): control
// (bit 1 IMASK) and compare value, which a power-down loses.
static inline void ellis_timers_read(uint64_t t[4])
{
    __asm__ volatile("mrs %0, cntv_ctl_el0" : "=r"(t[0]));
    __asm__ volatile("mrs %0, cntp_ctl_el0" : "=r"(t[1]));
    __asm__ volatile("mrs %0, cntv_cval_el0" : "=r"(t[2]));
    __asm__ volatile("mrs %0, cntp_cval_el0" : "=r"(t[3]));
}
static inline void ellis_timers_write(const uint64_t t[4])
{
    __asm__ volatile("msr cntv_cval_el0, %0" :: "r"(t[2]));
    __asm__ volatile("msr cntp_cval_el0, %0" :: "r"(t[3]));
    __asm__ volatile("msr cntv_ctl_el0, %0" :: "r"(t[0]));
    __asm__ volatile("msr cntp_ctl_el0, %0" :: "r"(t[1]));
    __asm__ volatile("isb" ::: "memory");
}
static inline uint64_t ellis_counter(void)
{
    uint64_t v;
    __asm__ volatile("isb\n mrs %0, cntvct_el0" : "=r"(v));
    return v;
}
// ICC_HPPIR1_EL1: the highest-priority interrupt pending at this CPU (1023: none).
static inline unsigned ellis_pending_irq(void)
{
    uint64_t v;
    __asm__ volatile("mrs %0, S3_0_C12_C12_2" : "=r"(v));
    return (unsigned)v & 0xffffff;
}
static inline uint64_t ellis_kernel_pa(const void *p)
{
    return addrFromKPPtr(p);
}
#endif

#ifndef ELLIS_PTR
#define ELLIS_PTR(p) ((uint64_t)(word_t)(p))
#endif

enum { ELLIS_GIC_WORDS = 32 };

static inline void ellis_gic_settle(void)
{
    // GICD_CTLR.RWP: the distributor has taken the changes.
    for (unsigned i = 0; i < 100000 && (gic_dist->ctlr & (1u << 31)); ++i) {
    }
    __asm__ volatile("dsb sy" ::: "memory");
}

// What a power-down may lose of the GIC: the distributor's configuration
// of every shared interrupt and this core's redistributor's of its own.
struct ellis_gic_saved {
    uint32_t ctlr, group[ELLIS_GIC_WORDS], enable[ELLIS_GIC_WORDS], config[2 * ELLIS_GIC_WORDS],
        priority[8 * ELLIS_GIC_WORDS];
    uint64_t route[32 * ELLIS_GIC_WORDS];
    uint32_t r_group, r_enable, r_config[2], r_priority[8];
};
static struct ellis_gic_saved ellis_gic;
static uint64_t ellis_ctx[ELLIS_CTX_WORDS] __attribute__((aligned(64)));

static void ellis_gic_save(unsigned words)
{
    volatile struct gic_rdist_sgi_ppi_map *own = gic_rdist_sgi_ppi_map[CURRENT_CPU_INDEX()];
    ellis_gic.ctlr = gic_dist->ctlr;
    for (unsigned w = 1; w < words; ++w) {
        ellis_gic.group[w] = gic_dist->igrouprn[w];
        ellis_gic.enable[w] = gic_dist->isenablern[w];
        for (unsigned k = 0; k < 2; ++k) ellis_gic.config[2 * w + k] = gic_dist->icfgrn[2 * w + k];
        for (unsigned k = 0; k < 8; ++k) ellis_gic.priority[8 * w + k] = gic_dist->ipriorityrn[8 * w + k];
        for (unsigned k = 0; k < 32; ++k) ellis_gic.route[32 * w + k - 32] = gic_dist->iroutern[32 * w + k - 32];
    }
    ellis_gic.r_group = own->igroupr0;
    ellis_gic.r_enable = own->isenabler0;
    ellis_gic.r_config[0] = own->icfgr0;
    ellis_gic.r_config[1] = own->icfgr1;
    for (unsigned k = 0; k < 8; ++k) ellis_gic.r_priority[k] = own->ipriorityrn[k];
}

// Everything back, the enables last.
static void ellis_gic_restore(unsigned words)
{
    volatile struct gic_rdist_sgi_ppi_map *own = gic_rdist_sgi_ppi_map[CURRENT_CPU_INDEX()];
    own->icenabler0 = 0xffffffffu;
    for (unsigned w = 1; w < words; ++w) gic_dist->icenablern[w] = 0xffffffffu;
    ellis_gic_settle();
    if (gic_dist->ctlr != ellis_gic.ctlr) {
        gic_dist->ctlr = ellis_gic.ctlr;
        ellis_gic_settle();
    }
    for (unsigned w = 1; w < words; ++w) {
        gic_dist->igrouprn[w] = ellis_gic.group[w];
        for (unsigned k = 0; k < 2; ++k) gic_dist->icfgrn[2 * w + k] = ellis_gic.config[2 * w + k];
        for (unsigned k = 0; k < 8; ++k) gic_dist->ipriorityrn[8 * w + k] = ellis_gic.priority[8 * w + k];
        for (unsigned k = 0; k < 32; ++k) gic_dist->iroutern[32 * w + k - 32] = ellis_gic.route[32 * w + k - 32];
    }
    own->igroupr0 = ellis_gic.r_group;
    own->icfgr0 = ellis_gic.r_config[0];
    own->icfgr1 = ellis_gic.r_config[1];
    for (unsigned k = 0; k < 8; ++k) own->ipriorityrn[k] = ellis_gic.r_priority[k];
    ellis_gic_settle();
    for (unsigned w = 1; w < words; ++w) gic_dist->isenablern[w] = ellis_gic.enable[w];
    own->isenabler0 = ellis_gic.r_enable;
    ellis_gic_settle();
}

// Bring-up breadcrumbs at 0x43fffa00 (monitor.S moto_power_resume), kept
// across a watchdog reset: word 0 "SUSP", word 1 the step: 0x10 a sleep
// begun (before the monitor's SPM calls), 1 entering the monitor's
// CPU_SUSPEND, 2 the resume entry, 3 its eret to EL1, 4 back at EL1, 5
// returned here, 6 the sleep done (the SPM's watchdog off); word 4 where the
// resume path resets the SoC instead (bring-up: 2 its entry, 3 its eret);
// word 5 the sleeps this boot, the last one's number; word 6 the counter's
// low word at step 1.
static unsigned ellis_sleeps;
#ifndef ELLIS_CRUMBS
static void ellis_crumbs(unsigned step)
{
    volatile uint32_t *c = (volatile uint32_t *)paddr_to_pptr(0x43fffa00);
    ellis_ctx[ELLIS_CTX_CRUMBS_VA] = ELLIS_PTR(c);
    c[0] = 0x50535553u;
    c[1] = step;
    c[4] = (unsigned)ellis_ctx[ELLIS_CTX_RESET_AT];
    c[5] = ellis_sleeps;
    if (step == 1) c[6] = (uint32_t)ellis_counter();
    __asm__ volatile("dc civac, %0\n dsb sy" :: "r"(c) : "memory");
}
#endif

static void ellis_sleep(const struct ellis_call c[ELLIS_POWER_CALLS], unsigned how, unsigned reply[4])
{
    uint64_t timers[4], masked[4];
    unsigned words = (gic_dist->typer & 0x1f) + 1, out[4];
    if (words > ELLIS_GIC_WORDS - 1) words = ELLIS_GIC_WORDS - 1;
    volatile struct gic_rdist_sgi_ppi_map *own = gic_rdist_sgi_ppi_map[CURRENT_CPU_INDEX()];

    ellis_timers_read(timers);
    for (unsigned i = 0; i < 4; ++i) masked[i] = timers[i];
    masked[0] |= 2;
    masked[1] |= 2;
    ellis_timers_write(masked);
    ellis_gic_save(words);
    own->icenabler0 = 0xffffffffu;
    for (unsigned w = 1; w < words; ++w) gic_dist->icenablern[w] = 0xffffffffu;
    gic_dist->isenablern[ELLIS_SPM_INTID / 32] = 1u << (ELLIS_SPM_INTID % 32);
    if (c[2].x[0] == ELLIS_CORE_DOWN_STATE) {
        // The resume path's test: the kernel's tick (PPI 27) wakes the core
        // about 5 ms from now.
        uint64_t t[4];
        for (unsigned i = 0; i < 4; ++i) t[i] = masked[i];
        t[0] = 1;
        t[2] = ellis_counter() + 65000;
        ellis_timers_write(t);
        own->isenabler0 = 1u << 27;
    }
    ellis_gic_settle();

    ++ellis_sleeps;
    ellis_crumbs(0x10);
    reply[ELLIS_SLEEP_REPLY_ARGS] = reply[ELLIS_SLEEP_REPLY_SLEEP] = ELLIS_SMC_UNKNOWN;
    reply[ELLIS_SLEEP_REPLY_PENDING] = 0xffffffffu;
    reply[ELLIS_SLEEP_REPLY_FAILED] = 0;
    for (unsigned i = 0; i < ELLIS_POWER_CALLS; ++i) {
        // Without the watchdog and the arguments the monitor accepted, no
        // sleep: straight to the watchdog's off.
        if (i == ELLIS_SLEEP_CALL && (reply[ELLIS_SLEEP_REPLY_FAILED] & 3)) {
            reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << 8;
            continue;
        }
        if (i == ELLIS_SLEEP_CALL) {
            reply[ELLIS_SLEEP_REPLY_PENDING] = ellis_pending_irq() & 0xffff;
            ellis_ctx[ELLIS_CTX_RESUMED] = 0;
            ellis_ctx[ELLIS_CTX_RESUME_VA] = ELLIS_PTR(moto_power_resume_el1);
            ellis_ctx[ELLIS_CTX_SELF_VA] = ELLIS_PTR(ellis_ctx);
            ellis_ctx[ELLIS_CTX_RESET_AT] = how == 3 ? 2 : how == 4 ? 3 : 0;
            ellis_crumbs(1);
            unsigned long r = moto_power_suspend(c[i].fid, c[i].x[0], ellis_ctx, ellis_kernel_pa(ellis_ctx),
                                                 ellis_kernel_pa(moto_power_resume));
            out[0] = (unsigned)r;
            if (ellis_ctx[ELLIS_CTX_RESUMED]) reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << 9;
            ellis_crumbs(5);
            reply[ELLIS_SLEEP_REPLY_PENDING] |= ellis_pending_irq() << 16;
        } else {
            moto_power_smc(c[i].fid, c[i].x[0], c[i].x[1], c[i].x[2], c[i].x[3], out);
        }
        if (out[0] == ELLIS_SMC_UNKNOWN) reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << i;
        if (i == 1) reply[ELLIS_SLEEP_REPLY_ARGS] = out[0];
        if (i == ELLIS_SLEEP_CALL) reply[ELLIS_SLEEP_REPLY_SLEEP] = out[0];
    }

    ellis_crumbs(6);
    ellis_gic_restore(words);
    ellis_timers_write(timers);
}

static exception_t ellisPowerInvocation(word_t label, word_t length, bool_t call)
{
    tcb_t *thread = NODE_STATE(ksCurThread);
    unsigned a = getSyscallArg(0, NULL), b = length > 1 ? getSyscallArg(1, NULL) : 0, reply[4] = {0, 0, 0, 0};
    struct ellis_call c[ELLIS_POWER_CALLS];
    if (!call || !ellis_power_calls(label, length, a, b, c)) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
#if defined(CONFIG_MAX_NUM_NODES) && CONFIG_MAX_NUM_NODES > 1
    // A sleep powers the cluster down with every shared interrupt disabled
    // at the distributor, so with other cores online they would stop
    // without being parked. Refused on a kernel built for more than one
    // core until it parks them first (PSCI CPU_OFF, then CPU_ON after).
    if (label == ELLIS_POWER_SLEEP) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
#endif
    if (label == ELLIS_POWER_SLEEP) {
        ellis_sleep(c, b, reply);
    } else {
        moto_power_smc(c[0].fid, c[0].x[0], c[0].x[1], c[0].x[2], c[0].x[3], reply);
    }
    setRegister(thread, badgeRegister, 0);
    for (unsigned i = 0; i < 4; ++i) setRegister(thread, msgRegisters[i], reply[i]);
    setRegister(thread, msgInfoRegister, wordFromMessageInfo(seL4_MessageInfo_new(0, 0, 0, 4)));
    setThreadState(thread, ThreadState_Running);
    return EXCEPTION_NONE;
}
