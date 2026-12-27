from pathlib import Path
import subprocess,struct,sys,os,json,time
ROOT=Path(__file__).resolve().parents[3];src=ROOT/'tools/vulkan/probe';out=ROOT/'build/vulkan-probe';out.mkdir(parents=True,exist_ok=True)
lab=ROOT.parent/'VioletOS-vulkan-lab';ndk=Path.home()/'Library/Android/sdk/ndk/28.2.13676358';shader_tools=ndk/'shader-tools/darwin-x86_64';mvk=lab/'.tools/MoltenVK/MoltenVK';include=mvk/'include';lib=mvk/'dynamic/dylib/macOS'
start=time.monotonic();subprocess.run([shader_tools/'glslc','--target-env=vulkan1.0','-O',src/'fill.comp','-o',out/'fill.spv'],check=True);subprocess.run([shader_tools/'spirv-val','--target-env','vulkan1.0',out/'fill.spv'],check=True)
b=(out/'fill.spv').read_bytes();words=struct.unpack('<'+'I'*(len(b)//4),b);(out/'shader.h').write_text('static const uint32_t shader[]={'+','.join(hex(v) for v in words)+'};\n')
subprocess.run(['clang','-O2','-std=c99','-Wall','-Wextra','-I'+str(include),'-I'+str(out),src/'main.c','-o',out/'probe-mac'],check=True)
env=dict(os.environ,VIOLET_VULKAN_LIBRARY=str(lib/'libMoltenVK.dylib'))
r=subprocess.run([out/'probe-mac'],env=env,text=True,capture_output=True);(out/'mac.log').write_text(r.stdout+r.stderr);print(r.stdout,end='');assert r.returncode==0,r.stderr
no_driver=subprocess.run([out/'probe-mac'],env=dict(env,VIOLET_VULKAN_LIBRARY='/nonexistent/violet-native-driver'),text=True,capture_output=True);assert no_driver.returncode==77;print(no_driver.stdout,end='')

# Exercise a Vulkan 1.0 loader without instance-version enumeration.
sp=subprocess
fake=out/'fake-cpu.dylib'
sp.run(['clang','-shared','-O2','-std=c99','-Wall','-Wextra','-Werror','-I'+str(include),
 ROOT/'tools/vulkan/probe/fake_cpu.c','-o',fake],check=True)
cpu=sp.run([out/'probe-mac'],env={**env,'VIOLET_VULKAN_LIBRARY':str(fake)},capture_output=True,text=True,timeout=10)
(out/'cpu-rejected.log').write_text(cpu.stdout+cpu.stderr)
assert cpu.returncode==77 and ('CPU' in cpu.stdout or 'No hardware' in cpu.stdout),(cpu.returncode,cpu.stdout,cpu.stderr)
sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths;repo_paths.add_tools_path(ROOT);import build_initfs,vbundle
cc,flags,link,tail=build_initfs.c_toolchain('aarch64');subprocess.run([str(cc),*map(str,flags),'-O2','-std=c99','-Wall','-Wextra','-I'+str(include),'-I'+str(out),*map(str,link),src/'main.c',*map(str,tail),'-o',out/'probe-phone'],check=True)
dist=out/'bundle';dist.mkdir(exist_ok=True);(dist/'main').write_bytes((out/'probe-phone').read_bytes());(dist/'main').chmod(0o755);(out/'probe.vbdl').write_bytes(vbundle.pack_bundle(dist,'main',''))
record={'mac':'passed hardware compute readback','missing_driver':'exit 77 confirmed on Mac','cpu_driver':'exit 77 with legacy Vulkan 1.0 loader confirmed','phone':'AArch64 cross-compiled; not run','elapsed_seconds':time.monotonic()-start,'phone_bytes':(out/'probe-phone').stat().st_size,'bundle_bytes':(out/'probe.vbdl').stat().st_size};(out/'results.json').write_text(json.dumps(record,indent=2)+'\n');print(json.dumps(record))
