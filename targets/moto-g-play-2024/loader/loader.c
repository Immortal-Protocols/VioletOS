/* VioletOS AArch64 seL4 loader for Moto G Play 2024 (fogona).
 *
 * Entered at EL1 with MMU/D-cache off. Prepares clean DRAM regions for:
 *   - Open apps' sockets (0xc4000000..0xc4a43000), zeroed
 *   - Virtual device + catalog scratch (0xc5000000..0xc5900000), VRK1
 *   - /apps initfs.cpio (0xd0000000)
 *   - seL4 kernel ELF (0xc0000000)
 *   - VioletOS Supervisor root task binary (0xc0400000, ROOT_BYTES window)
 * Builds 4 KiB-granule boot page tables matching seL4's MAIR/kernel window,
 * turns on the MMU, and enters seL4.
 */

#pragma GCC visibility push(hidden)

typedef unsigned long u64;
typedef unsigned int u32;
typedef unsigned short u16;
typedef unsigned char u8;

#define PSTORE_CONSOLE      0xaf000000ul
#include "../reset_trace.h"
#define PSTORE_CONSOLE_SIZE FG_TRACE_OFFSET
#define PSTORE_SIG          0x43474244u

#ifndef ROOT_PA
#define ROOT_PA    0xc0400000ul
#endif
#ifndef ROOT_BYTES
#define ROOT_BYTES 0x00200000ul
#endif
#ifndef ROOT_ENTRY
#define ROOT_ENTRY 0x00100000ul
#endif
#ifndef VIOLET_CORES
#define VIOLET_CORES 1
#endif

#define SCRATCH_PA   0xc5000000ul
#define SCRATCH_SIZE 0x00900000ul
/* Open apps' sockets (fogona_supervisor.h FG_PA_NET, NET_EXTENT): zeroed so
   no slot of an earlier boot survives a restart. */
#define NET_PA       0xc4000000ul
#define NET_SIZE     0x00a43000ul
#define ROOT_KEY_PA  0xc5013000ul
#define APPS_PA      0xd0000000ul
#define FP_TA_PA     0xf2000000ul
#define FP_SHM_PA    0xf2400000ul

struct pstore_buf { volatile u32 sig, start, size; volatile u8 data[]; };
static u32 pstore_len;
static struct pstore_buf *pstore_zone;

static inline void pstore_sync(void) {
    pstore_zone->start = pstore_len;
    pstore_zone->size = pstore_len;
    pstore_zone->sig = PSTORE_SIG;
    __asm__ volatile("dsb sy" ::: "memory");
}
static inline void pstore_init(u64 base) {
    pstore_zone = (struct pstore_buf *)base;
    pstore_len = 0;
    pstore_sync();
}
static inline void pstore_putc(char c) {
    if (pstore_len < PSTORE_CONSOLE_SIZE - 16)
        pstore_zone->data[pstore_len++] = (u8)c;
}
static inline void pstore_puts(const char *s) { while (*s) pstore_putc(*s++); pstore_sync(); }
static inline void pstore_hex(u64 v) {
    static const char d[] = "0123456789abcdef";
    pstore_putc('0'); pstore_putc('x');
    int st = 0;
    for (int sh = 60; sh >= 0; sh -= 4) {
        u32 x = (u32)((v >> sh) & 15u);
        if (x || st || sh == 0) { pstore_putc(d[x]); st = 1; }
    }
    pstore_sync();
}

u64 read_counter(void);
u64 read_cntfrq(void);
void psci_reset(void);
u64 current_el(void);
void drop_to_el1(void (*entry)(u64), u64 arg);
void enter_kernel(u64, u64, u64, u64, u64, u64, u64 entry);
long psci_cpu_on(u64 mpidr, u64 entry_pa, u64 context_id);
void secondary_entry(void);

extern const u8 kernel_elf[], kernel_elf_end[];
extern const u8 root_bin[], root_bin_end[];
extern const u8 initfs_cpio[], initfs_cpio_end[];
extern const u8 vrk_blob[], vrk_blob_end[];
extern const u8 touch_fw_blob[], touch_fw_blob_end[];
extern const u8 modem_blob[], modem_blob_end[];
#ifdef FOGONA_WLAN_LOADER
#include "memory.h"
int fg_wlan_prepare(u8 *fdt, void (*log_value)(const char *, u64));
#endif
void fogona_modem_boot(const u8 *image, u64 size, void (*log_value)(const char *, u64));


static void log(const char *s) { pstore_puts(s); }
static void logx(const char *s, u64 v) { pstore_puts(s); pstore_hex(v); pstore_puts("\n"); }

static void die(const char *why) {
    log("loader: FATAL "); log(why); log("\n");
    u64 hz = read_cntfrq(), until = read_counter() + 2 * hz;
    while (read_counter() < until) {}
    psci_reset();
    for (;;) __asm__ volatile("wfe");
}

void loader_fault(u64 el, u64 esr, u64 elr, u64 far) {
    log("loader: EXCEPTION\n");
    logx("  EL  ", el);
    logx("  ESR ", esr);
    logx("  ELR ", elr);
    logx("  FAR ", far);
    die("exception");
}

static u64 rd(const u8 *p, int n) {
    u64 v = 0;
    for (int i = n - 1; i >= 0; i--) v = (v << 8) | p[i];
    return v;
}

static void fast_copy(u64 dst, const u8 *src, u64 n) {
    if (((dst | (u64)src) & 7ul) == 0) {
        volatile u64 *d64 = (volatile u64 *)dst;
        const u64 *s64 = (const u64 *)src;
        u64 words = n >> 3;
        for (u64 i = 0; i < words; i++) d64[i] = s64[i];
        dst += words << 3;
        src += words << 3;
        n &= 7ul;
    }
    volatile u8 *d = (volatile u8 *)dst;
    for (u64 i = 0; i < n; i++) d[i] = src[i];
}

static void fast_zero(u64 dst, u64 n) {
    if ((dst & 7ul) == 0) {
        volatile u64 *d64 = (volatile u64 *)dst;
        u64 words = n >> 3;
        for (u64 i = 0; i < words; i++) d64[i] = 0;
        dst += words << 3;
        n &= 7ul;
    }
    volatile u8 *d = (volatile u8 *)dst;
    for (u64 i = 0; i < n; i++) d[i] = 0;
}

static void inv_range(u64 start, u64 end) {
    for (u64 a = start & ~63ul; a < end; a += 64)
        __asm__ volatile("dc ivac, %0" ::"r"(a) : "memory");
}

struct phdr { u32 type, flags; u64 offset, vaddr, paddr, filesz, memsz, align; };

static int phdr_at(const u8 *elf, int i, struct phdr *ph) {
    u64 phoff = rd(elf + 32, 8);
    u16 phentsize = (u16)rd(elf + 54, 2), phnum = (u16)rd(elf + 56, 2);
    if (i >= phnum) return 0;
    const u8 *p = elf + phoff + (u64)i * phentsize;
    ph->type = (u32)rd(p, 4);
    ph->offset = rd(p + 8, 8);
    ph->vaddr = rd(p + 16, 8);
    ph->paddr = rd(p + 24, 8);
    ph->filesz = rd(p + 32, 8);
    ph->memsz = rd(p + 40, 8);
    return 1;
}

static int check_elf(const u8 *elf) {
    return elf[0] == 0x7f && elf[1] == 'E' && elf[2] == 'L' && elf[3] == 'F' &&
           elf[4] == 2 && rd(elf + 18, 2) == 183;
}

static u64 k_entry, k_vbase, k_pbase, ui_p, ui_end, pv_off, ui_entry, loader_base, apps_end;

static u64 lo_l0[512] __attribute__((aligned(4096)));
static u64 lo_l1[512] __attribute__((aligned(4096)));
static u64 hi_l0[512] __attribute__((aligned(4096)));
static u64 hi_l1[512] __attribute__((aligned(4096)));
static u64 hi_l2[512] __attribute__((aligned(4096)));

/* Per-core SMP boot handoff (shared with loader/head.S secondary_entry).
 * Each CPU slot is padded to one 64-byte cache line to avoid false sharing. */
struct fg_smp_cpu {
    volatile u64 ready;
    volatile u64 el;
    volatile u64 mpidr;
    volatile u64 midr;
    u64 pad[4];
};
struct fg_smp_handoff {
    u64 mair;
    u64 tcr;
    u64 ttbr0;
    u64 ttbr1;
    u64 k_entry;
    u64 ui_p;
    u64 ui_end;
    u64 pv_off;
    u64 ui_entry;
    u64 pad[7];
    struct fg_smp_cpu cpus[8];
};
_Static_assert(sizeof(struct fg_smp_cpu) == 64, "fg_smp_cpu must be 64B");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, mair) == 0x00, "mair offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, tcr) == 0x08, "tcr offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, ttbr0) == 0x10, "ttbr0 offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, ttbr1) == 0x18, "ttbr1 offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, k_entry) == 0x20, "k_entry offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, ui_p) == 0x28, "ui_p offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, ui_end) == 0x30, "ui_end offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, pv_off) == 0x38, "pv_off offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, ui_entry) == 0x40, "ui_entry offset");
_Static_assert(__builtin_offsetof(struct fg_smp_handoff, cpus) == 0x80, "cpus offset");

struct fg_smp_handoff fg_smp_boot __attribute__((aligned(64)));

/* BIG-first logical->MPIDR map on SM6225 (Khaje):
 *   logical 0   = 0x0   (LITTLE 0, ABL boot core: OS services + OpenRT)
 *   logical 1   = 0x100 (BIG 0, Kryo Gold / A73: foreground app + family)
 *   logical 2   = 0x101 (BIG 1: Storage + Camera + bg apps)
 *   logical 3   = 0x102 (BIG 2: Radio + bg apps)
 *   logical 4   = 0x103 (BIG 3: dedicated bg apps)
 *   logical 5-7 = 0x1-3 (LITTLE 1-3: bg apps / idle) */
static const u64 fg_mpidr[8] = {
    0x0ul, 0x100ul, 0x101ul, 0x102ul, 0x103ul, 0x1ul, 0x2ul, 0x3ul,
};

#define PTE_TABLE    3ul
#define PTE_BLOCK    1ul
#define PTE_AF       (1ul << 10)
#define PTE_SH_INNER (3ul << 8)
#define PTE_ATTR(i)  ((u64)(i) << 2)
#define PTE_PXN      (1ul << 53)
#define PTE_UXN      (1ul << 54)
#define MAIR_VALUE   0x0000bbff440c0400ul

static void fogona_log_osm_domain(const char *tag, u64 base);

static void el1_main(u64 unused) {
    (void)unused;
    for (u64 i = 0; i < 512; i++) {
        u64 pa = i << 30, attr;
        if (pa == (loader_base & ~((1ul << 30) - 1)))
            attr = PTE_ATTR(3) | PTE_SH_INNER;
        else if (pa < 0x40000000ul)
            attr = PTE_ATTR(0) | PTE_PXN | PTE_UXN;
        else if (pa < 0xc0000000ul)
            attr = PTE_ATTR(3) | PTE_SH_INNER;
        else
            attr = PTE_ATTR(4) | PTE_SH_INNER;
        lo_l1[i] = pa | attr | PTE_AF | PTE_BLOCK;
    }
    lo_l0[0] = (u64)lo_l1 | PTE_TABLE;

    u64 vgb = k_vbase & ~((1ul << 30) - 1), pgb = k_pbase & ~((1ul << 30) - 1);
    hi_l0[(vgb >> 39) & 511] = (u64)hi_l1 | PTE_TABLE;
    hi_l1[(vgb >> 30) & 511] = (u64)hi_l2 | PTE_TABLE;
    for (u64 i = 0; i < 512; i++)
        hi_l2[i] = (pgb + (i << 21)) | PTE_ATTR(4) | PTE_SH_INNER | PTE_AF | PTE_BLOCK;

    u64 mmfr0;
    __asm__ volatile("mrs %0, id_aa64mmfr0_el1" : "=r"(mmfr0));
    u64 ips = mmfr0 & 0xf;
    if (ips > 5) ips = 5;
    u64 tcr = 16ul | (1ul << 8) | (1ul << 10) | (3ul << 12) | (0ul << 14) |
              (16ul << 16) | (1ul << 24) | (1ul << 26) | (3ul << 28) | (2ul << 30) |
              (ips << 32) | ((((mmfr0 >> 4) & 0xf) == 2) ? (1ul << 36) : 0);

    fg_smp_boot.mair = MAIR_VALUE;
    fg_smp_boot.tcr = tcr;
    fg_smp_boot.ttbr0 = (u64)lo_l0;
    fg_smp_boot.ttbr1 = (u64)hi_l0;
    fg_smp_boot.k_entry = k_entry;
    fg_smp_boot.ui_p = ui_p;
    fg_smp_boot.ui_end = ui_end;
    fg_smp_boot.pv_off = pv_off;
    fg_smp_boot.ui_entry = ui_entry;
    for (u64 i = 0; i < 8; i++) {
        fg_smp_boot.cpus[i].ready = 0;
        fg_smp_boot.cpus[i].el = 0;
        fg_smp_boot.cpus[i].mpidr = 0;
        fg_smp_boot.cpus[i].midr = 0;
    }

    /* Invalidate all kernel/loader regions to PoC BEFORE releasing secondary cores,
     * so core 0 never invalidates a dirty cache line written by a secondary core. */
    inv_range(k_pbase, ui_end);
    inv_range(SCRATCH_PA, SCRATCH_PA + SCRATCH_SIZE);
    inv_range(NET_PA, NET_PA + NET_SIZE);
    inv_range(APPS_PA, apps_end);
#ifdef FOGONA_WLAN_LOADER
    inv_range(FG_WLAN_FIRMWARE, FG_WLAN_FIRMWARE + FG_WLAN_FW_BYTES);
    inv_range(FG_IPA_DMA_PA, FG_IPA_DMA_PA + FG_IPA_DMA_BYTES);
    inv_range(FG_IPA_SMMU_L1_PA, FG_IPA_SMMU_L1_PA + 0x4000ul);
#endif
#ifdef FOGONA_DAILY_AUDIO
    inv_range(0xc6940000ul, 0xc6980000ul);
#endif
#ifdef FOGONA_FP_SERVICE
    inv_range(FP_TA_PA, FP_SHM_PA + 0x00800000ul);
#endif
#ifdef FOGONA_GPU
    inv_range(0xf103f000ul, 0xf1040000ul);
#endif
    inv_range((u64)lo_l0, (u64)hi_l2 + 4096);
    inv_range((u64)&fg_smp_boot, (u64)&fg_smp_boot + sizeof(fg_smp_boot));
    __asm__ volatile("dsb sy" ::: "memory");

#if VIOLET_CORES > 1
    {
        u64 mpidr0 = 0, midr0 = 0;
        __asm__ volatile("mrs %0, mpidr_el1" : "=r"(mpidr0));
        __asm__ volatile("mrs %0, midr_el1" : "=r"(midr0));
        logx("smp: target_cores ", (u64)VIOLET_CORES);
        logx("smp: cpu0 mpidr   ", mpidr0);
        logx("smp: cpu0 midr    ", midr0);
        for (u64 i = 1; i < (u64)VIOLET_CORES; i++) {
            long ret = psci_cpu_on(fg_mpidr[i], (u64)secondary_entry, i);
            if (ret != 0) {
                logx("smp: cpu_on idx   ", i);
                logx("smp: cpu_on mpidr ", fg_mpidr[i]);
                logx("smp: cpu_on err   ", (u64)ret);
                die("psci_cpu_on failed");
            }
        }
        u64 hz = read_cntfrq();
        if (hz < 1000000ul) hz = 19200000ul;
        u64 start = read_counter();
        for (u64 i = 1; i < (u64)VIOLET_CORES; i++) {
            while (!fg_smp_boot.cpus[i].ready) {
                if (read_counter() - start > hz) {
                    logx("smp: timeout idx  ", i);
                    logx("smp: timeout mpidr", fg_mpidr[i]);
                    logx("smp: timeout el   ", fg_smp_boot.cpus[i].el);
                    logx("smp: timeout midr ", fg_smp_boot.cpus[i].midr);
                    die("smp secondary timeout");
                }
            }
            __asm__ volatile("dsb sy" ::: "memory");
            /* Pack (idx<<40 | el<<32 | midr) alongside mpidr so pstore stays compact. */
            logx("smp: online idx   ", i);
            logx("smp:   mpidr      ", fg_smp_boot.cpus[i].mpidr);
            logx("smp:   midr       ", fg_smp_boot.cpus[i].midr);
            logx("smp:   el         ", fg_smp_boot.cpus[i].el);
        }
        /* Re-probe BIG OSM read-only after psci_cpu_on (en flips 0 -> 1 once BIG wakes). */
        fogona_log_osm_domain("big_on", 0x0f523000ul);
    }
#endif

    __asm__ volatile(
        "dsb sy\n"
        "msr mair_el1, %0\n"
        "msr tcr_el1, %1\n"
        "msr ttbr0_el1, %2\n"
        "msr ttbr1_el1, %3\n"
        "isb\n"
        "tlbi vmalle1\n"
        "dsb sy\n"
        "ic iallu\n"
        "dsb sy\n"
        "isb\n"
        "mrs x9, sctlr_el1\n"
        "orr x9, x9, #(1 << 0)\n"
        "orr x9, x9, #(1 << 2)\n"
        "orr x9, x9, #(1 << 12)\n"
        "msr sctlr_el1, x9\n"
        "isb\n" ::"r"(MAIR_VALUE),
        "r"(tcr), "r"((u64)lo_l0), "r"((u64)hi_l0)
        : "x9", "memory");
    log("loader: MMU on -> entering VioletOS seL4\n");
    enter_kernel(ui_p, ui_end, pv_off, ui_entry, 0, 0, k_entry);
    die("kernel returned");
}

static void delay_us(u64 us) {
    u64 ticks = (read_cntfrq() * us) / 1000000ul;
    u64 until = read_counter() + (ticks ? ticks : 1ul);
    while (read_counter() < until) {}
}

static inline u32 mmio_r32(u64 a) {
    u32 v = *(volatile u32 *)a;
    __asm__ volatile("dsb sy" ::: "memory");
    return v;
}
static inline void mmio_w32(u64 a, u32 v) {
    __asm__ volatile("dsb sy" ::: "memory");
    *(volatile u32 *)a = v;
    __asm__ volatile("dsb sy" ::: "memory");
}

static u16 cts_crc16(const u8 *data, u32 len) {
    u16 crc = 0;
    for (u32 i = 0; i < len; i++) {
        crc ^= (u16)data[i] << 8;
        for (int b = 0; b < 8; b++)
            crc = (crc & 0x8000u) ? (u16)((crc << 1) ^ 0x8005u) : (u16)(crc << 1);
    }
    return crc;
}

static int geni_spi_xfer(u64 base, u32 cs, const u8 *tx, u32 txlen, u8 *rx, u32 rxlen) {
    mmio_w32(base + 0x250ul, cs); /* SE_SPI_DEMUX_SEL */
    mmio_w32(base + 0x618ul, 0xffffffffu); /* SE_GENI_M_IRQ_CLEAR */
    u32 op = 0;
    if (txlen && rxlen) {
        op = 3u; /* SPI_TX_RX on Khaje GENI FW 0x102 (spi-msm-geni.ko bfi #27,#2) */
        mmio_w32(base + 0x26cul, txlen);
        mmio_w32(base + 0x270ul, rxlen);
    } else if (txlen) {
        op = 1u; /* SPI_TX_ONLY */
        mmio_w32(base + 0x26cul, txlen);
    } else if (rxlen) {
        op = 2u; /* SPI_RX_ONLY */
        mmio_w32(base + 0x270ul, rxlen);
    } else {
        return 0;
    }
    mmio_w32(base + 0x25cul, 0u);          /* SE_SPI_TRANS_CFG: CS_TOGGLE=0 */
    mmio_w32(base + 0x600ul, op << 27);    /* SE_GENI_M_CMD0 */
    u32 ti = 0, ri = 0;
    for (u32 spin = 0; spin < 200000u; spin++) {
        while (ti < txlen) {
            u32 tx_cnt = mmio_r32(base + 0x800ul) & 0x0fffffffu;
            if (tx_cnt >= 14u) break;
            mmio_w32(base + 0x700ul, tx[ti++]);
        }
        while (ri < rxlen) {
            u32 rx_cnt = mmio_r32(base + 0x804ul) & 0x01ffffffu;
            if (!rx_cnt) break;
            rx[ri++] = (u8)(mmio_r32(base + 0x780ul) & 0xffu);
        }
        u32 irq = mmio_r32(base + 0x610ul);
        if ((irq & 1u) && ti == txlen && ri == rxlen) {
            mmio_w32(base + 0x618ul, irq);
            return 0;
        }
        if ((irq & 1u) && ti == txlen && rxlen) {
            while (ri < rxlen && (mmio_r32(base + 0x804ul) & 0x01ffffffu))
                rx[ri++] = (u8)(mmio_r32(base + 0x780ul) & 0xffu);
            if (ri == rxlen) {
                mmio_w32(base + 0x618ul, irq);
                return 0;
            }
        }
    }
    mmio_w32(base + 0x604ul, 1u);
    delay_us(500);
    mmio_w32(base + 0x618ul, 0xffffffffu);
    return -1;
}

static u32 cts_crc32(const u8 *data, u32 len) {
    u32 crc = 0;
    for (u32 i = 0; i < len; i++) {
        crc ^= (u32)data[i] << 24;
        for (int b = 0; b < 8; b++)
            crc = (crc & 0x80000000u) ? ((crc << 1) ^ 0x04c11db7u) : (crc << 1);
    }
    return crc;
}

static int cts_prog_read(u64 spi, u32 addr, u8 *dst, u32 len) {
    u8 tx[16] = {0}, rx[16] = {0};
    if (len > 8) return -1;
    tx[0] = 0x61u;
    tx[1] = (u8)((addr >> 16) & 0xffu);
    tx[2] = (u8)((addr >> 8) & 0xffu);
    tx[3] = (u8)(addr & 0xffu);
    int r = geni_spi_xfer(spi, 0, tx, len + 5u, rx, len + 5u);
    if (r == 0) {
        for (u32 i = 0; i < len; i++) dst[i] = rx[5 + i];
    }
    return r;
}

static int cts_prog_write(u64 spi, u32 addr, const u8 *src, u32 len) {
    static u8 tx[260];
    if (len > 256) return -1;
    tx[0] = 0x60u;
    tx[1] = (u8)((addr >> 16) & 0xffu);
    tx[2] = (u8)((addr >> 8) & 0xffu);
    tx[3] = (u8)(addr & 0xffu);
    for (u32 i = 0; i < len; i++) tx[4 + i] = src[i];
    return geni_spi_xfer(spi, 0, tx, len + 4u, 0, 0);
}

static int cts_prog_write_u32(u64 spi, u32 addr, u32 v) {
    u8 b[4] = { (u8)v, (u8)(v >> 8), (u8)(v >> 16), (u8)(v >> 24) };
    return cts_prog_write(spi, addr, b, 4);
}

static int cts_tcs_read(u64 spi, u16 cmd, u8 *dst, u32 rlen) {
    u8 tx[7], rx[32] = {0};
    if (rlen + 5u > sizeof(rx)) return -1;
    tx[0] = 0xf1u;
    tx[1] = (u8)(cmd & 0xffu);
    tx[2] = (u8)(cmd >> 8);
    tx[3] = (u8)(rlen & 0xffu);
    tx[4] = (u8)(rlen >> 8);
    u16 crc = cts_crc16(tx, 5);
    tx[5] = (u8)(crc & 0xffu);
    tx[6] = (u8)(crc >> 8);
    if (geni_spi_xfer(spi, 0, tx, 7, 0, 0) != 0) return -1;
    delay_us(150);
    if (geni_spi_xfer(spi, 0, 0, 0, rx, rlen + 5u) != 0) return -2;
    u16 got_crc = (u16)rx[rlen + 3] | ((u16)rx[rlen + 4] << 8);
    u16 exp_crc = cts_crc16(rx, rlen + 3u);
    for (u32 i = 0; i < rlen; i++) dst[i] = rx[i];
    return (got_crc == exp_crc && rx[rlen] == 0) ? 0 : -3;
}

static void fogona_probe_touch_spi(void) {
    /* 1. Enable all 5 QUPv3 wrap0 + se0 SPI0 GCC clocks (voter 0x0147900c |= 0x7c0). */
    u32 vote = mmio_r32(0x0147900cul);
    mmio_w32(0x0147900cul, vote | 0x7c0u);
    mmio_w32(0x0141f14cul, 0u); /* XO 19.2 MHz */
    mmio_w32(0x0141f148ul, 1u);
    for (u32 i = 0; i < 100000u && (mmio_r32(0x0141f148ul) & 1u); i++) {}
    const u64 cbcrs[5] = { 0x0141f004ul, 0x0141f008ul, 0x0141f00cul, 0x0141f014ul, 0x0141f144ul };
    for (int c = 0; c < 5; c++) {
        for (u32 i = 0; i < 100000u && (mmio_r32(cbcrs[c]) & 0x80000000u); i++) {}
    }

    /* 2. Mux GPIO 0..3 to func 1 (qup0, 6mA, no pull = 0x84) and GPIO 80 input pull-up (0x03). */
    mmio_w32(0x00500000ul, 0x84u);
    mmio_w32(0x00501000ul, 0x84u);
    mmio_w32(0x00502000ul, 0x84u);
    mmio_w32(0x00503000ul, 0x84u);
    mmio_w32(0x00550000ul, 0x03u);

    /* 3. Reset Chipone ICNL9916C on GPIO 86 (0x00556000): 1(1ms) -> 0(10ms) -> 1(50ms). */
    mmio_w32(0x00556000ul, 0x2c0u);
    mmio_w32(0x00556004ul, 2u);
    delay_us(1000);
    mmio_w32(0x00556004ul, 0u);
    delay_us(10000);
    mmio_w32(0x00556004ul, 2u);
    delay_us(50000);

    /* 4. Initialize QUPv3 SE0 SPI0 (0x04a80000) in FIFO mode, 8-bit, 4.8 MHz. */
    u64 spi = 0x04a80000ul;
    u32 fwrev = mmio_r32(spi + 0x068ul);
    logx("touch: geni_fwrev ", fwrev);
    if (((fwrev >> 8) & 0xffu) != 1u) return;

    u32 r2b0 = mmio_r32(spi + 0x2b0ul);
    u32 r2b4 = mmio_r32(spi + 0x2b4ul);
    logx("touch: r2b0_init  ", r2b0);
    logx("touch: r2b4_init  ", r2b4);

    mmio_w32(spi + 0x028ul, mmio_r32(spi + 0x028ul) | 0x7fu);
    mmio_w32(spi + 0x024ul, 0x7fu);
    mmio_w32(spi + 0x020ul, 1u);
    mmio_w32(spi + 0xe18ul, 0u);
    mmio_w32(spi + 0x258ul, 0u);
    mmio_w32(spi + 0x07cul, 0u);
    mmio_w32(spi + 0x048ul, 1u | (8u << 4)); /* 2.4 MHz (proven clean on Probe 3) */
    mmio_w32(spi + 0x22cul, 0u);
    mmio_w32(spi + 0x24cul, 0u);
    mmio_w32(spi + 0x254ul, 0u);
    mmio_w32(spi + 0x268ul, 4u);
    mmio_w32(spi + 0x260ul, 0x000000ffu);
    mmio_w32(spi + 0x264ul, 0u);
    mmio_w32(spi + 0x284ul, 0x000000ffu);
    mmio_w32(spi + 0x288ul, 0u);
    mmio_w32(spi + 0x274ul, 0u);
    mmio_w32(spi + 0x278ul, 0u);
    mmio_w32(spi + 0x614ul, 0u);

    /* 5. Calibrate MISO sampling edge keeping r2b0=0xc0033f default intact.
     *    Mode 0 (CPHA=0, CPOL=0, r2b4=0) reads exact 0x0099c162 on the first try. */
    const u32 cpha_cfg[4] = { 0u, 1u, 0u, 1u };
    const u32 cpol_cfg[4] = { 0u, 4u, 0u, 4u };
    const u32 r2b4_cfg[4] = { 0u, 1u, 1u, 0u };
    int matched = -1;
    for (int m = 0; m < 4; m++) {
        mmio_w32(spi + 0x224ul, cpha_cfg[m]);
        mmio_w32(spi + 0x230ul, cpol_cfg[m]);
        mmio_w32(spi + 0x2b0ul, r2b0);
        mmio_w32(spi + 0x2b4ul, r2b4_cfg[m]);
        if (m == 0) mmio_w32(spi + 0x084ul, 1u);
        const u8 magic[4] = { 0xccu, 0x33u, 0x55u, 0x5au };
        geni_spi_xfer(spi, 0, magic, 4, 0, 0);
        delay_us(5000);
        u8 hb[4] = {0};
        cts_prog_read(spi, 0x030000u, hb, 4);
        u32 hwid = (u32)hb[0] | ((u32)hb[1] << 8) | ((u32)hb[2] << 16) | ((u32)hb[3] << 24);
        logx(m == 0 ? "touch: hwid_m0_0  " : m == 1 ? "touch: hwid_m3_1  "
             : m == 2 ? "touch: hwid_m0_1  " : "touch: hwid_m3_0  ", hwid);
        if ((hwid & 0x00fffff0u) == 0x0099c160u) {
            matched = m;
            break;
        }
    }
    if (matched < 0) {
        log("touch: HWID not matched cleanly\n");
        return;
    }

    /* 6. Upload Chipone ICNL9916C firmware into SRAM (0x000000) and switch to normal SRAM boot. */
    u64 fw_len = (u64)(touch_fw_blob_end - touch_fw_blob);
    logx("touch: fw_len     ", fw_len);
    if (fw_len < 0x200ul || fw_len > 96ul * 1024ul) return;

    for (u32 off = 0; off < (u32)fw_len; off += 256u) {
        u32 chunk = ((u32)fw_len - off > 256u) ? 256u : ((u32)fw_len - off);
        if (cts_prog_write(spi, off, touch_fw_blob + off, chunk) != 0) {
            logx("touch: sram_err   ", off);
            return;
        }
        delay_us(40);
    }
    u8 vfy[4] = {0};
    cts_prog_read(spi, 0x000000u, vfy, 4);
    u32 sram0 = (u32)vfy[0] | ((u32)vfy[1] << 8) | ((u32)vfy[2] << 16) | ((u32)vfy[3] << 24);
    logx("touch: sram0_vfy  ", sram0);

    u32 fwcrc = cts_crc32(touch_fw_blob, (u32)fw_len);
    logx("touch: fw_crc32   ", fwcrc);
    cts_prog_write_u32(spi, 0x01fff0u, 0xcc33555au);
    cts_prog_write_u32(spi, 0x01fff8u, fwcrc);
    cts_prog_write_u32(spi, 0x01fffcu, (u32)fw_len);

    u8 bm = 3u; /* CTS_DEV_BOOT_MODE_SRAM */
    cts_prog_write(spi, 0x030010u, &bm, 1);
    delay_us(50000);

    /* 7. Verify Normal TCS mode is alive! */
    u8 idb[2] = {0}, verb[2] = {0}, xyb[4] = {0};
    int rid  = cts_tcs_read(spi, 0x4003u, idb, 2);
    int rver = cts_tcs_read(spi, 0x4005u, verb, 2);
    int rxy  = cts_tcs_read(spi, 0x4007u, xyb, 4);
    u32 fwid  = (u32)idb[0] | ((u32)idb[1] << 8);
    u32 fwver = (u32)verb[0] | ((u32)verb[1] << 8);
    u32 rx_res = (u32)xyb[0] | ((u32)xyb[1] << 8);
    u32 ry_res = (u32)xyb[2] | ((u32)xyb[3] << 8);
    logx("touch: tcs_fwid   ", ((u64)(rid == 0) << 32) | fwid);
    logx("touch: tcs_fwver  ", ((u64)(rver == 0) << 32) | fwver);
    logx("touch: tcs_res    ", ((u64)(rxy == 0) << 32) | ((u64)rx_res << 16) | ry_res);
    logx("touch: gpio80_run ", mmio_r32(0x00550004ul));
}

/* SM6225 (Khaje / SM6115) per-GPIO TLMM tile base (verified against pinctrl-sm6115.c):
 *   WEST  = 0x0050_0000: 0..7, 12..17, 65..71, 80..86, 89, 92..97
 *   SOUTH = 0x0090_0000: 72..79, 98..112
 *   EAST  = 0x00d0_0000: 8..11, 18..64, 87..88, 90..91
 * Strictly skips TZ-locked GPIOs 14..17 (overlay tlmm-tz = <0x0e 0x0f 0x10 0x11>). */
static u64 fogona_tlmm_gpio_pa(u32 g) {
    u64 tile;
    if ((g <= 7u) || (g >= 12u && g <= 17u) || (g >= 65u && g <= 71u) ||
        (g >= 80u && g <= 86u) || g == 89u || (g >= 92u && g <= 97u)) {
        tile = 0x00500000ul; /* WEST */
    } else if ((g >= 72u && g <= 79u) || (g >= 98u && g <= 112u)) {
        tile = 0x00900000ul; /* SOUTH */
    } else {
        tile = 0x00d00000ul; /* EAST */
    }
    return tile + ((u64)g << 12);
}

/* Quiesce all Normal-World TLMM GPIO interrupts before seL4 starts so ONLY
 * Touch's GPIO 80 can raise the shared TLMM summary GIC SPI 227 (INTID 259). */
static void fogona_quiesce_tlmm_irqs(void) {
    u32 masked = 0u, cleared = 0u, logged = 0u;
    for (u32 g = 0u; g <= 112u; g++) {
        if (g >= 14u && g <= 17u) continue; /* TZ-locked QUPv3 SE5 (XPU3 protected) */
        u64 pa = fogona_tlmm_gpio_pa(g);
        u32 cfg = mmio_r32(pa + 0x08ul);
        u32 st  = mmio_r32(pa + 0x0cul);
        if ((cfg & 1u) != 0u || (st & 1u) != 0u) {
            if (logged < 16u) {
                logx("tlmm: quiesce_pin ", ((u64)g << 48) | ((u64)(cfg & 0xffffu) << 16) | (st & 0xffffu));
                logged++;
            }
            if ((cfg & 1u) != 0u) {
                mmio_w32(pa + 0x08ul, cfg & ~1u);
                masked++;
            }
            if ((st & 1u) != 0u) {
                mmio_w32(pa + 0x0cul, 0u);
                cleared++;
            }
        }
    }
    logx("tlmm: quiesced    ", ((u64)masked << 32) | cleared);
}

/* Confine MDSS apps-smmu@0x0c600000 CB3 (SID 0x420/0x422, ABL SMR[4] -> CB3)
 * with 1:1 read-only 2 MiB L2 block mappings covering ONLY:
 *   - 0x5c000000..0x5cffffff (16 MiB: SCANOUT[0/1])
 *   - 0xd6000000..0xd6ffffff (16 MiB: OPEN_SURFACE[0/1])
 * Page tables live in reserved DRAM 0xc6909000..0xc690bfff (clear of audio
 * 0xc6900000..2fff, camera 0xc6904000..5fff, FastRPC 0xc6906000..8fff and
 * CAL_SCRATCH 0xc6910000..). Switches SCTLR.M=1 in VBlank and verifies one live
 * scanout frame with FSR==0, rolling back to ABL bypass on any mismatch/fault. */
#ifdef FOGONA_WLAN_LOADER
/* Read-only verification of SM6225 UIM1 TLMM pinmux (GPIO 76..79 on SOUTH tile, func 1)
 * and SIM tray card-present line without altering TZ-owned UIM pad configuration. */
static void fogona_check_uim1_tlmm(void) {
    u64 state = 0;
    for (u32 i = 0; i < 4u; i++) {
        u64 pa = fogona_tlmm_gpio_pa(76u + i);
        u32 cfg = mmio_r32(pa);
        u32 io = mmio_r32(pa + 4ul);
        u32 func = (cfg >> 2) & 0xfu;
        state |= ((u64)((func & 0xfu) | ((io & 1u) << 4)) << (i * 8u));
    }
    logx("tlmm: uim1_76_79 ", state);
}

/* Program apps_smmu@0x0c600000 Stage-1 4K LPAE bank for ipa_smmu_{ap,wlan,uc}
 * SIDs 0x140..0x142 -> IOVA 0x10000000..0x1007ffff (512 KiB DMA) + IMEM 0x0c123000. */
static u32 fogona_ipa_smmu_map(void) {
    const u64 smmu = 0x0c600000ul;
    const u32 sids[3] = { 0x140u, 0x141u, 0x142u };
    if (mmio_r32(smmu + 0x20ul) != 0x4c017e32u ||
        mmio_r32(smmu + 0x24ul) != 0x50000030u ||
        (mmio_r32(smmu) & 0x409u) != 0x400u)
        return 0u;

    u32 slots[3] = { 0, 0, 0 };
    u32 free_n = 0u;
    u64 used = 0u;
    for (u32 slot = 0u; slot < 50u; slot++) {
        u32 smr = mmio_r32(smmu + 0x800ul + 4ul * slot);
        u32 s2cr = mmio_r32(smmu + 0xc00ul + 4ul * slot);
        if ((smr >> 31) == 0u) {
            if (free_n < 3u) slots[free_n++] = slot;
            continue;
        }
        for (u32 i = 0u; i < 3u; i++) {
            if (((smr ^ sids[i]) & ~(smr >> 16) & 0x7fffu) == 0u)
                return 0u;
        }
        if (((s2cr >> 16) & 3u) == 0u && (s2cr & 0xffu) < 48u)
            used |= (1ul << (s2cr & 0xffu));
    }
    if (free_n < 3u) return 0u;

    u32 bank = 0u;
    for (u32 b = 47u; b >= 1u; b--) {
        if (!(used & (1ul << b)) && (mmio_r32(smmu + 0x40000ul + (u64)b * 4096ul) & 1u) == 0u) {
            bank = b;
            break;
        }
    }
    if (!bank) return 0u;

    volatile u64 *l1 = (volatile u64 *)(u64)FG_IPA_SMMU_L1_PA;
    volatile u64 *l2 = (volatile u64 *)(u64)FG_IPA_SMMU_L2_PA;
    volatile u64 *l3_imem = (volatile u64 *)(u64)FG_IPA_SMMU_L3_IMEM_PA;
    volatile u64 *l3_dma = (volatile u64 *)(u64)FG_IPA_SMMU_L3_DMA_PA;
    for (u32 i = 0u; i < 512u; i++) {
        l1[i] = 0ul; l2[i] = 0ul; l3_imem[i] = 0ul; l3_dma[i] = 0ul;
    }
    l1[0] = (u64)FG_IPA_SMMU_L2_PA | 3ul;
    l2[(0x0c123000u >> 21) & 511u] = (u64)FG_IPA_SMMU_L3_IMEM_PA | 3ul;
    l2[(FG_IPA_IOVA >> 21) & 511u] = (u64)FG_IPA_SMMU_L3_DMA_PA | 3ul;
    for (u32 p = 0u; p < 2u; p++) {
        u64 pa = 0x0c123000ul + (u64)p * 4096ul;
        l3_imem[((0x0c123000u >> 12) & 511u) + p] = pa | (3ul << 53) | 0x743ul;
    }
    for (u32 p = 0u; p < (FG_IPA_DMA_BYTES / 4096u); p++) {
        u64 pa = (u64)FG_IPA_DMA_PA + (u64)p * 4096ul;
        l3_dma[p] = pa | (3ul << 53) | 0x743ul;
    }
    for (u64 a = FG_IPA_SMMU_L1_PA; a < FG_IPA_SMMU_L1_PA + 0x4000ul; a += 64ul)
        __asm__ volatile("dc cvac, %0" ::"r"(a) : "memory");
    __asm__ volatile("dsb sy" ::: "memory");

    u64 cb = smmu + 0x40000ul + (u64)bank * 4096ul;
    u64 ttbr = (((u64)(0x100u + bank)) << 48) | (u64)FG_IPA_SMMU_L1_PA;
    mmio_w32(smmu + 0x1800ul + 4ul * bank, 1u);
    mmio_w32(smmu + 0x1000ul + 4ul * bank, 0x1f300u);
    mmio_w32(cb + 0x10ul, 0x38010u);
    mmio_w32(cb + 0x30ul, 0x803020u);
    *(volatile u64 *)(cb + 0x20ul) = ttbr;
    *(volatile u64 *)(cb + 0x28ul) = 0ul;
    mmio_w32(cb + 0x38ul, 0x44u);
    mmio_w32(cb + 0x3cul, 0u);
    mmio_w32(cb + 0x610ul, 0x100u + bank);
    mmio_w32(cb + 0x7f0ul, 0u);
    for (u32 i = 0u; i < 10000u && (mmio_r32(cb + 0x7f4ul) & 1u); i++) {}
    mmio_w32(cb, 0x1007u);
    __asm__ volatile("dsb sy" ::: "memory");
    if ((mmio_r32(cb) & 1u) == 0u || *(volatile u64 *)(cb + 0x20ul) != ttbr) {
        mmio_w32(cb, 0u);
        return 0u;
    }
    /* SID 0x140 (ipa_smmu_ap) uses the confined Stage-1 bank (0x10000000..0x1007ffff
     * -> FG_IPA_DMA_PA); SIDs 0x141/0x142 (ipa_smmu_wlan/uc) use S2CR bypass (1<<16)
     * so TZ-authenticated ipa_fws/uC can reach modem-owned DDR during QMI_IPA_INIT_DRIVER. */
    for (u32 i = 0u; i < 3u; i++) {
        u32 slot = slots[i];
        u32 s2cr_val = (i == 0u) ? bank : (1u << 16);
        mmio_w32(smmu + 0xc00ul + 4ul * slot, s2cr_val);
        mmio_w32(smmu + 0x800ul + 4ul * slot, 0x80000000u | sids[i]);
        if (mmio_r32(smmu + 0x800ul + 4ul * slot) != (0x80000000u | sids[i])) {
            for (u32 j = 0u; j <= i; j++) mmio_w32(smmu + 0x800ul + 4ul * slots[j], 0u);
            mmio_w32(cb, 0u);
            return 0u;
        }
    }
    return 1u;
}
#endif

#ifdef FOGONA_IPA_FIRMWARE
extern const u8 ipa_fw_blob[], ipa_fw_blob_end[];

static u64 ipa_smc_pas(u32 fn, u64 a1, u64 a2, u64 a3, u64 *r1) {
    u32 arginfo = fn == 0x42000201u ? 0x82u : (fn == 0x42000202u ? 3u : 1u);
    register u64 x0 __asm__("x0") = fn;
    register u64 x1 __asm__("x1") = arginfo;
    register u64 x2 __asm__("x2") = a1;
    register u64 x3 __asm__("x3") = a2;
    register u64 x4 __asm__("x4") = a3;
    register u64 x5 __asm__("x5") = 0;
    register u64 x6 __asm__("x6") = 0;
    register u64 x7 __asm__("x7") = 0;
    for (u32 i = 0u; i < 32u; i++) {
        x0 = fn;
        x1 = arginfo;
        x2 = a1;
        x3 = a2;
        x4 = a3;
        x5 = x7 = 0;
        __asm__ volatile("dsb sy; smc #0"
                         : "+r"(x0), "+r"(x1), "+r"(x2), "+r"(x3), "+r"(x4), "+r"(x5), "+r"(x6), "+r"(x7)
                         :: "memory", "cc");
        if (x0 != 1ul) break;
    }
    if (r1) *r1 = x1;
    return x0;
}

static u32 ipa_pack_pas_err(u32 stage, u64 rc, u64 r1) {
    u64 v = rc ? rc : r1;
    return ((stage & 0xfu) << 4) | (((u32)(v & 0xffffffu)) << 8);
}

static u32 fogona_boot_ipa_fw(void) {
    u64 total = (u64)(ipa_fw_blob_end - ipa_fw_blob);
    if (total < 24u) { logx("ipa: missing blob ", total); return ipa_pack_pas_err(1u, total, 0u); }
    const u32 *hdr = (const u32 *)ipa_fw_blob;
    if (hdr[0] != 0x46415049u) { logx("ipa: bad magic ", hdr[0]); return ipa_pack_pas_err(1u, hdr[0], 0u); }
    u32 mdt_sz = hdr[1], nseg = hdr[2], fw_base = hdr[3], span = hdr[4], pas = hdr[5];
    u64 rec_off = 24ul, mdt_off = rec_off + (u64)nseg * 16ul;
    if (mdt_off + mdt_sz > total || span == 0u || span > FG_IPA_FW_BYTES) {
        logx("ipa: bounds ", span);
        return ipa_pack_pas_err(1u, span, 0u);
    }

    /* Stage signed MDT outside ipa_fw_region@55600000, authenticate metadata first,
     * call MEM_SETUP to open the PAS 15 window, then copy + flush segments and reset. */
    u8 *mdt_stage = (u8 *)(u64)FG_IPA_DMA_PA;
    for (u32 i = 0u; i < mdt_sz; i++) mdt_stage[i] = ipa_fw_blob[mdt_off + i];
    for (u64 a = FG_IPA_DMA_PA; a < FG_IPA_DMA_PA + ((mdt_sz + 63ul) & ~63ul); a += 64ul)
        __asm__ volatile("dc cvac, %0" ::"r"(a) : "memory");
    __asm__ volatile("dsb sy" ::: "memory");

    u64 r1 = 0, rc = ipa_smc_pas(0x42000201u, pas, FG_IPA_DMA_PA, 0, &r1);
    logx("ipa: PAS init_image ", rc | (r1 << 32));
    if (rc || r1) return ipa_pack_pas_err(2u, rc, r1);

    rc = ipa_smc_pas(0x42000202u, pas, fw_base, span, &r1);
    logx("ipa: PAS mem_setup  ", rc | (r1 << 32));
    if (rc || r1) return ipa_pack_pas_err(3u, rc, r1);

    for (u32 i = 0u; i < nseg; i++) {
        const u32 *r = (const u32 *)(ipa_fw_blob + rec_off + (u64)i * 16ul);
        u32 pa = r[0], msz = r[1], boff = r[2], fsz = r[3];
        if (pa < fw_base || (u64)(pa - fw_base) + msz > FG_IPA_FW_BYTES || (u64)boff + fsz > total)
            return ipa_pack_pas_err(4u, i, pa);
        u8 *dst = (u8 *)(u64)pa;
        for (u32 j = 0u; j < fsz; j++) dst[j] = ipa_fw_blob[boff + j];
        for (u32 j = fsz; j < msz; j++) dst[j] = 0u;
    }
    for (u64 a = fw_base; a < (u64)fw_base + span; a += 64ul)
        __asm__ volatile("dc cvac, %0" ::"r"(a) : "memory");
    __asm__ volatile("dsb sy" ::: "memory");

    rc = ipa_smc_pas(0x42000205u, pas, 0, 0, &r1);
    logx("ipa: PAS auth_reset ", rc | (r1 << 32));
    if (rc || r1) return ipa_pack_pas_err(5u, rc, r1);
    return (1u << 2) | (6u << 4);
}
#endif

static void fogona_mdss_smmu_map(void) {
    const u64 smmu = 0x0c600000ul;
    const u64 l1_pa = 0xc6909000ul;
    const u64 l2_fb_pa = 0xc690a000ul;
    const u64 l2_open_pa = 0xc690b000ul;
    const u64 ro_block_attr = (3ul << 53) | 0x7c1ul; /* UXN|PXN|AF|SH_IS|AP_RO|Attr0(NC)|L2_BLOCK */

    if (mmio_r32(smmu + 0x20ul) != 0x4c017e32u ||
        mmio_r32(smmu + 0x24ul) != 0x50000030u ||
        (mmio_r32(smmu) & 0x409u) != 0x400u) {
        log("mdss: smmu_cb3_skip not_ready\n");
        return;
    }

    /* Confirm live VIG0 scans inside 0x5c000000..0x5cffffff before enabling Stage-1. */
    u32 vig0_addr = mmio_r32(0x05e05014ul);
    if ((vig0_addr & 0xff000000u) != 0x5c000000u) {
        logx("mdss: smmu_cb3_skip vig0 ", vig0_addr);
        return;
    }

    /* Locate ABL's SMR slot matching MDSS SID 0x420 and confirm it routes to CB3. */
    u32 bank = 0xffffffffu;
    for (u32 slot = 0u; slot < 50u; slot++) {
        u32 smr = mmio_r32(smmu + 0x800ul + 4ul * slot);
        if ((smr >> 31) == 0u) continue;
        if (((smr ^ 0x420u) & ~(smr >> 16) & 0x7fffu) == 0u) {
            u32 s2cr = mmio_r32(smmu + 0xc00ul + 4ul * slot);
            if (((s2cr >> 16) & 3u) == 0u) bank = s2cr & 0xffu;
            break;
        }
    }
    if (bank != 3u) {
        logx("mdss: smmu_cb3_skip bank ", bank);
        return;
    }

    u64 cb = smmu + 0x40000ul + (u64)bank * 4096ul;
    u32 orig_sctlr = mmio_r32(cb + 0x00ul);
    if (orig_sctlr & 1u) {
        logx("mdss: smmu_cb3_skip sctlr ", orig_sctlr);
        return;
    }

    /* Build 1:1 Stage-1 L1 + L2 block tables in DRAM (MMU/cache off in loader). */
    const u64 tables[3] = { l1_pa, l2_fb_pa, l2_open_pa };
    for (u32 t = 0u; t < 3u; t++) {
        volatile u64 *p = (volatile u64 *)tables[t];
        for (u32 i = 0u; i < 512u; i++) p[i] = 0ul;
    }
    ((volatile u64 *)l1_pa)[1] = l2_fb_pa | 3ul;   /* 0x40000000..0x7fffffff */
    ((volatile u64 *)l1_pa)[3] = l2_open_pa | 3ul; /* 0xc0000000..0xffffffff */

    const u32 fb_l2 = (0x5c000000u >> 21) & 511u;
    const u32 open_l2 = (0xd6000000u >> 21) & 511u;
    for (u32 b = 0u; b < 8u; b++) {
        ((volatile u64 *)l2_fb_pa)[fb_l2 + b] = (0x5c000000ul + ((u64)b << 21)) | ro_block_attr;
        ((volatile u64 *)l2_open_pa)[open_l2 + b] = (0xd6000000ul + ((u64)b << 21)) | ro_block_attr;
    }
    __asm__ volatile("dsb sy" ::: "memory");

    /* Program CB3 translation state while M=0 (bypass active, live scanout undisturbed). */
    mmio_w32(smmu + 0x1800ul + 4ul * bank, 1u);
    mmio_w32(smmu + 0x1000ul + 4ul * bank, 0x1f300u);
    mmio_w32(cb + 0x10ul, 0x38010u);
    mmio_w32(cb + 0x30ul, 0x803020u);
    u64 ttbr = ((0x100ul + (u64)bank) << 48) | l1_pa;
    *(volatile u64 *)(cb + 0x20ul) = ttbr;
    *(volatile u64 *)(cb + 0x28ul) = 0ul;
    mmio_w32(cb + 0x38ul, 0x44u);
    mmio_w32(cb + 0x3cul, 0u);
    u32 stale_fsr = mmio_r32(cb + 0x58ul) & 0xc00001feu;
    if (stale_fsr) mmio_w32(cb + 0x58ul, stale_fsr);
    __asm__ volatile("dsb sy" ::: "memory");

    /* Invalidate CB3 TLB before enabling translation. */
    mmio_w32(cb + 0x610ul, 0x100u + bank);
    mmio_w32(cb + 0x7f0ul, 0u);
    for (u32 i = 0u; i < 10000u && (mmio_r32(cb + 0x7f4ul) & 1u); i++) {}

    /* Wait for VBlank (INTF_1 LINE_COUNT >= 1600, bounded 25 ms) so VIG0 is idle. */
    u64 hz = read_cntfrq();
    if (!hz) hz = 19200000ul;
    if (mmio_r32(0x05e6b800ul) & 1u) {
        u64 deadline = read_counter() + hz / 40ul;
        while (mmio_r32(0x05e6b8b0ul) < 1600u && read_counter() < deadline) {}
    }

    /* Enable Stage-1 translation (M=1, TRE=1, AFE=1, CFRE=1, HUPCF=1; no stall/IRQ). */
    mmio_w32(cb + 0x00ul, 0x1027u);
    u32 sctlr = mmio_r32(cb + 0x00ul);
    u64 got_ttbr = *(volatile u64 *)(cb + 0x20ul);

    /* Verify one live scanout frame completes cleanly with zero SMMU fault bits
     * (mask 0xc00001fe: MULTI|SS|UUT|TLBLKF|TLBMCF|EF|PF|AFF|TF; ignore RO bit 10 FORMAT). */
    if (mmio_r32(0x05e6b800ul) & 1u) {
        u32 fc0 = mmio_r32(0x05e6b8acul);
        u64 deadline = read_counter() + hz / 40ul;
        while (mmio_r32(0x05e6b8acul) == fc0 && read_counter() < deadline) {}
    }
    u32 fsr = mmio_r32(cb + 0x58ul) & 0xc00001feu;
    if ((sctlr & 1u) == 0u || got_ttbr != ttbr || fsr != 0u) {
        mmio_w32(cb + 0x00ul, orig_sctlr);
        if (fsr) mmio_w32(cb + 0x58ul, fsr);
        logx("mdss: smmu_cb3_err ", ((u64)sctlr << 32) | fsr);
        return;
    }
    logx("mdss: smmu_cb3_ok  ", ((u64)sctlr << 32) | (u32)got_ttbr);
}

#ifdef FOGONA_COMBINED_FIRMWARE
/* APPS_PA is populated with initfs later. Wipe all temporary firmware first. */
static void boot_paged_dsp(const u8 *blob, const u8 *blob_end,
                           void (*boot)(const u8 *, u64, void (*)(const char *, u64))) {
    const u64 bytes = blob_end - blob;
    if (bytes < 8) return;
    const u32 *header = (const u32 *)blob;
    const u64 size = header[0], unique = header[1], count = (size + 4095) / 4096;
    const u64 page_offset = (8 + 2 * count + 7) & ~7ul;
    if (!size || size > 0x4000000 || !unique || unique > count ||
        page_offset + 4096 * unique != bytes) return;
    const unsigned short *indices = (const unsigned short *)(blob + 8);
    const u8 *pages = blob + page_offset;
    for (u64 i = 0; i < count; ++i) if (indices[i] >= unique) return;
    for (u64 i = 0; i < count; ++i) {
        const u64 left = size - i * 4096;
        fast_copy(APPS_PA + i * 4096, pages + 4096ul * indices[i], left < 4096 ? left : 4096);
    }
    boot((const u8 *)APPS_PA, size, logx);
    fast_zero(APPS_PA, size);
}
#endif

static void fogona_log_osm_domain(const char *tag, u64 base) {
    u32 en = mmio_r32(base + 0x000ul) & 1u;
    u32 idx = mmio_r32(base + 0x920ul) & 0xffu;
    u32 vote = mmio_r32(base + 0x704ul);
    u32 min_l = 0, max_l = 0, prev_l = 0, lut_len = 0, cur_l = 0;
    for (u32 i = 0; i < 12u; i++) {
        u32 l = mmio_r32(base + 0x110ul + 0x20ul * i) & 0xffu;
        if (!l || (i > 0u && l == prev_l)) break;
        if (i == 0u || l < min_l) min_l = l;
        if (l > max_l) max_l = l;
        if (i == idx) cur_l = l;
        prev_l = l;
        lut_len++;
    }
    if (!cur_l && idx < 12u)
        cur_l = mmio_r32(base + 0x110ul + 0x20ul * idx) & 0xffu;
    u32 cur_mhz = (cur_l * 192u) / 10u;
    u32 min_mhz = (min_l * 192u) / 10u;
    u32 max_mhz = (max_l * 192u) / 10u;
    log("osm: "); log(tag); logx(" en/idx/len ", ((u64)en << 32) | ((u64)idx << 16) | lut_len);
    log("osm: "); log(tag); logx(" vote       ", vote);
    log("osm: "); log(tag); logx(" mhz(c/n/x) ", ((u64)cur_mhz << 32) | ((u64)min_mhz << 16) | max_mhz);
}

static int fogona_tsens_mc(u32 sensor, int *out_mc) {
    for (u32 tries = 0; tries < 16u; tries++) {
        u32 v = mmio_r32(0x04411000ul + 0xa0ul + 4ul * sensor);
        if (v & (1u << 21)) {
            /* LAST_TEMP is bits 11:0, signed, in tenths of a degree. */
            int raw = (int)(v & 0xfffu);
            if (raw & 0x800) raw -= 0x1000;
            *out_mc = raw * 100;
            return 1;
        }
    }
    return 0;
}

static void fogona_log_clocks_and_thermals(void) {
    fogona_log_osm_domain("little", 0x0f521000ul);
    fogona_log_osm_domain("big   ", 0x0f523000ul);
    logx("tsens: srot_ver   ", mmio_r32(0x04410000ul));
    int big_max = -273000, big_ok = 0, little_mc = 0;
    for (u32 s = 6u; s <= 9u; s++) {
        int mc = 0;
        if (fogona_tsens_mc(s, &mc)) {
            if (!big_ok || mc > big_max) big_max = mc;
            big_ok = 1;
        }
    }
    if (big_ok) logx("tsens: big_mc     ", (u32)big_max);
    if (fogona_tsens_mc(12u, &little_mc)) logx("tsens: little_mc  ", (u32)little_mc);
}

static u32 mdss_be32(const u8 *p) {
    return ((u32)p[0] << 24) | ((u32)p[1] << 16) | ((u32)p[2] << 8) | (u32)p[3];
}

static int mdss_str_eq(const u8 *a, u32 max_a, const char *b) {
    u32 i = 0u;
    while (b[i]) {
        if (i >= max_a || a[i] != (u8)b[i]) return 0;
        i++;
    }
    return i < max_a && a[i] == 0u;
}

/* Read-only ABL FDT /chosen panel helper (logs panel_name and mmi,panel_id). */
static void fogona_probe_fdt_panel(u64 fdt_pa, u64 img0, u64 img1) {
    if (fdt_pa < 0x40000000ul || fdt_pa >= 0xc0000000ul || (fdt_pa & 3ul) != 0ul) return;
    if (fdt_pa >= img0 && fdt_pa < img1) return;
    const u8 *fdt = (const u8 *)(uintptr_t)fdt_pa;
    if (mdss_be32(fdt) != 0xd00dfeedu) return;
    u32 size = mdss_be32(fdt + 4u);
    u32 off_struct = mdss_be32(fdt + 8u);
    u32 off_strings = mdss_be32(fdt + 12u);
    u32 size_strings = mdss_be32(fdt + 32u);
    u32 size_struct = mdss_be32(fdt + 36u);
    if (size < 40u || size > 4u * 1024u * 1024u ||
        off_struct > size || size_struct > size - off_struct ||
        off_strings > size || size_strings > size - off_strings)
        return;
    const u8 *p = fdt + off_struct;
    const u8 *end = p + size_struct;
    const u8 *strings = fdt + off_strings;
    u32 depth = 0u, chosen = 0u;
    int got_name = 0, got_id = 0;
    while ((u64)(end - p) >= 4ul) {
        u32 tag = mdss_be32(p);
        p += 4;
        if (tag == 1u) {
            u32 len = 0u;
            while (p + len < end && p[len]) len++;
            u32 aligned = (len + 4u) & ~3u;
            if ((u64)aligned > (u64)(end - p)) return;
            depth++;
            if (depth == 2u && len == 6u && mdss_str_eq(p, len + 1u, "chosen")) chosen = 1u;
            p += aligned;
        } else if (tag == 2u) {
            if (!depth) return;
            if (depth == 2u) chosen = 0u;
            depth--;
        } else if (tag == 3u) {
            if ((u64)(end - p) < 8ul) return;
            u32 len = mdss_be32(p), nameoff = mdss_be32(p + 4u);
            p += 8;
            u64 aligned = ((u64)len + 3ul) & ~3ul;
            if (aligned > (u64)(end - p)) return;
            if (chosen && depth == 2u && nameoff < size_strings) {
                const u8 *pname = strings + nameoff;
                u32 pmax = size_strings - nameoff;
                if (!got_name && mdss_str_eq(pname, pmax, "mmi,panel_name") && len > 0u) {
                    log("mdss: panel_name  ");
                    for (u32 i = 0u; i < len && i < 96u && p[i]; i++)
                        pstore_putc((char)p[i]);
                    log("\n");
                    got_name = 1;
                } else if (!got_id && mdss_str_eq(pname, pmax, "mmi,panel_id") && len >= 4u) {
                    u64 id = (len >= 8u) ? (((u64)mdss_be32(p) << 32) | mdss_be32(p + 4u)) : (u64)mdss_be32(p);
                    logx("mdss: panel_id    ", id);
                    got_id = 1;
                }
            }
            p += aligned;
            if (got_name && got_id) return;
        } else if (tag == 9u) {
            return;
        } else if (tag != 4u) {
            return;
        }
    }
}

void loader_main(u64 fdt, u64 entry_ticks, u64 img0, u64 img1) {
    (void)entry_ticks;
    loader_base = img0;
    pstore_init(PSTORE_CONSOLE);
    log("\n=== VioletOS AArch64 loader (fogona) ===\n");
    logx("loader: EL        ", current_el());
    logx("loader: FDT       ", fdt);
    logx("loader: image     ", img0);
    logx("loader: image_end ", img1);
    fogona_log_clocks_and_thermals();
    fogona_probe_fdt_panel(fdt, img0, img1);

#ifdef FOGONA_WLAN_LOADER
    volatile struct FgWlanHandoff *wlan = (void *)(uintptr_t)FG_WLAN_HANDOFF;
    wlan->ready = wlan->stage = wlan->detail = 0;
    wlan->last_event[0] = 0;
#ifdef FOGONA_DAILY_AUDIO
    *(volatile u32 *)(FG_WLAN_HANDOFF + 512) = 0;
    wlan->mic_frames = wlan->mic_error = wlan->mic_peak = wlan->audio_request = wlan->audio_serial = 0;
    wlan->codec_ready = wlan->jack_sample = wlan->headphone_on = 0;
    wlan->audio_blocks = wlan->audio_frames = wlan->audio_errors = wlan->audio_peak = 0;
#endif
#endif
    fogona_probe_touch_spi();
#ifdef FOGONA_FP_PROBE
    extern void fogona_fp_probe(void (*)(const char *), void (*)(const char *, u64));
    fogona_fp_probe(log, logx);
#endif
    fogona_quiesce_tlmm_irqs();
    if (fdt >= img0 && fdt < img1) {
        logx("modem: boot image overlaps FDT ", fdt);
    } else {
#ifdef FOGONA_WLAN_LOADER
        if (img0 == 0x40000000ul && fg_wlan_prepare((u8 *)fdt, logx))
#ifdef FOGONA_COMBINED_FIRMWARE
            boot_paged_dsp(modem_blob, modem_blob_end, fogona_modem_boot);
#else
            fogona_modem_boot(modem_blob, modem_blob_end - modem_blob, logx);
#endif
        else
            log("wlan: loader preparation failed\n");
#else
        fogona_modem_boot(modem_blob, modem_blob_end - modem_blob, logx);
#endif
    }

#ifdef FOGONA_SPEAKER_GRAPH
    extern u32 fogona_amp_word(u8 address, u8 reg);
    for (u8 address = 0x34; address <= 0x35; ++address) {
        logx("speaker: I2C address ", address);
        logx("speaker: amplifier ID ", fogona_amp_word(address, 0));
        logx("speaker: system status ", fogona_amp_word(address, 1));
    }
#endif
#ifdef FOGONA_AUDIO_PAYLOAD
    extern const u8 audio_blob[], audio_blob_end[];
    extern void fogona_audio_boot(const u8 *, u64, void (*)(const char *, u64));
    if (img0 == 0x40000000ul && img1 <= 0x4ab00000ul &&
        !(fdt >= img0 && fdt < img1) && !(fdt >= 0x53800000ul && fdt < 0x55600000ul))
#ifdef FOGONA_COMBINED_FIRMWARE
        boot_paged_dsp(audio_blob, audio_blob_end, fogona_audio_boot);
#else
        fogona_audio_boot(audio_blob, audio_blob_end - audio_blob, logx);
#endif
#endif
    /* Clear live MDSS framebuffer (720x1600 BGRA8888) with a visible Violet boot banner. */
    volatile u32 *fb32 = (volatile u32 *)0x5c000000ul;
    for (u64 i = 0; i < 720ul * 1600ul; i++) {
        fb32[i] = (i < 720ul * 64ul) ? 0xff7b4bc4u : (i < 720ul * 72ul) ? 0xfff5eedcu : 0xff1e1828u;
    }

    if (!check_elf(kernel_elf)) die("bad kernel ELF");

    /* 1. Zero virtual device + catalog scratch region and install the developer VRK1. */
    fast_zero(SCRATCH_PA, SCRATCH_SIZE);
    fast_zero(NET_PA, NET_SIZE);
#ifdef FOGONA_DAILY_AUDIO
    /* Publish capability to Audio only if GLINK mapped the PCM pool this boot. */
    *(volatile u32 *)0xc5204040ul = wlan->codec_ready;
    *(volatile u32 *)0xc5204000ul = *(volatile u32 *)(FG_WLAN_HANDOFF + 512);
    extern u32 fogona_camera_map(void);
    logx("camera: SMMU SID 0x400 map ", fogona_camera_map());
    fast_zero(0xc6940000ul, 0x40000ul);
    extern u32 fogona_fastrpc_map(void);
    logx("fastrpc: SMMU SID 0x1c3..7 map ", fogona_fastrpc_map());
#endif
#ifdef FOGONA_GPU
    extern void fogona_gpu_init(void (*)(const char *, u64));
    fogona_gpu_init(logx);
#endif
#ifdef FOGONA_WLAN_LOADER
    fogona_check_uim1_tlmm();
    u32 smmu_ok = fogona_ipa_smmu_map();
    u32 ipa_loader_diag = (smmu_ok != 0u) ? 1u : 0u;
    logx("ipa: SMMU SID 0x140..2 map ", smmu_ok);
#ifdef FOGONA_IPA_FIRMWARE
    ipa_loader_diag |= (1u << 1) | fogona_boot_ipa_fw();
#endif
    {
        volatile struct FgIpaHandoff *ih =
            (volatile struct FgIpaHandoff *)(FG_WLAN_HANDOFF + FG_IPA_HANDOFF_OFFSET);
        fast_zero(FG_WLAN_HANDOFF + FG_IPA_HANDOFF_OFFSET, sizeof(*ih));
        ih->loader_diag = ipa_loader_diag;
    }
    fast_zero(FG_IPA_DMA_PA, FG_IPA_DMA_BYTES);
#endif
    fogona_mdss_smmu_map();
    u64 vrk_len = (u64)(vrk_blob_end - vrk_blob);
    extern const u8 fogona_image_stamp[];
    fast_copy(ROOT_KEY_PA + 128, fogona_image_stamp, 40);
    if (vrk_len <= 128ul) fast_copy(ROOT_KEY_PA, vrk_blob, vrk_len);
    /* "ISAR" and ID_AA64ISAR0_EL1's low word, which EL0 cannot read, for
       Storage (storage.rs cpu_has_aes): XTS uses the AES instructions when
       its AES field says they are there (services/storage/crypt/aes.rs). */
    {
        u64 isar0;
        __asm__ volatile("mrs %0, id_aa64isar0_el1" : "=r"(isar0));
        *(volatile u32 *)(ROOT_KEY_PA + 0x204) = (u32)isar0;
        *(volatile u32 *)(ROOT_KEY_PA + 0x200) = 0x52415349u;
    }

    /* 2. Copy /apps initfs.cpio to 0xd0000000. */
    u64 initfs_len = (u64)(initfs_cpio_end - initfs_cpio);
    logx("loader: initfs    ", initfs_len);
    fast_copy(APPS_PA, initfs_cpio, initfs_len);
    fast_zero(APPS_PA + initfs_len, 4096ul);
    apps_end = (APPS_PA + initfs_len + 4096ul + 63ul) & ~63ul;
#ifdef FOGONA_FP_SERVICE
    {
        extern const u8 fp_fpc_ta_blob[], fp_fpc_ta_blob_end[];
        u64 ta_len = (u64)(fp_fpc_ta_blob_end - fp_fpc_ta_blob);
        if (ta_len >= 8ul && rd(fp_fpc_ta_blob, 4) == 0x5a545046u) { /* "FPTZ" zero-run packed */
            u64 orig = rd(fp_fpc_ta_blob + 4, 4);
            u64 pos = 8ul, out = 0ul;
            while (pos + 4ul <= ta_len && orig <= 0x00400000ul) {
                u32 tag = (u32)rd(fp_fpc_ta_blob + pos, 4);
                pos += 4ul;
                if (tag & 0x80000000u) {
                    u64 z = tag & 0x7fffffffu;
                    if (z > orig - out) break;
                    fast_zero(FP_TA_PA + out, z);
                    out += z;
                } else {
                    u64 l = tag;
                    u64 padded = (l + 3ul) & ~3ul;
                    if (l > orig - out || padded > ta_len - pos) break;
                    fast_copy(FP_TA_PA + out, fp_fpc_ta_blob + pos, l);
                    pos += padded;
                    out += l;
                }
            }
            logx("loader: fp_ta     ", out);
            if (out < 0x00400000ul)
                fast_zero(FP_TA_PA + out, 4096ul < (0x00400000ul - out) ? 4096ul : (0x00400000ul - out));
        } else {
            logx("loader: fp_ta     ", ta_len);
            if (ta_len <= 0x00400000ul) {
                fast_copy(FP_TA_PA, fp_fpc_ta_blob, ta_len);
                if (ta_len < 0x00400000ul)
                    fast_zero(FP_TA_PA + ta_len, 4096ul < (0x00400000ul - ta_len) ? 4096ul : (0x00400000ul - ta_len));
            }
        }
        fast_zero(FP_SHM_PA, 0x00800000ul);
    }
#endif

    /* 3. Load seL4 kernel ELF PT_LOAD segments at 0xc0000000. */
    struct phdr ph;
    u64 kend = 0;
    k_pbase = ~0ul;
    for (int i = 0; phdr_at(kernel_elf, i, &ph); i++) {
        if (ph.type != 1) continue;
        fast_copy(ph.paddr, kernel_elf + ph.offset, ph.filesz);
        fast_zero(ph.paddr + ph.filesz, ph.memsz - ph.filesz);
        if (ph.paddr < k_pbase) k_pbase = ph.paddr, k_vbase = ph.vaddr;
        if (ph.paddr + ph.memsz > kend) kend = ph.paddr + ph.memsz;
    }
    k_entry = rd(kernel_elf + 24, 8);
    logx("loader: k_pbase   ", k_pbase);
    logx("loader: kend      ", kend);
    logx("loader: k_entry   ", k_entry);
    if (kend > ROOT_PA) die("kernel overlaps ROOT_PA");

    /* 4. Load Supervisor root.bin at ROOT_PA (0xc0400000) with full ROOT_BYTES window. */
    u64 root_len = (u64)(root_bin_end - root_bin);
    logx("loader: root_len  ", root_len);
    if (root_len > ROOT_BYTES - 8192ul) die("root.bin exceeds ROOT_BYTES");
    fast_zero(ROOT_PA, ROOT_BYTES);
    fast_copy(ROOT_PA, root_bin, root_len);

    ui_p = ROOT_PA;
    ui_end = ROOT_PA + ROOT_BYTES;
    pv_off = ROOT_PA - 0x100000ul;
    ui_entry = ROOT_ENTRY;
    logx("loader: ui_p      ", ui_p);
    logx("loader: ui_entry  ", ui_entry);

    drop_to_el1(el1_main, 0);
    die("drop_to_el1 returned");
}
