from pathlib import Path
import subprocess,sys,os
ROOT=Path(__file__).resolve().parents[3];sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths;base=ROOT/'build/vulkan-cross/runtime';ndk=Path.home()/'Library/Android/sdk/ndk/28.2.13676358';llvm=ndk/'toolchains/llvm/prebuilt/darwin-x86_64';sysroot=repo_paths.musl_sysroot('aarch64',ROOT);cmake=Path.home()/'Library/Android/sdk/cmake/3.22.1/bin/cmake';ninja=ROOT/'build/turnip-tools/.venv/bin/ninja'
toolchain=f'''set(CMAKE_SYSTEM_NAME Linux)
set(CMAKE_SYSTEM_PROCESSOR aarch64)
set(CMAKE_C_COMPILER "{llvm}/bin/clang")
set(CMAKE_CXX_COMPILER "{llvm}/bin/clang++")
set(CMAKE_ASM_COMPILER "{llvm}/bin/clang")
set(CMAKE_C_COMPILER_TARGET aarch64-linux-musl)
set(CMAKE_CXX_COMPILER_TARGET aarch64-linux-musl)
set(CMAKE_ASM_COMPILER_TARGET aarch64-linux-musl)
set(CMAKE_SYSROOT "{sysroot}")
set(CMAKE_TRY_COMPILE_TARGET_TYPE STATIC_LIBRARY)
set(CMAKE_C_FLAGS_INIT "-D_GNU_SOURCE -mcpu=cortex-a53")
set(CMAKE_CXX_FLAGS_INIT "-D_GNU_SOURCE -mcpu=cortex-a53")
set(CMAKE_AR "{llvm}/bin/llvm-ar")
set(CMAKE_RANLIB "{llvm}/bin/llvm-ranlib")
set(CMAKE_FIND_ROOT_PATH_MODE_PROGRAM NEVER)
set(CMAKE_FIND_ROOT_PATH_MODE_LIBRARY ONLY)
set(CMAKE_FIND_ROOT_PATH_MODE_INCLUDE ONLY)
''';(base/'toolchain.cmake').write_text(toolchain)
args=[cmake,'-S',base/'runtimes','-B',base/'mbuild','-G','Ninja','-DCMAKE_MAKE_PROGRAM='+str(ninja),'-DCMAKE_TOOLCHAIN_FILE='+str(base/'toolchain.cmake'),'-DCMAKE_BUILD_TYPE=Release','-DCMAKE_C_FLAGS=-D_GNU_SOURCE -mcpu=cortex-a53 -idirafter '+str(ROOT/'build/vulkan-cross/uapi'),'-DCMAKE_CXX_FLAGS=-D_GNU_SOURCE -mcpu=cortex-a53 -idirafter '+str(ROOT/'build/vulkan-cross/uapi'),'-DLLVM_ENABLE_RUNTIMES=libcxx;libcxxabi;libunwind','-DLIBCXX_ENABLE_SHARED=OFF','-DLIBCXX_ENABLE_STATIC=ON','-DLIBCXXABI_ENABLE_SHARED=OFF','-DLIBCXXABI_ENABLE_STATIC=ON','-DLIBUNWIND_ENABLE_SHARED=OFF','-DLIBUNWIND_ENABLE_STATIC=ON','-DLIBCXX_HAS_MUSL_LIBC=ON','-DLIBCXX_ABI_NAMESPACE=__ndk1','-DLLVM_INCLUDE_TESTS=OFF','-DLIBCXX_INCLUDE_BENCHMARKS=OFF','-DLIBCXX_INCLUDE_TESTS=OFF','-DLIBCXXABI_INCLUDE_TESTS=OFF','-DLIBUNWIND_INCLUDE_TESTS=OFF','-DLIBCXX_ENABLE_ABI_LINKER_SCRIPT=OFF']
subprocess.run(args,check=True)
subprocess.run([ninja,'-C',base/'mbuild','-j4','cxx_static','cxxabi_static','unwind_static'],check=True)
