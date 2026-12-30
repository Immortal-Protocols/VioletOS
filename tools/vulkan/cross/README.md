# AArch64 musl Turnip compilation

These scripts compile the patched Mesa source already prepared by the Turnip experiments. They reuse that source tree directly. Generated files, pinned runtime archives, objects and executables remain under `build/vulkan-cross`.

The compiler target is `aarch64-linux-musl`. Mesa's host operating system is described as `violet`, since this seL4 target does not supply Linux DRM. Claiming Linux makes Mesa require libdrm even with both KNL drivers disabled. The cross file uses Violet's real musl crt, libc and zlib and the NDK's LLVM compiler. Kernel UAPI includes are restricted to `linux`, `asm` and `asm-generic`; the Android libc is not used.

From this worktree

```sh
python3 tools/vulkan/cross/build.py
python3 tools/vulkan/cross/fetch_runtime.py
python3 tools/vulkan/cross/runtime.py
python3 tools/vulkan/cross/link.py
```

`build.py` configures Mesa, compiles its actual object and static-library dependencies and collects 487 target objects into `libturnip-violet.a`. It skips Mesa's shared-library linker step because the intended output is static. `archive.py` verifies the ELF class and AArch64 machine code of every member. The static library includes Mesa's complete compiler/runtime dependencies from that target graph. The upstream LLVM 19 stdatomic.h is supplied with its license in compat, with the include-next fallback disabled for this musl build to avoid the NDK's Android-only header.

`fetch_runtime.py` verifies pinned SHA-256 digests for official LLVM 19.1.7 source releases. `runtime.py` builds libc++, libc++abi and libunwind against musl. The C++ ABI namespace is `__ndk1`, matching the NDK libc++ headers used to compile Turnip. These libraries contain AArch64 Linux code and do not use the NDK's Android C++ binaries.

`link.py` links the actual Vulkan qualification probe, a loader entrypoint adapter, Turnip, the new C++ runtime libraries and musl into a static PIE. The offline backend reports an A610 for compiler experiments and deliberately refuses GPU queue submissions. An executable file is not evidence of on-phone Vulkan rendering. No device is controlled by these scripts.

For a newer patched Mesa source

```sh
python3 tools/vulkan/cross/build.py --source build/turnip-modern/mesa-26.3.3 --out build/vulkan-cross/modern
python3 tools/vulkan/cross/link.py --out build/vulkan-cross/modern
```

The glslangValidator built by the modern experiment is included on the configure PATH. The runtime libraries are reused across Mesa builds. Normal builds are incremental; `configure.py --wipe` is available after changing the compiler definition.

Measured Mesa 24.3.4 outputs were 487 ELF64 AArch64 objects, a 21,484,392-byte static archive and an 11,936,376-byte statically linked probe. LLVM runtime archives were 2.5 MiB libc++, 733 KiB libc++abi and 127 KiB libunwind. The entire cross work directory occupied 281 MiB before adding the modern build. The linked probe has no dynamic library dependencies or ELF interpreter. It has not been run on a handset.

Mesa 26.3.3 also compiled completely: 549 ELF64 AArch64 objects, a 29,350,260-byte archive and an 18,618,696-byte static PIE probe. Both complete executables passed Violet's actual `tools/elf_check.py` loader checks as `PIE, loads`. No ELF interpreter or shared dependency is present. The two builds plus downloaded and compiled musl C++ runtime occupied 442 MiB together. Neither target executable was run on a phone; both still contain the deliberately offline KNL backend.
