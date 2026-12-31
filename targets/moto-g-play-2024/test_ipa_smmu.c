/* Host tests for loader/ipa_smmu.h: the IPA's SMMU streams 0x140..0x142 on a
 * fake apps_smmu. Checks every page the tables map, that 0x141 and 0x142
 * map nothing, that no stream is ever put in bypass, and that each failure
 * undoes what it wrote and leaves the IPA off. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

#include "wlan/memory.h"

typedef uint64_t u64;
typedef uint32_t u32;

/* apps_smmu: GR0, GR1 and the 48 context banks, 0x0c600000..0x0c66ffff. */
#define SMMU_BYTES 0x70000u
static u32 regs[SMMU_BYTES / 4u];
static u32 stuck_at[8];      /* register offsets that ignore writes */
static unsigned stuck_n;
static unsigned bypass_writes, writes;

/* Page-table pages by physical address. */
static u64 pages[5][512];
static const u64 page_pa[5] = {
    FG_IPA_SMMU_L1_PA, FG_IPA_SMMU_L2_PA, FG_IPA_SMMU_L3_IMEM_PA, FG_IPA_SMMU_L3_DMA_PA,
    FG_IPA_SMMU_EMPTY_L1_PA,
};
static unsigned cleaned[5];

static u32 *reg(u64 pa)
{
    assert(pa >= 0x0c600000ul && pa + 4u <= 0x0c600000ul + SMMU_BYTES && (pa & 3u) == 0u);
    return &regs[(pa - 0x0c600000ul) / 4u];
}
static int is_stuck(u64 pa)
{
    for (unsigned i = 0; i < stuck_n; i++)
        if (stuck_at[i] == (u32)(pa - 0x0c600000ul)) return 1;
    return 0;
}
static u32 fg_smmu_r32(u64 pa) { return *reg(pa); }
static void fg_smmu_w32(u64 pa, u32 v)
{
    writes++;
    u64 off = pa - 0x0c600000ul;
    if (off >= 0xc00u && off < 0xc00u + 4u * 50u && ((v >> 16) & 3u) == 1u) bypass_writes++;
    if (off >= 0x40000u && (off & 0xfffu) == 0x58u) { *reg(pa) &= ~v; return; } /* FSR: write 1 to clear */
    if (!is_stuck(pa)) *reg(pa) = v;
}
static u64 fg_smmu_r64(u64 pa) { return (u64)*reg(pa) | ((u64)*reg(pa + 4u) << 32); }
static void fg_smmu_w64(u64 pa, u64 v)
{
    writes++;
    if (is_stuck(pa)) return;
    *reg(pa) = (u32)v;
    *reg(pa + 4u) = (u32)(v >> 32);
}
static volatile u64 *fg_smmu_table(u64 pa)
{
    for (unsigned i = 0; i < 5; i++)
        if (page_pa[i] == pa) return pages[i];
    assert(!"page table outside the reserved pages");
    return 0;
}
static void fg_smmu_clean(u64 pa, u64 bytes)
{
    for (unsigned i = 0; i < 5; i++)
        if (page_pa[i] >= pa && page_pa[i] + 4096u <= pa + bytes) cleaned[i]++;
}

#include "loader/ipa_smmu.h"

#define SMR_OFF(n)  (0x800u + 4u * (n))
#define S2CR_OFF(n) (0xc00u + 4u * (n))
#define CB_OFF(b)   (0x40000u + 4096u * (b))

/* The phone as the loader finds it: the display's stream on CB3, the WLAN
 * copy engines on bank 47, the rest of the entries free with a reset S2CR
 * of bypass (harmless while their match entry is invalid). */
static void reset_smmu(void)
{
    memset(regs, 0, sizeof(regs));
    memset(pages, 0xa5, sizeof(pages)); /* stale RAM */
    memset(cleaned, 0, sizeof(cleaned));
    stuck_n = 0;
    bypass_writes = writes = 0;
    *reg(0x0c600000ul) = 0x00200400u;   /* sCR0: USFCFG, client ports on */
    *reg(0x0c600020ul) = 0x4c017e32u;
    *reg(0x0c600024ul) = 0x50000030u;
    for (u32 n = 0; n < 50u; n++) *reg(0x0c600000ul + S2CR_OFF(n)) = 1u << 16;
    *reg(0x0c600000ul + SMR_OFF(0)) = FG_SMR_VALID | 0x420u;
    *reg(0x0c600000ul + S2CR_OFF(0)) = 3u;
    *reg(0x0c600000ul + CB_OFF(3)) = 1u;
    *reg(0x0c600000ul + SMR_OFF(1)) = FG_SMR_VALID | (1u << 16) | 0x1a0u;
    *reg(0x0c600000ul + S2CR_OFF(1)) = 47u;
    *reg(0x0c600000ul + CB_OFF(47)) = 1u;
}

/* Walk a bank's tables as the SMMU does (4 KiB granule, T0SZ 32, start at
 * level 1). Returns the descriptor of the leaf, or 0 for a translation fault. */
static u64 walk(u64 ttbr, u64 iova)
{
    if (iova >> 32) return 0;
    const u64 *l1 = (const u64 *)fg_smmu_table(ttbr & 0x0000fffffffff000ull);
    u64 d = l1[(iova >> 30) & 3u];
    if ((d & 3u) != 3u) return 0;
    const u64 *l2 = (const u64 *)fg_smmu_table(d & 0x0000fffffffff000ull);
    d = l2[(iova >> 21) & 511u];
    if ((d & 3u) != 3u) return 0;
    const u64 *l3 = (const u64 *)fg_smmu_table(d & 0x0000fffffffff000ull);
    d = l3[(iova >> 12) & 511u];
    return (d & 3u) == 3u ? d : 0;
}

/* Every valid leaf a bank's tables hold, by IOVA: no blocks allowed, and the
 * levels above only as tables. */
static unsigned leaves(u64 ttbr, u64 iova_out[], u64 desc_out[], unsigned cap)
{
    unsigned n = 0;
    const u64 *l1 = (const u64 *)fg_smmu_table(ttbr & 0x0000fffffffff000ull);
    for (unsigned a = 0; a < 512; a++) {
        if (!(l1[a] & 1u)) continue;
        assert(a < 4u && (l1[a] & 3u) == 3u);           /* T0SZ 32: four L1 entries, tables only */
        const u64 *l2 = (const u64 *)fg_smmu_table(l1[a] & 0x0000fffffffff000ull);
        for (unsigned b = 0; b < 512; b++) {
            if (!(l2[b] & 1u)) continue;
            assert((l2[b] & 3u) == 3u);                 /* no 2 MiB blocks */
            const u64 *l3 = (const u64 *)fg_smmu_table(l2[b] & 0x0000fffffffff000ull);
            for (unsigned c = 0; c < 512; c++) {
                if (!(l3[c] & 1u)) continue;
                assert((l3[c] & 3u) == 3u);
                assert(n < cap);
                iova_out[n] = ((u64)a << 30) | ((u64)b << 21) | ((u64)c << 12);
                desc_out[n++] = l3[c];
            }
        }
    }
    return n;
}

static u64 ttbr_of(u32 bank) { return fg_smmu_r64(0x0c600000ul + CB_OFF(bank) + 0x20u); }

/* Valid match entries for a stream, and where they send it. */
static unsigned matches(u32 sid, u32 *s2cr_out)
{
    unsigned n = 0;
    for (u32 slot = 0; slot < 50u; slot++) {
        u32 smr = *reg(0x0c600000ul + SMR_OFF(slot));
        if (!(smr & FG_SMR_VALID) || ((smr ^ sid) & ~(smr >> 16) & 0x7fffu)) continue;
        if (s2cr_out) *s2cr_out = *reg(0x0c600000ul + S2CR_OFF(slot));
        n++;
    }
    return n;
}

static void expect_ipa_unmatched(void)
{
    for (unsigned i = 0; i < 3; i++) assert(matches(fg_ipa_smmu_sids[i], 0) == 0);
    assert(bypass_writes == 0);
}

static void test_confines_all_three(void)
{
    struct FgIpaSmmuPlan plan;
    reset_smmu();
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CONFINED);
    assert(bypass_writes == 0);
    for (unsigned i = 0; i < 3; i++) {
        u32 s2cr = 0xffffffffu, bank = plan.banks[i];
        assert(matches(fg_ipa_smmu_sids[i], &s2cr) == 1);
        assert(FG_S2CR_TYPE(s2cr) == 0u && (s2cr & 0xffu) == bank);   /* translate, own bank */
        assert(bank >= FG_IPA_SMMU_BANK_MIN && bank < 47u && bank != 3u);
        for (unsigned j = 0; j < i; j++) assert(plan.banks[j] != bank && plan.slots[j] != plan.slots[i]);
        u64 cb = 0x0c600000ul + CB_OFF(bank);
        assert(*reg(cb) == FG_IPA_CB_SCTLR && (*reg(cb) & 1u));
        assert(*reg(cb + 0x30u) == 0x803020u);                       /* T0SZ 32, EPD1 */
        assert((ttbr_of(bank) & 0x0000ffffffffffffull) == fg_ipa_smmu_l1(i));
        assert((ttbr_of(bank) >> 48) == 0x100u + bank);               /* own ASID */
        assert(*reg(0x0c600000ul + 0x1000u + 4u * bank) == 0x1f300u);
    }
    /* The display's and the copy engines' entries are untouched. */
    assert(*reg(0x0c600000ul + SMR_OFF(0)) == (FG_SMR_VALID | 0x420u) && *reg(0x0c600000ul + S2CR_OFF(0)) == 3u);
    assert(*reg(0x0c600000ul + S2CR_OFF(1)) == 47u && *reg(0x0c600000ul + CB_OFF(47)) == 1u);
    for (unsigned i = 0; i < 5; i++) assert(cleaned[i] >= 1);
}

static void test_ap_tables_map_only_imem_and_dma(void)
{
    struct FgIpaSmmuPlan plan;
    static u64 iova[1024], desc[1024];
    reset_smmu();
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CONFINED);
    u64 ttbr = ttbr_of(plan.banks[0]);
    unsigned n = leaves(ttbr, iova, desc, 1024);
    assert(n == FG_IPA_IMEM_BYTES / 4096u + FG_IPA_DMA_BYTES / 4096u);
    unsigned imem = 0, dma = 0;
    for (unsigned i = 0; i < n; i++) {
        u64 pa = desc[i] & 0x0000fffffffff000ull;
        assert((desc[i] & ~0x0000fffffffff000ull) == FG_IPA_PTE_RW);   /* RW, XN|PXN, AF, AttrIndx 0 */
        assert(desc[i] & (1ull << 54) && desc[i] & (1ull << 53));
        assert(!(desc[i] & (1ull << 7)));                               /* AP[2] = 0: writable */
        if (iova[i] >= FG_IPA_IMEM_PA && iova[i] < FG_IPA_IMEM_PA + FG_IPA_IMEM_BYTES) {
            assert(pa == iova[i]);                                      /* IMEM 1:1 */
            imem++;
        } else {
            assert(iova[i] >= FG_IPA_IOVA && iova[i] < FG_IPA_IOVA + FG_IPA_DMA_BYTES);
            assert(pa == FG_IPA_DMA_PA + (iova[i] - FG_IPA_IOVA));
            dma++;
        }
    }
    assert(imem == 2 && dma == 128);
    /* Next to the windows, and memory the IPA must never reach. */
    static const u64 outside[] = {
        0x0, FG_IPA_IMEM_PA - 4096u, FG_IPA_IMEM_PA + FG_IPA_IMEM_BYTES, FG_IPA_IOVA - 4096u,
        FG_IPA_IOVA + FG_IPA_DMA_BYTES, 0x40400000u, 0x46000000u /* SMEM */, 0x4ab00000u /* modem */,
        FG_IPA_FW_PA, 0xc0000000u /* seL4 */, FG_IPA_DMA_PA, FG_IPA_SMMU_L1_PA, 0xffffe000u,
        0x100000000ull,
    };
    for (unsigned i = 0; i < sizeof(outside) / sizeof(*outside); i++) assert(walk(ttbr, outside[i]) == 0);
    assert(walk(ttbr, FG_IPA_IOVA + 0x7f000u) == ((FG_IPA_DMA_PA + 0x7f000u) | FG_IPA_PTE_RW));
}

static void test_wlan_and_uc_map_nothing(void)
{
    struct FgIpaSmmuPlan plan;
    u64 iova[1], desc[1];
    reset_smmu();
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CONFINED);
    for (unsigned i = 1; i < 3; i++) {
        u64 ttbr = ttbr_of(plan.banks[i]);
        assert((ttbr & 0x0000ffffffffffffull) == FG_IPA_SMMU_EMPTY_L1_PA);
        assert(leaves(ttbr, iova, desc, 1) == 0);
        for (u64 a = 0; a < 0x100000000ull; a += 0x00200000u) assert(walk(ttbr, a) == 0);
    }
    for (unsigned k = 0; k < 512; k++) assert(pages[4][k] == 0);
}

static void test_failures_leave_ipa_off(void)
{
    struct FgIpaSmmuPlan plan;
    struct FgIpaSmmuHandoff rec;

    reset_smmu();
    *reg(0x0c600024ul) = 0x50000020u;                 /* another SMMU */
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_BAD_SMMU && writes == 0);
    expect_ipa_unmatched();

    reset_smmu();
    *reg(0x0c600000ul) = 0x00200000u;                 /* unmatched streams would bypass */
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_BAD_SMMU && writes == 0);

    reset_smmu();
    *reg(0x0c600000ul + SMR_OFF(9)) = FG_SMR_VALID | 0x141u; /* someone else's entry */
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CLAIMED && writes == 0);
    fg_ipa_smmu_record(&rec, &plan);
    assert(!fg_ipa_smmu_confined(&rec));

    reset_smmu();
    *reg(0x0c600000ul + SMR_OFF(5)) = FG_SMR_VALID | 0x100u | (0x7fu << 16); /* masks 0x100..0x17f */
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CLAIMED && writes == 0);

    reset_smmu();
    for (u32 n = 2; n < 48u; n++) *reg(0x0c600000ul + SMR_OFF(n)) = FG_SMR_VALID | (0x600u + n);
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_NO_SMR && writes == 0);
    expect_ipa_unmatched();

    reset_smmu();
    for (u32 b = 4; b < 46u; b++) *reg(0x0c600000ul + CB_OFF(b)) = 1u;  /* only bank 46 left */
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_NO_BANK && writes == 0);

    /* Banks below 4 are not used: the supervisor cannot read them. */
    reset_smmu();
    for (u32 b = 4; b < 47u; b++) *reg(0x0c600000ul + CB_OFF(b)) = 1u;
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_NO_BANK);

    /* The third bank does not turn on: all three end up off again. */
    reset_smmu();
    stuck_at[stuck_n++] = CB_OFF(44);
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_BANK_FAIL);
    for (unsigned i = 0; i < 3; i++) assert(!(*reg(0x0c600000ul + CB_OFF(plan.banks[i])) & 1u));
    expect_ipa_unmatched();

    /* A bank keeps M but not its table. */
    reset_smmu();
    stuck_at[stuck_n++] = CB_OFF(45) + 0x20u;
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_BANK_FAIL);
    expect_ipa_unmatched();

    /* The third stream's match entry does not take: the first two are
     * withdrawn, their routes set to fault, and the banks turned off. */
    reset_smmu();
    stuck_at[stuck_n++] = SMR_OFF(4);
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_SMR_FAIL);
    expect_ipa_unmatched();
    for (unsigned i = 0; i < 2; i++) {
        assert(*reg(0x0c600000ul + S2CR_OFF(plan.slots[i])) == FG_S2CR_FAULT);
        assert(!(*reg(0x0c600000ul + CB_OFF(plan.banks[i])) & 1u));
    }
    fg_ipa_smmu_record(&rec, &plan);
    assert(rec.magic == FG_IPA_SMMU_HANDOFF_MAGIC && rec.status == FG_IPA_SMMU_SMR_FAIL);
    assert(!fg_ipa_smmu_confined(&rec));
}

static void test_record(void)
{
    struct FgIpaSmmuPlan plan;
    struct FgIpaSmmuHandoff rec;
    memset(&rec, 0, sizeof(rec));
    assert(!fg_ipa_smmu_confined(&rec));             /* the loader never ran */
    reset_smmu();
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CONFINED);
    fg_ipa_smmu_record(&rec, &plan);
    assert(fg_ipa_smmu_confined(&rec));
    assert((rec.banks & 0xffu) == plan.banks[0] && ((rec.banks >> 8) & 0xffu) == plan.banks[1] &&
           ((rec.banks >> 16) & 0xffu) == plan.banks[2]);
    assert((rec.smrs & 0xffu) == plan.slots[0] && (rec.smrs >> 16 & 0xffu) == plan.slots[2]);
    rec.magic = 0;
    assert(!fg_ipa_smmu_confined(&rec));
    _Static_assert(FG_IPA_SMMU_HANDOFF_OFFSET + sizeof(struct FgIpaSmmuHandoff) <= 4096u, "record in the page");
}

/* A second boot, or a loader run after a warm reset, finds its own earlier
 * entries valid: it must not stack a second set on top. */
static void test_rerun_refuses(void)
{
    struct FgIpaSmmuPlan plan;
    reset_smmu();
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CONFINED);
    writes = 0;
    assert(fg_ipa_smmu_confine(&plan) == FG_IPA_SMMU_CLAIMED && writes == 0);
}

int main(void)
{
    test_confines_all_three();
    test_ap_tables_map_only_imem_and_dma();
    test_wlan_and_uc_map_nothing();
    test_failures_leave_ipa_off();
    test_record();
    test_rerun_refuses();
    printf("ipa_smmu: all passed\n");
    return 0;
}
