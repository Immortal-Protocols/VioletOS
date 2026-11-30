#include <sel4/sel4.h>

void fogona_power_off(void) {
    seL4_ARM_SMCContext args = { .x0 = 0x84000008ul };
    seL4_ARM_SMCContext reply = {0};
    seL4_ARM_SMC_Call(14, &args, &reply);
}
