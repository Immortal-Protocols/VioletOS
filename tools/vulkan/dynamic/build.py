"""Build and execute a real Vulkan triangle qualification test, without deployment."""
from pathlib import Path
import subprocess as sp,struct,sys,os,json,time
ROOT=Path(__file__).resolve().parents[3]
src=ROOT/'tools/vulkan/dynamic';out=ROOT/'build/vulkan-dynamic';out.mkdir(parents=True,exist_ok=True)
lab=ROOT.parent/'VioletOS-vulkan-lab'
ndk=Path.home()/'Library/Android/sdk/ndk/28.2.13676358'
st=ndk/'shader-tools/darwin-x86_64';mvk=lab/'.tools/MoltenVK/MoltenVK'
start=time.monotonic();header=''
for kind in ('vert','frag'):
    binary=out/f'triangle.{kind}.spv'
    sp.run([st/'glslc','--target-env=vulkan1.3','-O',src/f'triangle.{kind}','-o',binary],check=True)
    sp.run([st/'spirv-val','--target-env','vulkan1.3',binary],check=True)
    raw=binary.read_bytes();words=struct.unpack('<'+'I'*(len(raw)//4),raw)
    name='vertex' if kind=='vert' else 'fragment'
    header+='static const uint32_t '+name+'_shader[]={'+','.join(hex(w) for w in words)+'};\n'
(out/'shaders.h').write_text(header)
sp.run(['clang','-O2','-std=c99','-Wall','-Wextra','-Werror','-I'+str(mvk/'include'),'-I'+str(out),src/'main.c','-o',out/'triangle-mac'],check=True)
env={**os.environ,'VIOLET_VULKAN_LIBRARY':str(mvk/'dynamic/dylib/macOS/libMoltenVK.dylib'),'MVK_CONFIG_LOG_LEVEL':'1'}
results=[]
for run in range(6):
    p=sp.run([out/'triangle-mac'],env=env,capture_output=True,text=True,timeout=15)
    (out/f'mac-{run}.log').write_text(p.stdout+p.stderr)
    assert p.returncode in (0,77),(p.stdout,p.stderr)
    results.append({'run':run,'returncode':p.returncode})
missing=sp.run([out/'triangle-mac'],env={**env,'VIOLET_VULKAN_LIBRARY':'/nonexistent/violet-native-driver'},capture_output=True,text=True,timeout=10)
assert missing.returncode==77
(out/'missing.log').write_text(missing.stdout+missing.stderr)

# Exercise a Vulkan 1.0 loader without instance-version enumeration.
fake=out/'fake-cpu.dylib'
sp.run(['clang','-shared','-O2','-std=c99','-Wall','-Wextra','-Werror','-I'+str(mvk/'include'),
 ROOT/'tools/vulkan/probe/fake_cpu.c','-o',fake],check=True)
cpu=sp.run([out/'triangle-mac'],env={**env,'VIOLET_VULKAN_LIBRARY':str(fake)},capture_output=True,text=True,timeout=10)
(out/'cpu-rejected.log').write_text(cpu.stdout+cpu.stderr)
assert cpu.returncode==77,(cpu.returncode,cpu.stdout,cpu.stderr)

# Explicitly exercise all three rejection gates using a controlled test fixture.
fixture=out/'fake-gates.dylib'
sp.run(['clang','-shared','-O2','-Wall','-Wextra','-Werror','-I'+str(mvk/'include'),src/'fake_loader.c','-o',fixture],check=True)
for case in ('lower','cpu','no-feature'):
    result=sp.run([out/'triangle-mac'],env={**env,'VIOLET_VULKAN_LIBRARY':str(fixture),'FAKE_VK_CASE':case},capture_output=True,text=True,timeout=10)
    (out/(case+'.log')).write_text(result.stdout+result.stderr)
    assert result.returncode==77,(case,result.returncode,result.stdout,result.stderr)
sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
repo_paths.add_tools_path(ROOT)
import build_initfs,vbundle
cc,flags,link,tail=build_initfs.c_toolchain('aarch64')
sp.run([str(cc),*map(str,flags),'-O2','-std=c99','-Wall','-Wextra','-I'+str(mvk/'include'),'-I'+str(out),
    *map(str,link),src/'main.c',*map(str,tail),'-o',out/'triangle-phone'],check=True)
bundle=out/'bundle';bundle.mkdir(exist_ok=True)
(bundle/'main').write_bytes((out/'triangle-phone').read_bytes());(bundle/'main').chmod(0o755)
(out/'triangle.vbdl').write_bytes(vbundle.pack_bundle(bundle,'main',''))
record={'mac_hardware_triangle':'unsupported' if all(r['returncode']==77 for r in results) else 'passed','samples_per_run':5,'runs':results,
 'missing_driver_exit':missing.returncode,'cpu_driver':'exit 77 with Vulkan 1.3 CPU confirmed','lower_device':'exit 77 with reported API 1.0 confirmed','missing_feature':'exit 77 confirmed','phone':'AArch64 static executable built, not run',
 'phone_bytes':(out/'triangle-phone').stat().st_size,'bundle_bytes':(out/'triangle.vbdl').stat().st_size,
 'elapsed_seconds':time.monotonic()-start}
(out/'results.json').write_text(json.dumps(record,indent=2)+'\n')
print(json.dumps(record))

if len(sys.argv)>1:
    assert len(sys.argv)==3 and sys.argv[1]=='--record-driver','Use --record-driver PATH'
    driver=Path(sys.argv[2]).resolve()
    sp.run(['clang','-DVIOLET_OFFLINE_RECORD','-O2','-std=c99','-Wall','-Wextra','-I'+str(mvk/'include'),'-I'+str(out),src/'main.c','-o',out/'record'],check=True)
    r=sp.run([out/'record'],env={**env,'VIOLET_VULKAN_LIBRARY':str(driver)},capture_output=True,text=True,timeout=20)
    (out/'record.log').write_text(r.stdout+r.stderr)
    record_mode={'kind':'offline command generation only, no hardware submission or pixel verification','driver':str(driver),'returncode':r.returncode,'stdout':r.stdout,'stderr':r.stderr}
    (out/'offline.json').write_text(json.dumps(record_mode,indent=2))
    assert r.returncode in (0,77),record_mode
    print(json.dumps(record_mode))
