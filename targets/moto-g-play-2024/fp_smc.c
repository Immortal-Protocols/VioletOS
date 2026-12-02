/* Least-privilege EL0 seL4 SMC bridge for Moto G Play 2024 (fogona) Fingerprint service.
 *
 * Each CNode slot 16..28 holds a badged seL4_CapSMC minted by Supervisor for ONE
 * specific Qualcomm SMCCC function ID (enforced by seL4's decodeARMSMCInvocation).
 * No unbadged SMC capability is ever granted to this process.
 */
#include <sel4/sel4.h>
#include <stdint.h>

int32_t fogona_fp_smc(uint32_t cap_slot, uint64_t regs[8]) {
    seL4_ARM_SMCContext args = {
        .x0 = regs[0],
        .x1 = regs[1],
        .x2 = regs[2],
        .x3 = regs[3],
        .x4 = regs[4],
        .x5 = regs[5],
        .x6 = regs[6],
        .x7 = regs[7],
    };
    seL4_ARM_SMCContext reply = {0};
    __asm__ volatile("dsb sy" ::: "memory");
    seL4_Error err = seL4_ARM_SMC_Call(cap_slot, &args, &reply);
    __asm__ volatile("dsb sy" ::: "memory");
    regs[0] = reply.x0;
    regs[1] = reply.x1;
    regs[2] = reply.x2;
    regs[3] = reply.x3;
    regs[4] = reply.x4;
    regs[5] = reply.x5;
    regs[6] = reply.x6;
    regs[7] = reply.x7;
    return (int32_t)err;
}
