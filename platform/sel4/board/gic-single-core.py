"""Add an Ellis-only GIC mapping to the disposable upstream source checkout:
the distributor and one 128 KiB redistributor frame per core the kernel
boots (KernelMaxNumNodes). The 32-bit kernel maps four (cluster 0 of the
MT6765: its 1 MiB device window holds no more); VIOLET_GIC_FRAMES gives
the bytes to map, 0x100000 for the AArch64 kernel's eight (both clusters,
kernel/sel4/aarch64/build.py)."""
from pathlib import Path
import os
import re
import sys
src=Path(sys.argv[1])
# The redistributors' bytes; the kernel uses the frames it has cores for.
FRAMES=int(os.environ.get("VIOLET_GIC_FRAMES","0x80000"),0)
rules=src/"tools/hardware.yml"
text=rules.read_text()
anchor="  - compatible:\n      - arm,gic-v3"
custom=anchor.replace("arm,gic-v3","violet,ellis-boot-gic")+f"\n    regions:\n      - {{index: 0, kernel: GICD_PPTR, kernel_size: 0x10000}}\n      - {{index: 1, kernel: GICR_PPTR, kernel_size: {FRAMES:#x}}}\n    interrupts: {{INTERRUPT_VGIC_MAINTENANCE: 0}}\n"
if "violet,ellis-boot-gic" not in text:
    assert text.count(anchor)==1
    rules.write_text(text.replace(anchor,custom+anchor))
else:
    rules.write_text(re.sub(r"(index: 1, kernel: GICR_PPTR, kernel_size: )0x[0-9a-f]+", rf"\g<1>{FRAMES:#x}", text))
driver=src/"src/arch/arm/machine/gic_v3.c"
text=driver.read_text()
anchor="#define GICR_SIZE           (0x100000)"
mine="#ifdef CONFIG_PLAT_ELLIS\n#define GICR_SIZE (GICR_PER_CORE_SIZE * CONFIG_MAX_NUM_NODES)\n#else\n"+anchor+"\n#endif"
if "CONFIG_PLAT_ELLIS" not in text:
    assert text.count(anchor)==1
    driver.write_text(text.replace(anchor,mine))
else:
    driver.write_text(text.replace("#define GICR_SIZE GICR_PER_CORE_SIZE\n","#define GICR_SIZE (GICR_PER_CORE_SIZE * CONFIG_MAX_NUM_NODES)\n"))
