from pathlib import Path
import sys,subprocess,json,os,shlex,argparse
ROOT=Path(__file__).resolve().parents[3];parser=argparse.ArgumentParser();parser.add_argument('--source',type=Path,default=ROOT/'build/turnip-native/mesa-24.3.4');parser.add_argument('--out',type=Path,default=ROOT/'build/vulkan-cross');parser.add_argument('--wipe',action='store_true');options=parser.parse_args();out=options.out.resolve();out.mkdir(parents=True,exist_ok=True)
sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths
repo_paths.add_tools_path(ROOT);import build_initfs
cc,flags,link,tail=build_initfs.c_toolchain('aarch64');ndk=Path.home()/'Library/Android/sdk/ndk/28.2.13676358';llvm=ndk/'toolchains/llvm/prebuilt/darwin-x86_64';src=options.source.resolve();tools=ROOT/'build/turnip-tools';meson=tools/'.venv/bin/meson';ninja=tools/'.venv/bin/ninja';sysroot=repo_paths.musl_sysroot('aarch64',ROOT)
uapi=out/'uapi';uapi.mkdir(exist_ok=True)
for name,rel in [('linux','linux'),('asm-generic','asm-generic'),('asm','aarch64-linux-android/asm')]:
 path=uapi/name
 if not path.exists():path.symlink_to(llvm/'sysroot/usr/include'/rel)
def q(x):return repr(str(x))
def arr(a):return '['+','.join(q(x) for x in a)+']'
cross=f'''[binaries]
c = {arr([cc,*flags,'-D_GNU_SOURCE'])}
cpp = {arr([llvm/'bin/clang++','-nostdinc++','-isystem',llvm/'sysroot/usr/include/c++/v1',*flags,'-D_GNU_SOURCE'])}
ar = {q(llvm/'bin/llvm-ar')}
strip = {q(llvm/'bin/llvm-strip')}
pkg-config = '/usr/bin/false'
[host_machine]
system = 'violet'
cpu_family = 'aarch64'
cpu = 'cortex-a53'
endian = 'little'
[properties]
needs_exe_wrapper = true
[built-in options]
c_link_args = {arr([*link,*tail])}
cpp_link_args = {arr(['-nostdlib++',*link,*tail])}
'''
(out/'cross.ini').write_text(cross)
env=dict(os.environ,PATH=str(ROOT/'build/turnip-modern/glslang-build/StandAlone')+os.pathsep+str(tools/'.venv/bin')+os.pathsep+str(tools/'tools/bin')+os.pathsep+os.environ.get('PATH',''))
args=[str(meson),'setup',str(out/'mbuild'),str(src),'--cross-file',str(out/'cross.ini'),'--buildtype=release','-Dplatforms=','-Dgallium-drivers=','-Dvulkan-drivers=freedreno','-Dfreedreno-kmds=','-Dtools=','-Dglx=disabled','-Degl=disabled','-Dgbm=disabled','-Dgles1=disabled','-Dgles2=disabled','-Dopengl=false','-Dllvm=disabled','-Dshared-glapi=disabled','-Dglvnd=disabled','-Dzstd=disabled','-Dzlib=disabled','-Dbuild-tests=false','-Dvideo-codecs=','-Dexpat=disabled','-Dxmlconfig=disabled','-Dshader-cache=disabled', '-Dc_args=-D_GNU_SOURCE -I'+str(ROOT/'tools/vulkan/cross/compat')+' -idirafter '+str(uapi), '-Dcpp_args=-D_GNU_SOURCE -D_LIBCPP_HAS_MUSL_LIBC -idirafter '+str(uapi)]
if (out/'mbuild/build.ninja').exists():args.insert(2,'--wipe' if '--wipe' in sys.argv else '--reconfigure')
print(shlex.join(args),flush=True);subprocess.run(args,env=env,check=True)
