// The AArch64 handset's DRAM beyond the kernel's, for the Open Runtime's page
// pool: 2 GiB in 21 power-of-two pieces, each aligned to its size, in pool
// order (runtime/open/pages.rs BOARD_POOL_BITS_MOTO64 lists the same sizes).
//
// The pieces avoid the 22 reservations LK hands over on the XT2163DL
// (`build/moto-debug` `reservations`, read on ZY22HWZ4M5 on November 29,
// 2026: ATF and its neighbours at 0x47c80000-0x47dd0000, the display and
// other buffers at 0x72000000-0x80000000, the modem's 256 MiB at 0x8e000000,
// 0x9f900000-0xa0000000, 0xbff40000-0xc0000000 and the last page), the
// kernel's RAM (0x40000000-0x44000000 and, on this kernel, 0x80000000-
// 0x8e000000, platform/sel4/board/moto64-memory.dts), the open apps' image
// and surfaces (0xc0000000-0xc7000000) and Camera's frames (0xe0000000).
// About 250 MiB of DRAM stays unused as margin.
//
// The first piece holds the heaps and the last the unpacked /apps image;
// both lie in the window the loader already requires free for the open apps
// (0xc0000000-0xdfffffff, "OPEN"). The loader checks every piece against the
// live reservations each boot and leaves a bit set for each free one
// (MOTO_POOL_MASK_PA, after "POOL" at MOTO_POOL_MAGIC_PA); the supervisor
// gives the process manager only those, and the process manager leaves a
// missing piece's pages out of the pool (system/procmgr/process.rs `cut`).
#ifndef VIOLET_MOTO_POOL_H
#define VIOLET_MOTO_POOL_H
#include <stdint.h>
struct moto_pool_piece { uint32_t pa; uint8_t bits; };
static const struct moto_pool_piece moto_pool[] = {
    {0xc8000000u, 27},  // the heaps (inside the open apps' window)
    {0x48000000u, 27}, {0x50000000u, 28}, {0x60000000u, 28}, {0x70000000u, 25},
    {0xa0000000u, 28}, {0xb0000000u, 27}, {0xb8000000u, 26}, {0xbc000000u, 25}, {0xbe000000u, 24},
    {0xe0800000u, 23}, {0xe1000000u, 24}, {0xe2000000u, 25}, {0xe4000000u, 26}, {0xe8000000u, 27},
    {0xf0000000u, 27}, {0xf8000000u, 26}, {0xfc000000u, 25}, {0xfe000000u, 24}, {0xff000000u, 23},
    {0xd0000000u, 28},  // the /apps image at the top (inside the open apps' window)
};
enum { MOTO_POOL_PIECES = sizeof moto_pool / sizeof moto_pool[0] };
// The kernel RAM the AArch64 handset kernel has beyond 0x40000000-0x44000000
// (moto64-memory.dts), which the loader also checks against the reservations.
enum { MOTO64_KERNEL_EXTRA = 0x80000000u, MOTO64_KERNEL_EXTRA_SIZE = 0x0e000000u };
#define MOTO_POOL_MAGIC_PA 0x43ffffb0u
#define MOTO_POOL_MASK_PA 0x43ffffb4u
#endif
