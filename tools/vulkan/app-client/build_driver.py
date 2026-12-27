from pathlib import Path
import json,struct,subprocess,shlex,shutil,hashlib,sys
import argparse
p=argparse.ArgumentParser();p.add_argument('--capture',type=Path,required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args()
out=a.out.resolve();capture=a.capture.resolve();generated=capture;slug='app';pipeline=5
ROOT=Path(__file__).resolve().parents[3];src=ROOT/'tools/vulkan/app-client'
if str(ROOT/'tools/vulkan') not in sys.path:sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
cross_dir=repo_paths.vulkan_cross_dir(ROOT);modern=cross_dir/'modern/mbuild';source=repo_paths.turnip_modern_dir(ROOT)/'mesa-26.3.3';meta=json.loads((capture/'game.json').read_text());fixture=(capture/'game.fixed').read_bytes();pairs=sorted(struct.iter_unpack('<II',fixture));descs=[];values=[]
assert hashlib.sha256(fixture).hexdigest()==meta['fixture_sha256']
assert meta['width']==192 and meta['height']==384 and len(meta['pushes'])==1 and meta['pushes'][0]['words']==16 and len(meta['commands'])==1
assert meta['push_packet_prefix']==[0x70b60013,0x04384000,0,0]
for base,b in meta['buffers'].items():
 base=int(base);first=len(values);values.extend((a,v) for a,v in pairs if base<=a<base+b['size']);descs.append((base,b['size'],b['flags'],b['name'],first,len(values)))
out.mkdir(parents=True,exist_ok=True)
h='static const unsigned expected_pipeline='+str(pipeline)+';\nstruct ExpectedValue{uint64_t address;uint32_t value;};\nstatic const ExpectedValue expected_values[]={'+','.join('{%dull,%du}'%p for p in values)+'};\n'
h+='struct ExpectedBO{uint64_t base;uint32_t bytes,flags;const char*name;unsigned first,last;};\nstatic const ExpectedBO expected_bos[]={'+','.join('{%dull,%du,%du,%s,%du,%du}'%(a,b,c,json.dumps(d),e,f) for a,b,c,d,e,f in descs)+'};\n'
h+='static const uint64_t expected_push=%dull, expected_ib=%dull;\nstatic const unsigned expected_ib_offset=%d,expected_ib_bytes=%d;\n'%(meta['pushes'][0]['address'],meta['commands'][0]['base'],meta['commands'][0]['offset'],meta['commands'][0]['bytes']);(out/'expected.h').write_text(h)
s=(source/'src/freedreno/vulkan/tu_knl_offline.cc').read_text();s='#include '+json.dumps(str(src/'queue_hook.cc'))+'\n'+s
s=s.replace('auto bo=(tu_bo*)calloc(1,sizeof(tu_bo));','size=(size+16383ull)&~16383ull; auto bo=(tu_bo*)calloc(1,sizeof(tu_bo));')
s=s.replace('bo->iova=(uintptr_t)bo->map;', 'if(!track(bo,flags,name)){free(bo->map);free(bo);return VK_ERROR_OUT_OF_DEVICE_MEMORY;}')
s=s.replace('VkMemoryPropertyFlags,tu_bo_alloc_flags,tu_sparse_vma', 'VkMemoryPropertyFlags,tu_bo_alloc_flags flags,tu_sparse_vma')
s=s.replace('free(bo->map);free(bo);}', 'untrack(bo);free(bo->map);free(bo);}')
s=s.replace('.queue_submit=offline_submit,', '.submit_create=bridge_create,.submit_finish=bridge_finish,.submit_add_entries=bridge_add,.queue_submit=bridge_submit,.queue_wait_fence=bridge_wait,')
s=s.replace('dev->sync_types[0]=&vk_sync_dummy_type;', 'dev->sync_types[0]=&bridge_sync_type;')
(out/'tu_knl_offline.cc').write_text(s)
ninja=repo_paths.ninja_bin(ROOT);target='src/freedreno/vulkan/libvulkan_freedreno.so.p/tu_knl_offline.cc.o';commands=subprocess.check_output([ninja,'-C',modern,'-t','commands',target],text=True).splitlines();cmd=shlex.split([c for c in commands if '-c ' in c and c.endswith('tu_knl_offline.cc')][-1]);cmd[cmd.index('-o')+1]=str(out/'tu_knl_offline.cc.o');cmd[cmd.index('-c')+1]=str(out/'tu_knl_offline.cc');cmd[cmd.index('-MF')+1]=str(out/'tu_knl_offline.cc.o.d');cmd+=['-I'+str(out)];subprocess.run(cmd,cwd=modern,check=True)
archive=out/'libturnip-game.a';shutil.copy2(cross_dir/'modern/libturnip-violet.a',archive);ar=repo_paths.llvm_ar_bin(ROOT);subprocess.run([ar,'rcs',archive,out/'tu_knl_offline.cc.o'],check=True);print(archive)
# Static binaries cannot identify their driver via dladdr. Mesa explicitly
# supports TU_BUILD_ID_OVERRIDE; scope it to these exact pinned inputs.
import hashlib
identity=hashlib.sha256((cross_dir/'modern/libturnip-violet.a').read_bytes()+(generated/'shaders.h').read_bytes()+fixture).hexdigest()
target='src/freedreno/vulkan/libvulkan_freedreno.so.p/tu_device.cc.o';commands=subprocess.check_output([ninja,'-C',modern,'-t','commands',target],text=True).splitlines();cmd=shlex.split([c for c in commands if '-c ' in c and c.endswith('tu_device.cc')][-1]);cmd[cmd.index('-o')+1]=str(out/'tu_device.cc.o');cmd[cmd.index('-MF')+1]=str(out/'tu_device.cc.o.d');cmd+=['-DTU_BUILD_ID_OVERRIDE="'+identity+'"'];subprocess.run(cmd,cwd=modern,check=True);subprocess.run([ar,'rcs',archive,out/'tu_device.cc.o'],check=True);(out/'driver-build-id.txt').write_text(identity+'\n')

# Mesa compiles its generated IR3 decoder into two static dependencies.
# Retain one copy when the whole driver archive is linked.
subprocess.run([ar,"d",archive,"meson-generated_.._.._isa_ir3-isa.c.o"],check=True)
