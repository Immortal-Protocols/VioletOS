Run python3 tools/vulkan/timing/run.py from the hardware checkout to measure the fixed game build paths. The script uses the existing C toolchain, Mesa recorder and static Turnip archive. Each of three repetitions uses a new temporary directory under build/vulkan-timing and deletes generated binaries, bundles and capture buffers immediately afterward. Existing app and driver build artifacts are read as dependencies and never overwritten. The final numeric report is build/vulkan-timing/results.json.

Measured medians on this Mac on 22 December

| Stage | Neon Run | Prism Bounce | Moon Lander |
| --- | ---: | ---: | ---: |
| Small client compile, link, ELF check and VBDL | 0.388 s | 0.478 s | 0.390 s |
| GLSL to SPIR-V and validation | 0.182 s | 0.115 s | 0.114 s |
| Mesa pipeline startup, compile, commands and offline capture | 0.261 s | 0.251 s | 0.262 s |

The full static Turnip Neon build took a median 2.201 s, with samples 1.241, 2.253 and 2.201 s. Its ELF was 16,764,728 bytes and bundle 16,842,752 bytes. This includes compiling the wrapper, gameplay state, fixed Vulkan renderer and loader entry, then linking the already built whole Turnip archive and C++ runtime, checking the ELF and packaging. It does not rebuild Mesa.

A cached-wrapper gameplay change took a median 0.122 s. That test copies the Neon game model, changes the travel-speed constant from .24 to .25, compiles only that game object, links the cached wrapper, checks the ELF and writes a VBDL. It leaves the fixed shader unchanged. This establishes a fast path for gameplay tuning within an existing pinned graphics preset.

The small bundles were all 196,608 bytes. All produced ELF files passed the Violet loader check. Shader compilation uses Vulkan 1.3 as the target. The Mesa timing disables its shader disk cache, executes the fixed record-mode program and captures its output into a fresh directory. It measures actual compiler and command-generation work, including capture file writes, without hardware submission.

These are warm development-toolchain component measurements. They omit natural-language interpretation, model reasoning, code generation, initial toolchain setup, full driver rebuild, preset validation review, file transfer, phone installation and starting an app. A custom shader change still requires recapturing and validating the trusted command preset. The normal Mac builder may build Rust or Python, use different caches, and spend most of its time generating or reviewing code. These measurements cannot establish that Vulkan is faster than the normal end-to-end Mac builder.
