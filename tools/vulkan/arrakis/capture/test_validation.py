"""Exercise real first-bind validation gate and cheap reused-command checks."""
from pathlib import Path
import subprocess,tempfile
H=Path(__file__).resolve().parent
s=(H/'queue_hook.cc').read_text()
a=s[s.index('static bool mutable_address'):s.index('static bool upload_changed')]
harness='''
#include <stdint.h>
#include <string.h>
#include <stdio.h>
#include <assert.h>
struct BO{uint64_t iova;uint32_t size;void*map;};
struct Tracked{BO*bo;unsigned flags;char name[80];};
static Tracked tracked[2];static unsigned tracked_count=2;
static int bridge_error;static bool record_valid;static unsigned allocation_generation=1,validated_generation;
struct ExpectedBO{uint64_t base;uint32_t bytes,flags;const char*name;unsigned first,last;};
static const ExpectedBO expected_bos[]={{0xf1100000,16,2,"code",0,1},{0xf2c00000,16,0,"data",1,2}};
struct Value{uint64_t address;uint32_t value;};static const Value expected_values[]={{0xf1100000,7},{0xf2c00000,9}};
struct Range{uint32_t base,bytes;};static const Range mutable_ranges[]={{0xf2c00008,8}};
'''+a+'''
int main(){
 uint32_t code[4]={7},data[4]={9};BO a={0xf1100000,16,code},b={0xf2c00000,16,data};tracked[0].bo=&a;tracked[0].flags=2;strcpy(tracked[0].name,"code");tracked[1].bo=&b;strcpy(tracked[1].name,"data");
 code[0]=8;assert(!validate_record()&&!record_valid);code[0]=7;
 assert(validate_record()&&record_valid);
 data[2]=99;assert(validate_record());
 // Once commands are validated they are never uploaded. A local write cannot
 // change the server's commands. Shapes are still checked on every submit.
 code[0]=8;assert(validate_record());
 a.size=12;assert(!validate_record());a.size=16;
 // A rebind of the same recorded buffer forces a fresh full verification.
 record_valid=false;assert(!validate_record());code[0]=7;assert(validate_record());
 code[0]=8;allocation_generation++;assert(!validate_record());code[0]=7;assert(validate_record());
 return 0;
}
'''
with tempfile.TemporaryDirectory() as t:
 p=Path(t);(p/'test.cc').write_text(harness)
 subprocess.run(['clang++','-std=c++17','-Wall','-Wextra','-Werror',p/'test.cc','-o',p/'test'],check=True)
 subprocess.run([p/'test'],check=True)
print('initial tamper rejection, reuse, mutable update, shape checks, rebind and allocation-generation checks passed')
