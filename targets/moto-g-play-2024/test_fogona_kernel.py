"""The Moto G Play's kernel, built and read (make test-unit). It takes about
four seconds: only the kernel is compiled, by build.py's own build_kernel."""
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path[:0] = [str(REPO / "tools"), str(REPO / "kernel/sel4")]
import delta
import violet_toolchain as tc


def load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


board = load("fogona_build_kernel_test", HERE / "build.py")
ARCHIVE = REPO / "build/sel4/downloads/seL4-17.0.0.tar.gz"


def missing():
    """Why the kernel cannot be built here. CI has built an image before this
    runs, so there it is never a reason to skip."""
    if os.environ.get("CI"):
        return None
    if not ARCHIVE.is_file() or not (REPO / "build/sel4/venv/bin/python").exists():
        return "run `make setup` and build an image once (seL4's source and the build's Python)"
    if not tc.find_llvm_bin("clang", repo=REPO):
        return "no clang for the kernel"
    return None


def function(listing, name):
    """One function's lines of a disassembly."""
    match = re.search(rf"^[0-9a-f]+ <{re.escape(name)}>:\n(.*?)(?=^\s*$|\Z)", listing, re.M | re.S)
    return match[1] if match else None


@unittest.skipIf(missing(), missing())
class Kernel(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        out = REPO / "build/tests/fogona-kernel"
        out.mkdir(parents=True, exist_ok=True)
        cls.kernel = board.build_kernel(out)
        cls.cache = delta.cache_settings((cls.kernel / "CMakeCache.txt").read_text())
        objdump = tc.find_llvm_bin("llvm-objdump", repo=REPO)
        cls.listing = subprocess.check_output([objdump, "-d", cls.kernel / "kernel.elf"], text=True)

    def test_there_is_no_kernel_console(self):
        self.assertEqual({k: self.cache[k] for k in ("KernelPrinting", "KernelDebugBuild", "KernelIRQReporting")},
                         {"KernelPrinting": "OFF", "KernelDebugBuild": "OFF", "KernelIRQReporting": "OFF"})
        # The driver any thread could reach through seL4_DebugPutChar is not in it.
        self.assertIsNone(function(self.listing, "uart_drv_putchar"))
        self.assertIsNotNone(function(self.listing, "handleDoubleFault"))

    def test_a_double_fault_resets_the_phone_and_cannot_hang(self):
        fault = function(self.listing, "handleDoubleFault")
        self.assertIn("<fogonaReset>", fault)
        for name in ("handleDoubleFault", "fogonaReset"):
            for hang in ("<halt>", "<idle_thread>", "\twfi", "\twfe"):
                self.assertNotIn(hang, function(self.listing, name))
        # PSCI SYSTEM_RESET, again if it ever comes back, with no way out.
        reset = function(self.listing, "fogonaReset")
        self.assertRegex(reset, r"mov\s+w0, #0x9\b.*\n.*movk\s+w0, #0x8400, lsl #16")
        self.assertIn("\tsmc\t", reset)
        self.assertNotIn("\tret", reset)
        self.assertRegex(reset.strip().splitlines()[-1], r"\tb\t.*<fogonaReset")
        # Nothing the board's patch adds calls halt(), and halt() resets too.
        patch = (HERE / "fogona-reset.patch").read_text()
        self.assertFalse([l for l in patch.splitlines() if re.match(r"\+\s*halt\(\)", l)])
        self.assertIn("<fogonaReset>", function(self.listing, "halt"))



class Console(unittest.TestCase):
    def test_no_character_is_a_command(self):
        # The driver a bench kernel would use, on a ring in memory: 0x04 used to
        # reset the phone and 0x06 to dump and program the timers.
        source = r"""
#include <stdint.h>
#include <string.h>
#include <assert.h>
static uint32_t ring[0x10000 / 4];
#define UART_PPTR ((uintptr_t)ring)
#define CONFIG_PRINTING 1
void uart_drv_putchar(unsigned char c);
#include "driver.c"
int main(void) {
    unsigned char *text = (unsigned char *)ring + 12;
    memset(ring, 0xa5, sizeof ring);
    for (unsigned c = 0; c < 256; c++) uart_drv_putchar((unsigned char)c);
    assert(ring[0] == FG_RING_SIG && ring[1] == 256 && ring[2] == 256);
    for (unsigned c = 0; c < 256; c++) assert(text[c] == c);
    /* Full: it starts again and never reaches the note and trace after it. */
    for (unsigned n = 0; n < 0x20000; n++) uart_drv_putchar('x');
    assert(ring[2] && ring[2] <= FG_RING_LIMIT);
    for (unsigned at = FG_NOTE_OFFSET; at < sizeof ring; at++) assert(((unsigned char *)ring)[at] == 0xa5);
    /* A length nobody could have written is not an index. */
    ring[2] = 0xfffffff0u; uart_drv_putchar('y');
    assert(ring[2] == 1 && text[0] == 'y');
    return 0;
}
"""
        driver = (HERE / "violet-pstore.c").read_text()
        self.assertNotIn("smc", driver)
        # The barrier is AArch64's; the host has its own.
        driver = re.sub(r"__asm__ volatile\([^;]*\);", "", driver)
        driver = "\n".join(l for l in driver.splitlines() if not re.match(r"#include <(config|machine|plat|stdint|util)", l))
        with tempfile.TemporaryDirectory() as scratch:
            scratch = Path(scratch)
            (scratch / "driver.c").write_text(driver)
            (scratch / "main.c").write_text(source)
            shutil.copyfile(HERE / "reset_trace.h", scratch / "fogona_reset_trace.h")
            subprocess.run([shutil.which("cc") or "cc", "-Wall", "-Werror", "-I", scratch,
                            scratch / "main.c", "-o", scratch / "ring"], check=True)
            subprocess.run([scratch / "ring"], check=True)

    def test_the_supervisor_resets_with_its_own_capability(self):
        # Without a kernel console seL4_DebugPutChar does nothing, so a reset
        # written that way would leave the phone running.
        text = (HERE / "fogona_supervisor.h").read_text()
        self.assertNotIn("seL4_Debug", text)
        self.assertNotIn("fg_log_putc(0x", text)
        reset = text[text.index("static void fg_system_reset(void) {"):]
        reset = reset[:reset.index("\n}\n")]
        self.assertIn("0x84000009u", reset)
        self.assertIn("seL4_CallWithMRs(seL4_CapSMC, seL4_MessageInfo_new(ARMSMCCall, 0, 0, 8)", reset)
        # The kernel reads eight words only from a thread that has an IPC
        # buffer: every thread that resets needs its own.
        self.assertRegex(text, r"seL4_TCB_Configure\(fg_usb_thread,[^;]*fg_reset_ipc\)")
        self.assertIn("seL4_TCB_SetIPCBuffer(tk_thread, FG_TK_IPC, fg_reset_ipc)", text)


if __name__ == "__main__":
    unittest.main()
