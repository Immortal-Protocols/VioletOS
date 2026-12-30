"""Build private Turnip queue adapter for one exact trusted Arrakis capture."""
import argparse,hashlib,json,shlex,shutil,struct,subprocess
from pathlib import Path
HERE=Path(__file__).resolve().parent;ROOT=HERE.parents[3]
def main():
 p=argparse.ArgumentParser();p.add_argument('--capture',type=Path,required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args();capture=a.capture.resolve();out=a.out.resolve();out.mkdir(parents=True,exist_ok=True)
 meta=json.loads((capture/'arrakis.json').read_text());fixed=(capture/'arrakis.fixed').read_bytes();assert hashlib.sha256(fixed).hexdigest()==meta['fixture_sha256']
 # The frame-specific vertex data and textures are ignored during validation.
 # Keep only immutable words, exactly as the signed program packer does.
 ranges=meta['mutable_ranges']
 pairs=sorted((addr,value) for addr,value in struct.iter_unpack('<II',fixed)
              if not any(r['base'] <= addr < r['base']+r['bytes'] for r in ranges))
 values=[];descs=[]
 for base,b in meta['buffers'].items():
  base=int(base);first=len(values);values.extend((addr,v) for addr,v in pairs if base<=addr<base+b['size']);descs.append((base,b['size'],b['flags'],b['name'],first,len(values)))
 h='struct ExpectedValue{uint64_t address;uint32_t value;};\nstatic const ExpectedValue expected_values[]={'+','.join('{%dull,%du}'%v for v in values)+'};\n'
 h+='struct ExpectedBO{uint64_t base;uint32_t bytes,flags;const char*name;unsigned first,last;};\nstatic const ExpectedBO expected_bos[]={'+','.join('{%dull,%du,%du,%s,%du,%du}'%(x,y,z,json.dumps(n),f,l) for x,y,z,n,f,l in descs)+'};\n'
 h+='struct MutableRange{uint32_t base,bytes;};\nstatic const MutableRange mutable_ranges[]={'+','.join('{%du,%du}'%(r['base'],r['bytes']) for r in ranges)+'};\n'
 h+='struct ExpectedIB{uint64_t base;uint32_t offset,bytes;};\nstatic const ExpectedIB expected_ibs[]={'+','.join('{%dull,%du,%du}'%(r['base'],r['offset'],r['bytes']) for r in meta['commands'])+'};\n'
 (out/'expected.h').write_text(h)
 source=ROOT/'build/turnip-modern/mesa-26.3.3';modern=ROOT/'build/vulkan-cross/modern/mbuild'
 s=(source/'src/freedreno/vulkan/tu_knl_offline.cc').read_text()
 s=s.replace('auto bo=(tu_bo*)calloc(1,sizeof(tu_bo));','size=(size+16383ull)&~16383ull; auto bo=(tu_bo*)calloc(1,sizeof(tu_bo));')
 s=s.replace('bo->iova=(uintptr_t)bo->map;','if(!track(bo,flags,name)){free(bo->map);free(bo);return VK_ERROR_OUT_OF_DEVICE_MEMORY;}')
 s=s.replace('VkMemoryPropertyFlags,tu_bo_alloc_flags,tu_sparse_vma','VkMemoryPropertyFlags,tu_bo_alloc_flags flags,tu_sparse_vma')
 s=s.replace('free(bo->map);free(bo);}', 'untrack(bo);free(bo->map);free(bo);}')
 s=s.replace('.queue_submit=offline_submit,','.submit_create=bridge_create,.submit_finish=bridge_finish,.submit_add_entries=bridge_add,.queue_submit=bridge_submit,.queue_wait_fence=bridge_wait,')
 s=s.replace('dev->sync_types[0]=&vk_sync_dummy_type;','dev->sync_types[0]=&bridge_sync_type;')
 shutil.copyfile(HERE/'damage.h',out/'damage.h')
 (out/'tu_knl_offline.cc').write_text((HERE/'queue_hook.cc').read_text()+'\n'+s)
 ninja=ROOT/'build/turnip-tools/.venv/bin/ninja';ar=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/toolchains/llvm/prebuilt/darwin-x86_64/bin/llvm-ar'
 def compile(obj,source=None,extra=()):
  target='src/freedreno/vulkan/libvulkan_freedreno.so.p/'+obj+'.o'
  commands=subprocess.check_output([ninja,'-C',modern,'-t','commands',target],text=True).splitlines();cmd=shlex.split([c for c in commands if '-c ' in c and c.endswith(obj)][-1]);cmd[cmd.index('-o')+1]=str(out/(obj+'.o'));cmd[cmd.index('-MF')+1]=str(out/(obj+'.o.d'))
  if source:cmd[cmd.index('-c')+1]=str(source)
  subprocess.run(cmd+list(extra)+['-I'+str(out)],cwd=modern,check=True)
  return out/(obj+'.o')
 allocator=compile('tu_knl_offline.cc',out/'tu_knl_offline.cc')
 archive=out/'libturnip-arrakis.a';shutil.copy2(ROOT/'build/vulkan-cross/modern/libturnip-violet.a',archive);subprocess.run([ar,'rcs',archive,allocator],check=True)
 identity=hashlib.sha256((ROOT/'build/vulkan-cross/modern/libturnip-violet.a').read_bytes()+fixed).hexdigest()
 device=compile('tu_device.cc',extra=['-DTU_BUILD_ID_OVERRIDE="'+identity+'"']);subprocess.run([ar,'rcs',archive,device],check=True)
 subprocess.run([ar,'d',archive,'meson-generated_.._.._isa_ir3-isa.c.o'],check=True)
 (out/'driver-build-id.txt').write_text(identity+'\n');print(archive)
if __name__=='__main__':main()
