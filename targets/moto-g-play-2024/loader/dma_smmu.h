/* One device stream behind its own Stage-1 bank that maps only the device's
 * DMA windows, 1:1, read/write and never executable (dma_windows.h).
 *
 * Unlike the IPA's streams, UFS and USB are in use before the loader runs:
 * ABL reads the boot image over UFS and serves fastboot over USB, so it
 * leaves a route for them (a match entry that bypasses the SMMU, or that
 * points at a bank of its own). The loader takes that route over:
 *   - one valid entry matches the stream exactly (mask 0): its S2CR is
 *     pointed at our bank, one write, so the stream never goes unmatched;
 *   - no entry matches: a free entry is added, S2CR before SMR;
 *   - an entry also matches other streams (a mask), or several match: the
 *     route belongs to more than this device. Nothing is changed and the
 *     status says so (the supervisor's route report shows it too).
 * Any other failure fails closed: a matching entry is set to fault, and a
 * new one is withdrawn, so the device cannot reach memory at all. The
 * loader then stops the boot on any status but CONFINED (loader.c
 * fogona_dma_confine_one): there is no fallback.
 *
 * Call it only when the device is idle (no transfer in flight). Needs
 * smmu_bank.h and its accessors. */
#pragma once

#include "smmu_bank.h"

enum FgDmaSmmuStatus {
    FG_DMA_SMMU_NOT_RUN   = 0u,
    FG_DMA_SMMU_CONFINED  = 1u,
    FG_DMA_SMMU_BAD_SMMU  = 2u, /* ID registers or sCR0 not the ones these banks assume: nothing changed */
    FG_DMA_SMMU_SHARED    = 3u, /* the matching entry covers other streams too: nothing changed */
    FG_DMA_SMMU_MULTI     = 4u, /* several entries match: nothing changed */
    FG_DMA_SMMU_NO_SMR    = 5u, /* no entry matched and none was free: the stream stays unmatched */
    FG_DMA_SMMU_NO_BANK   = 6u, /* no free bank: the route is set to fault */
    FG_DMA_SMMU_BANK_FAIL = 7u, /* the bank did not keep its settings: the route is set to fault */
    FG_DMA_SMMU_SMR_FAIL  = 8u, /* the route did not keep its value: set to fault */
    FG_DMA_SMMU_BAD_WINDOW = 9u, /* a window is not page aligned or leaves the one 2 MiB block */
};

struct FgDmaWindow {
    u64 pa, bytes;
};

struct FgDmaStream {
    u32 sid;
    u64 l1, l2, l3;                    /* the three table pages */
    const struct FgDmaWindow *windows; /* all within one 2 MiB block */
    u32 n;
};

struct FgDmaResult {
    u32 status;      /* enum FgDmaSmmuStatus */
    u32 slot;        /* the match entry now routing the stream */
    u32 bank;
    u32 before;      /* that entry's S2CR before (all ones: there was none) */
};

/* Build the three tables: L1 -> L2 -> L3 with one page descriptor per page
 * of every window. Returns 0 if a window is not mappable that way. */
static inline int fg_dma_smmu_tables(const struct FgDmaStream *s)
{
    if (!s->n) return 0;
    u64 block = s->windows[0].pa >> 21;
    for (u32 w = 0u; w < s->n; w++) {
        const struct FgDmaWindow *win = &s->windows[w];
        if ((win->pa | win->bytes) & 0xffful || !win->bytes || (win->pa >> 21) != block ||
            ((win->pa + win->bytes - 1ul) >> 21) != block || (win->pa >> 32))
            return 0;
    }
    fg_smmu_zero(s->l1);
    fg_smmu_zero(s->l2);
    fg_smmu_zero(s->l3);
    volatile u64 *l1 = fg_smmu_table(s->l1), *l2 = fg_smmu_table(s->l2), *l3 = fg_smmu_table(s->l3);
    l1[(block >> 9) & 511u] = s->l2 | FG_PTE_NEXT;
    l2[block & 511u] = s->l3 | FG_PTE_NEXT;
    for (u32 w = 0u; w < s->n; w++)
        for (u64 pa = s->windows[w].pa; pa < s->windows[w].pa + s->windows[w].bytes; pa += 4096ul)
            l3[(pa >> 12) & 511u] = pa | FG_PTE_RW_XN;
    fg_smmu_clean(s->l1, 4096ul);
    fg_smmu_clean(s->l2, 4096ul);
    fg_smmu_clean(s->l3, 4096ul);
    return 1;
}

static inline u32 fg_dma_smmu_confine(const struct FgDmaStream *s, struct FgDmaResult *r)
{
    u32 found = 0u, exact = 1u, slot = 0u, free_slot = FG_SMMU_SMR_SLOTS;
    r->slot = r->bank = 0u;
    r->before = 0xffffffffu;
    if (!fg_smmu_ready()) return r->status = FG_DMA_SMMU_BAD_SMMU;
    for (u32 n = 0u; n < FG_SMMU_SMR_SLOTS; n++) {
        u32 smr = fg_smmu_r32(FG_SMMU_SMR(n));
        if (!(smr & FG_SMR_VALID)) {
            if (free_slot == FG_SMMU_SMR_SLOTS) free_slot = n;
            continue;
        }
        if (!FG_SMR_MATCHES(smr, s->sid)) continue;
        found++;
        slot = n;
        if (smr != (FG_SMR_VALID | s->sid)) exact = 0u;
    }
    if (found > 1u) return r->status = FG_DMA_SMMU_MULTI;
    if (found && !exact) return r->status = FG_DMA_SMMU_SHARED;
    if (!found && free_slot == FG_SMMU_SMR_SLOTS) return r->status = FG_DMA_SMMU_NO_SMR;
    if (found) r->before = fg_smmu_r32(FG_SMMU_S2CR(slot));
    r->slot = found ? slot : free_slot;

    u32 status = FG_DMA_SMMU_CONFINED;
    u32 bank = fg_smmu_free_bank(0ul);
    if (!bank) status = FG_DMA_SMMU_NO_BANK;
    else if (!fg_dma_smmu_tables(s)) status = FG_DMA_SMMU_BAD_WINDOW;
    else if (!fg_smmu_bank_on(bank, s->l1)) status = FG_DMA_SMMU_BANK_FAIL;
    if (status == FG_DMA_SMMU_CONFINED) {
        r->bank = bank;
        fg_smmu_w32(FG_SMMU_S2CR(r->slot), bank);
        if (!found) fg_smmu_w32(FG_SMMU_SMR(r->slot), FG_SMR_VALID | s->sid);
        if (fg_smmu_r32(FG_SMMU_S2CR(r->slot)) != bank ||
            fg_smmu_r32(FG_SMMU_SMR(r->slot)) != (FG_SMR_VALID | s->sid))
            status = FG_DMA_SMMU_SMR_FAIL;
    }
    if (status != FG_DMA_SMMU_CONFINED) {
        /* Fail closed: no route to memory for this stream. */
        if (found) {
            fg_smmu_w32(FG_SMMU_S2CR(r->slot), FG_S2CR_FAULT);
        } else {
            fg_smmu_w32(FG_SMMU_SMR(r->slot), 0u);
            fg_smmu_w32(FG_SMMU_S2CR(r->slot), FG_S2CR_FAULT);
        }
        if (bank && status != FG_DMA_SMMU_NO_BANK) fg_smmu_w32(FG_SMMU_CB(bank) + FG_CB_SCTLR, 0u);
        r->bank = 0u;
    }
    return r->status = status;
}
