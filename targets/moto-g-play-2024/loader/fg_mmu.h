/* Freestanding AArch64 4 KiB-granule identity page-table builder (L1 1G / L2 2M / L3 4K). */
#pragma once

#include <stdint.h>

#define FG_PTE_TABLE    3ull
#define FG_PTE_BLOCK    1ull
#define FG_PTE_PAGE     3ull
#define FG_PTE_AF       (1ull << 10)
#define FG_PTE_SH_INNER (3ull << 8)
#define FG_PTE_ATTR(i)  ((uint64_t)(i) << 2)
#define FG_PTE_PXN      (1ull << 53)
#define FG_PTE_UXN      (1ull << 54)
#define FG_MAIR_VALUE   0x0000bbff440c0400ull

#define FG_MMU_ATTR_WB_RWX  (FG_PTE_ATTR(4) | FG_PTE_SH_INNER | FG_PTE_AF)
#define FG_MMU_ATTR_WB_DATA (FG_PTE_ATTR(4) | FG_PTE_SH_INNER | FG_PTE_AF | FG_PTE_PXN | FG_PTE_UXN)
#define FG_MMU_ATTR_NC_DATA (FG_PTE_ATTR(3) | FG_PTE_SH_INNER | FG_PTE_AF | FG_PTE_PXN | FG_PTE_UXN)
#define FG_MMU_ATTR_DEV     (FG_PTE_ATTR(0) | FG_PTE_PXN | FG_PTE_UXN | FG_PTE_AF)

#ifndef FG_PT_MAX_L2
#define FG_PT_MAX_L2 4u
#endif
#ifndef FG_PT_MAX_L3
#define FG_PT_MAX_L3 12u
#endif

struct FgPtPool {
    uint64_t l0[512];
    uint64_t l1[512];
    uint64_t l2[FG_PT_MAX_L2][512];
    uint64_t l3[FG_PT_MAX_L3][512];
    uint32_t l2_used;
    uint32_t l3_used;
};

static inline void fg_pt_zero_table(uint64_t tbl[512])
{
    for (uint32_t i = 0; i < 512u; ++i) {
        tbl[i] = 0ull;
    }
}

static inline void fg_pt_reset(struct FgPtPool *pt)
{
    fg_pt_zero_table(pt->l0);
    fg_pt_zero_table(pt->l1);
    pt->l2_used = 0u;
    pt->l3_used = 0u;
    pt->l0[0] = (uint64_t)(uintptr_t)pt->l1 | FG_PTE_TABLE;
}

static inline uint64_t *fg_pt_ensure_l2(struct FgPtPool *pt, uint64_t l1_idx)
{
    uint64_t entry = pt->l1[l1_idx];
    if ((entry & 3ull) == FG_PTE_TABLE) {
        return (uint64_t *)(uintptr_t)(entry & 0x0000fffffffff000ull);
    }
    if (pt->l2_used >= FG_PT_MAX_L2) {
        return (uint64_t *)0;
    }
    uint64_t *tbl = pt->l2[pt->l2_used++];
    if ((entry & 3ull) == FG_PTE_BLOCK) {
        uint64_t old_pa = entry & 0x0000ffffc0000000ull;
        uint64_t old_attr = entry & ~0x0000fffffffff003ull;
        for (uint64_t k = 0; k < 512ull; ++k) {
            tbl[k] = (old_pa + (k << 21)) | old_attr | FG_PTE_BLOCK;
        }
    } else {
        fg_pt_zero_table(tbl);
    }
    pt->l1[l1_idx] = (uint64_t)(uintptr_t)tbl | FG_PTE_TABLE;
    return tbl;
}

static inline uint64_t *fg_pt_ensure_l3(struct FgPtPool *pt, uint64_t *l2, uint64_t l2_idx)
{
    uint64_t entry = l2[l2_idx];
    if ((entry & 3ull) == FG_PTE_TABLE) {
        return (uint64_t *)(uintptr_t)(entry & 0x0000fffffffff000ull);
    }
    if (pt->l3_used >= FG_PT_MAX_L3) {
        return (uint64_t *)0;
    }
    uint64_t *tbl = pt->l3[pt->l3_used++];
    if ((entry & 3ull) == FG_PTE_BLOCK) {
        uint64_t old_pa = entry & 0x0000ffffffe00000ull;
        uint64_t old_attr = entry & ~0x0000fffffffff003ull;
        for (uint64_t k = 0; k < 512ull; ++k) {
            tbl[k] = (old_pa + (k << 12)) | old_attr | FG_PTE_PAGE;
        }
    } else {
        fg_pt_zero_table(tbl);
    }
    l2[l2_idx] = (uint64_t)(uintptr_t)tbl | FG_PTE_TABLE;
    return tbl;
}

/* Map [start, end) rounded outward to 4 KiB pages with 1G/2M blocks where aligned and L3 pages on edges. */
static inline int fg_pt_map_range(struct FgPtPool *pt, uint64_t start, uint64_t end, uint64_t attr)
{
    if (end <= start) {
        return 0;
    }
    uint64_t a = start & ~0xfffull;
    if (end > (512ull << 30) - 0xfffull) {
        return -1;
    }
    uint64_t b = (end + 0xfffull) & ~0xfffull;
    for (uint64_t cur = a; cur < b;) {
        uint64_t l1_idx = cur >> 30;
        if (l1_idx >= 512ull) {
            return -1;
        }
        if ((cur & 0x3fffffffull) == 0ull && (b - cur) >= (1ull << 30) &&
            (pt->l1[l1_idx] & 3ull) != FG_PTE_TABLE) {
            pt->l1[l1_idx] = cur | attr | FG_PTE_BLOCK;
            cur += (1ull << 30);
            continue;
        }
        uint64_t *l2 = fg_pt_ensure_l2(pt, l1_idx);
        if (!l2) {
            return -1;
        }
        uint64_t l2_idx = (cur >> 21) & 511ull;
        if ((cur & 0x1fffffull) == 0ull && (b - cur) >= 0x200000ull &&
            (l2[l2_idx] & 3ull) != FG_PTE_TABLE) {
            l2[l2_idx] = cur | attr | FG_PTE_BLOCK;
            cur += 0x200000ull;
            continue;
        }
        uint64_t *l3 = fg_pt_ensure_l3(pt, l2, l2_idx);
        if (!l3) {
            return -1;
        }
        uint64_t l3_idx = (cur >> 12) & 511ull;
        uint64_t blk_end = (cur & ~0x1fffffull) + 0x200000ull;
        uint64_t stop = (b < blk_end) ? b : blk_end;
        for (; cur < stop; cur += 4096ull, ++l3_idx) {
            l3[l3_idx] = cur | attr | FG_PTE_PAGE;
        }
    }
    return 0;
}
