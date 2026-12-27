"""Host tests of the narrow upload adapter; never executes user game sources."""
from pathlib import Path
import subprocess
import tempfile
HERE = Path(__file__).resolve().parent
with tempfile.TemporaryDirectory(prefix='vulkan-app-upload-') as tmp:
    out = Path(tmp)
    (out / 'program.h').write_text('static const unsigned char app_program[]={1,2,3,4};\n')
    (out / 'test.cc').write_text(r'''
#include <sys/ioctl.h>
#include <stdint.h>
#include <errno.h>
#include <assert.h>
#include <stdarg.h>
static int uploads, draws, fail_upload;
static int fake_ioctl(int fd, unsigned long request, ...) {
 va_list ap; va_start(ap, request); void *p=va_arg(ap, void*); va_end(ap);
 assert(fd>=0);
 if(request==0xc010568bul) {
  uploads++; struct Upload{uint32_t target,len;uint64_t addr;};
  Upload*u=(Upload*)p; assert(u->target&&u->len==4);
  assert(((unsigned char*)(uintptr_t)u->addr)[3]==4);
  if(fail_upload){errno=EPERM;return -1;}return 0;
 }
 assert(request==0xc050568aul); draws++; return 0;
}
#define APP_UPLOAD_TEST
#define ioctl fake_ioctl
#include "queue_hook.cc"
#undef ioctl
int main() {
 uint32_t d[20]={1,5};
 assert(app_ioctl(4,0xc050568aul,d)==0&&uploads==1&&draws==1);
 assert(app_ioctl(4,0xc050568aul,d)==0&&uploads==1&&draws==2);
 d[0]=2;assert(app_ioctl(4,0xc050568aul,d)==0&&uploads==2&&draws==3);
 assert(app_ioctl(5,0xc050568aul,d)==0&&uploads==3&&draws==4);
 d[0]=3;fail_upload=1;assert(app_ioctl(5,0xc050568aul,d)<0&&uploads==4&&draws==4);
 fail_upload=0;assert(app_ioctl(5,0xc050568aul,d)==0&&uploads==5&&draws==5);
 d[1]=4;assert(app_ioctl(5,0xc050568aul,d)<0&&uploads==5&&draws==5);
 d[1]=5;d[0]=0;assert(app_ioctl(5,0xc050568aul,d)<0&&uploads==5&&draws==5);
 assert(app_ioctl(5,1,d)<0&&uploads==5&&draws==5);
 assert(app_ioctl(5,0xc050568aul,0)<0&&uploads==5&&draws==5);
}
''')
    subprocess.run(['c++', '-std=c++17', '-Wall', '-Wextra', '-I'+str(out), '-I'+str(HERE),
                    str(out/'test.cc'), '-o', str(out/'test')],check=True)
    subprocess.run([str(out/'test')],check=True)
    print('Upload adapter: 10 checks passed (cache, target/fd changes, failure/retry, invalid draws)')
