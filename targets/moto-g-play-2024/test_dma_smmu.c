/* Host tests for loader/dma_smmu.h and smmu_route.h on a fake apps_smmu:
 * taking over the route ABL left for a device stream, the tables mapping
 * exactly the device's DMA windows, failing closed, and the supervisor's
 * route report and bypass audit. Also checks that dma_windows.h still
 * names the buffers ufs.rs hands the controller. */
#include <assert.h>
#include <stdint.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

#include "dma_windows.h"
#include "smmu_route.h"

typedef uint64_t u64;
typedef uint32_t u32;

#define SMMU_BYTES 0x70000u
static u32 regs[SMMU_BYTES / 4u];
static u32 stuck_at[8];
static unsigned stuck_n, bypass_writes, writes;
static u32 order[16];        /* offsets of the last writes to SMR/S2CR, in order */
static unsigned order_n;

#define TABLES 6
static u64 pages[TABLES][512];
static const u64 page_pa[TABLES] = {
    FG_DMA_UFS_L1_PA, FG_DMA_UFS_L2_PA, FG_DMA_UFS_L3_PA, FG_DMA_USB_L1_PA, FG_DMA_USB_L2_PA, FG_DMA_USB_L3_PA,
};
static unsigned cleaned[TABLES];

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
    if (off >= 0x800u && off < 0xc00u + 4u * 50u && order_n < 16) order[order_n++] = (u32)off;
    if (off >= 0xc00u && off < 0xc00u + 4u * 50u && ((v >> 16) & 3u) == 1u) bypass_writes++;
    if (off >= 0x40000u && (off & 0xfffu) == 0x58u) { *reg(pa) &= ~v; return; }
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
    for (unsigned i = 0; i < TABLES; i++)
        if (page_pa[i] == pa) return pages[i];
    assert(!"page table outside the reserved pages");
    return 0;
}
static void fg_smmu_clean(u64 pa, u64 bytes)
{
    for (unsigned i = 0; i < TABLES; i++)
        if (page_pa[i] >= pa && page_pa[i] + 4096u <= pa + bytes) cleaned[i]++;
}

#include "loader/dma_smmu.h"

#define SMR_OFF(n)  (0x800u + 4u * (n))
#define S2CR_OFF(n) (0xc00u + 4u * (n))
#define CB_OFF(b)   (0x40000u + 4096u * (b))
#define R(off)      (*reg(0x0c600000ul + (off)))

static const struct FgDmaWindow ufs_windows[] = {
    { FG_DMA_UFS_DESC_PA, FG_DMA_UFS_DESC_BYTES },
    { FG_DMA_UFS_RUN_PA, FG_DMA_UFS_RUN_BYTES },
};
static const struct FgDmaStream ufs = {
    FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, FG_DMA_UFS_L2_PA, FG_DMA_UFS_L3_PA, ufs_windows, 2u,
};

static const struct FgDmaWindow usb_windows[] = {
    { FG_DMA_USB_EVT_PA, FG_DMA_USB_CTRL_BYTES },
    { FG_DMA_USB_INSTALL_PA, FG_DMA_USB_INSTALL_BYTES },
};
static const struct FgDmaStream usb = {
    FG_DMA_SID_USB, FG_DMA_USB_L1_PA, FG_DMA_USB_L2_PA, FG_DMA_USB_L3_PA, usb_windows, 2u,
};

/* The phone as ABL may leave it: the display on CB3, UFS and USB matched
 * exactly and bypassing the SMMU, the rest free with a reset S2CR of bypass. */
static void reset_smmu(void)
{
    memset(regs, 0, sizeof(regs));
    memset(pages, 0xa5, sizeof(pages));
    memset(cleaned, 0, sizeof(cleaned));
    stuck_n = bypass_writes = writes = order_n = 0;
    R(0x0) = 0x00200400u;
    R(0x20) = 0x4c017e32u;
    R(0x24) = 0x50000030u;
    for (u32 n = 0; n < 50u; n++) R(S2CR_OFF(n)) = 1u << 16;
    R(SMR_OFF(0)) = FG_SMR_VALID | 0x420u; R(S2CR_OFF(0)) = 3u; R(CB_OFF(3)) = 1u;
    R(SMR_OFF(1)) = FG_SMR_VALID | FG_DMA_SID_UFS;  /* S2CR stays bypass */
    R(SMR_OFF(2)) = FG_SMR_VALID | FG_DMA_SID_USB;
}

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

static unsigned leaves(u64 ttbr, u64 *iova, u64 *desc, unsigned cap)
{
    unsigned n = 0;
    const u64 *l1 = (const u64 *)fg_smmu_table(ttbr & 0x0000fffffffff000ull);
    for (unsigned a = 0; a < 512; a++) {
        if (!(l1[a] & 1u)) continue;
        assert(a < 4u && (l1[a] & 3u) == 3u);
        const u64 *l2 = (const u64 *)fg_smmu_table(l1[a] & 0x0000fffffffff000ull);
        for (unsigned b = 0; b < 512; b++) {
            if (!(l2[b] & 1u)) continue;
            assert((l2[b] & 3u) == 3u);
            const u64 *l3 = (const u64 *)fg_smmu_table(l2[b] & 0x0000fffffffff000ull);
            for (unsigned c = 0; c < 512; c++) {
                if (!(l3[c] & 1u)) continue;
                assert((l3[c] & 3u) == 3u && n < cap);
                iova[n] = ((u64)a << 30) | ((u64)b << 21) | ((u64)c << 12);
                desc[n++] = l3[c];
            }
        }
    }
    return n;
}

/* The supervisor's view of the fake: banks 0..47 readable, as on the phone. */
static unsigned view_gr0(void *ctx, unsigned off) { (void)ctx; return R(off); }
static int view_cb(void *ctx, unsigned bank, unsigned off, unsigned *value)
{
    (void)ctx;
    if (bank > 47u) return 0;
    *value = R(CB_OFF(bank) + off);
    return 1;
}
static const struct FgSmmuView view = {0, view_gr0, view_cb};

static unsigned route_of(u32 sid, u64 l1)
{
    struct FgStreamRoute r;
    fg_stream_route(&view, sid, l1, &r);
    return r.route;
}

static void test_takes_over_abl_bypass(void)
{
    struct FgDmaResult r;
    struct FgBypassAudit a;
    static u64 iova[64], desc[64];
    reset_smmu();
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 2 && a.first == (FG_SMR_VALID | FG_DMA_SID_UFS));
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_BYPASS);

    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_CONFINED);
    assert(r.slot == 1 && r.before == (1u << 16) && r.bank == 47u);
    assert(bypass_writes == 0);
    /* One write moved the route: the entry itself was never invalid. */
    assert(order_n == 1 && order[0] == S2CR_OFF(1));
    assert(R(SMR_OFF(1)) == (FG_SMR_VALID | FG_DMA_SID_UFS) && R(S2CR_OFF(1)) == 47u);
    assert(R(CB_OFF(47)) == FG_CB_SCTLR_ON && R(CB_OFF(47) + 0x30) == FG_CB_TCR_4G);
    for (unsigned i = 0; i < 3; i++) assert(cleaned[i] == 1);

    u64 ttbr = fg_smmu_r64(0x0c600000ul + CB_OFF(47) + 0x20);
    assert((ttbr & 0x0000ffffffffffffull) == FG_DMA_UFS_L1_PA && (ttbr >> 48) == 0x100u + 47u);
    unsigned n = leaves(ttbr, iova, desc, 64);
    assert(n == (FG_DMA_UFS_DESC_BYTES + FG_DMA_UFS_RUN_BYTES) / 4096u);
    for (unsigned i = 0; i < n; i++) {
        u64 pa = desc[i] & 0x0000fffffffff000ull;
        assert(pa == iova[i]);                                 /* 1:1 */
        assert((desc[i] & ~0x0000fffffffff000ull) == FG_PTE_RW_XN);
        assert((iova[i] >= FG_DMA_UFS_DESC_PA && iova[i] < FG_DMA_UFS_DESC_PA + FG_DMA_UFS_DESC_BYTES) ||
               (iova[i] >= FG_DMA_UFS_RUN_PA && iova[i] < FG_DMA_UFS_RUN_PA + FG_DMA_UFS_RUN_BYTES));
    }
    static const u64 outside[] = {
        FG_DMA_UFS_DESC_PA - 4096u, FG_DMA_UFS_DESC_PA + FG_DMA_UFS_DESC_BYTES,
        FG_DMA_UFS_RUN_PA - 4096u, FG_DMA_UFS_RUN_PA + FG_DMA_UFS_RUN_BYTES,
        0xc5013000u /* the root key */, 0xc5000000u, 0xc0000000u /* seL4 */, 0xc0400000u,
        0xf4000000u, 0xd0000000u, 0x5c000000u, FG_DMA_UFS_L1_PA, 0x0, 0xfffff000u,
    };
    for (unsigned i = 0; i < sizeof(outside) / sizeof(*outside); i++) assert(walk(ttbr, outside[i]) == 0);

    struct FgStreamRoute rr;
    fg_stream_route(&view, FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, &rr);
    assert(rr.route == FG_ROUTE_CONFINED && rr.bank == 47u && rr.slot == 1u && !rr.shared && rr.fsr == 0);
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 1 && a.first == (FG_SMR_VALID | FG_DMA_SID_USB)); /* USB still as ABL left it */

    /* FSR's FORMAT field reads 0x400 with no fault (as on the phone). */
    R(CB_OFF(47) + 0x58) = 0x400u; R(CB_OFF(47) + 0x60) = 0x77fdffeeu;
    fg_stream_route(&view, FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, &rr);
    assert(rr.route == FG_ROUTE_CONFINED && rr.fsr == 0u);
    /* A fault shows with its address. */
    R(CB_OFF(47) + 0x58) = 0x402u; R(CB_OFF(47) + 0x60) = 0xc5013000u; R(CB_OFF(47) + 0x68) = 0x11u;
    fg_stream_route(&view, FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, &rr);
    assert(rr.fsr == 2u && rr.far == 0xc5013000u && rr.fsynr0 == 0x11u);
}

static void test_abl_bank_and_no_entry(void)
{
    struct FgDmaResult r;
    /* ABL translates UFS through a bank of its own, with its own table. */
    reset_smmu();
    R(S2CR_OFF(1)) = 20u; R(CB_OFF(20)) = 1u; R(CB_OFF(20) + 0x20) = 0x80000000u;
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_OTHER_TABLE);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_CONFINED && r.before == 20u && r.bank == 47u);
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_CONFINED);

    /* ABL routes it to a bank that is off: no translation, counted as bypass. */
    reset_smmu();
    R(S2CR_OFF(1)) = 21u;
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_BANK_OFF);
    struct FgBypassAudit a;
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 2);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_CONFINED && r.bank == 47u);

    /* No entry at all: a new one, S2CR written before the entry is valid. */
    reset_smmu();
    R(SMR_OFF(1)) = 0;
    assert(route_of(FG_DMA_SID_UFS, 0) == FG_ROUTE_UNMATCHED);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_CONFINED && r.before == 0xffffffffu);
    assert(r.slot == 1 && order_n == 2 && order[0] == S2CR_OFF(1) && order[1] == SMR_OFF(1));
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_CONFINED && bypass_writes == 0);
}

static void test_not_ours_to_change(void)
{
    struct FgDmaResult r;
    struct FgStreamRoute rr;
    reset_smmu();
    R(0x24) = 0x50000020u;
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_BAD_SMMU && writes == 0);

    /* A masked entry also routes 0x101..0x103: not this device's alone. */
    reset_smmu();
    R(SMR_OFF(1)) = FG_SMR_VALID | FG_DMA_SID_UFS | (3u << 16);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_SHARED && writes == 0);
    fg_stream_route(&view, FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, &rr);
    assert(rr.route == FG_ROUTE_BYPASS && rr.shared);

    reset_smmu();
    R(SMR_OFF(7)) = FG_SMR_VALID | 0x100u | (0xffu << 16);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_MULTI && writes == 0);
    assert(route_of(FG_DMA_SID_UFS, 0) == FG_ROUTE_MULTI);

    /* Every entry taken and none matches. */
    reset_smmu();
    R(SMR_OFF(1)) = 0;
    for (u32 n = 1; n < 50u; n++) R(SMR_OFF(n)) = FG_SMR_VALID | (0x600u + n);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_NO_SMR && writes == 0);
}

static void test_fails_closed(void)
{
    struct FgDmaResult r;
    /* No free bank: ABL's bypass becomes a fault. */
    reset_smmu();
    for (u32 b = 4; b < 48u; b++) R(CB_OFF(b)) = 1u;
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_NO_BANK);
    assert(R(S2CR_OFF(1)) == FG_S2CR_FAULT && bypass_writes == 0);
    assert(route_of(FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA) == FG_ROUTE_FAULT);

    /* The bank does not turn on: fault, and the bank is left off. */
    reset_smmu();
    stuck_at[stuck_n++] = CB_OFF(47);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_BANK_FAIL);
    assert(R(S2CR_OFF(1)) == FG_S2CR_FAULT && !(R(CB_OFF(47)) & 1u));

    /* A new entry does not take: it is withdrawn and its route set to fault. */
    reset_smmu();
    R(SMR_OFF(1)) = 0;
    stuck_at[stuck_n++] = SMR_OFF(1);
    assert(fg_dma_smmu_confine(&ufs, &r) == FG_DMA_SMMU_SMR_FAIL);
    assert(R(SMR_OFF(1)) == 0 && R(S2CR_OFF(1)) == FG_S2CR_FAULT && !(R(CB_OFF(47)) & 1u));
    assert(route_of(FG_DMA_SID_UFS, 0) == FG_ROUTE_UNMATCHED);

    /* A window that leaves its 2 MiB block is refused, closed. */
    reset_smmu();
    static const struct FgDmaWindow wide[] = { { 0xc51ff000u, 0x2000u } };
    const struct FgDmaStream bad = { FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, FG_DMA_UFS_L2_PA, FG_DMA_UFS_L3_PA, wide, 1u };
    assert(fg_dma_smmu_confine(&bad, &r) == FG_DMA_SMMU_BAD_WINDOW && R(S2CR_OFF(1)) == FG_S2CR_FAULT);
    static const struct FgDmaWindow odd[] = { { 0xc5008800u, 0x1000u } };
    const struct FgDmaStream bad2 = { FG_DMA_SID_UFS, FG_DMA_UFS_L1_PA, FG_DMA_UFS_L2_PA, FG_DMA_UFS_L3_PA, odd, 1u };
    reset_smmu();
    assert(fg_dma_smmu_confine(&bad2, &r) == FG_DMA_SMMU_BAD_WINDOW);
}

static void test_report_edges(void)
{
    struct FgBypassAudit a;
    reset_smmu();
    R(S2CR_OFF(1)) = 50u;                             /* a bank the supervisor cannot read */
    assert(route_of(FG_DMA_SID_UFS, 0) == FG_ROUTE_UNREADABLE);
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 1 && a.unknown == 1);
    R(S2CR_OFF(1)) = FG_S2CR_FAULT;
    assert(route_of(FG_DMA_SID_UFS, 0) == FG_ROUTE_FAULT);
    R(S2CR_OFF(2)) = FG_S2CR_FAULT;
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 0 && a.unknown == 0 && a.first == 0);
    /* The display's bank on, with no table we know: another table, not bypass. */
    assert(route_of(0x420u, 0) == FG_ROUTE_OTHER_TABLE);
}

/* Both streams, as the loader runs them: each its own bank and table, USB
 * mapping its 22 pages and nothing else, and no bypass left for either. */
static void test_usb_and_ufs(void)
{
    struct FgDmaResult ru, rs;
    struct FgBypassAudit a;
    static u64 iova[64], desc[64];
    reset_smmu();
    assert(fg_dma_smmu_confine(&ufs, &ru) == FG_DMA_SMMU_CONFINED);
    assert(fg_dma_smmu_confine(&usb, &rs) == FG_DMA_SMMU_CONFINED);
    assert(ru.bank == 47u && rs.bank == 46u && rs.slot == 2u && rs.before == (1u << 16));
    fg_smmu_audit(&view, &a);
    assert(a.bypass == 0 && a.unknown == 0 && bypass_writes == 0);
    assert(route_of(FG_DMA_SID_USB, FG_DMA_USB_L1_PA) == FG_ROUTE_CONFINED);
    assert(route_of(FG_DMA_SID_USB, FG_DMA_UFS_L1_PA) == FG_ROUTE_OTHER_TABLE);
    u64 ttbr = fg_smmu_r64(0x0c600000ul + CB_OFF(46) + 0x20);
    unsigned n = leaves(ttbr, iova, desc, 64);
    assert(n == 6u + 16u);
    for (unsigned i = 0; i < n; i++) {
        assert((desc[i] & 0x0000fffffffff000ull) == iova[i] && (desc[i] & ~0x0000fffffffff000ull) == FG_PTE_RW_XN);
        assert((iova[i] >= FG_DMA_USB_EVT_PA && iova[i] < FG_DMA_USB_EVT_PA + FG_DMA_USB_CTRL_BYTES) ||
               (iova[i] >= FG_DMA_USB_INSTALL_PA && iova[i] < FG_DMA_USB_INSTALL_PA + FG_DMA_USB_INSTALL_BYTES));
    }
    static const u64 outside[] = {
        FG_DMA_UFS_RUN_PA, FG_DMA_UFS_DESC_PA, 0xc5906000u, 0xc590f000u, 0xc5920000u, 0xc58ff000u,
        0xc5013000u, 0xc0000000u, 0xf4000000u, 0xd0000000u,
    };
    for (unsigned i = 0; i < sizeof(outside) / sizeof(*outside); i++) assert(walk(ttbr, outside[i]) == 0);
    /* And UFS cannot reach USB's pages. */
    assert(walk(fg_smmu_r64(0x0c600000ul + CB_OFF(47) + 0x20), FG_DMA_USB_EVT_PA) == 0);
}

/* No window or table page overlaps another reserved region, or another. */
static void test_layout(void)
{
    static const struct { u64 lo, hi; } used[] = {
        {0xc5000000u, 0xc5008000u}, {0xc500a000u, 0xc5100000u}, {0xc5110000u, 0xc5230000u},
        {0xc5300000u, 0xc5900000u},                                  /* catalogs */
        {0xc5a00000u, 0xc5a10000u}, {0xc5c01000u, 0xc5e01000u},      /* PAS metadata, RMTFS */
        {0xc6000000u, 0xc6500000u}, {0xc6600000u, 0xc6803000u},      /* memshare, WLAN DMA .. handoff */
        {0xc6900000u, 0xc6a00000u},                                  /* audio, IPA, camera, FastRPC, MDSS tables, DMA */
    };
    static const struct { u64 lo, hi; } ours[] = {
        {FG_DMA_UFS_DESC_PA, FG_DMA_UFS_DESC_PA + FG_DMA_UFS_DESC_BYTES},
        {FG_DMA_UFS_RUN_PA, FG_DMA_UFS_RUN_PA + FG_DMA_UFS_RUN_BYTES},
        {FG_DMA_USB_EVT_PA, FG_DMA_USB_EVT_PA + FG_DMA_USB_CTRL_BYTES},
        {FG_DMA_USB_INSTALL_PA, FG_DMA_USB_INSTALL_PA + FG_DMA_USB_INSTALL_BYTES},
        {FG_DMA_UFS_L1_PA, FG_DMA_UFS_L3_PA + 4096u}, {FG_DMA_USB_L1_PA, FG_DMA_USB_L3_PA + 4096u},
    };
    for (unsigned i = 0; i < 6; i++) {
        for (unsigned j = 0; j < 6; j++)
            assert(i == j || ours[i].hi <= ours[j].lo || ours[j].hi <= ours[i].lo);
        for (unsigned j = 0; j < sizeof(used) / sizeof(*used); j++) {
            if (i < 2) continue; /* UFS's windows are Storage's own pages in the scratch region */
            assert(ours[i].hi <= used[j].lo || used[j].hi <= ours[i].lo);
        }
    }
    assert(FG_DMA_USB_EP0_PA == FG_DMA_USB_EVT_PA + 4096u && FG_DMA_USB_SCRATCH_PA == FG_DMA_USB_EP0_PA + 4096u);
    assert(FG_DMA_USB_SCRATCH_PA + 4u * 4096u == FG_DMA_USB_EVT_PA + FG_DMA_USB_CTRL_BYTES);
    assert(FG_DMA_USB_INSTALL_BYTES == 16u * 4096u && (FG_DMA_USB_INSTALL_PA & 0xffffu) == 0u);
}

static char *slurp(const char *path, size_t *len)
{
    FILE *f = fopen(path, "r");
    if (!f) { fprintf(stderr, "dma_smmu: run from the repository root (%s)\n", path); exit(1); }
    static char buf[2][1 << 20];
    static int which;
    char *src = buf[which++ & 1];
    *len = fread(src, 1, sizeof(buf[0]) - 1, f);
    fclose(f);
    src[*len] = 0;
    return src;
}

/* The supervisor gives the USB controller only the fixed pages. */
static void test_usb_pages_are_fixed(void)
{
    size_t len;
    const char *src = slurp("targets/moto-g-play-2024/fogona_supervisor.h", &len);
    assert(strstr(src, "fg_pa_evt = FG_DMA_USB_EVT_PA;") && strstr(src, "fg_pa_ep0 = FG_DMA_USB_EP0_PA;"));
    assert(strstr(src, "fg_scratch[i] = FG_DMA_USB_SCRATCH_PA + i * PAGE;"));
    assert(strstr(src, "fg_install_pa[i] = FG_DMA_USB_INSTALL_PA + i * PAGE;"));
    assert(strstr(src, "device(0, FG_DMA_USB_EVT_PA, FG_VA_DMA_EVT, 12);"));
    assert(strstr(src, "device(0, FG_DMA_USB_EP0_PA, FG_VA_DMA_EP0, 12);"));
    assert(strstr(src, "device(0, FG_DMA_USB_INSTALL_PA, 0x0c0f0000u, 16);"));
    /* No other assignment gives the controller an address. */
    unsigned evt = 0, ep0 = 0, install = 0, scratch = 0;
    for (const char *p = src; (p = strstr(p, "fg_pa_evt = ")) != 0; p++) evt++;
    for (const char *p = src; (p = strstr(p, "fg_pa_ep0 = ")) != 0; p++) ep0++;
    for (const char *p = src; (p = strstr(p, "fg_install_pa[")) != 0; p++) if (strstr(p, "] = ") == strchr(p, ']')) install++;
    for (const char *p = src; (p = strstr(p, "fg_scratch[i] = ")) != 0; p++) scratch++;
    assert(evt == 1 && ep0 == 1 && install == 1 && scratch == 1);
    /* Endpoint 0's buffers are inside its page or an install page. */
    for (const char *p = src; (p = strstr(p, "fg_ep0_trb(")) != 0; p++) {
        if (!strncmp(p - 12, "static void ", 12)) continue;
        const char *arg = strchr(p, ',') + 1;
        while (*arg == ' ') arg++;
        assert(!strncmp(arg, "fg_pa_ep0 + ", 12) || !strncmp(arg, "data ? fg_install_pa[", 21));
    }
}

/* ufs.rs must still hand the controller only what dma_windows.h maps. */
static void test_windows_match_ufs_rs(void)
{
    FILE *f = fopen("targets/moto-g-play-2024/ufs.rs", "r");
    if (!f) { fprintf(stderr, "dma_smmu: run from the repository root\n"); exit(1); }
    static char src[1 << 17];
    size_t len = fread(src, 1, sizeof(src) - 1, f);
    fclose(f);
    src[len] = 0;
    char want[128];
    snprintf(want, sizeof(want), "const DMA_PA: u32 = 0x%08x;", FG_DMA_UFS_DESC_PA);
    assert(strstr(src, want));
    snprintf(want, sizeof(want), "const RUN_PA: u32 = 0x%08x;", FG_DMA_UFS_RUN_PA);
    assert(strstr(src, want));
    snprintf(want, sizeof(want), "pub const RUN_BLOCKS: usize = %u;", FG_DMA_UFS_RUN_BYTES / 4096u);
    assert(strstr(src, want));
    assert(strstr(src, "const BLOCK: usize = 4096;") && strstr(src, "const BUF: usize = DMA + BLOCK;"));
    assert(FG_DMA_UFS_DESC_BYTES == 2u * 4096u);
    /* Every physical address ufs.rs puts in a descriptor is one of these. */
    for (const char *p = src; (p = strstr(p, "_PA")) != 0; p++) {
        const char *s = p;
        while (s > src && (s[-1] == '_' || (s[-1] >= 'A' && s[-1] <= 'Z'))) s--;
        assert(!strncmp(s, "DMA_PA", 6) || !strncmp(s, "RUN_PA", 6));
    }
}

int main(void)
{
    test_takes_over_abl_bypass();
    test_abl_bank_and_no_entry();
    test_not_ours_to_change();
    test_fails_closed();
    test_report_edges();
    test_windows_match_ufs_rs();
    test_usb_and_ufs();
    test_layout();
    test_usb_pages_are_fixed();
    printf("dma_smmu: all passed\n");
    return 0;
}
