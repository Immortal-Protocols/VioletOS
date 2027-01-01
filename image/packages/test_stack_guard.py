"""The stack protector of the services' C (runtime/stack_guard.h): host tests, a second or two."""
from pathlib import Path
import re
import runpy
import shutil
import signal
import subprocess
import sys
import tempfile
import unittest

HERE = Path(__file__).resolve().parent
REPO = HERE.parents[1]
sys.path[:0] = [str(HERE), str(REPO / "tools")]
import violet_arch
import violet_toolchain as tc

# What runs is the header the services build, in a host program whose
# __stack_chk_guard and __stack_chk_fail are its own.
PROGRAM = r"""
#include <stdio.h>
#include <stdlib.h>
#include <string.h>
#include "stack_guard.h"
__attribute__((noinline)) static void fill(volatile char *p, unsigned long n) { while (n--) *p++ = 'A'; }
__attribute__((noinline)) static int copy(unsigned long n) { char name[16]; fill(name, n); return name[3]; }
__attribute__((no_stack_protector)) int main(int argc, char **argv) {
  (void)argc;
  stack_guard_init(7);
  uintptr_t first = __stack_chk_guard;
  stack_guard_init(8);
  if (__stack_chk_guard != first) return 2;
  printf("%llx\n", (unsigned long long)first);
  fflush(stdout);
  return copy(strtoul(argv[1], 0, 10)) != 'A';
}
"""


class StackGuard(unittest.TestCase):
    def host(self, folder, *flags):
        cc = shutil.which("clang") or shutil.which("cc")
        source, program = Path(folder) / "guard.c", Path(folder) / "guard"
        source.write_text(PROGRAM)
        subprocess.run([cc, "-std=gnu11", "-O1", "-Wall", "-Werror", *flags, "-I", REPO / "runtime", source, "-o", program], check=True)
        return lambda n: subprocess.run([program, str(n)], capture_output=True, text=True)

    def test_an_overrun_stops_the_process_before_the_function_returns(self):
        with tempfile.TemporaryDirectory() as folder:
            run = self.host(folder, "-fstack-protector-strong")
            values = set()
            for _ in range(8):
                good = run(16)
                self.assertEqual(good.returncode, 0, good)
                value = int(good.stdout, 16)
                self.assertNotEqual(value >> 8, 0)
                self.assertEqual(value & 0xFF, 0, "a string copy cannot write it back")
                values.add(value)
            self.assertGreater(len(values), 6, "each process has its own")
            # As far as the value and no further: the return address is whole,
            # so only the guard can see it.
            self.assertIn(-run(24).returncode, (signal.SIGTRAP, signal.SIGILL))

    def test_only_the_services_c_gets_it(self):
        common = ["cc", "--target=aarch64-none-elf", "-Oz", "-fno-stack-protector", "-fno-pic"]
        service = violet_arch.service_c(common)
        self.assertIn("-fstack-protector-strong", service)
        self.assertNotIn("-fno-stack-protector", service)
        self.assertEqual([f for f in common if f != "-fno-stack-protector"], service[:-1])
        self.assertEqual(violet_arch.service_c(service).count("-fstack-protector-strong"), 1)
        old = ["cc", "--target=arm-none-eabi", "-fno-stack-protector"]
        self.assertEqual(violet_arch.service_c(old), old)
        # C an image build compiles itself for a service, not the package builder.
        for path in ("targets/qemu64/stack.py", "targets/moto-g-pure/build64.py", "targets/moto-g-play-2024/build.py"):
            text = (REPO / path).read_text()
            compiled = re.findall(r'run\(((?:(?!run\().)*?)"-D(?:VIOLET_COMPONENT|FOGONA_RADIO)"', text, re.S)
            self.assertTrue(compiled, path)
            for flags in compiled:
                self.assertRegex(flags, r"^(service|violet_arch\.service_c\(common\)) \+", path)
        play = (REPO / "targets/moto-g-play-2024/build.py").read_text()
        for call in ("supplicant_objects(REPO, out, service)", "ip_objects(REPO, out, [*service,", "radio_tls(REPO, out, service, reseed=False)"):
            self.assertIn(call, play)

    def test_radio_uses_the_service_guard_with_ndk_headers(self):
        clang = tc.find_llvm_bin("clang", repo=REPO)
        if not clang:
            self.skipTest("no clang for AArch64")
        source = "void use(char *); void f(void) { char buf[32]; use(buf); }"
        service = violet_arch.service_c(["--target=aarch64-none-elf", "-Oz"])
        for name in ("build_ip.py", "build_supplicant.py"):
            with self.subTest(builder=name):
                flags = runpy.run_path(str(REPO / "targets/moto-g-pure" / name))["android_flags"]
                self.assertEqual(flags(["--target=arm-none-eabi"]), ["--target=armv7a-linux-androideabi21"])
                asm = subprocess.check_output(
                    [clang, *service, *flags(service), "-S", "-x", "c", "-", "-o", "-"],
                    input=source, text=True)
                self.assertIn("__stack_chk_guard", asm)
                self.assertIn("__stack_chk_fail", asm)
                self.assertNotIn("tpidr_el0", asm.lower())

    def test_the_package_build_sees_a_component_that_lost_it(self):
        clang, lld = tc.find_llvm_bin("clang", repo=REPO), tc.find_llvm_bin("ld.lld", repo=REPO)
        if not clang or not lld:
            self.skipTest("no clang and ld.lld for AArch64")
        common = [clang, "--target=aarch64-none-elf", "-Oz", "-ffreestanding", "-fno-stack-protector", "-fno-pic", "-I", REPO / "runtime"]
        source = ('#include "stack_guard.h"\nvoid get(char *);\n__attribute__((weak)) void get(char *p) { *p = 1; }\n'
                  "int name(void) { char b[16]; get(b); return b[3]; }\n"
                  "__attribute__((no_stack_protector)) void process_entry(unsigned id) { stack_guard_init(id); name(); for (;;); }\n")
        with tempfile.TemporaryDirectory() as folder:
            calls = {}
            for name, flags in (("with", violet_arch.service_c(common)), ("without", common)):
                c, o, elf = (Path(folder) / (name + s) for s in (".c", ".o", ".elf"))
                c.write_text(source)
                subprocess.run([*flags, "-c", c, "-o", o], check=True)
                subprocess.run([lld, "-e", "process_entry", o, "-o", elf], check=True)
                calls[name] = violet_arch.guarded_calls(elf.read_bytes())
            self.assertEqual(calls, {"with": 1, "without": 0})


if __name__ == "__main__":
    unittest.main()
