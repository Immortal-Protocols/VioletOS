from pathlib import Path
import subprocess as sp,struct,sys
sunslip='--sunslip' in sys.argv
ink='--ink' in sys.argv
puff='--puff' in sys.argv or ink
if puff and not (sunslip and '--reuse' in sys.argv):
 raise SystemExit('--puff requires --sunslip --reuse')
if sunslip and ('--fast' not in sys.argv or '--detail' in sys.argv):
 raise SystemExit('--sunslip requires the --fast renderer')
ROOT=Path(__file__).resolve().parents[4];src=Path(__file__).parent;detail='--detail' in sys.argv;reuse='--reuse' in sys.argv or detail;fast='--fast' in sys.argv or reuse;hud='--hud' in sys.argv or fast;linear='--linear' in sys.argv or hud;indirect='--indirect' in sys.argv or linear;out=ROOT/('build/vulkan-sunslip-ink' if ink else 'build/vulkan-sunslip-puff' if puff else 'build/vulkan-sunslip-direct' if sunslip and reuse else 'build/vulkan-sunslip-renderer' if sunslip else 'build/vulkan-arrakis-renderer-detail' if detail else 'build/vulkan-arrakis-renderer-reuse' if reuse else 'build/vulkan-arrakis-renderer-fast' if fast else 'build/vulkan-arrakis-renderer-hud' if hud else 'build/vulkan-arrakis-renderer-linear' if linear else 'build/vulkan-arrakis-renderer-indirect' if indirect else 'build/vulkan-arrakis-renderer');out.mkdir(parents=True,exist_ok=True)
lab=ROOT.parent/'VioletOS-vulkan-lab';st=Path.home()/'Library/Android/sdk/ndk/28.2.13676358/shader-tools/darwin-x86_64';mvk=lab/'.tools/MoltenVK/MoltenVK'
header=''
for file,name in [('scene.vert','vertex'),('scene.frag','fragment'),('texture.frag','texture')]+([('fast_color.vert','fast_color'),('fast_sky.vert','fast_sky_vertex'),('fast_sky.frag','fast_sky_fragment'),('fast_hud.vert','fast_hud')] if fast else [])+([('shared.vert','shared')] if reuse else [])+([('material.frag','material')] if detail or puff else [])+([('ink.frag','ink'),('geometry.vert','geometry')] if ink else []):
 shader=src/file if name not in ('ink','geometry') else src.parents[1]/'catalog/sunslip-direct/analytic'/file
 if puff and name in ('shared','material'):
  shader=src.parents[1]/'catalog/sunslip-direct/analytic'/('shared.vert' if name=='shared' else 'scene.frag')
 binary=out/(file+'.spv');sp.run([st/'glslc',*(['-DSUN_INK=1'] if ink else []),*(['-DSUN_PUFF=1','-DAR_REUSE=1'] if puff else []),*(['-DSUNSLIP_VK=1'] if sunslip else []),*(['-DAR_DETAIL=1'] if detail else []),*(['-DAR_HUD=1'] if hud else []),'--target-env=vulkan1.3','-O',shader,'-o',binary],check=True);sp.run([st/'spirv-val','--target-env','vulkan1.3',binary],check=True);raw=binary.read_bytes();header+='static const uint32_t '+name+'_shader[]={'+','.join(hex(w) for w in struct.unpack('<'+'I'*(len(raw)//4),raw))+'};\n'
(out/'shaders.h').write_text(header)
flags=(['clang','-DAR_INDIRECT=1'] if indirect else ['clang'])+(['-DAR_LINEAR=1'] if linear else [])+(['-DAR_HUD=1'] if hud else [])+(['-DAR_FAST=1'] if fast else [])+(['-DAR_REUSE=1'] if reuse else [])+(['-DAR_DETAIL=1'] if detail else [])+['-O2','-std=c99','-Wall','-Wextra','-I'+str(mvk/'include'),'-I'+str(out)]
if ink: flags.append("-DSUN_INK=1")
if puff: flags.append("-DSUN_PUFF=1")
if sunslip: flags.append("-DSUNSLIP_VK=1")
for name,extra in [('arrakis-mac',[]),('arrakis-record',['-DVIOLET_OFFLINE_RECORD']),('libarrakis.dylib',['-DAR_LIBRARY','-shared'])]:sp.run(flags+extra+[src/'main.c','-o',out/name],check=True)
print(out)
