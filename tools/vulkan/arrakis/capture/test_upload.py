"""Exercise actual changed-page upload function with owned host memory."""
from pathlib import Path
import subprocess,tempfile
HERE=Path(__file__).resolve().parent
source=(HERE/'queue_hook.cc').read_text()
start=source.index('// Violet')
end=source.index('static bool validate_record')
support=source[start:end]
upload=source[source.index('static bool upload_changed'):source.index('struct Submit')]
harness='''
#include <stdint.h>
#include <stdlib.h>
#include <string.h>
#include <assert.h>
#include "damage.h"
ArDamageBytes ar_damage_bytes={};
struct MutableRange{uint32_t base,bytes;};
static const MutableRange mutable_ranges[]={{0xf2c00000,8192}};
struct BO{uint64_t iova;uint32_t size;void*map;};
struct Tracked{BO*bo;};static Tracked tracked[1];static unsigned tracked_count=1;
static bool record_valid;
static int bound_fd=4,bridge_error;static uint32_t bound_target=7;
static unsigned uploads,uploaded_bytes,fail;
extern "C" int mesh_upload(int fd,uint32_t target,uint32_t va,const void*data,uint32_t bytes){
 assert(fd==4&&target==7&&va>=0xf2c00000&&va+bytes<=0xf2c02000&&data);
 if(fail)return -1;uploads++;uploaded_bytes+=bytes;return 0;
}
'''+support+upload+'''
int main(){
 ar_damage_bytes.vertices[0]=8192;
 ar_damage_bytes.first[0]=4095;ar_damage_bytes.end[0]=4101;
 ar_damage_bytes.first[1]=16384;ar_damage_bytes.end[1]=20000;
 for(unsigned off=0;off<24576;off++){
  assert(ar_may_change(&ar_damage_bytes,0,off,4)==(off<8192));
  assert(ar_may_change(&ar_damage_bytes,6,off,4)==((off<4101&&off+4>4095)||(off<20000&&off+4>16384)));
  assert(ar_may_change(&ar_damage_bytes,7,off,4));
 }
 unsigned char a[4100]={},b[4100]={};
 for(unsigned off=0;off<4096;off++){
   assert(!page_changed(a+1,b+2,off));
   b[2+off]=1;
   assert(page_changed(a+1,b+2,off+1));
   assert(page_changed(a+1,b+2,4096));
   b[2+off]=0;
 }
 unsigned char data[8192];memset(data,1,sizeof(data));BO bo={0xf2c00000,8192,data};tracked[0].bo=&bo;
 assert(upload_changed()&&uploads==1&&uploaded_bytes==8192);
 assert(upload_changed()&&uploads==1);
 memset(data,0,4096);assert(upload_changed()&&uploads==2&&uploaded_bytes==12288);
 data[6000]=2;fail=1;assert(!upload_changed()&&uploads==2);fail=0;
 assert(upload_changed()&&uploads==3&&uploaded_bytes==20480);
 invalidate_cache();assert(upload_changed()&&uploads==4&&uploaded_bytes==28672);
 free(previous[0]);return 0;
}
'''
with tempfile.TemporaryDirectory() as tmp:
 p=Path(tmp);(p/'test.cc').write_text(harness)
 subprocess.run(['clang++','-std=c++17','-I',HERE,'-Wall','-Wextra','-Werror','-Wno-unused-function',p/'test.cc','-o',p/'test'],check=True)
 subprocess.run([p/'test'],check=True)
print('initial upload, unchanged pages, zero changes, failed upload retry, new target cache reset passed')
