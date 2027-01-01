/* apps_smmu (0x0c600000, SMMU-500) registers and one Stage-1 context bank,
 * shared by the loader's IPA (ipa_smmu.h) and device DMA (dma_smmu.h) code.
 *
 * The includer defines, before including this file:
 *   u32 fg_smmu_r32(u64 pa);          void fg_smmu_w32(u64 pa, u32 v);
 *   u64 fg_smmu_r64(u64 pa);          void fg_smmu_w64(u64 pa, u64 v);
 *   volatile u64 *fg_smmu_table(u64 pa);    a page-table page by its address
 *   void fg_smmu_clean(u64 pa, u64 bytes);  clean to the point of coherency
 * and the types u32 and u64. The host tests fake them. */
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
 * FG_VA_SMMU_CB_RO), after the display's CB3: only those are used here. */
#define FG_SMMU_BANK_MIN    4u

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
/* Whether a valid match entry covers a stream (its mask bits are "don't care"). */
#define FG_SMR_MATCHES(smr, sid) (((((smr) ^ (sid)) & ~((smr) >> 16)) & 0x7fffu) == 0u)

/* SCTLR: M, TRE, AFE, ASIDPNE (as the display's CB3). */
#define FG_CB_SCTLR_ON     0x1007u
/* TCR: T0SZ 32 (4 GiB of IOVA), inner shareable, 4 KiB granule, EPD1. */
#define FG_CB_TCR_4G       0x803020u
/* MAIR0 attribute 0: normal memory, non-cacheable. */
#define FG_CB_MAIR0_NC     0x44u
/* Page descriptor: page, AttrIndx 0, AP[1] (any privilege), read/write,
 * inner shareable, AF; PXN | XN. */
#define FG_PTE_RW_XN       ((3ul << 53) | 0x743ul)
#define FG_PTE_NEXT        3ul

static inline int fg_smmu_ready(void)
{
    return fg_smmu_r32(FG_SMMU_BASE + 0x20ul) == 0x4c017e32u &&
           fg_smmu_r32(FG_SMMU_BASE + 0x24ul) == 0x50000030u &&
           (fg_smmu_r32(FG_SMMU_BASE) & 0x409u) == 0x400u;
}

static inline void fg_smmu_zero(u64 pa)
{
    volatile u64 *t = fg_smmu_table(pa);
    for (u32 i = 0u; i < 512u; i++) t[i] = 0ul;
}

/* Banks a valid match entry translates through, as a mask. */
static inline u64 fg_smmu_banks_routed(void)
{
    u64 used = 0ul;
    for (u32 slot = 0u; slot < FG_SMMU_SMR_SLOTS; slot++) {
        u32 s2cr = fg_smmu_r32(FG_SMMU_S2CR(slot));
        if ((fg_smmu_r32(FG_SMMU_SMR(slot)) & FG_SMR_VALID) && FG_S2CR_TYPE(s2cr) == 0u &&
            (s2cr & 0xffu) < FG_SMMU_BANKS)
            used |= 1ul << (s2cr & 0xffu);
    }
    return used;
}

/* The highest bank no entry routes to, that is off and not in `skip`; 0 if none. */
static inline u32 fg_smmu_free_bank(u64 skip)
{
    u64 used = fg_smmu_banks_routed() | skip;
    for (u32 b = FG_SMMU_BANKS - 1u; b >= FG_SMMU_BANK_MIN; b--)
        if (!(used & (1ul << b)) && (fg_smmu_r32(FG_SMMU_CB(b) + FG_CB_SCTLR) & 1u) == 0u)
            return b;
    return 0u;
}

/* Turn on one bank translating through l1. Returns 0 if it did not keep it. */
static inline int fg_smmu_bank_on(u32 bank, u64 l1)
{
    u64 cb = FG_SMMU_CB(bank);
    u32 asid = 0x100u + bank;
    u64 ttbr = ((u64)asid << 48) | l1;
    fg_smmu_w32(FG_SMMU_CBA2R(bank), 1u);        /* AArch64 descriptors */
    fg_smmu_w32(FG_SMMU_CBAR(bank), 0x1f300u);   /* Stage 1, Stage 2 bypass */
    fg_smmu_w32(cb + FG_CB_TCR2, 0x38010u);
    fg_smmu_w32(cb + FG_CB_TCR, FG_CB_TCR_4G);
    fg_smmu_w64(cb + FG_CB_TTBR0, ttbr);
    fg_smmu_w64(cb + FG_CB_TTBR1, 0ul);
    fg_smmu_w32(cb + FG_CB_MAIR0, FG_CB_MAIR0_NC);
    fg_smmu_w32(cb + FG_CB_MAIR1, 0u);
    fg_smmu_w32(cb + FG_CB_FSR, fg_smmu_r32(cb + FG_CB_FSR)); /* clear a stale fault */
    fg_smmu_w32(cb + FG_CB_TLBIASID, asid);
    fg_smmu_w32(cb + FG_CB_TLBSYNC, 0u);
    for (u32 i = 0u; i < 10000u && (fg_smmu_r32(cb + FG_CB_TLBSTATUS) & 1u); i++) {}
    fg_smmu_w32(cb + FG_CB_SCTLR, FG_CB_SCTLR_ON);
    return (fg_smmu_r32(cb + FG_CB_SCTLR) & 1u) != 0u && fg_smmu_r64(cb + FG_CB_TTBR0) == ttbr;
}
