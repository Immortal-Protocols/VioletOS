#include <sel4/sel4.h>

void fogona_power_off(void) {
    /* Khaje do_msm_poweroff: SiP PWR/DEASSERT_PS_HOLD, then the MMIO fallback. */
    seL4_ARM_SMCContext args = { .x0 = 0xc2000902ul, .x1 = 1 };
    seL4_ARM_SMCContext reply = {0};
    seL4_ARM_SMC_Call(14, &args, &reply);
    *(volatile unsigned *)0x09016000u = 0;
    __asm__ volatile("dsb sy" ::: "memory");
    seL4_Word start, now, hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(start));
    do { __asm__ volatile("mrs %0, cntvct_el0" : "=r"(now)); } while (now - start < hz * 10);
}

void fogona_reboot(void) {
    /* Clean PSCI SYSTEM_RESET (0x84000009) through POWER's badged SMC cap (slot 16). */
    seL4_ARM_SMCContext args = { .x0 = 0x84000009ul };
    seL4_ARM_SMCContext reply = {0};
    __asm__ volatile("dsb sy" ::: "memory");
    seL4_ARM_SMC_Call(16, &args, &reply);
    seL4_Word start, now, hz;
    __asm__ volatile("mrs %0, cntfrq_el0" : "=r"(hz));
    __asm__ volatile("mrs %0, cntvct_el0" : "=r"(start));
    do { __asm__ volatile("mrs %0, cntvct_el0" : "=r"(now)); } while (now - start < hz * 10);
}
