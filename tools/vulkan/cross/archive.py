"""Collect real target ELF objects after the Turnip compile into a static archive."""
from pathlib import Path
import subprocess,json,os,argparse
ROOT=Path(__file__).resolve().parents[3];parser=argparse.ArgumentParser();parser.add_argument('--out',type=Path,default=ROOT/'build/vulkan-cross');options=parser.parse_args();out=options.out.resolve();build=out/'mbuild';llvm=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin';ninja=ROOT/'build/turnip-tools/.venv/bin/ninja'
target='src/freedreno/vulkan/libvulkan_freedreno.so'
inputs=subprocess.check_output([ninja,'-C',build,'-t','inputs',target],text=True).splitlines()
objects=[]
for name in inputs:
 p=build/name
 if p.suffix!='.o' or not p.is_file():continue
 data=p.read_bytes()
 if data[:4]!=b'\x7fELF':continue
 if data[4]!=2 or int.from_bytes(data[18:20],'little')!=183:raise SystemExit(f'Wrong object architecture {p}')
 objects.append(p.resolve())
if not objects:raise SystemExit('No AArch64 ELF objects to archive')
archive=out/'libturnip-violet.a'
archive.unlink(missing_ok=True)
subprocess.run([llvm/'llvm-ar','rcs',archive,*objects],check=True)
record={'archive':str(archive),'objects':len(objects),'bytes':archive.stat().st_size,'object_architecture':'ELF64 AArch64','note':'Static archive only. All required objects must be compiled before this is linkable. Offline backend rejects GPU submissions.'}
(out/'archive.json').write_text(json.dumps(record,indent=2)+'\n');print(json.dumps(record))
