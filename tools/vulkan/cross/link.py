from pathlib import Path
import subprocess,sys,json,argparse
ROOT=Path(__file__).resolve().parents[3];parser=argparse.ArgumentParser();parser.add_argument('--out',type=Path,default=ROOT/'build/vulkan-cross');options=parser.parse_args();out=options.out.resolve();sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths;repo_paths.add_tools_path(ROOT);import build_initfs,elf_check
cc,flags,link,tail=build_initfs.c_toolchain('aarch64');inc=repo_paths.vulkan_include_dir(ROOT);runtime=ROOT/'build/vulkan-cross/runtime/mbuild/lib';shader=ROOT/'build/vulkan-probe';src=ROOT/'tools/vulkan/cross';probe=ROOT/'tools/vulkan/probe/main.c'
subprocess.run([str(cc),*map(str,flags),'-O2','-I'+str(inc),'-I'+str(shader),*map(str,link),str(probe),str(src/'entry.c'),'-Wl,--start-group',str(out/'libturnip-violet.a'),str(runtime/'libc++.a'),str(runtime/'libc++abi.a'),str(runtime/'libunwind.a'),*map(str,tail),'-lz','-Wl,--end-group','-o',str(out/'probe-turnip')],check=True)
record={'linked':str(out/'probe-turnip'),'bytes':(out/'probe-turnip').stat().st_size,'executed':False,'backend':'offline; queue submission deliberately unsupported'}
elf=(out/'probe-turnip').read_bytes()
assert elf[:4]==b'\x7fELF' and elf[4]==2 and int.from_bytes(elf[18:20],'little')==183
llvm=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin'
dynamic=subprocess.check_output([llvm/'llvm-readelf','-d','-l',out/'probe-turnip'],text=True)
assert '(NEEDED)' not in dynamic and 'INTERP' not in dynamic
info=elf_check.inspect(elf);problems=elf_check.problems(info)
assert not problems,problems
record.update(violet_elf_loader='PIE, loads',architecture='ELF64 AArch64',interpreter=False,shared_dependencies=[])
(out/'link.json').write_text(json.dumps(record,indent=2)+'\n')
print(json.dumps(record))
