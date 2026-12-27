"""Capture fixed Prism Bounce/Moon Lander templates with the Neon layout."""
import hashlib
import importlib.util
import json
from pathlib import Path
import struct
import subprocess
import time

ROOT=Path(__file__).resolve().parents[3]
OUT=ROOT/'build/vulkan-sunset'
LAB=ROOT.parent/'VioletOS-vulkan-lab'
PLAY=ROOT/'tools/vulkan/play'
NDK=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/shader-tools/darwin-x86_64'
spec=importlib.util.spec_from_file_location('capture',ROOT/'tools/vulkan/template/capture.py')
capture=importlib.util.module_from_spec(spec);spec.loader.exec_module(capture)
original_instrument=capture.record.instrument
def shader_sizes(native,mesa,out):
    prefix=capture.record.HERE/'record.cc'
    text=prefix.read_text()
    text='#include "tu_shader.h"\n#include "ir3/ir3_shader.h"\n'+text
    needle='   auto &cs = cmd->cs;'
    assert text.count(needle)==1
    text=text.replace(needle,'''   for(unsigned stage=0;stage<MESA_SHADER_STAGES;stage++) {
      auto shader=cmd->state.shaders[stage];
      if(shader && shader->variant)printf("SHADER %u %u\\n",stage,shader->variant->info.sizedwords*4);
   }
'''+needle)
    prefix.write_text(text)
    return original_instrument(native,mesa,out)
capture.record.instrument=shader_sizes


def compile_renderer(name,out):
    header='';sizes={};shader_hashes={}
    for stage,label,source in [('vert','vertex',PLAY/'scene.vert'),('frag','fragment',ROOT/'tools/vulkan/sunset/scene.frag')]:
        spv=out/f'scene.{stage}.spv'
        subprocess.run([NDK/'glslc','--target-env=vulkan1.3','-O',source,'-o',spv],check=True)
        subprocess.run([NDK/'spirv-val','--target-env','vulkan1.3',spv],check=True)
        b=spv.read_bytes();sizes[label]=len(b);shader_hashes[label]=hashlib.sha256(b).hexdigest()
        header+='static const uint32_t '+label+'_shader[]={'+','.join(hex(v[0]) for v in struct.iter_unpack('<I',b))+'};\n'
    (out/'shaders.h').write_text(header)
    exe=out/'play-record'
    subprocess.run(['clang','-O2','-std=c99','-Wall','-Wextra','-Werror','-DVIOLET_OFFLINE_RECORD','-I'+str(ROOT/'build/turnip-modern/mesa-26.3.3/include'),'-I'+str(out),PLAY/'main.c',LAB/'examples/prism-bounce/game.c','-o',exe],check=True)
    return exe,sizes,shader_hashes

def main():
    OUT.mkdir(exist_ok=True)
    shared=OUT/'recorder';shared.mkdir(exist_ok=True)
    dylib=capture.instrument(shared)
    summary={}
    for name in ('sunset-prism',):
        out=OUT/name;out.mkdir(exist_ok=True);start=time.monotonic()
        exe,sizes,hashes=compile_renderer(name,out)
        modes=('zero','sentinel','game')
        images=[capture.capture(exe,dylib,out,mode) for mode in modes]
        pushes={mode:image['push_hex'] for mode,image in zip(modes,images)}
        patches=capture.identify(*(out/mode for mode in modes),images,pushes)
        memory=capture.blocks(out/'zero',images[0])
        sparse=b''.join(struct.pack('<II',pa+n*4,w) for pa,data in memory.items() for n,(w,) in enumerate(struct.iter_unpack('<I',data)) if w)
        (out/'game.fixed').write_bytes(sparse)
        meta={'game':name,'width':192,'height':384,'format':'RGBA8','row_pitch':768,'hardware_replay':False,'buffers':images[0]['buffers'],'commands':images[0]['commands'],'pushes':patches,'push_packet_prefix':[0x70b60013,0x04384000,0,0],'readback':dict(images[0]['readback'],row_pitch=768),'fixture_sha256':hashlib.sha256(sparse).hexdigest(),'fixture_bytes':len(sparse),'push_payloads':pushes,'spirv_bytes':sizes,'spirv_sha256':hashes,'build_and_capture_seconds':round(time.monotonic()-start,3),'renderer_sha256':hashlib.sha256(exe.read_bytes()).hexdigest(),'source_sha256':{str(p.relative_to(ROOT.parent)):hashlib.sha256(p.read_bytes()).hexdigest() for p in [PLAY/'main.c',PLAY/'scene.vert',ROOT/'tools/vulkan/sunset/scene.frag',LAB/'examples/prism-bounce/game.c']}}
        for mode in modes:
            reproduced={pa:bytearray(data) for pa,data in memory.items()}
            for patch in patches:reproduced[patch['buffer']][patch['byte_offset']:patch['byte_offset']+64]=bytes.fromhex(pushes[mode])
            assert all(bytes(data)==(out/mode/f'{pa:x}.bin').read_bytes() for pa,data in reproduced.items())
        meta['reproduced_captures']=3
        meta['a610_shader_bytes']={line.split()[1]:int(line.split()[2]) for line in (out/'zero/resources.txt').read_text().splitlines() if line.startswith('SHADER ')}
        (out/'game.json').write_text(json.dumps(meta,indent=2)+'\n');summary[name]=meta
        print(name,len(sparse),meta['fixture_sha256'],'IB',meta['commands'],'pushes',patches,'readback',meta['readback'],flush=True)
    (OUT/'results.json').write_text(json.dumps(summary,indent=2)+'\n')

if __name__=='__main__':main()
