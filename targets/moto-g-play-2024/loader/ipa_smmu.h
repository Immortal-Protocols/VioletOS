/* The IPA's three apps_smmu streams, each behind its own Stage-1 bank.
 *
 * The stock device tree (vendor_boot, Khaje) gives the IPA three context
 * banks:
 *   ipa_smmu_ap   0x140  pool 0x10000000+0x30000000, IMEM 0x0c123000+0x2000 1:1
 *   ipa_smmu_wlan 0x141  no pool and no fixed mapping
 *   ipa_smmu_uc   0x142  pool 0x40400000+0x1fc00000, no fixed mapping
 * Linux maps something for 0x141 and 0x142 only when it sets up WLAN or uC
 * offload (WDI) pipes. Violet sets up neither. Every DDR address Radio gives
 * the IPA is an IOVA in the 0x140 window (wlan/ipa_gsi.c), and
 * QMI_IPA_INIT_DRIVER only carries offsets in IPA SRAM. ipa_fws loads into
 * GSI IRAM (0x05808000) and the IPA's sequencer RAM (0x0585e000), not DDR. So:
 *   0x140: IMEM (2 pages) and the 512 KiB DMA window at FG_IPA_IOVA,
 *          read/write, never executable;
 *   0x141, 0x142: an empty table. Any access faults in that stream's bank,
 *          which records the address (FAR) for the USB status report.
 * No stream is left in bypass. If any step fails, every entry this code
 * wrote is undone, the streams stay unmatched (sCR0.USFCFG faults them) and
 * the caller keeps the IPA off.
 *
 * The includer defines, before including this file:
 *   u32 fg_smmu_r32(u64 pa);          void fg_smmu_w32(u64 pa, u32 v);
 *   u64 fg_smmu_r64(u64 pa);          void fg_smmu_w64(u64 pa, u64 v);
 *   volatile u64 *fg_smmu_table(u64 pa);    a page-table page by its address
 *   void fg_smmu_clean(u64 pa, u64 bytes);  clean to the point of coherency
 * and the types u32 and u64. The host test (test_ipa_smmu.c) fakes them. */
#pragma once

#define FG_SMMU_BASE        0x0c600000ul
#define FG_SMMU_CB(bank)    (FG_SMMU_BASE + 0x40000ul + (u64)(bank) * 4096ul)
#define FG_SMMU_SMR(n)      (FG_SMMU_BASE + 0x800ul + 4ul * (n))
#define FG_SMMU_S2CR(n)     (FG_SMMU_BASE + 0xc00ul + 4ul * (n))
#define FG_SMMU_CBAR(n)     (FG_SMMU_BASE + 0x1000ul + 4ul * (n))
#define FG_SMMU_CBA2R(n)    (FG_SMMU_BASE + 0x1800ul + 4ul * (n))
#define FG_SMMU_SMR_SLOTS   50u
#define FG_SMMU_BANKS       48u
/* The supervisor maps banks 4..47 read-only (fogona_supervisor.h
 * FG_VA_SMMU_CB_RO), after the display's CB3. */
#define FG_IPA_SMMU_BANK_MIN 4u

/* Context bank registers. */
#define FG_CB_SCTLR   0x00ul
#define FG_CB_TCR2    0x10ul
#define FG_CB_TTBR0   0x20ul
#define FG_CB_TTBR1   0x28ul
#define FG_CB_TCR     0x30ul
#define FG_CB_MAIR0   0x38ul
#define FG_CB_MAIR1   0x3cul
#define FG_CB_FSR     0x58ul
#define FG_CB_FAR     0x60ul
#define FG_CB_FSYNR0  0x68ul
#define FG_CB_TLBIASID 0x610ul
#define FG_CB_TLBSYNC  0x7f0ul
#define FG_CB_TLBSTATUS 0x7f4ul

/* S2CR.TYPE (bits 17:16): 0 translate through CBNDX, 1 bypass, 2 fault. */
#define FG_S2CR_TYPE(v)    (((v) >> 16) & 3u)
#define FG_S2CR_FAULT      (2u << 16)
#define FG_SMR_VALID       0x80000000u

/* SCTLR: M, TRE, AFE, ASIDPNE (as the display's CB3 and the old 0x140 bank). */
#define FG_IPA_CB_SCTLR    0x1007u
/* TCR: T0SZ 32 (4 GiB of IOVA), inner shareable, 4 KiB granule, EPD1. */
#define FG_IPA_CB_TCR      0x803020u
/* MAIR0 attribute 0: normal memory, non-cacheable. */
#define FG_IPA_CB_MAIR0    0x44u
/* Page descriptor: page, AttrIndx 0, AP[1] (any privilege), read/write,
 * inner shareable, AF; PXN | XN. */
#define FG_IPA_PTE_RW      ((3ul << 53) | 0x743ul)
#define FG_IPA_PTE_TABLE   3ul

#define FG_IPA_SID_AP   0x140u
#define FG_IPA_SID_WLAN 0x141u
#define FG_IPA_SID_UC   0x142u

struct FgIpaSmmuPlan {
    u32 status;      /* enum FgIpaSmmuStatus */
    u32 slots[3];    /* stream match entries for 0x140, 0x141, 0x142 */
    u32 banks[3];    /* their context banks */
};

static const u32 fg_ipa_smmu_sids[3] = { FG_IPA_SID_AP, FG_IPA_SID_WLAN, FG_IPA_SID_UC };

/* The L1 table each stream translates through. */
static inline u64 fg_ipa_smmu_l1(u32 stream)
{
    return stream == 0u ? (u64)FG_IPA_SMMU_L1_PA : (u64)FG_IPA_SMMU_EMPTY_L1_PA;
}

static void fg_ipa_smmu_zero(u64 pa)
{
    volatile u64 *t = fg_smmu_table(pa);
    for (u32 i = 0u; i < 512u; i++) t[i] = 0ul;
}

/* The 0x140 tables (L1 -> L2 -> two L3s) and the empty L1 of 0x141/0x142. */
static void fg_ipa_smmu_build_tables(void)
{
    fg_ipa_smmu_zero(FG_IPA_SMMU_L1_PA);
    fg_ipa_smmu_zero(FG_IPA_SMMU_L2_PA);
    fg_ipa_smmu_zero(FG_IPA_SMMU_L3_IMEM_PA);
    fg_ipa_smmu_zero(FG_IPA_SMMU_L3_DMA_PA);
    fg_ipa_smmu_zero(FG_IPA_SMMU_EMPTY_L1_PA);

    volatile u64 *l1 = fg_smmu_table(FG_IPA_SMMU_L1_PA);
    volatile u64 *l2 = fg_smmu_table(FG_IPA_SMMU_L2_PA);
    volatile u64 *l3_imem = fg_smmu_table(FG_IPA_SMMU_L3_IMEM_PA);
    volatile u64 *l3_dma = fg_smmu_table(FG_IPA_SMMU_L3_DMA_PA);
    /* Both windows sit in the first GiB, in different 2 MiB blocks. */
    l1[0] = (u64)FG_IPA_SMMU_L2_PA | FG_IPA_PTE_TABLE;
    l2[(FG_IPA_IMEM_PA >> 21) & 511u] = (u64)FG_IPA_SMMU_L3_IMEM_PA | FG_IPA_PTE_TABLE;
    l2[(FG_IPA_IOVA >> 21) & 511u] = (u64)FG_IPA_SMMU_L3_DMA_PA | FG_IPA_PTE_TABLE;
    for (u32 p = 0u; p < FG_IPA_IMEM_BYTES / 4096u; p++) {
        u64 pa = (u64)FG_IPA_IMEM_PA + (u64)p * 4096ul;
        l3_imem[((FG_IPA_IMEM_PA >> 12) & 511u) + p] = pa | FG_IPA_PTE_RW;
    }
    for (u32 p = 0u; p < FG_IPA_DMA_BYTES / 4096u; p++) {
        u64 pa = (u64)FG_IPA_DMA_PA + (u64)p * 4096ul;
        l3_dma[((FG_IPA_IOVA >> 12) & 511u) + p] = pa | FG_IPA_PTE_RW;
    }
    fg_smmu_clean(FG_IPA_SMMU_L1_PA, 0x4000ul);
    fg_smmu_clean(FG_IPA_SMMU_EMPTY_L1_PA, 0x1000ul);
}

/* Free stream match entries and context banks, or why there are not enough.
 * A bank is taken if a valid entry translates through it or it is on. */
static u32 fg_ipa_smmu_plan(struct FgIpaSmmuPlan *plan)
{
    u32 free_n = 0u;
    u64 used = 0ul;
    if (fg_smmu_r32(FG_SMMU_BASE + 0x20ul) != 0x4c017e32u ||
        fg_smmu_r32(FG_SMMU_BASE + 0x24ul) != 0x50000030u ||
        (fg_smmu_r32(FG_SMMU_BASE) & 0x409u) != 0x400u)
        return FG_IPA_SMMU_BAD_SMMU;
    for (u32 slot = 0u; slot < FG_SMMU_SMR_SLOTS; slot++) {
        u32 smr = fg_smmu_r32(FG_SMMU_SMR(slot));
        u32 s2cr = fg_smmu_r32(FG_SMMU_S2CR(slot));
        if ((smr & FG_SMR_VALID) == 0u) {
            if (free_n < 3u) plan->slots[free_n++] = slot;
            continue;
        }
        for (u32 i = 0u; i < 3u; i++)
            if (((smr ^ fg_ipa_smmu_sids[i]) & ~(smr >> 16) & 0x7fffu) == 0u)
                return FG_IPA_SMMU_CLAIMED;
        if (FG_S2CR_TYPE(s2cr) == 0u && (s2cr & 0xffu) < FG_SMMU_BANKS)
            used |= 1ul << (s2cr & 0xffu);
    }
    if (free_n < 3u) return FG_IPA_SMMU_NO_SMR;
    u32 found = 0u;
    for (u32 b = FG_SMMU_BANKS - 1u; b >= FG_IPA_SMMU_BANK_MIN && found < 3u; b--) {
        if (!(used & (1ul << b)) && (fg_smmu_r32(FG_SMMU_CB(b) + FG_CB_SCTLR) & 1u) == 0u)
            plan->banks[found++] = b;
    }
    return found == 3u ? FG_IPA_SMMU_CONFINED : FG_IPA_SMMU_NO_BANK;
}

static void fg_ipa_smmu_undo(const struct FgIpaSmmuPlan *plan, u32 banks_on, u32 smrs_on)
{
    for (u32 i = 0u; i < smrs_on; i++) {
        fg_smmu_w32(FG_SMMU_SMR(plan->slots[i]), 0u);
        fg_smmu_w32(FG_SMMU_S2CR(plan->slots[i]), FG_S2CR_FAULT);
    }
    for (u32 i = 0u; i < banks_on; i++)
        fg_smmu_w32(FG_SMMU_CB(plan->banks[i]) + FG_CB_SCTLR, 0u);
}

/* Turn on one bank translating through l1. Returns 0 if it did not keep it. */
static int fg_ipa_smmu_bank_on(u32 bank, u64 l1)
{
    u64 cb = FG_SMMU_CB(bank);
    u32 asid = 0x100u + bank;
    u64 ttbr = ((u64)asid << 48) | l1;
    fg_smmu_w32(FG_SMMU_CBA2R(bank), 1u);        /* AArch64 descriptors */
    fg_smmu_w32(FG_SMMU_CBAR(bank), 0x1f300u);   /* Stage 1, Stage 2 bypass */
    fg_smmu_w32(cb + FG_CB_TCR2, 0x38010u);
    fg_smmu_w32(cb + FG_CB_TCR, FG_IPA_CB_TCR);
    fg_smmu_w64(cb + FG_CB_TTBR0, ttbr);
    fg_smmu_w64(cb + FG_CB_TTBR1, 0ul);
    fg_smmu_w32(cb + FG_CB_MAIR0, FG_IPA_CB_MAIR0);
    fg_smmu_w32(cb + FG_CB_MAIR1, 0u);
    fg_smmu_w32(cb + FG_CB_FSR, fg_smmu_r32(cb + FG_CB_FSR)); /* clear a stale fault */
    fg_smmu_w32(cb + FG_CB_TLBIASID, asid);
    fg_smmu_w32(cb + FG_CB_TLBSYNC, 0u);
    for (u32 i = 0u; i < 10000u && (fg_smmu_r32(cb + FG_CB_TLBSTATUS) & 1u); i++) {}
    fg_smmu_w32(cb + FG_CB_SCTLR, FG_IPA_CB_SCTLR);
    return (fg_smmu_r32(cb + FG_CB_SCTLR) & 1u) != 0u && fg_smmu_r64(cb + FG_CB_TTBR0) == ttbr;
}

/* Confine all three streams or none. Each stream's S2CR is written before
 * its match entry becomes valid, so a stream is never matched to anything
 * but its own bank. */
static u32 fg_ipa_smmu_confine(struct FgIpaSmmuPlan *plan)
{
    for (u32 i = 0u; i < 3u; i++) plan->slots[i] = plan->banks[i] = 0u;
    plan->status = fg_ipa_smmu_plan(plan);
    if (plan->status != FG_IPA_SMMU_CONFINED) return plan->status;

    fg_ipa_smmu_build_tables();
    for (u32 i = 0u; i < 3u; i++) {
        if (!fg_ipa_smmu_bank_on(plan->banks[i], fg_ipa_smmu_l1(i))) {
            fg_ipa_smmu_undo(plan, i + 1u, 0u);
            return plan->status = FG_IPA_SMMU_BANK_FAIL;
        }
    }
    for (u32 i = 0u; i < 3u; i++) {
        u32 slot = plan->slots[i];
        fg_smmu_w32(FG_SMMU_S2CR(slot), plan->banks[i]);
        fg_smmu_w32(FG_SMMU_SMR(slot), FG_SMR_VALID | fg_ipa_smmu_sids[i]);
        if (fg_smmu_r32(FG_SMMU_S2CR(slot)) != plan->banks[i] ||
            fg_smmu_r32(FG_SMMU_SMR(slot)) != (FG_SMR_VALID | fg_ipa_smmu_sids[i])) {
            fg_ipa_smmu_undo(plan, 3u, i + 1u);
            return plan->status = FG_IPA_SMMU_SMR_FAIL;
        }
    }
    return plan->status;
}

static void fg_ipa_smmu_record(volatile struct FgIpaSmmuHandoff *h, const struct FgIpaSmmuPlan *plan)
{
    h->status = plan->status;
    h->banks = plan->banks[0] | (plan->banks[1] << 8) | (plan->banks[2] << 16);
    h->smrs = plan->slots[0] | (plan->slots[1] << 8) | (plan->slots[2] << 16);
    h->magic = FG_IPA_SMMU_HANDOFF_MAGIC;
}
