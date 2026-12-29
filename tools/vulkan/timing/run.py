"""Repeat cached-toolchain game build measurements in disposable directories.
Does not overwrite app, template, driver, shader or archive artifacts.
"""
from pathlib import Path
import subprocess as sp,sys,time,json,os,statistics,tempfile,shutil,hashlib
ROOT=Path(__file__).resolve().parents[3];OUT=ROOT/'build/vulkan-timing';OUT.mkdir(exist_ok=True)
LAB=ROOT.parent/'VioletOS-vulkan-lab'
sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
repo_paths.add_tools_path(ROOT)
import build_initfs,vbundle,elf_check
cc,flags,link,tail=build_initfs.c_toolchain('aarch64')
INC=ROOT/'apps/lib/violet/include';PLAY=ROOT/'tools/vulkan/play';PHONE=ROOT/'tools/vulkan/play-phone'
NDK=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/shader-tools/darwin-x86_64'
MVK=LAB/'.tools/MoltenVK/MoltenVK/include'
archive=ROOT/'build/vulkan-play-phone/libturnip-game.a';runtime=ROOT/'build/vulkan-cross/runtime/mbuild/lib'
report={'repeats':3,'scope':'warm cached toolchain and existing Turnip archive; no AI generation, SDK bootstrap, driver rebuild, deployment, app install or user acceptance time','measurements':[]}
def command(cmd,cwd=None,env=None):
 r=sp.run(list(map(str,cmd)),cwd=cwd,env=env,stdout=sp.PIPE,stderr=sp.PIPE,timeout=120)
 if r.returncode:raise RuntimeError(r.stderr.decode(errors='replace')[-2000:])
 return r
def bench(name,fn):
 values=[];detail=None
 for run in range(3):
  with tempfile.TemporaryDirectory(prefix='trial-',dir=OUT) as t:
   start=time.perf_counter();detail=fn(Path(t));elapsed=time.perf_counter()-start
   values.append(elapsed)
 result={'name':name,'seconds':values,'median_seconds':statistics.median(values),'detail':detail}
 report['measurements'].append(result);print(name,values,flush=True)
def package(tmp,binary):
 raw=binary.read_bytes();assert not elf_check.problems(elf_check.inspect(raw))
 d=tmp/'bundle';d.mkdir();(d/'main').write_bytes(raw);(d/'main').chmod(0o755)
 blob=vbundle.pack_bundle(d,'main','');(tmp/'app.vbdl').write_bytes(blob)
 return {'elf_bytes':len(raw),'bundle_bytes':len(blob),'elf_check':'passed'}
def direct(tmp,slug,preset):
 source=PHONE/'main.c';game=LAB/'examples'/slug/'game.c'
 out=tmp/'app'
 command([cc,*flags,'-O2','-std=c11','-DPIPELINE_ID='+str(preset),'-I'+str(INC),*link,source,game,*tail,'-o',out])
 return package(tmp,out)
def shader(tmp,slug):
 for suffix in ('vert','frag'):
  source=LAB/'renderer/fullscreen.vert' if suffix=='vert' else LAB/'examples'/slug/'scene.frag'
  obj=tmp/(suffix+'.spv')
  command([NDK/'glslc','--target-env=vulkan1.3','-O',source,'-o',obj])
  command([NDK/'spirv-val','--target-env','vulkan1.3',obj])
 return {'vertex_bytes':(tmp/'vert.spv').stat().st_size,'fragment_bytes':(tmp/'frag.spv').stat().st_size}
def full(tmp):
 out=tmp/'app';generated=ROOT/'build/vulkan-play'
 command([cc,*flags,'-O2','-std=c11','-DFULL_TURNIP','-DPLAY_LIBRARY','-DPIPELINE_ID=1',
 '-I'+str(INC),'-I'+str(MVK),'-I'+str(PLAY),'-I'+str(generated),*link,PHONE/'main.c',PLAY/'main.c',
 LAB/'examples/neon-run/game.c',ROOT/'tools/vulkan/cross/entry.c','-Wl,--build-id=sha1','-Wl,--gc-sections',
 '-Wl,--start-group','-Wl,--whole-archive',archive,'-Wl,--no-whole-archive',runtime/'libc++.a',
 runtime/'libc++abi.a',runtime/'libunwind.a',*tail,'-lz','-Wl,--end-group','-o',out])
 return package(tmp,out)
def capture(tmp,slug):
 renderer=ROOT/'build/vulkan-play/play-record' if slug=='neon-run' else ROOT/'build/vulkan-multi'/slug/'play-record'
 driver=ROOT/'build/vulkan-template/record.dylib'
 r=command([renderer,'game'],cwd=tmp,env={**os.environ,'VIOLET_VULKAN_LIBRARY':str(driver),'MESA_SHADER_CACHE_DISABLE':'true'})
 assert b'READBACK ' in r.stdout and b'OFFLINE ONLY' in r.stderr
 return {'stage':'Mesa startup, shader compile, pipeline creation, command recording and offline BO capture; no GPU execution'}
for slug,preset in [('neon-run',1),('prism-bounce',2),('moon-lander-vk',3)]:
 bench('small-client-link-package/'+slug,lambda tmp,s=slug,p=preset:direct(tmp,s,p))
 bench('GLSL-to-SPIRV-validation/'+slug,lambda tmp,s=slug:shader(tmp,s))
 bench('Mesa-pipeline-and-offline-capture/'+slug,lambda tmp,s=slug:capture(tmp,s))
bench('full-static-Turnip-link-package/neon-run',full)
# Isolate changed game-code compilation from the stable wrapper and runtime.
with tempfile.TemporaryDirectory(prefix='cached-',dir=OUT) as cached:
 stable=Path(cached)
 command([cc,*flags,'-O2','-std=c11','-I'+str(INC),'-c',PHONE/'main.c','-o',stable/'wrapper.o'])
 def mod(tmp):
  src=tmp/'game.c';text=(LAB/'examples/neon-run/game.c').read_text()
  assert text.count('.24f')==1
  src.write_text(text.replace('.24f','.25f',1))
  command([cc,*flags,'-O2','-std=c11','-c',src,'-o',tmp/'game.o'])
  command([cc,*flags,*link,stable/'wrapper.o',tmp/'game.o',*tail,'-o',tmp/'app'])
  return package(tmp,tmp/'app')
 bench('cached-wrapper-gameplay-tuning-mod/neon-run',mod)
report['comparison']='These commands compile C game state and link or package it. They omit natural-language interpretation and code generation by the normal Mac agent builder. GLSL compilation is measured separately. Mesa capture includes offline file writes and excludes phone command allowlisting review. A custom shader change still requires recapture and validation of the trusted preset.'
(OUT/'results.json').write_text(json.dumps(report,indent=2)+'\n')
