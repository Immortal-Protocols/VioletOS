/* How apps_smmu routes a stream, read back from the SMMU's own registers:
 * the supervisor reports it for every device whose DMA the loader confines
 * (fogona_supervisor.h fg_report_dma), and counts the entries that still let
 * a device reach memory without translation. Reads only. The host test
 * (test_dma_smmu.c) runs the same code on a fake SMMU. */
#pragma once

enum FgSmmuRoute {
    FG_ROUTE_UNMATCHED   = 0u, /* no entry: sCR0.USFCFG faults the stream */
    FG_ROUTE_CONFINED    = 1u, /* translated through our table */
    FG_ROUTE_OTHER_TABLE = 2u, /* translated, but through some other table */
    FG_ROUTE_BANK_OFF    = 3u, /* routed to a bank that is off: no translation */
    FG_ROUTE_BYPASS      = 4u, /* S2CR bypass */
    FG_ROUTE_FAULT       = 5u, /* S2CR fault: no access */
    FG_ROUTE_UNREADABLE  = 6u, /* routed to a bank the supervisor cannot read */
    FG_ROUTE_MULTI       = 7u, /* several entries match */
};

/* FSR bits that record a fault: MULTI, SS, UUT, ASF, TLBLKF, TLBMCF, EF, PF,
 * AFF, TF. Bits 9..10 (FORMAT) read 0x400 with no fault at all. */
#define FG_FSR_FAULTS 0xc00001feu

/* Register reads: GR0 by offset, and a context bank's register (returns 0
 * if that bank is not readable). */
struct FgSmmuView {
    void *ctx;
    unsigned (*gr0)(void *ctx, unsigned off);
    int (*cb)(void *ctx, unsigned bank, unsigned off, unsigned *value);
};

struct FgStreamRoute {
    unsigned route;   /* enum FgSmmuRoute */
    unsigned shared;  /* the matching entry also matches other streams */
    unsigned slot, bank;
    unsigned fsr, fsynr0;   /* fsr: fault bits only (FG_FSR_FAULTS) */
    unsigned long long far;
};

static inline int fg_smr_covers(unsigned smr, unsigned sid)
{
    return (smr & 0x80000000u) && ((((smr ^ sid) & ~(smr >> 16)) & 0x7fffu) == 0u);
}

/* What an entry's S2CR does with a stream, given the table we expect. */
static inline unsigned fg_s2cr_route(const struct FgSmmuView *v, unsigned s2cr,
                                     unsigned long long expect_l1, struct FgStreamRoute *out)
{
    unsigned type = (s2cr >> 16) & 3u, bank = s2cr & 0xffu, sctlr, lo, hi;
    if (out) out->bank = bank;
    if (type == 1u) return FG_ROUTE_BYPASS;
    if (type != 0u) return FG_ROUTE_FAULT;
    if (!v->cb(v->ctx, bank, 0x00u, &sctlr)) return FG_ROUTE_UNREADABLE;
    if (!(sctlr & 1u)) return FG_ROUTE_BANK_OFF;
    if (!v->cb(v->ctx, bank, 0x20u, &lo) || !v->cb(v->ctx, bank, 0x24u, &hi))
        return FG_ROUTE_UNREADABLE;
    if (out) {
        v->cb(v->ctx, bank, 0x58u, &out->fsr);
        out->fsr &= FG_FSR_FAULTS;
        v->cb(v->ctx, bank, 0x68u, &out->fsynr0);
        unsigned far_lo = 0, far_hi = 0;
        v->cb(v->ctx, bank, 0x60u, &far_lo);
        v->cb(v->ctx, bank, 0x64u, &far_hi);
        out->far = ((unsigned long long)far_hi << 32) | far_lo;
    }
    unsigned long long ttbr = (((unsigned long long)hi << 32) | lo) & 0x0000ffffffffffffull;
    return expect_l1 && ttbr == expect_l1 ? FG_ROUTE_CONFINED : FG_ROUTE_OTHER_TABLE;
}

static inline void fg_stream_route(const struct FgSmmuView *v, unsigned sid,
                                   unsigned long long expect_l1, struct FgStreamRoute *out)
{
    unsigned found = 0u;
    out->route = FG_ROUTE_UNMATCHED;
    out->shared = out->slot = out->bank = out->fsr = out->fsynr0 = 0u;
    out->far = 0ull;
    for (unsigned n = 0u; n < 50u; n++) {
        unsigned smr = v->gr0(v->ctx, 0x800u + 4u * n);
        if (!fg_smr_covers(smr, sid)) continue;
        if (found++) {
            out->route = FG_ROUTE_MULTI;
            return;
        }
        out->slot = n;
        out->shared = smr != (0x80000000u | sid);
    }
    if (found)
        out->route = fg_s2cr_route(v, v->gr0(v->ctx, 0xc00u + 4u * out->slot), expect_l1, out);
}

/* Valid entries that let a device reach memory untranslated (S2CR bypass, or
 * a bank that is off), entries routed to a bank the supervisor cannot read,
 * and the first bypassing entry's SMR. */
struct FgBypassAudit {
    unsigned bypass, unknown, first;
};

static inline void fg_smmu_audit(const struct FgSmmuView *v, struct FgBypassAudit *a)
{
    a->bypass = a->unknown = a->first = 0u;
    for (unsigned n = 0u; n < 50u; n++) {
        unsigned smr = v->gr0(v->ctx, 0x800u + 4u * n);
        if (!(smr & 0x80000000u)) continue;
        unsigned r = fg_s2cr_route(v, v->gr0(v->ctx, 0xc00u + 4u * n), 0ull, 0);
        if (r == FG_ROUTE_BYPASS || r == FG_ROUTE_BANK_OFF) {
            if (!a->bypass++) a->first = smr;
        } else if (r == FG_ROUTE_UNREADABLE) {
            a->unknown++;
        }
    }
}
