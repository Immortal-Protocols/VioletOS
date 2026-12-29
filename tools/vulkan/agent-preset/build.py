#!/usr/bin/env python3
"""Experimental native Vulkan preset client build. No arbitrary shaders or deploy."""
import argparse,hashlib,json,subprocess,sys,time,tempfile,shutil
from pathlib import Path
ROOT=Path(__file__).resolve().parents[3]
GAMES={'neon-run':(1,'vkfull-neon'),'prism-bounce':(2,'vkfull-prism'),'moon-lander-vk':(3,'vkfull-moon'),'sunset-prism':(4,'vkfull-sunset')}
# The reference models ship in this checkout, byte-identical to the Vulkan lab's.
MODELS={'neon-run':ROOT/'tools/vulkan/play/game.c','moon-lander-vk':ROOT/'tools/vulkan/app-shader/examples/moon-lacuna/game.c'}
MODELS['prism-bounce']=MODELS['sunset-prism']=ROOT/'tools/vulkan/app-shader/examples/prism-aurora/game.c'
def build(preset,output,game=None):
 if preset not in GAMES:raise ValueError('Only reviewed '+', '.join(GAMES)+' shader presets are supported; arbitrary shaders are unsupported')
 output=output.resolve()
 if output.exists():raise ValueError('Output already exists; choose a fresh output folder')
 pipeline,app_id=GAMES[preset];game=(game or MODELS[preset])
 if game.is_symlink() or not game.is_file() or game.suffix!='.c':raise ValueError('Gameplay source must be a regular .c file; arbitrary shader files are unsupported')
 game=game.resolve()
 if game.stat().st_size>1024*1024:raise ValueError('Gameplay source exceeds 1 MiB')
 source=ROOT/'tools/vulkan/play-phone';play=ROOT/'tools/vulkan/play';generated=ROOT/'build/vulkan-play' if preset=='neon-run' else ROOT/'build/vulkan-multi'/preset
 original=ROOT/'build/vulkan-play-phone';original=original if preset=='neon-run' else original/preset
 if preset=='sunset-prism':
  generated=ROOT/'build/vulkan-sunset/sunset-prism'
  original=ROOT/'build/vulkan-sunset/client-output'
 sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths
 archive=original/'libturnip-game.a';runtime=repo_paths.vulkan_cross_dir(ROOT)/'runtime/mbuild/lib'
 vulkan=repo_paths.vulkan_include_dir(ROOT)
 required=[archive,generated/'shaders.h',runtime/'libc++.a',runtime/'libc++abi.a',runtime/'libunwind.a']
 if any(not p.is_file() for p in required):raise ValueError('Prepared developer preset archives are missing; run the reviewed play-phone build first')
 repo_paths.add_tools_path(ROOT);import build_initfs,vbundle,elf_check
 start=time.monotonic();clang,flags,link,tail=build_initfs.c_toolchain('aarch64');output.parent.mkdir(parents=True,exist_ok=True)
 with tempfile.TemporaryDirectory(dir=output.parent,prefix='.native-preset-') as tmp:
  stage=Path(tmp);binary=stage/app_id
  cmd=[str(clang),*map(str,flags),'-O2','-std=c11','-DFULL_TURNIP','-DPLAY_LIBRARY','-DPIPELINE_ID='+str(pipeline),'-I'+str(ROOT/'apps/lib/violet/include'),'-I'+str(vulkan),'-I'+str(play),'-I'+str(generated),*map(str,link),str(source/'main.c'),str(play/'main.c'),str(game),str(ROOT/'tools/vulkan/cross/entry.c'),'-Wl,--build-id=sha1','-Wl,--gc-sections','-Wl,--start-group','-Wl,--whole-archive',str(archive),'-Wl,--no-whole-archive',str(runtime/'libc++.a'),str(runtime/'libc++abi.a'),str(runtime/'libunwind.a'),*map(str,tail),'-lz','-Wl,--end-group','-o',str(binary)]
  subprocess.run(cmd,check=True)
  data=binary.read_bytes();problems=elf_check.problems(elf_check.inspect(data))
  if problems:raise ValueError('Violet loader refused: '+str(problems))
  dist=stage/'bundle';dist.mkdir();(dist/'main').write_bytes(data);(dist/'main').chmod(0o755);bundle=stage/(app_id+'.vbdl');bundle.write_bytes(vbundle.pack_bundle(dist,'main',''))
  record={'ok':True,'experimental':True,'preset':preset,'pipeline':pipeline,'app_id':app_id,'source':str(game),'source_sha256':hashlib.sha256(game.read_bytes()).hexdigest(),'archive_sha256':hashlib.sha256(archive.read_bytes()).hexdigest(),'seconds':round(time.monotonic()-start,4),'bytes':len(data),'path':str(output/bundle.name),'sha256':hashlib.sha256(bundle.read_bytes()).hexdigest(),'renderer':'native Vulkan queue bridge for exact reviewed shader preset','shader_changes_supported':False,'deployed':False}
  result=stage/'result';result.mkdir();shutil.copy2(binary,result/binary.name);shutil.copy2(bundle,result/bundle.name);(result/'build.json').write_text(json.dumps(record,indent=2)+'\n');result.rename(output)
 return record
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('preset');p.add_argument('--output',required=True,type=Path);p.add_argument('--game',type=Path,help='Optional gameplay-only C source; shader preset remains fixed');a=p.parse_args()
 try:print(json.dumps(build(a.preset,a.output,a.game)))
 except (ValueError,OSError,subprocess.CalledProcessError) as e:raise SystemExit(str(e))
