"""Offline authoring and real Mac Vulkan preview for an existing game shader."""
from pathlib import Path
import argparse,hashlib,json,os,struct,subprocess as sp,sys,zlib,re
ROOT=Path(__file__).resolve().parents[3]
if str(ROOT/'tools/vulkan') not in sys.path:
 sys.path.insert(0,str(ROOT/'tools/vulkan'))
import repo_paths
SHIPPED_EXAMPLES=ROOT/'tools/vulkan/app-shader/examples'
# The lab's reference models ship in this checkout, byte for byte.
REFERENCE_GAMES={'neon-run':ROOT/'tools/vulkan/play/game.c','prism-bounce':SHIPPED_EXAMPLES/'prism-aurora/game.c','moon-lander-vk':SHIPPED_EXAMPLES/'moon-lacuna/game.c'}
GAMES=('neon-run','prism-bounce','moon-lander-vk','prism-aurora','prism-aurora-update','moon-eclipse','moon-lacuna','tide-run','prism-sprint')
def run(args,**kw):
 try:p=sp.run(list(map(str,args)),capture_output=True,timeout=30,**kw)
 except FileNotFoundError as exc:raise ValueError(f'Required tool missing: {args[0]}') from exc
 if p.returncode:raise ValueError(p.stderr.decode(errors='replace')[-3000:]+f'{Path(args[0]).name} exited with status {p.returncode}')
 return p
def _spv_string(words,start,end):
 raw=b''.join(struct.pack('<I',w) for w in words[start:end])
 return raw.split(b'\0',1)[0].decode('utf-8',errors='replace')
# Shortest valid word count of each instruction read below.
SPV_MIN={15:4,17:2,22:3,23:4,25:2,26:2,27:2,28:4,29:3,30:2,32:4,50:4,59:4,71:3,72:4,5341:2}
def reflect_spirv(raw):
 """Pure-Python SPIR-V 1.3 ABI reflector matching the fullscreen game contract."""
 if len(raw)<20 or len(raw)%4:raise ValueError('Invalid SPIR-V binary size')
 words=struct.unpack('<'+'I'*(len(raw)//4),raw)
 if words[0]!=0x07230203:raise ValueError('Invalid SPIR-V magic')
 caps=[];entry_points=[];interface=set();spec_constants=[];floats={};vectors={};structs={};pointers={};arrays=set()
 forbidden_types=set();variables=[];decs={};member_offsets={}
 at=5
 while at<len(words):
  count,op=words[at]>>16,words[at]&65535
  if not count or at+count>len(words):raise ValueError('Invalid SPIR-V instruction length')
  if count<SPV_MIN.get(op,1):raise ValueError('Truncated SPIR-V instruction')
  if op==17:caps.append(words[at+1])
  elif op==15:
   name=_spv_string(words,at+3,at+count);entry_points.append((words[at+1],name))
   interface.update(words[at+3+len(name.encode())//4+1:at+count])
  elif op==22:floats[words[at+1]]=words[at+2]
  elif op==23:vectors[words[at+1]]=(words[at+2],words[at+3])
  elif op in (25,26,27,5341):forbidden_types.add(words[at+1])
  elif op in (28,29):arrays.add(words[at+1])
  elif op==30:structs[words[at+1]]=list(words[at+2:at+count])
  elif op==32:pointers[words[at+1]]=(words[at+2],words[at+3])
  elif op==50:spec_constants.append((words[at+1],words[at+3]))
  elif op==59:variables.append((words[at+1],words[at+2],words[at+3]))
  elif op==71:
   tid,dec=words[at+1],words[at+2]
   value=words[at+3] if count>3 else True
   if decs.setdefault(tid,{}).setdefault(dec,value)!=value:raise ValueError('Conflicting SPIR-V decorations')
  elif op==72 and count>4 and words[at+3]==35:
   if member_offsets.setdefault((words[at+1],words[at+2]),words[at+4])!=words[at+4]:raise ValueError('Conflicting SPIR-V decorations')
  elif op in (73,74,75):raise ValueError('SPIR-V decoration groups are unsupported')
  at+=count
 if set(caps)-{1}:raise ValueError('Unsupported SPIR-V capability: '+str(caps))
 if entry_points!=[(4,'main')]:raise ValueError('Expected one main fragment entry point')
 if forbidden_types:raise ValueError('Unsupported descriptor resources: image/sampler/accel')
 # spirv-cross could not express these defaults, so they were never accepted.
 if any(floats.get(t)==32 and v&0x7f800000==0x7f800000 for t,v in spec_constants):raise ValueError('Specialization constant default must be finite')
 is_vec4=lambda tid:tid in vectors and vectors[tid][1]==4 and floats.get(vectors[tid][0])==32
 outputs=[];pushes=[]
 for ptr_tid,vid,sc in variables:
  if sc==0:raise ValueError('Unsupported descriptor resources: uniform_constant')
  if sc==2:raise ValueError('Unsupported descriptor resources: ubos')
  if sc==12:raise ValueError('Unsupported descriptor resources: ssbos')
  if sc==1:
   if 11 not in decs.get(vid,{}):raise ValueError('Fullscreen renderer does not provide fragment vertex inputs')
  elif sc==3:
   if 11 not in decs.get(vid,{}):outputs.append((ptr_tid,vid))
  elif sc==9:
   pushes.append((ptr_tid,vid))
 if len(outputs)!=1:raise ValueError('Expected one vec4 output at location zero')
 out_ptr,out_vid=outputs[0]
 out_tid=pointers.get(out_ptr,(None,None))[1]
 if not is_vec4(out_tid) or decs.get(out_vid,{}).get(30)!=0:
  raise ValueError('Expected one vec4 output at location zero')
 # From SPIR-V 1.4 the entry point must list every global it uses.
 if words[1]>=0x10400:pushes=[p for p in pushes if p[1] in interface]
 if len(pushes)!=1:raise ValueError('Expected the game push constant block')
 push_tid=pointers.get(pushes[0][0],(None,None))[1]
 members=structs.get(push_tid)
 if not members or len(members)!=4 or any(
   m in arrays or not is_vec4(m) or member_offsets.get((push_tid,i))!=i*16
   for i,m in enumerate(members)):
  raise ValueError('Game ABI requires exactly four vec4 push members at offsets 0,16,32,48')
def validate(source,out):
 source=Path(source).resolve();out=Path(out).resolve();out.mkdir(parents=True,exist_ok=True)
 raw_source=source.read_bytes()
 if len(raw_source)>128*1024:raise ValueError('Fragment source exceeds 128 KiB')
 text=raw_source.decode('utf-8')
 normalized=text.replace(chr(92)+chr(13)+chr(10),'').replace(chr(92)+chr(10),'')
 normalized=re.sub(r'/\*.*?\*/',' ',normalized,flags=re.S)
 normalized=re.sub(r'//[^\n]*',' ',normalized)
 if re.search(r'^\s*#\s*include\b',normalized,re.M):raise ValueError('Shader includes are unsupported; supply a self-contained fragment source')
 frozen=out/'validated.frag'
 frozen.write_bytes(raw_source)
 binary=out/'custom.spv'
 st=repo_paths.shader_tools_dir(ROOT)
 run([st/'glslc','--target-env=vulkan1.3','-O','-fshader-stage=frag',frozen,'-o',binary])
 run([st/'spirv-val','--target-env','vulkan1.3',binary])
 raw=binary.read_bytes()
 reflect_spirv(raw)
 result={'source':str(source),'sha256':hashlib.sha256(raw).hexdigest(),'bytes':len(raw),'abi':'four vec4 push constants, one vec4 output','shader_target':'Vulkan1.3','phone_installed':False}
 (out/'validation.json').write_text(json.dumps(result,indent=2))
 return binary,result
def png(w,h,raw):
 def c(tag,data):return struct.pack('>I',len(data))+tag+data+struct.pack('>I',zlib.crc32(tag+data))
 scan=b''.join(b'\0'+raw[i:i+4*w] for i in range(0,len(raw),4*w))
 return b'\x89PNG\r\n\x1a\n'+c(b'IHDR',struct.pack('>2I5B',w,h,8,6,0,0,0))+c(b'IDAT',zlib.compress(scan))+c(b'IEND',b'')
def _game_c_for(game,source_dir=None):
 if source_dir is not None:cand=Path(source_dir).resolve()/'game.c'
 else:cand=REFERENCE_GAMES.get(game,SHIPPED_EXAMPLES/game/'game.c')
 if not cand.is_file():raise ValueError(f'Game source not found: {cand}')
 return cand
def preview(source,game,out,source_dir=None):
 out=Path(out).resolve();game_c=_game_c_for(game,source_dir=source_dir)
 binary,result=validate(source,out)
 st=repo_paths.shader_tools_dir(ROOT)
 play=ROOT/'tools/vulkan/play'
 run([st/'glslc','--target-env=vulkan1.3','-O',play/'scene.vert','-o',out/'vertex.spv'])
 header=''
 for label,spv in (('vertex',out/'vertex.spv'),('fragment',binary)):
  raw_spv=spv.read_bytes();words=struct.unpack('<'+'I'*(len(raw_spv)//4),raw_spv)
  header+='static const uint32_t '+label+'_shader[]={'+','.join(hex(w) for w in words)+'};\n'
 (out/'shaders.h').write_text(header)
 vk_inc=repo_paths.vulkan_include_dir(ROOT)
 mvk_lib=repo_paths.moltenvk_dylib(ROOT)
 if not mvk_lib.is_file():raise ValueError(f'MoltenVK missing at {mvk_lib}; set VIOLET_VULKAN_LIBRARY or VIOLET_MOLTENVK_DIR')
 if not (vk_inc/'vulkan/vulkan.h').is_file():raise ValueError(f'Vulkan headers missing at {vk_inc}; set VIOLET_VULKAN_INCLUDE or VIOLET_MOLTENVK_DIR')
 run(['clang','-O2','-std=c99','-Wall','-Wextra','-Werror','-DPLAY_LIBRARY','-I'+str(vk_inc),'-I'+str(play),'-I'+str(out),play/'main.c',Path(__file__).resolve().parent/'host.c',game_c,'-o',out/'view'])
 width,height=192,384
 inputs=b''.join(struct.pack('<4f',.05,.5+.1*(i/47),.5,i%12<8) for i in range(48))
 p=run([out/'view'],input=inputs,env={**os.environ,'VIOLET_VULKAN_LIBRARY':str(mvk_lib),'MVK_CONFIG_LOG_LEVEL':'1'})
 (out/'renderer.log').write_bytes(p.stderr)
 size=16+width*height*4
 if len(p.stdout)!=48*size:raise ValueError('Renderer returned incomplete frames')
 frames=[]
 for index in (0,19,47):
  packet=p.stdout[index*size:(index+1)*size];status=struct.unpack('<4f',packet[:16]);raw=packet[16:]
  if not all(raw[i]==255 for i in range(3,len(raw),4)):raise ValueError('Preview shader output must be opaque')
  (out/f'frame-{index+1}.png').write_bytes(png(width,height,raw))
  (out/f'frame-{index+1}.rgba').write_bytes(raw)
  frames.append({'index':index+1,'png':str(out/f'frame-{index+1}.png'),'game_score':status[0],'game_over':status[1],'elapsed':status[2],'render_ms':status[3]})
 result.update(game=game,frames=frames,renderer='actual Mac Vulkan through MoltenVK',vulkan_library=str(mvk_lib),dimensions=[width,height])
 (out/'preview.json').write_text(json.dumps(result,indent=2));return result
def main():
 parser=argparse.ArgumentParser();parser.add_argument('action',choices=('validate','preview'))
 parser.add_argument('shader',type=Path);parser.add_argument('--game',choices=GAMES,default='prism-bounce')
 parser.add_argument('--source',type=Path,default=None)
 parser.add_argument('--out',type=Path,default=ROOT/'build/vulkan-custom/preview')
 args=parser.parse_args()
 try:
  value=preview(args.shader,args.game,args.out,source_dir=args.source) if args.action=='preview' else validate(args.shader,args.out)[1]
  print(json.dumps(value,indent=2))
 except (ValueError,sp.TimeoutExpired) as exc:
  print(json.dumps({'status':'rejected','reason':str(exc)}));return 1
 return 0
if __name__=='__main__':raise SystemExit(main())
