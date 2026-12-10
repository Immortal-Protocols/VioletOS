/* Host unit tests for targets/moto-g-play-2024/loader/fg_mmu.h L1/L2/L3 page table builder. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>

#include "loader/fg_mmu.h"

static int walk_pa(const struct FgPtPool *pt, uint64_t va, uint64_t *pte_out, int *level_out)
{
    uint64_t e0 = pt->l0[(va >> 39) & 511ull];
    if ((e0 & 3ull) != FG_PTE_TABLE) return 0;
    const uint64_t *l1 = (const uint64_t *)(uintptr_t)(e0 & 0x0000fffffffff000ull);
    uint64_t e1 = l1[(va >> 30) & 511ull];
    if ((e1 & 1ull) == 0ull) return 0;
    if ((e1 & 3ull) == FG_PTE_BLOCK) {
        if ((e1 & 0x0000ffffc0000000ull) != (va & 0x0000ffffc0000000ull)) return -1;
        *pte_out = e1;
        *level_out = 1;
        return 1;
    }
    const uint64_t *l2 = (const uint64_t *)(uintptr_t)(e1 & 0x0000fffffffff000ull);
    uint64_t e2 = l2[(va >> 21) & 511ull];
    if ((e2 & 1ull) == 0ull) return 0;
    if ((e2 & 3ull) == FG_PTE_BLOCK) {
        if ((e2 & 0x0000ffffffe00000ull) != (va & 0x0000ffffffe00000ull)) return -1;
        *pte_out = e2;
        *level_out = 2;
        return 1;
    }
    const uint64_t *l3 = (const uint64_t *)(uintptr_t)(e2 & 0x0000fffffffff000ull);
    uint64_t e3 = l3[(va >> 12) & 511ull];
    if ((e3 & 3ull) != FG_PTE_PAGE) return 0;
    if ((e3 & 0x0000fffffffff000ull) != (va & 0x0000fffffffff000ull)) return -1;
    *pte_out = e3;
    *level_out = 3;
    return 1;
}

static struct FgPtPool pt __attribute__((aligned(4096)));

int main(void)
{
    /* 1. Exact load_initfs_from_initrd map: loader [0x40000000, 0x40275000),
     *    initrd [0x43daf000, 0x456ff800), APPS_PA [0xd0000000, 0xd1051000). */
    fg_pt_reset(&pt);
    assert(fg_pt_map_range(&pt, 0x40000000ull, 0x40275000ull, FG_MMU_ATTR_WB_RWX) == 0);
    assert(fg_pt_map_range(&pt, 0x43daf000ull, 0x456ff800ull, FG_MMU_ATTR_WB_DATA) == 0);
    assert(fg_pt_map_range(&pt, 0xd0000000ull, 0xd1051000ull, FG_MMU_ATTR_WB_DATA) == 0);
    assert(pt.l2_used == 2u);
    assert(pt.l3_used == 4u);

    uint64_t pte = 0;
    int lvl = 0;
    /* Loader RX/WB mapped accurately, adjacent unmapped page faults. */
    assert(walk_pa(&pt, 0x40000000ull, &pte, &lvl) == 1 && lvl == 2);
    assert((pte & FG_MMU_ATTR_WB_RWX) == FG_MMU_ATTR_WB_RWX && (pte & FG_PTE_PXN) == 0ull);
    assert(walk_pa(&pt, 0x40274000ull, &pte, &lvl) == 1 && lvl == 3);
    assert(walk_pa(&pt, 0x40275000ull, &pte, &lvl) == 0);

    /* Initrd lower & upper boundaries keep FDT below and HYP (0x45700000) above unmapped! */
    assert(walk_pa(&pt, 0x43dae000ull, &pte, &lvl) == 0);
    assert(walk_pa(&pt, 0x43daf000ull, &pte, &lvl) == 1 && lvl == 3);
    assert((pte & (FG_PTE_PXN | FG_PTE_UXN)) == (FG_PTE_PXN | FG_PTE_UXN));
    assert(walk_pa(&pt, 0x43e00000ull, &pte, &lvl) == 1 && lvl == 2);
    assert(walk_pa(&pt, 0x456ff000ull, &pte, &lvl) == 1 && lvl == 3);
    assert(walk_pa(&pt, 0x45700000ull, &pte, &lvl) == 0); /* HYP unmapped! */

    /* Protected / XPU / peripheral / framebuffer / pstore regions all fault! */
    const uint64_t must_fault[] = {
        0x00000000ull, 0x04804000ull, 0x45700000ull, 0x4ab00000ull,
        0x53800000ull, 0x5c000000ull, 0xaf000000ull, 0xc7000000ull,
        0xd1051000ull, 0xf2000000ull,
    };
    for (size_t i = 0; i < sizeof(must_fault) / sizeof(must_fault[0]); ++i) {
        assert(walk_pa(&pt, must_fault[i], &pte, &lvl) == 0);
    }

    /* APPS_PA exact end. */
    assert(walk_pa(&pt, 0xd0000000ull, &pte, &lvl) == 1 && lvl == 2);
    assert(walk_pa(&pt, 0xd1050000ull, &pte, &lvl) == 1 && lvl == 3);
    assert((pte & (FG_PTE_PXN | FG_PTE_UXN)) == (FG_PTE_PXN | FG_PTE_UXN));

    /* 2. Odd 1 MiB MODEM base + coarse-then-fine L2 split + empty/overflow guards. */
    fg_pt_reset(&pt);
    assert(fg_pt_map_range(&pt, 0x4ab00000ull, 0x51400000ull, FG_MMU_ATTR_WB_DATA) == 0);
    assert(walk_pa(&pt, 0x4aaff000ull, &pte, &lvl) == 0);
    assert(walk_pa(&pt, 0x4ab00000ull, &pte, &lvl) == 1 && lvl == 3);
    assert(fg_pt_map_range(&pt, 0xc6000000ull, 0xc6800000ull, FG_MMU_ATTR_WB_DATA) == 0);
    assert(fg_pt_map_range(&pt, 0xc6600000ull, 0xc6610000ull, FG_MMU_ATTR_NC_DATA) == 0);
    assert(walk_pa(&pt, 0xc6600000ull, &pte, &lvl) == 1 && lvl == 3);
    assert(((pte >> 2) & 7ull) == 3ull);
    assert(walk_pa(&pt, 0xc6610000ull, &pte, &lvl) == 1 && lvl == 3);
    assert(((pte >> 2) & 7ull) == 4ull);
    assert(fg_pt_map_range(&pt, 0x5000ull, 0x5000ull, FG_MMU_ATTR_DEV) == 0);
    assert(fg_pt_map_range(&pt, (512ull << 30), (512ull << 30) + 4096ull, FG_MMU_ATTR_DEV) < 0);

    puts("PASS test_fg_mmu");
    return 0;
}
