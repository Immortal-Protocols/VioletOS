from pathlib import Path
import subprocess as sp,struct,os,json,re,sys
ROOT=Path(__file__).resolve().parents[3];src=ROOT/'tools/vulkan/play';out=ROOT/'build/vulkan-play';out.mkdir(parents=True,exist_ok=True)
if str(ROOT/'tools/vulkan') not in sys.path:sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
st=repo_paths.shader_tools_dir(ROOT);vk_inc=repo_paths.vulkan_include_dir(ROOT);mvk_lib=repo_paths.moltenvk_dylib(ROOT)
header=''
for suffix,name in [('vert','vertex'),('frag','fragment')]:
 binary=out/('scene.'+suffix+'.spv')
 sp.run([st/'glslc','--target-env=vulkan1.3','-O',src/('scene.'+suffix),'-o',binary],check=True)
 sp.run([st/'spirv-val','--target-env','vulkan1.3',binary],check=True)
 raw=binary.read_bytes();words=struct.unpack('<'+'I'*(len(raw)//4),raw)
 header+='static const uint32_t '+name+'_shader[]={'+','.join(hex(w) for w in words)+'};\n'
(out/'shaders.h').write_text(header)
flags=['clang','-O2','-std=c99','-Wall','-Wextra','-Werror','-I'+str(vk_inc),'-I'+str(out)]
for name,extra in [('play-mac',[]),('play-record',['-DVIOLET_OFFLINE_RECORD'])]:
 sp.run(flags+extra+[src/'main.c',src/'game.c','-o',out/name],check=True)
env={**os.environ,'VIOLET_VULKAN_LIBRARY':str(mvk_lib),'MVK_CONFIG_LOG_LEVEL':'1','PLAY_RGBA':str(out/'start.rgba')}
r=sp.run([out/'play-mac','game'],env=env,capture_output=True,text=True,timeout=15)
(out/'mac.log').write_text(r.stdout+r.stderr);assert r.returncode==0,(r.stdout,r.stderr)
print(r.stdout)

push_hex=re.search(r'PUSH_HEX64=([0-9a-f]{128})',r.stderr).group(1)
pushes={'zero':bytes(64).hex(),'sentinel':struct.pack('<16f',*range(1001,1017)).hex(),'game':push_hex}
(out/'pushes.json').write_text(json.dumps(pushes,indent=2))
for mode,h in pushes.items():(out/(mode+'.push')).write_bytes(bytes.fromhex(h))
