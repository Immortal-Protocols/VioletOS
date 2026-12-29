"""Compare real MoltenVK frame submission, including synchronous GPU completion."""
from pathlib import Path
import ctypes as C,json,os,statistics,time,sys
r=Path(__file__).resolve().parents[4];variant=sys.argv[1] if len(sys.argv)>1 else 'fast';scene=sys.argv[2] if len(sys.argv)>2 else 'play'
os.environ['VIOLET_VULKAN_LIBRARY']=str(r.parent/'VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib');os.environ['MVK_CONFIG_LOG_LEVEL']='1'
lib=C.CDLL(str(r/f'build/vulkan-arrakis-renderer-{variant}/libarrakis.dylib'));lib.ar_record.argtypes=[C.c_void_p];lib.ar_submit.argtypes=[C.c_void_p,C.c_size_t]
f=C.create_string_buffer((r/f'tools/vulkan/arrakis/game/build/{scene}.frame').read_bytes());pixels=C.create_string_buffer(720*1528*4)
assert lib.ar_init()==0
update=[];submit=[]
for i in range(65):
 t=time.perf_counter();assert lib.ar_record(f)==0;m=time.perf_counter();assert lib.ar_submit(pixels,len(pixels))==0;e=time.perf_counter()
 if i>=15:update.append((m-t)*1000);submit.append((e-m)*1000)
assert lib.ar_close()==0
row=dict(variant=variant,scene=scene,frames=len(update),update_ms=statistics.median(update),submit_wait_readback_ms=statistics.median(submit),total_ms=statistics.median([a+b for a,b in zip(update,submit)]));print(json.dumps(row))
