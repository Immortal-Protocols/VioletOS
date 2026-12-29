from pathlib import Path
import ctypes as C,os,struct,json
ROOT=Path(__file__).resolve().parents[4];out=Path(os.environ.get('AR_RENDERER_OUT',str(ROOT/'build/vulkan-arrakis-renderer')));lab=ROOT.parent/'VioletOS-vulkan-lab'
os.environ['VIOLET_VULKAN_LIBRARY']=str(lab/'.tools/MoltenVK/MoltenVK/dynamic/dylib/macOS/libMoltenVK.dylib');os.environ['MVK_CONFIG_LOG_LEVEL']='1'
class V(C.Structure):_fields_=[('v',C.c_float*8)]
class Frame(C.Structure):_fields_=[('mvp',C.c_float*16),('sky_end',C.c_float),('clear_color',C.c_uint32),('counts',C.c_uint32*3),('opaque',V*81918),('alpha',V*30432),('additive',V*9744),('wash',V*6),('sky',C.c_uint8*(96*128*4)),('hud',C.c_uint8*(720*1528*4))]
lib=C.CDLL(str(out/'libarrakis.dylib'));lib.ar_record.argtypes=[C.POINTER(Frame)];lib.ar_submit.argtypes=[C.c_void_p,C.c_size_t]
assert lib.ar_init()==0
f=Frame();rgba=(C.c_uint8*(720*1528*4))()
for i in range(4):f.mvp[i*5]=1
f.sky_end=1528
for i in range(0,len(f.sky),4):f.sky[i:i+4]=(32,48,64,255)
def triangle(dst,z,color):
 for i,(x,y) in enumerate([(-.6,-.6),(.6,-.6),(0,.6)]):dst[i].v[:]=(x,y,z,0,*color)
def render():
 assert lib.ar_record(C.byref(f))==0;assert lib.ar_submit(rgba,len(rgba))==0
 p=tuple(rgba[(764*720+360)*4:(764*720+360)*4+4]);return (p[2],p[1],p[0],p[3])
assert render()==(32,48,64,255)
triangle(f.opaque,.3,(1,0,0,1));triangle(f.alpha,.6,(0,1,0,1));f.counts[:]=(3,3,0)
assert render()[:3]==(255,0,0),'far alpha failed depth test'
triangle(f.alpha,.2,(0,1,0,.5));p=render();assert abs(p[0]-128)<=1 and abs(p[1]-128)<=1,p
triangle(f.additive,.1,(0,0,1,.5));f.counts[2]=3;p=render();assert abs(p[2]-128)<=1,p
for i in range(0,len(f.hud),4):f.hud[i:i+4]=(255,255,255,255)
assert render()==(255,255,255,255),'HUD overlay failed'
# Decreasing mesh counts clears prior active tails; old geometry cannot linger.
f.counts[:]=(0,0,0)
C.memset(C.addressof(f.hud),0,len(f.hud))
assert render()==(32,48,64,255),'retired vertices remained visible'
if os.environ.get('AR_HUD_EXPECT')=='1':
 for y in (21,1501):
  for x in range(720):f.hud[(y*720+x)*4:(y*720+x)*4+4]=(255,255,255,255)
 assert render()==(32,48,64,255),'empty HUD gap changed the background'
 for y in (21,1501):assert tuple(rgba[(y*720+360)*4:(y*720+360)*4+4])==(255,255,255,255),'native one-pixel HUD line lost'
 for y in (20,22,1500,1502):assert tuple(rgba[(y*720+360)*4:(y*720+360)*4+4])==(64,48,32,255),'HUD range spilled into transparent rows'
f.counts[0]=81919
assert lib.ar_record(C.byref(f))==1,'oversized vertex list accepted'
f.counts[0]=0
assert lib.ar_close()==0
(out/'test-results.json').write_text(json.dumps({'native_vulkan':'MoltenVK','resolution':[720,1528],'tests':['texture-sky','opaque-depth','alpha-depth-rejection','alpha-blend','additive-blend','textured-HUD','device-cleanup','mesh-shrink-clears-tail','oversized-list-rejected']},indent=2))
print('9 native Vulkan rendering checks passed')
