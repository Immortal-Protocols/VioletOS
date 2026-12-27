"""Actual Vulkan game readback and reusable-primary tests on the host."""
from pathlib import Path
import ctypes as C,subprocess as sp,os,sys,time,json,statistics,struct,zlib,math
ROOT=Path(__file__).resolve().parents[3];src=ROOT/'tools/vulkan/play';out=ROOT/'build/vulkan-play'
if str(ROOT/'tools/vulkan') not in sys.path:sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
vk_inc=repo_paths.vulkan_include_dir(ROOT);mvk_lib=repo_paths.moltenvk_dylib(ROOT)
sp.run(['clang','-DPLAY_LIBRARY','-O2','-std=c99','-Wall','-Wextra','-Werror','-shared','-fPIC','-I'+str(vk_inc),'-I'+str(out),src/'main.c',src/'game.c','-o',out/'play.dylib'],check=True)
os.environ['VIOLET_VULKAN_LIBRARY']=str(mvk_lib)
os.environ['MVK_CONFIG_LOG_LEVEL']='1'
lib=C.CDLL(str(out/'play.dylib'))
lib.play_record.argtypes=[C.POINTER(C.c_float)];lib.play_submit_readback.argtypes=[C.c_void_p,C.c_size_t]
lib.game_update.argtypes=[C.c_float,C.c_float,C.c_float,C.c_int];lib.game_uniforms.argtypes=[C.POINTER(C.c_float)]
assert lib.play_init()==0,'Vulkan renderer did not start with '+str(mvk_lib)
pc=(C.c_float*16)(192,384);rgba=(C.c_ubyte*(192*384*4))()
def state():
 lib.game_uniforms(C.cast(C.byref(pc,16),C.POINTER(C.c_float)))
def frame():
 assert lib.play_record(pc)==0
 assert lib.play_submit_readback(rgba,len(rgba))==0
 b=bytes(rgba);assert all(b[i]==255 for i in range(3,len(b),4))
 return b
lib.game_reset();state();first=frame()
assert lib.play_record(pc)==0
assert lib.play_submit_only()==0
assert frame()==first
pushes={'zero':bytes(64).hex(),'sentinel':struct.pack('<16f',*range(1001,1017)).hex(),'game':bytes(pc).hex()}
(out/'pushes.json').write_text(json.dumps(pushes,indent=2))
for name,h in pushes.items():(out/(name+'.push')).write_bytes(bytes.fromhex(h))
durations=[]
for i in range(32):
 lib.game_update(.05,.5+.2*math.sin(i*.1),.5,i%12<8);pc[2]+=.05;state()
 start=time.perf_counter();last=frame();durations.append((time.perf_counter()-start)*1000)
changed=sum(first[i:i+4]!=last[i:i+4] for i in range(0,len(last),4));assert changed>1000,changed
lib.game_reset();pc[2]=0;state();reset=frame();assert reset==first
assert lib.play_submit_readback(rgba,1)==1
invalid=(C.c_float*16)(*pc);invalid[4]=float('nan');assert lib.play_record(invalid)==1
assert lib.play_close()==0
def png(b):
 def chunk(tag,data):return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
 data=b''.join(b'\0'+b[i:i+768] for i in range(0,len(b),768))
 return b'\x89PNG\r\n\x1a\n'+chunk(b'IHDR',struct.pack('>2I5B',192,384,8,6,0,0,0))+chunk(b'IDAT',zlib.compress(data))+chunk(b'IEND',b'')
(out/'start.png').write_bytes(png(first));(out/'changed.png').write_bytes(png(last))
record={'api':'genuine Vulkan1.3 dynamicRendering on MoltenVK M3Ultra','dimensions':[192,384],'frames':36,'reusable_primary':True,'submit_only_passed':True,'mean_frame_ms':statistics.fmean(durations),'median_frame_ms':statistics.median(durations),'max_frame_ms':max(durations),'changed_pixels':changed,'reset_identical':True,'opaque_alpha':True,'undersized_output_rejected':True,'nonfinite_push_rejected':True}
(out/'results.json').write_text(json.dumps(record,indent=2))
print(json.dumps(record))
