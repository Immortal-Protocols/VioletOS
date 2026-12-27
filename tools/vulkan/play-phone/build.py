from pathlib import Path
import subprocess,sys,json,time
from config import selection
slug,pipeline,small,full_id,out,capture,generated=selection()
ROOT=Path(__file__).resolve().parents[3];out.mkdir(parents=True,exist_ok=True);source=ROOT/'tools/vulkan/play-phone';lab=ROOT.parent/'VioletOS-vulkan-lab';sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths;repo_paths.add_tools_path(ROOT);import build_initfs,vbundle,elf_check
start=time.monotonic();clang,flags,link,tail=build_initfs.c_toolchain('aarch64');include=ROOT/'apps/lib/violet/include';game=lab/'examples'/slug/'game.c'
subprocess.run([str(clang),*map(str,flags),'-O2','-std=c11','-DPIPELINE_ID='+str(pipeline),'-I'+str(include),*map(str,link),str(source/'main.c'),str(game),*map(str,tail),'-o',str(out/small)],check=True)
b=(out/small).read_bytes();assert not elf_check.problems(elf_check.inspect(b));dist=out/'bundle';dist.mkdir(exist_ok=True);(dist/'main').write_bytes(b);(dist/'main').chmod(0o755);(out/(small+'.vbdl')).write_bytes(vbundle.pack_bundle(dist,'main',''))
subprocess.run(['clang','-O2','-std=c11','-Wall','-Wextra','-I'+str(include),str(source/'main.c'),str(game),'-o',str(out/'host-test')],check=True)
subprocess.run([out/'host-test','--test-error-ppm',out/'unavailable.ppm'],check=True)
r=subprocess.run([out/'host-test'],capture_output=True);assert r.returncode==2,'No-device host must exit before attempting shader submission'
pixels=(out/'unavailable.ppm').read_bytes().split(b'\n',3)[3];assert len(pixels)==720*1600*3;assert pixels[720*3*72:720*3*73].count(bytes.fromhex('111421'))==720;assert pixels.count(bytes.fromhex('f5f3ef'))>100
record={'app_id':small,'binary_bytes':len(b),'bundle_bytes':(out/(small+'.vbdl')).stat().st_size,'seconds':time.monotonic()-start,'host_no_device_exit':r.returncode,'error_image':'passed','shader_renderer':'hardware-only fixed verified service shader','phone_executed':False};(out/'results.json').write_text(json.dumps(record,indent=2)+'\n');print(json.dumps(record))
# The optional full Turnip path records a real Vulkan draw every frame, then
# uses the fixed trusted developer ioctl to execute the exact preset shader.
# The current offline KNL cannot perform vkQueueSubmit on the handset.
play=ROOT/'tools/vulkan/play';cross=ROOT/'build/vulkan-cross';runtime=cross/'runtime/mbuild/lib';archive=out/'libturnip-game.a';vulkan=repo_paths.vulkan_include_dir(ROOT)
if '--full-turnip' in sys.argv:
 subprocess.run([sys.executable,str(source/'build_hook.py'),'--game',slug],check=True)
 if not (generated/'shaders.h').is_file():raise SystemExit('Run tools/vulkan/play/build.py first to generate verified shaders')
 subprocess.run([str(clang),*map(str,flags),'-O2','-std=c11','-DFULL_TURNIP','-DPLAY_LIBRARY','-DPIPELINE_ID='+str(pipeline),'-I'+str(include),'-I'+str(vulkan),'-I'+str(play),'-I'+str(generated),*map(str,link),str(source/'main.c'),str(play/'main.c'),str(game),str(ROOT/'tools/vulkan/cross/entry.c'),'-Wl,--build-id=sha1','-Wl,--gc-sections','-Wl,--start-group','-Wl,--whole-archive',str(archive),'-Wl,--no-whole-archive',str(runtime/'libc++.a'),str(runtime/'libc++abi.a'),str(runtime/'libunwind.a'),*map(str,tail),'-lz','-Wl,--end-group','-o',str(out/full_id)],check=True)
 data=(out/full_id).read_bytes();assert not elf_check.problems(elf_check.inspect(data));full=out/'full-bundle';full.mkdir(exist_ok=True);(full/'main').write_bytes(data);(full/'main').chmod(0o755);(out/(full_id+'.vbdl')).write_bytes(vbundle.pack_bundle(full,'main',''))
 print(json.dumps({'full_turnip_bytes':len(data),'bundle_bytes':(out/(full_id+'.vbdl')).stat().st_size,'phone_executed':False,'submission':'real vkQueueSubmit; exact recorded preset validation and extracted push64 to fixed hardware service ioctl; general Vulkan unsupported'}))
