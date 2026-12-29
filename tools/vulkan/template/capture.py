"""Record one pinned Vulkan game and identify bounded push-constant patches."""
import argparse
import hashlib
import importlib.util
import json
import os
import re
from pathlib import Path
import struct
import subprocess
import sys

HERE=Path(__file__).resolve().parent
ROOT=HERE.parents[2]
if str(ROOT/'tools/vulkan') not in sys.path:
    sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
RECORD=HERE.parent/'record'
spec=importlib.util.spec_from_file_location('violet_record',RECORD/'run.py')
record=importlib.util.module_from_spec(spec)
spec.loader.exec_module(record)

def instrument(out):
    # Extend a private recorder copy. The existing recorder and Mesa builds
    # remain unchanged. The imported instrument function relinks privately.
    source=(RECORD/'record.cc').read_text()
    assert source.count('0xf4000000')==1
    source=source.replace('0xf4000000','0xf3000000')
    source+='''\n#include "tu_buffer.h"
extern "C" __attribute__((visibility("default"))) int record_readback(VkBuffer);
extern "C" __attribute__((visibility("default"))) int record_readback(VkBuffer handle) {
 auto b=(tu_buffer*)handle;
 if(!b || !b->bo || b->vk.size!=192*384*4) return 12;
 bool found=false;
 for(unsigned i=0;i<count;i++)if(objects[i].bo==b->bo)found=true;
 if(!found || b->vk.device_address<b->bo->iova || b->vk.device_address+b->vk.size>b->bo->iova+b->bo->size)return 13;
 printf("READBACK %llx %llu\\n",(unsigned long long)b->vk.device_address,(unsigned long long)b->vk.size);
 return 0;
}
'''
    private=out/'instrument';private.mkdir(parents=True,exist_ok=True)
    (private/'record.cc').write_text(source)
    record.HERE=private
    native=repo_paths.turnip_modern_dir(ROOT)
    return record.instrument(native,native/'mesa-26.3.3',out)

def capture(renderer,dylib,out,mode):
    dest=out/mode;dest.mkdir(exist_ok=True)
    env=dict(os.environ,VIOLET_VULKAN_LIBRARY=str(dylib),MESA_SHADER_CACHE_DISABLE='true')
    for k in ('TU_DEBUG','MESA_VK_VERSION_OVERRIDE','MESA_VK_DEVICE_SELECT'):env.pop(k,None)
    run=subprocess.run([str(renderer),mode],cwd=dest,env=env,capture_output=True,text=True,timeout=60)
    (dest/'resources.txt').write_text(run.stdout)
    (dest/'stderr.txt').write_text(run.stderr)
    if run.returncode:raise ValueError(f'{mode}: renderer exited {run.returncode}: {run.stderr[-500:]}')
    image=record.inspect(dest,run.stdout)
    for pa,b in image['buffers'].items():
        limit=(0xf1100000,0xf1200000) if b['name']=='pipeline_suballoc' else (0xf2c00000,0xf3000000)
        if not limit[0]<=pa<pa+((b['size']+4095)&~4095)<=limit[1]:raise ValueError('outside template reservation')
    readbacks=[s.split() for s in run.stdout.splitlines() if s.startswith('READBACK ')]
    if len(readbacks)!=1:raise ValueError('one explicit readback buffer required')
    rb=int(readbacks[0][1],16);size=int(readbacks[0][2]);hits=[(pa,b) for pa,b in image['buffers'].items() if pa<=rb and rb+size<=pa+b['size']]
    if len(hits)!=1 or size!=192*384*4:raise ValueError('invalid readback range')
    push=re.findall(r'PUSH_HEX64=([0-9a-fA-F]{128})',run.stderr)
    if len(push)!=1:raise ValueError('one exact 64-byte push payload required')
    image['push_hex']=push[0].lower()
    image['readback']={'base':rb,'bytes':size,'buffer':hits[0][0],'offset':rb-hits[0][0]}
    return image

def blocks(directory,image):
    return {pa:(directory/f'{pa:x}.bin').read_bytes() for pa in image['buffers']}

def identify(zero,sentinel,game,images,pushes):
    z,s,g=[blocks(p,i) for p,i in zip((zero,sentinel,game),images)]
    shape=lambda i:([(p,b['size'],b['flags'],b['name']) for p,b in i['buffers'].items()],i['commands'],i['readback'])
    if not shape(images[0])==shape(images[1])==shape(images[2]):raise ValueError('allocation/command/readback shape changed')
    needle=bytes.fromhex(pushes['sentinel']);expected=bytes.fromhex(pushes['game']);empty=bytes.fromhex(pushes['zero'])
    if len(needle)!=64 or len(expected)!=64 or empty!=bytes(64):raise ValueError('require 64-byte pushes')
    if len(set(struct.unpack('<16I',needle)))!=16:raise ValueError('sentinel must identify each push dword uniquely')
    patches=[]
    for pa,data in s.items():
        start=0
        while (pos:=data.find(needle,start))!=-1:
            if pos%4 or not 0xf2c00000<=pa+pos<pa+pos+64<=0xf3000000:raise ValueError('push outside aligned data range')
            if images[0]['buffers'][pa]['name'] != 'draw sub cs' or pos<16 or struct.unpack_from('<4I',data,pos-16)!=(0x70b60013,0x04384000,0,0):raise ValueError('push is not the reviewed immediate CP_LOAD_STATE6 constants packet')
            if z[pa][pos:pos+64]!=empty or g[pa][pos:pos+64]!=expected:raise ValueError('push does not track all three payloads')
            patches.append({'buffer':pa,'byte_offset':pos,'dword_offset':pos//4,'address':pa+pos,'words':16});start=pos+64
    if len(patches)!=1:raise ValueError('expected exactly one reviewed constants packet')
    for pa,data in z.items():
        for other,payload in ((s,needle),(g,expected)):
            patched=bytearray(data)
            for p in patches:
                if p['buffer']==pa:patched[p['byte_offset']:p['byte_offset']+64]=payload
            if bytes(patched)!=other[pa]:raise ValueError(f'non-push changes at {pa:x}')
    return patches

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('--renderer',type=Path,required=True);p.add_argument('--pushes',type=Path);p.add_argument('--out',type=Path,default=ROOT/'build/vulkan-template');a=p.parse_args();out=a.out.resolve();out.mkdir(parents=True,exist_ok=True)
    dylib=instrument(out);images=[capture(a.renderer.resolve(),dylib,out,m) for m in ('zero','sentinel','game')];pushes=json.loads(a.pushes.read_text()) if a.pushes else {m:i['push_hex'] for m,i in zip(('zero','sentinel','game'),images)};patches=identify(out/'zero',out/'sentinel',out/'game',images,pushes)
    data=blocks(out/'zero',images[0]);sparse=b''.join(struct.pack('<II',pa+i*4,w) for pa,b in data.items() for i,(w,) in enumerate(struct.iter_unpack('<I',b)) if w)
    (out/'neon.fixed').write_bytes(sparse)
    meta={'kind':'fixed trusted Neon Run command template; not arbitrary Vulkan submission','clear_ranges':[{'base':pa,'bytes':(b['size']+4095)&~4095} for pa,b in images[0]['buffers'].items()],'push_packet_prefix':[0x70b60013,0x04384000,0,0],'width':192,'height':384,'format':'RGBA8','rendered':False,'buffers':images[0]['buffers'],'commands':images[0]['commands'],'readback':dict(images[0]['readback'],row_pitch=192*4),'pushes':patches,'fixture_sha256':hashlib.sha256(sparse).hexdigest(),'fixture_bytes':len(sparse),'renderer_sha256':hashlib.sha256(a.renderer.read_bytes()).hexdigest(),'push_payloads':pushes}
    (out/'neon.json').write_text(json.dumps(meta,indent=2)+'\n');print(json.dumps(meta,indent=2))
