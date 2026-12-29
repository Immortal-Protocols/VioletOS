from pathlib import Path
import subprocess,shlex,os
import argparse,shutil,json
import sys, tempfile
here = Path(__file__).resolve().parent
p = argparse.ArgumentParser()
for key in ("driver", "capture", "out"):
    p.add_argument("--"+key, type=Path)
a = p.parse_args()
if not any(vars(a).values()):
    # The unit runner invokes this script without command-line arguments.
    # Use only a locally reviewed fixture. No signing keys or handset needed.
    fixture = here.parents[2]/"build/vulkan-app-shader/prism-aurora"
    # Only the zero-argument host runner can skip the optional Mac toolchain.
    # An explicit qualification invocation must always fail on missing inputs.
    if sys.platform != 'darwin' or not (fixture/"program.vks").is_file():
        import unittest
        class PhoneQueue(unittest.TestCase):
            @unittest.skip("requires macOS with the offline Turnip build and reviewed Prism Aurora capture")
            def test_reviewed_capture(self):
                pass
        unittest.main()
    with tempfile.TemporaryDirectory(prefix="violet-app-queue-") as tmp:
        work = Path(tmp)
        program = (fixture/"program.vks").read_bytes()
        if not 0 < len(program) <= 65536:
            raise ValueError("Invalid application program fixture size")
        (work/"program.h").write_text("static const unsigned char app_program[]={" +
                                      ",".join(map(str,program)) + "};\n")
        subprocess.run([sys.executable, here/"build_driver.py", "--capture", fixture,
                        "--out", work], check=True)
        subprocess.run([sys.executable, Path(__file__).resolve(), "--driver", work,
                        "--capture", fixture, "--out", work/"test"], check=True)
    sys.exit(0)
if not all(vars(a).values()):
    p.error("provide --driver, --capture and --out together")
driver=a.driver.resolve();generated=a.capture.resolve();out=a.out.resolve()
if out.exists():raise SystemExit('Queue test output must be fresh')
out.mkdir(parents=True)
for name in ('tu_knl_offline.cc','expected.h','program.h'):shutil.copy2(driver/name,out/name)
assert len(json.loads((generated/'game.json').read_text())['buffers'])==8
ROOT=Path(__file__).resolve().parents[3];sys.path.insert(0,str(ROOT/'tools/vulkan'));import repo_paths
src=ROOT/'tools/vulkan/play-phone';build=repo_paths.turnip_modern_dir(ROOT).resolve()/'mbuild';ninja=repo_paths.ninja_bin(ROOT);obj='src/freedreno/vulkan/libvulkan_freedreno.dylib.p/tu_knl_offline.cc.o';lib='src/freedreno/vulkan/libvulkan_freedreno.dylib'
commands=subprocess.check_output([ninja,'-C',build,'-t','commands',lib],text=True).splitlines();compile_cmd,link=[shlex.split(c) for c in commands if obj in c]
s=(out/'tu_knl_offline.cc').read_text();s+='\nextern "C" PFN_vkVoidFunction vk_icdGetInstanceProcAddr(VkInstance,const char*);\nextern "C" __attribute__((visibility("default"))) PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance,const char*);\nextern "C" __attribute__((visibility("default"))) PFN_vkVoidFunction vkGetInstanceProcAddr(VkInstance i,const char*n){return vk_icdGetInstanceProcAddr(i,n);}\n';s+='\nextern "C" __attribute__((visibility("default"))) void violet_test_corrupt(int);\nextern "C" __attribute__((visibility("default"))) void violet_test_corrupt(int mode){if(mode>=1&&mode<=8){auto base=expected_bos[mode-1].base;for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo&&tracked[i].bo->iova==base)((uint32_t*)tracked[i].bo->map)[0]^=1;}else if(mode==9||mode==10){for(unsigned i=0;i<tracked_count;i++)if(tracked[i].bo&&tracked[i].bo->iova<=expected_push&&expected_push+64<=tracked[i].bo->iova+tracked[i].bo->size){uint32_t *p=(uint32_t*)((char*)tracked[i].bo->map+expected_push-tracked[i].bo->iova);p[mode==9?2:0]=mode==9?0x7fc00000:0;}}}\n'
(out/'host-hook.cc').write_text(s)
subprocess.run(compile_cmd[:compile_cmd.index('-MD')]+['-I'+str(out),'-o',str(out/'host-hook.o'),'-c',str(out/'host-hook.cc')],cwd=build,check=True)
link[link.index(obj)]=str(out/'host-hook.o');link[link.index(lib)]=str(out/'host-hook.dylib');subprocess.run(link,cwd=build,check=True)
(out/'queue-harness.c').write_text('''#include "play.h"
#include <dlfcn.h>
#include <fcntl.h>
#include <stdlib.h>
#include <stdio.h>
int main(int argc,char**argv){void*d=dlopen(getenv("VIOLET_VULKAN_LIBRARY"),RTLD_NOW|RTLD_GLOBAL);if(!d)return 4;int(*bind)(int,unsigned)=dlsym(d,"violet_play_bind_gpu");if(!bind)return 5;int r=play_init();if(r)return r;float p[16]={192,384,0,0,.5,0,0,0,.5,-1,.5,.08,.5,.8,0,0};if(play_record(p))return 6;if(argc>1){void(*corrupt)(int)=dlsym(d,"violet_test_corrupt");if(!corrupt)return 8;corrupt(atoi(argv[1]));}bind(open("/dev/null",O_RDWR),1);fprintf(stderr,"EXPECT real ioctl failure through vkQueueSubmit\\n");return play_submit_only();}
''')
subprocess.run(['clang','-O2','-DPLAY_LIBRARY','-I'+str(repo_paths.vulkan_include_dir(ROOT)),'-I'+str(ROOT/'tools/vulkan/play'),'-I'+str(generated),str(ROOT/'tools/vulkan/play/main.c'),str(out/'queue-harness.c'),'-o',str(out/'queue-harness')],check=True)
results=[]
for mode in range(11):
 r=subprocess.run([out/'queue-harness',str(mode)],env=dict(os.environ,VIOLET_VULKAN_LIBRARY=str(out/'host-hook.dylib'),MESA_SHADER_CACHE_DISABLE='true'),capture_output=True,text=True,timeout=20)
 text=r.stdout+r.stderr;(out/f'queue-test-{mode}.log').write_text(text)
 assert r.returncode==1,(mode,r.returncode,text)
 if mode==0:assert 'app shader upload failed' in text and 'failed (-4)' in text,text
 else:assert 'app shader upload failed' not in text and 'failed (-8)' in text,text
 results.append({'mode':mode,'passed':True,'expected':'upload error propagation' if mode==0 else 'rejected before ioctl'})
import json
(out/'queue-tests.json').write_text(json.dumps(results,indent=2)+'\n');print(json.dumps(results))
