"""Build small GPU-only fixed preset clients from the shared phone wrapper.
No device or remote operations. Generated source lives only in build/.
"""
from pathlib import Path
import subprocess as sp,sys,json,time,hashlib
ROOT=Path(__file__).resolve().parents[3]
out=ROOT/'build/vulkan-multi-clients';out.mkdir(exist_ok=True)
lab=ROOT.parent/'VioletOS-vulkan-lab'
sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
repo_paths.add_tools_path(ROOT)
import build_initfs,vbundle,elf_check
cc,flags,link,tail=build_initfs.c_toolchain('aarch64')
include=ROOT/'apps/lib/violet/include'
template=ROOT/'tools/vulkan/play-phone/main.c'
original=template.read_bytes()
assert original.count(b'.pipeline=1,')==1,'shared wrapper pipeline initialization changed'
results=[]
for slug,preset,appid,title in [('prism-bounce',2,'vkg-prism','Prism Bounce GPU'),('moon-lander-vk',3,'vkg-lander','Moon Lander GPU')]:
 start=time.perf_counter();d=out/slug;d.mkdir(exist_ok=True)
 game=lab/'examples'/slug/'game.c'
 source=original.replace(b'.pipeline=1,',f'.pipeline={preset},'.encode())
 source=source.replace(b'neon gpu',appid.encode())
 generated=d/'main.c';generated.write_bytes(source)
 cmd=[str(cc),*map(str,flags),'-O2','-std=c11','-I'+str(include),*map(str,link),generated,game,*map(str,tail),'-o',d/'main']
 sp.run(cmd,check=True)
 data=(d/'main').read_bytes();problems=elf_check.problems(elf_check.inspect(data));assert not problems,problems
 bundle=d/'bundle';bundle.mkdir(exist_ok=True)
 (bundle/'main').write_bytes(data);(bundle/'main').chmod(0o755)
 artifact=d/(appid+'.vbdl');artifact.write_bytes(vbundle.pack_bundle(bundle,'main',''))
 inspect=sp.run([sys.executable,repo_paths.tool_script('vbundle.py',ROOT),'--inspect',artifact],capture_output=True,text=True)
 (d/'inspection.log').write_text(inspect.stdout+inspect.stderr)
 assert inspect.returncode==0 and '0 bad' in inspect.stdout,(inspect.stdout,inspect.stderr)
 # Host wrapper must fail before submitting when no Violet device exists.
 sp.run(['clang','-O2','-std=c11','-Wall','-Wextra','-I'+str(include),generated,game,'-o',d/'host'],check=True)
 no_device=sp.run([d/'host'],capture_output=True,timeout=10);assert no_device.returncode==2
 sp.run([d/'host','--test-error-ppm',d/'unsupported.ppm'],check=True,timeout=10)
 raw=(d/'unsupported.ppm').read_bytes().split(b'\n',3)[3]
 assert len(raw)==720*1600*3 and raw.count(bytes.fromhex('f5f3ef'))>100
 result={'slug':slug,'preset':preset,'appid':appid,'title':title,'artifact':str(artifact),'binary_bytes':len(data),
   'bundle_bytes':artifact.stat().st_size,'build_seconds':time.perf_counter()-start,
   'template_sha256':hashlib.sha256(original).hexdigest(),'game_sha256':hashlib.sha256(game.read_bytes()).hexdigest(),
   'host_no_device_exit':no_device.returncode,'error_image':'passed','loader_check':'passed','phone_executed':False,
   'gpu_renderer':'fixed trusted service preset; no CPU shader fallback'}
 (d/'results.json').write_text(json.dumps(result,indent=2));results.append(result)
assert template.read_bytes()==original,'shared wrapper changed during build'
(out/'results.json').write_text(json.dumps(results,indent=2))
print(json.dumps(results,indent=2))
