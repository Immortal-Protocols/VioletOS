#!/usr/bin/env python3
"""Build the private AArch64 tool loader from Violet's pinned musl SDK source."""
from pathlib import Path
import argparse,os,shutil,subprocess,sys
ROOT=Path(__file__).resolve().parents[3]
def main():
 p=argparse.ArgumentParser(description=__doc__)
 p.add_argument('--sdk-source',required=True,type=Path,help='musl-loader-src already prepared by tools/build_initfs.py')
 p.add_argument('--out',required=True,type=Path,help='new, private build folder')
 a=p.parse_args();source=a.sdk_source.resolve();out=a.out.resolve()
 if not (source/'.violet-loader-2').exists():p.error('expected the pinned Violet musl-loader-src tree')
 if out.exists():p.error('choose a new build folder')
 out.mkdir(parents=True);copy=out/'source';shutil.copytree(source,copy,ignore=shutil.ignore_patterns('obj','lib','config.mak'))
 patch=Path(__file__).with_name('tool-loader.patch')
 subprocess.run(['patch','--batch','-p1','-i',str(patch)],cwd=copy,check=True)
 sys.path.insert(0,str(ROOT/'tools'));import violet_toolchain as tc,build_python
 target=build_python.TARGETS['aarch64'];clang=tc.find_llvm_bin('clang',repo=ROOT) or (build_python.ndk_bin()/'clang')
 ar=tc.find_llvm_bin('llvm-ar',repo=ROOT) or (build_python.ndk_bin()/'llvm-ar')
 ranlib=tc.find_llvm_bin('llvm-ranlib',repo=ROOT) or (build_python.ndk_bin()/'llvm-ranlib')
 builtins=tc.find_builtins('aarch64',clang_bin=clang,repo=ROOT) or build_python.builtins_for(target)
 build=out/'build';build.mkdir()
 env=dict(os.environ,CC=f'{clang} {target.flags}',AR=str(ar),RANLIB=str(ranlib))
 subprocess.run([str(copy/'configure'),'--prefix=/','--target=aarch64-linux-musl','--disable-static'],cwd=build,env=env,check=True,stdout=subprocess.DEVNULL)
 subprocess.run(['make',f'-j{min(os.cpu_count() or 4,8)}',f'AR={ar}',f'RANLIB={ranlib}',f'LIBCC={builtins}','lib/libc.so'],cwd=build,check=True,stdout=subprocess.DEVNULL)
 print(build/'lib/libc.so')
if __name__=='__main__':main()
