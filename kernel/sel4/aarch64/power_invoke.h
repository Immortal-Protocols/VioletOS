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
// The GIC state saved is the calling core's redistributor and every shared
// interrupt is disabled while asleep, so on a kernel built for more than one
// core (CONFIG_MAX_NUM_NODES > 1) a sleep is refused unless every other core
// is parked (ELLIS_POWER_PARK, below: each powered off with its state saved).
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
    ELLIS_CTX_AP1R0 = 104,
    ELLIS_CTX_WORDS = 112,
};
extern char moto_power_resume_core[];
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
char moto_power_resume[1], moto_power_resume_el1[1], moto_power_resume_core[1];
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
// A full barrier (the host tests define their own: they also build on x86).
#ifndef ELLIS_DSB
#define ELLIS_DSB() __asm__ volatile("dsb sy" ::: "memory")
#endif

enum { ELLIS_GIC_WORDS = 32 };

static inline void ellis_gic_settle(void)
{
    // GICD_CTLR.RWP: the distributor has taken the changes.
    for (unsigned i = 0; i < 100000 && (gic_dist->ctlr & (1u << 31)); ++i) {
    }
    ELLIS_DSB();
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
// word 5 the sleeps this boot, the last one's number; words 6 and 7 the
// counter's low word at steps 1 and 5.
static unsigned ellis_sleeps;
// Words 8-31 of the breadcrumbs: how the last park and unpark went (the
// parking cores' own in 16-23, one each), kept across a reset like the rest.
#ifndef ELLIS_CRUMBS
static inline void ellis_crumb_word(unsigned i, uint32_t v)
{
    volatile uint32_t *c = (volatile uint32_t *)paddr_to_pptr(0x43fffa00);
    c[i] = v;
    __asm__ volatile("dc civac, %0\n dsb sy" :: "r"(&c[i]) : "memory");
}
#else
static inline void ellis_crumb_word(unsigned i, uint32_t v) { (void)i; (void)v; }
#endif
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
    if (step == 5) c[7] = (uint32_t)ellis_counter();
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
            uint64_t counted = ellis_counter();
            unsigned long r = moto_power_suspend(c[i].fid, c[i].x[0], ellis_ctx, ellis_kernel_pa(ellis_ctx),
                                                 ellis_kernel_pa(moto_power_resume));
            out[0] = (unsigned)r;
            if (ellis_ctx[ELLIS_CTX_RESUMED]) reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << 9;
            // The counter went back (it restarted while the SoC slept).
            if (ellis_counter() < counted) reply[ELLIS_SLEEP_REPLY_FAILED] |= 1u << 10;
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

#if defined(CONFIG_MAX_NUM_NODES) && CONFIG_MAX_NUM_NODES > 1
#ifndef ELLIS_PARK_HOST
#include <smp/lock.h>
#include <smp/ipi.h>
#endif
// Parking the other cores for a sleep, as Linux's suspend takes the non-boot
// CPUs offline first (disable_nonboot_cpus). The caller (the supervisor,
// holding the kernel lock) sends each other core the EllisPark remote call
// (ellis-park.patch). That core, unless it is itself waiting for the kernel
// lock (it would hold a place in the lock's queue while off), saves its
// redistributor, its timers and its CPU state, meets the caller's barrier
// and makes PSCI CPU_OFF. The caller waits until the monitor reports it OFF
// (AFFINITY_INFO). Unparking is CPU_ON of each into moto_power_resume_core
// with its saved state, which returns into ellisParkLocal as from the
// CPU_OFF; it restores the rest and goes on with the interrupt it was
// handling. Between a park and an unpark only the caller's core runs the
// kernel, and nothing may send a blocking remote call: the supervisor makes
// only the sleep in between (system/supervisor/suspend.h).
// A core that is lost (an unpark did not get it back, or it never answered
// a park) still counts as online to the rest of the kernel, whose next
// blocking remote call waits for it forever; from then on every park and
// every sleep is refused (ellis_lost), and the supervisor leaves the
// watchdog in reset mode so that wait ends in a reset.
// Host-tested: targets/moto-g-pure/test_ellis_park.c.
enum { ELLIS_PARK_IDLE, ELLIS_PARK_ASKED, ELLIS_PARK_DECLINED, ELLIS_PARK_OFF_REFUSED, ELLIS_PARK_BACK };
static uint64_t ellis_park_ctx[CONFIG_MAX_NUM_NODES][ELLIS_CTX_WORDS] __attribute__((aligned(64)));
static uint32_t ellis_park_scratch[CONFIG_MAX_NUM_NODES][16] __attribute__((aligned(64)));
static uint32_t ellis_park_state[CONFIG_MAX_NUM_NODES];
static uint64_t ellis_park_mpidr[CONFIG_MAX_NUM_NODES];
static word_t ellis_parked, ellis_lost;
struct ellis_rdist_saved { uint32_t group, enable, active, config[2], priority[8]; };
static struct ellis_rdist_saved ellis_park_rdist[CONFIG_MAX_NUM_NODES];
static uint64_t ellis_park_timers[CONFIG_MAX_NUM_NODES][4];
#ifndef ELLIS_PARK_HOST
static inline uint64_t ellis_mpidr(void)
{
    uint64_t v;
    __asm__ volatile("mrs %0, mpidr_el1" : "=r"(v));
    return v;
}
#endif

static void ellis_rdist_save(word_t cpu, struct ellis_rdist_saved *r)
{
    volatile struct gic_rdist_sgi_ppi_map *g = gic_rdist_sgi_ppi_map[cpu];
    r->group = g->igroupr0, r->enable = g->isenabler0, r->active = g->isactiver0;
    r->config[0] = g->icfgr0, r->config[1] = g->icfgr1;
    for (unsigned k = 0; k < 8; ++k) r->priority[k] = g->ipriorityrn[k];
}
static void ellis_rdist_restore(word_t cpu, const struct ellis_rdist_saved *r)
{
    volatile struct gic_rdist_sgi_ppi_map *g = gic_rdist_sgi_ppi_map[cpu];
    g->icenabler0 = 0xffffffffu;
    g->icactiver0 = 0xffffffffu;
    g->igroupr0 = r->group, g->icfgr0 = r->config[0], g->icfgr1 = r->config[1];
    for (unsigned k = 0; k < 8; ++k) g->ipriorityrn[k] = r->priority[k];
    ELLIS_DSB();
    if (r->active) g->isactiver0 = r->active;
    g->isenabler0 = r->enable;
    ELLIS_DSB();
}

// The other core's half (the remote call). Interrupts are masked: it is in
// the kernel handling the remote call's interrupt.
void ellisParkLocal(void)
{
    word_t cpu = getCurrentCPUIndex();
    clh_node_t *node = &big_kernel_lock.node[cpu];
    ellis_park_mpidr[cpu] = ellis_mpidr() & 0xff00ffffffull;
    if (clh_is_self_in_queue()) {
        __atomic_store_n(&ellis_park_state[cpu], ELLIS_PARK_DECLINED, __ATOMIC_RELEASE);
        node->ipi = 0;
        ipi_wait();
        return;
    }
    uint64_t *ctx = ellis_park_ctx[cpu];
    ellis_timers_read(ellis_park_timers[cpu]);
    ellis_rdist_save(cpu, &ellis_park_rdist[cpu]);
    // Quiesce local timers and redistributor before PSCI CPU_OFF.
    uint64_t masked[4];
    for (unsigned i = 0; i < 4; ++i) masked[i] = ellis_park_timers[cpu][i];
    masked[0] |= 2;
    masked[1] |= 2;
    ellis_timers_write(masked);
    volatile struct gic_rdist_sgi_ppi_map *g = gic_rdist_sgi_ppi_map[cpu];
    g->icenabler0 = 0xffffffffu;
    g->icpendr0 = 0xffffffffu;
    g->icactiver0 = 0xffffffffu;
    ELLIS_DSB();
    ctx[ELLIS_CTX_RESUMED] = 0;
    ctx[ELLIS_CTX_RESUME_VA] = ELLIS_PTR(moto_power_resume_el1);
    ctx[ELLIS_CTX_SELF_VA] = ELLIS_PTR(ctx);
    ctx[ELLIS_CTX_CRUMBS_VA] = ELLIS_PTR(ellis_park_scratch[cpu]);
    ctx[ELLIS_CTX_RESET_AT] = 0;
    ellis_crumb_word(16 + (cpu & 7), 0x10000u | (uint32_t)cpu);
    // The caller goes on from here and waits on AFFINITY_INFO for this core.
    node->ipi = 0;
    ipi_wait();
    // On CPU_OFF this does not return until the caller's CPU_ON resumes the
    // core at moto_power_resume_core, which returns here with r = 0 and
    // ctx[ELLIS_CTX_RESUMED] = 1.
    unsigned long r = moto_power_suspend(ELLIS_PSCI_CPU_OFF, 0, ctx, ellis_kernel_pa(ctx), 0);
    ellis_rdist_restore(cpu, &ellis_park_rdist[cpu]);
    ellis_timers_write(ellis_park_timers[cpu]);
    __atomic_store_n(&ellis_park_state[cpu], ctx[ELLIS_CTX_RESUMED] ? ELLIS_PARK_BACK : ELLIS_PARK_OFF_REFUSED,
                     __ATOMIC_RELEASE);
    ellis_crumb_word(16 + (cpu & 7),
                     ((ctx[ELLIS_CTX_RESUMED] ? 0x20000u : 0x30000u) | ((uint32_t)r & 0xffffu)));
}

static unsigned ellis_psci(unsigned fid, unsigned a, unsigned b, unsigned c)
{
    unsigned out[4];
    moto_power_smc(fid, a, b, c, 0, out);
    return out[0];
}
// ELLIS_TICKS_MS: the counter's ticks in a millisecond (the handset's 13 MHz).
#ifndef ELLIS_TICKS_MS
#define ELLIS_TICKS_MS 13000u
#endif

// Every parked core back with PSCI CPU_ON, waiting up to a second for each.
static void ellis_unpark(unsigned reply[4])
{
    word_t back = 0;
    uint32_t answers = 0, states = 0, affinity = 0;
    ellis_crumb_word(11, 0x554e0001u); // "UN", step 1: CPU_ON
    for (word_t i = 0; i < ksNumCPUs; ++i) {
        if (!(ellis_parked & BIT(i))) continue;
        unsigned r = ellis_psci(ELLIS_PSCI_CPU_ON, (unsigned)ellis_park_mpidr[i],
                                (unsigned)ellis_kernel_pa(moto_power_resume_core), (unsigned)ellis_kernel_pa(ellis_park_ctx[i]));
        answers |= ((0u - r) & 0xfu) << (4 * (i & 7));
        if (r != 0) continue;
        uint64_t start = ellis_counter();
        while (__atomic_load_n(&ellis_park_state[i], __ATOMIC_ACQUIRE) != ELLIS_PARK_BACK &&
               ellis_counter() - start < 1000ull * ELLIS_TICKS_MS) {
        }
        if (__atomic_load_n(&ellis_park_state[i], __ATOMIC_ACQUIRE) == ELLIS_PARK_BACK) back |= BIT(i);
        states |= (__atomic_load_n(&ellis_park_state[i], __ATOMIC_ACQUIRE) & 0xfu) << (4 * (i & 7));
        affinity |= (ellis_psci(ELLIS_PSCI_AFFINITY_INFO, (unsigned)ellis_park_mpidr[i], 0, 0) & 0xfu) << (4 * (i & 7));
    }
    ellis_crumb_word(9, answers);
    ellis_crumb_word(10, (uint32_t)back | (uint32_t)(ellis_parked & ~back) << 8);
    ellis_crumb_word(12, states);
    ellis_crumb_word(13, affinity);
    ellis_crumb_word(11, 0x554e0003u); // step 3: done
    reply[ELLIS_PARK_REPLY_LOST] = (unsigned)(ellis_parked & ~back);
    ellis_lost |= ellis_parked & ~back;
    ellis_parked &= ~back;
    reply[ELLIS_PARK_REPLY_PARKED] = (unsigned)ellis_parked;
}

// Every other core off at once, then power down each dead core (and any
// emptied cluster) via MediaTek's hotplug SiP calls as Linux's mtk_cpuhp does.
static bool_t ellis_park(unsigned reply[4])
{
    word_t self = getCurrentCPUIndex(), mask = 0, busy = 0, stuck = 0, silent = 0;
    if (ellis_lost) {
        reply[ELLIS_PARK_REPLY_PARKED] = (unsigned)ellis_parked;
        reply[ELLIS_PARK_REPLY_BUSY] = reply[ELLIS_PARK_REPLY_STUCK] = 0;
        reply[ELLIS_PARK_REPLY_LOST] = (unsigned)ellis_lost;
        return false;
    }
    for (word_t i = 0; i < ksNumCPUs; ++i) {
        if (i == self || (ellis_parked & BIT(i))) continue;
        mask |= BIT(i);
        __atomic_store_n(&ellis_park_state[i], ELLIS_PARK_ASKED, __ATOMIC_RELEASE);
    }
    if (mask) doRemoteMaskOp(IpiRemoteCall_EllisPark, 0, 0, 0, mask);
    unsigned cluster_online[4] = {0, 0, 0, 0};
    unsigned cluster_parked[4] = {0, 0, 0, 0};
    unsigned self_cluster = (unsigned)((ellis_mpidr() >> 8) & 0xffu);
    if (self_cluster < 4) cluster_online[self_cluster]++;
    for (word_t i = 0; i < ksNumCPUs; ++i) {
        if (!(mask & BIT(i))) continue;
        unsigned c = (unsigned)((ellis_park_mpidr[i] >> 8) & 0xffu);
        uint64_t start = ellis_counter();
        for (;;) {
            unsigned state = __atomic_load_n(&ellis_park_state[i], __ATOMIC_ACQUIRE);
            if (state == ELLIS_PARK_DECLINED) {
                busy |= BIT(i);
                if (c < 4) cluster_online[c]++;
                break;
            }
            if (state == ELLIS_PARK_OFF_REFUSED) {
                stuck |= BIT(i);
                if (c < 4) cluster_online[c]++;
                break;
            }
            if (ellis_psci(ELLIS_PSCI_AFFINITY_INFO, (unsigned)ellis_park_mpidr[i], 0, 0) == 1) {
                ellis_psci(ELLIS_SIP_POWER_DOWN_CORE, (unsigned)i, 0, 0);
                ellis_parked |= BIT(i);
                if (c < 4) cluster_parked[c]++;
                break;
            }
            if (ellis_counter() - start >= 1000ull * ELLIS_TICKS_MS) {
                stuck |= BIT(i);
                silent |= BIT(i);
                if (c < 4) cluster_online[c]++;
                break;
            }
        }
    }
    ellis_crumb_word(8, (uint32_t)ellis_parked | (uint32_t)busy << 8 | (uint32_t)stuck << 16);
    ellis_crumb_word(11, 0x50410000u); // "PA": parked, no unpark yet
    for (unsigned k = 9; k < 11; ++k) ellis_crumb_word(k, 0);
    reply[ELLIS_PARK_REPLY_BUSY] = (unsigned)busy;
    reply[ELLIS_PARK_REPLY_STUCK] = (unsigned)stuck;
    reply[ELLIS_PARK_REPLY_PARKED] = (unsigned)ellis_parked;
    reply[ELLIS_PARK_REPLY_LOST] = 0;
    if (!busy && !stuck) {
        for (unsigned c = 0; c < 4; ++c) {
            if (cluster_parked[c] && !cluster_online[c]) {
                ellis_psci(ELLIS_SIP_POWER_DOWN_CLUSTER, c, 0, 0);
            }
        }
        return true;
    }
    unsigned again[4];
    ellis_unpark(again);
    ellis_lost |= silent;
    reply[ELLIS_PARK_REPLY_PARKED] = again[ELLIS_PARK_REPLY_PARKED];
    reply[ELLIS_PARK_REPLY_LOST] = again[ELLIS_PARK_REPLY_LOST] | (unsigned)silent;
    return false;
}
// Every other core is parked and none is lost (a sleep may be made).
static bool_t ellis_all_parked(void)
{
    return !ellis_lost && (ellis_parked | BIT(getCurrentCPUIndex())) == BIT(ksNumCPUs) - 1;
}
#endif

static exception_t ellisPowerInvocation(word_t label, word_t length, bool_t call)
{
    tcb_t *thread = NODE_STATE(ksCurThread);
    word_t raw_a = getSyscallArg(0, NULL), raw_b = length > 1 ? getSyscallArg(1, NULL) : 0;
    unsigned reply[4] = {0, 0, 0, 0};
    struct ellis_call c[ELLIS_POWER_CALLS];
    if (label != (word_t)(unsigned)label || length != (word_t)(unsigned)length
            || raw_a != (word_t)(unsigned)raw_a || raw_b != (word_t)(unsigned)raw_b) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
    unsigned a = (unsigned)raw_a, b = (unsigned)raw_b;
    if (call && (label == ELLIS_POWER_PARK || label == ELLIS_POWER_UNPARK) && length == 1 && a == 0) {
        // On a kernel built for one core there is nothing to park.
#if defined(CONFIG_MAX_NUM_NODES) && CONFIG_MAX_NUM_NODES > 1
        if (label == ELLIS_POWER_PARK) {
            if (!ellis_park(reply)) reply[ELLIS_PARK_REPLY_BUSY] |= 0x80000000u;
        } else {
            ellis_unpark(reply);
            reply[ELLIS_PARK_REPLY_BUSY] = reply[ELLIS_PARK_REPLY_STUCK] = 0;
        }
#endif
        goto done;
    }
    if (!call || !ellis_power_calls(label, length, a, b, c)) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
#if defined(CONFIG_MAX_NUM_NODES) && CONFIG_MAX_NUM_NODES > 1
    // A sleep powers the cluster down with every shared interrupt disabled
    // at the distributor, so every other core must be parked first
    // (ELLIS_POWER_PARK: PSCI CPU_OFF, then CPU_ON after).
    if (label == ELLIS_POWER_SLEEP && !ellis_all_parked()) {
        current_syscall_error.type = seL4_IllegalOperation;
        return EXCEPTION_SYSCALL_ERROR;
    }
#endif
    if (label == ELLIS_POWER_SLEEP) {
        ellis_sleep(c, b, reply);
    } else {
        moto_power_smc(c[0].fid, c[0].x[0], c[0].x[1], c[0].x[2], c[0].x[3], reply);
    }
done:
    setRegister(thread, badgeRegister, 0);
    for (unsigned i = 0; i < 4; ++i) setRegister(thread, msgRegisters[i], reply[i]);
    setRegister(thread, msgInfoRegister, wordFromMessageInfo(seL4_MessageInfo_new(0, 0, 0, 4)));
    setThreadState(thread, ThreadState_Running);
    return EXCEPTION_NONE;
}
