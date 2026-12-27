"""Exercise genuine Vulkan cache load/save and strict header rejection on MoltenVK."""
from pathlib import Path
import ctypes as C,json,os,subprocess,sys,tempfile,time,struct,re
root=Path(__file__).resolve().parents[4];out=root/'build/vulkan-arrakis-renderer-fast';library=out/'libarrakis.dylib'
if not library.is_file():
    raise SystemExit(print('skipped: needs the desktop build of the Arrakis renderer (tools/vulkan/arrakis)'))
def load():
 os.environ['VIOLET_VULKAN_LIBRARY']=str(root.parent/'VioletOS-vulkan-lab/.tools/MoltenVK/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib');os.environ['MVK_CONFIG_LOG_LEVEL']='1'
 lib=C.CDLL(str(library));lib.ar_cache_configure.argtypes=[C.c_char_p];lib.ar_cache_header_matches.argtypes=[C.c_void_p,C.c_size_t,C.c_uint32,C.c_uint32,C.c_void_p];return lib
if len(sys.argv)>1 and sys.argv[1]=='worker':
 lib=load();assert lib.ar_cache_configure(os.fsencode(sys.argv[2]))==0;t=time.perf_counter();assert lib.ar_init()==0;elapsed=(time.perf_counter()-t)*1000;assert lib.ar_cache_configure(b'late')==1;assert lib.ar_close()==0;print(json.dumps({'init_ms':elapsed}));sys.exit(0)
with tempfile.TemporaryDirectory(prefix='arrakis-pipeline-cache-') as tmp:
 path=Path(tmp)/'arrakis.cache';rows=[]
 def worker(label):
  p=subprocess.run([sys.executable,__file__,'worker',str(path)],capture_output=True,text=True,check=True);loaded=int(re.search(r'PIPE_CACHE loaded_bytes=(\d+)',p.stderr).group(1));pipeline_ms=float(re.search(r'PIPE_CACHE pipelines_ms=([\d.]+)',p.stderr).group(1));rows.append(dict(test=label,loaded_bytes=loaded,pipeline_ms=pipeline_ms,**json.loads(p.stdout)));return loaded
 assert worker('cold')==0 and path.stat().st_size>=32
 initial=path.read_bytes();assert worker('warm')==len(initial)
 lib=load();valid=C.create_string_buffer(initial);vendor,device=struct.unpack_from('<II',initial,8);uuid=C.create_string_buffer(initial[16:32]);check=lambda b:lib.ar_cache_header_matches(C.create_string_buffer(b),len(b),vendor,device,uuid)
 assert check(initial)==1
 for offset in (0,4,8,12,16):
  altered=bytearray(initial);altered[offset]^=1;assert check(bytes(altered))==0
 assert check(initial[:31])==0
 assert lib.ar_cache_header_matches(valid,8*1024*1024+1,vendor,device,uuid)==0
 altered=bytearray(initial);altered[16]^=1;path.write_bytes(altered);assert worker('foreign-uuid-rejected')==0
 path.write_bytes(b'bad');assert worker('truncated-rejected')==0
 assert not list(Path(tmp).glob('*.tmp-*'))
 report=dict(header_rejections=7,actual_vulkan_cache=True,runs=rows);(out/'cache-test-results.json').write_text(json.dumps(report,indent=2));print(json.dumps(report,indent=2))
