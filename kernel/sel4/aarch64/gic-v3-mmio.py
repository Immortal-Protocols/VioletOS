"""Patch GICv3 for ellis (single-core GICR rule + non-writeback MMIO writes for HVF)."""
from pathlib import Path
import subprocess
import sys

HERE = Path(__file__).resolve().parent
BOARD = HERE.parents[2] / "platform/sel4/board"

HELPERS = """/* HVF/ARMv8 requires ISV=1 on MMIO traps; forbid Clang post-indexed str in loops. */
static inline uint64_t gicv3_mmio_read64(volatile uint64_t *reg)
{
    uint64_t val;
    asm volatile("ldr %x0, [%1]" : "=r"(val) : "r"(reg) : "memory");
    return val;
}

static inline void gicv3_mmio_write32(volatile uint32_t *reg, uint32_t val)
{
    asm volatile("str %w0, [%1]" : : "rZ"(val), "r"(reg) : "memory");
}

static inline void gicv3_mmio_write64(volatile uint64_t *reg, uint64_t val)
{
    asm volatile("str %x0, [%1]" : : "rZ"(val), "r"(reg) : "memory");
}

"""


def main():
    src = Path(sys.argv[1])
    subprocess.run([sys.executable, str(BOARD / "gic-single-core.py"), str(src)], check=True)
    path = src / "src/arch/arm/machine/gic_v3.c"
    text = path.read_text()
    anchor = "BOOT_CODE static void dist_init(void)"
    if anchor not in text:
        raise SystemExit("unexpected gic_v3.c layout: missing dist_init")
    if "gicv3_mmio_write32" not in text:
        text = text.replace(anchor, HELPERS + anchor, 1)
    replacements = [
        ("gic_dist->icfgrn[(i / 16)] = 0;",
         "gicv3_mmio_write32(&gic_dist->icfgrn[(i / 16)], 0);"),
        ("gic_dist->ipriorityrn[(i / 4)] = priority;",
         "gicv3_mmio_write32(&gic_dist->ipriorityrn[(i / 4)], priority);"),
        ("gic_dist->icenablern[(i / 32)] = IRQ_SET_ALL;",
         "gicv3_mmio_write32(&gic_dist->icenablern[(i / 32)], IRQ_SET_ALL);"),
        ("gic_dist->icpendrn[(i / 32)] = IRQ_SET_ALL;",
         "gicv3_mmio_write32(&gic_dist->icpendrn[(i / 32)], IRQ_SET_ALL);"),
        ("gic_dist->igrouprn[(i / 32)] = IRQ_SET_ALL;",
         "gicv3_mmio_write32(&gic_dist->igrouprn[(i / 32)], IRQ_SET_ALL);"),
        ("gic_dist->iroutern[i - SPI_START] = affinity;",
         "gicv3_mmio_write64(&gic_dist->iroutern[i - SPI_START], affinity);"),
        ("uint64_t typer = ((struct gic_rdist_map *)((word_t)gicr_base + offset))->typer;",
         "uint64_t typer = gicv3_mmio_read64(&((volatile struct gic_rdist_map *)((word_t)gicr_base + offset))->typer);"),
        ("gic_rdist_sgi_ppi_map[CURRENT_CPU_INDEX()]->ipriorityrn[i / 4] = priority;",
         "gicv3_mmio_write32(&gic_rdist_sgi_ppi_map[CURRENT_CPU_INDEX()]->ipriorityrn[i / 4], priority);"),
    ]
    for old, new in replacements:
        # A tree an earlier build already patched has the new form alone.
        if old not in text and new not in text:
            raise SystemExit(f"unexpected gic_v3.c layout: missing {old!r}")
        text = text.replace(old, new)
    if text != path.read_text():
        path.write_text(text)


if __name__ == "__main__":
    main()
