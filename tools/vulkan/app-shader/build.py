"""Compile reviewed local fragment GLSL and capture its trusted AOT command data.
Application gameplay C is read and hashed, never compiled or run on the Mac.
"""
from pathlib import Path
import argparse,hashlib,importlib.util,json,struct,subprocess as sp,sys,time
ROOT=Path(__file__).resolve().parents[3];HERE=Path(__file__).resolve().parent
if str(ROOT/'tools/vulkan') not in sys.path:sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
def module(name,path):
 spec=importlib.util.spec_from_file_location(name,path);m=importlib.util.module_from_spec(spec);spec.loader.exec_module(m);return m
def main():
 parser=argparse.ArgumentParser();parser.add_argument('--source',type=Path,required=True);parser.add_argument('--out',type=Path,required=True)
 args=parser.parse_args();source=args.source.resolve();out=args.out.resolve()
 if out.exists() and any(out.iterdir()):raise SystemExit('Capture output must be fresh and empty')
 if not (source/'game.c').is_file() or not (source/'scene.frag').is_file():raise SystemExit('Expected local game.c and scene.frag')
 out.mkdir(parents=True,exist_ok=True)
 start=time.perf_counter()
 # Snapshot inputs before any compiler work. Capture does not modify source.
 snapshots={f:(source/f).read_bytes() for f in ('game.c','scene.frag')}
 (out/'scene.frag').write_bytes(snapshots['scene.frag'])
 author=module('aot_author',HERE.parent/'custom/author.py')
 binary,validation=author.validate(out/'scene.frag',out/'shader-review')
 (out/'scene.frag.spv').write_bytes(binary.read_bytes())
 ndk=repo_paths.shader_tools_dir(ROOT)
 play=HERE.parent/'play'
 sp.run([ndk/'glslc','--target-env=vulkan1.3','-O',play/'scene.vert','-o',out/'scene.vert.spv'],check=True)
 sp.run([ndk/'spirv-val','--target-env','vulkan1.3',out/'scene.vert.spv'],check=True)
 header='';sizes={};hashes={}
 for suffix,label in [('vert','vertex'),('frag','fragment')]:
  raw=(out/f'scene.{suffix}.spv').read_bytes();sizes[label]=len(raw);hashes[label]=hashlib.sha256(raw).hexdigest()
  header+='static const uint32_t '+label+'_shader[]={'+','.join(hex(v[0]) for v in struct.iter_unpack('<I',raw))+'};\n'
 (out/'shaders.h').write_text(header)
 capture=module('app_capture',HERE.parent/'template/capture.py')
 turnip=repo_paths.turnip_modern_dir(ROOT)
 if not (turnip/'mesa-26.3.3/src/freedreno/vulkan/tu_knl_offline.cc').is_file() or not (turnip/'mbuild/src/freedreno/vulkan/libvulkan_freedreno.dylib').is_file():
  raise SystemExit(f'Offline Turnip build missing at {turnip} (build via tools/vulkan/turnip-modern/README.md or set VIOLET_TURNIP_MODERN_DIR)')
 original=capture.record.instrument
 def instrument_sizes(native,mesa,dest):
  prefix=capture.record.HERE/'record.cc'
  text='#include "tu_shader.h"\n#include "ir3/ir3_shader.h"\n'+prefix.read_text()
  needle='   auto &cs = cmd->cs;';assert text.count(needle)==1
  text=text.replace(needle,'''   for(unsigned stage=0;stage<MESA_SHADER_STAGES;stage++) {
      auto shader=cmd->state.shaders[stage];
      if(shader && shader->variant)printf("SHADER %u %u\\n",stage,shader->variant->info.sizedwords*4);
   }
'''+needle);prefix.write_text(text)
  return original(native,mesa,dest)
 capture.record.instrument=instrument_sizes
 exe=out/'play-record'
 sp.run(['clang','-O2','-std=c99','-Wall','-Wextra','-Werror','-DVIOLET_OFFLINE_RECORD',
  '-I'+str(repo_paths.vulkan_include_dir(ROOT)),'-I'+str(out),play/'main.c',HERE/'capture_game.c','-o',exe],check=True)
 recorder=out/'recorder';recorder.mkdir();dylib=capture.instrument(recorder)
 modes=('zero','sentinel','game');images=[capture.capture(exe,dylib,out,m) for m in modes]
 pushes={mode:image['push_hex'] for mode,image in zip(modes,images)}
 patches=capture.identify(*(out/m for m in modes),images,pushes)
 memory=capture.blocks(out/'zero',images[0])
 sparse=b''.join(struct.pack('<II',pa+n*4,w) for pa,data in memory.items() for n,(w,) in enumerate(struct.iter_unpack('<I',data)) if w)
 (out/'game.fixed').write_bytes(sparse)
 for mode in modes:
  reproduced={pa:bytearray(data) for pa,data in memory.items()}
  for patch in patches:reproduced[patch['buffer']][patch['byte_offset']:patch['byte_offset']+64]=bytes.fromhex(pushes[mode])
  assert all(bytes(data)==(out/mode/f'{pa:x}.bin').read_bytes() for pa,data in reproduced.items())
 meta={'game':source.name,'width':192,'height':384,'format':'RGBA8','row_pitch':768,'hardware_replay':False,
 'buffers':images[0]['buffers'],'commands':images[0]['commands'],'pushes':patches,
 'push_packet_prefix':[0x70b60013,0x04384000,0,0],'readback':dict(images[0]['readback'],row_pitch=768),
 'fixture_sha256':hashlib.sha256(sparse).hexdigest(),'fixture_bytes':len(sparse),'push_payloads':pushes,
 'spirv_bytes':sizes,'spirv_sha256':hashes,'reproduced_captures':3,
 'capture_input_kind':'trusted fixed capture_game.c; application C never executed on host',
 'source_sha256':{f:hashlib.sha256(snapshots[f]).hexdigest() for f in ('game.c','scene.frag')},
 'a610_shader_bytes':{line.split()[1]:int(line.split()[2]) for line in (out/'zero/resources.txt').read_text().splitlines() if line.startswith('SHADER ')},
 'build_and_capture_seconds':time.perf_counter()-start,'validation':validation}
 (out/'game.json').write_text(json.dumps(meta,indent=2)+'\n')
 print(json.dumps({'capture':str(out),'fixed_bytes':len(sparse),'sha256':meta['fixture_sha256'],'shaders':meta['a610_shader_bytes']}))
if __name__=='__main__':main()
