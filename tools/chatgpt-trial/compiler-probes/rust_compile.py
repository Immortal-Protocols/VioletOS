#!/bin/python3
import base64,hashlib,json,os,subprocess,time
root='/data/rnext2/main'
os.makedirs('/data/rnext2',exist_ok=True)
env=dict(os.environ,LD_LIBRARY_PATH='/apps/rprobe/lib',RUST_BACKTRACE='0')
def run(args,label,seconds=120):
    print('RPROBE',label,'START',flush=True)
    try:r=subprocess.run(args,env=env,stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=seconds)
    except Exception as e:print('RPROBE',label,type(e).__name__,str(e),flush=True);return None
    print('RPROBE',label,'RC',r.returncode,'STDOUT',r.stdout.decode(errors='replace')[:2000],'STDERR',r.stderr.decode(errors='replace')[:3500],flush=True)
    return r
version=run(['/apps/rprobe/bin/rustc','--version'],'VERSION')
if version and version.returncode==0:
    source='''#![no_std]
#![no_main]
#[panic_handler]
fn panic(_: &core::panic::PanicInfo) -> ! { loop {} }
#[no_mangle]
pub extern "C" fn _start() -> ! {
    let mut result:u64=12;
    for i in 0..5 { result += 5; let _ = i; }
    let message=b"RUST-GUEST-EXECUTION-OK\\n";
    unsafe {
        core::arch::asm!("svc #0", in("x8") 64u64, in("x0") 1u64, in("x1") message.as_ptr(), in("x2") message.len(), lateout("x0") _, options(nostack));
        core::arch::asm!("svc #0", in("x8") 94u64, in("x0") result, options(noreturn));
    }
}
'''
    with open(root+'.rs','w') as f:f.write(source)
    compiled=run(['/apps/rprobe/bin/rustc','--sysroot','/apps/rprobe','--edition=2021','--target=aarch64-unknown-linux-musl','-Cpanic=abort','-Copt-level=1','-Coverflow-checks=no','-Ccodegen-units=1','--emit=obj','-o',root+'.o',root+'.rs'],'COMPILE')
    if compiled and compiled.returncode==0:
        linked=run(['/apps/cprobe/bin/tcc','-nostdlib','-static','-Wl,-e,_start','-o',root+'.out',root+'.o'],'LINK')
        if linked and linked.returncode==0:
            data=open(root+'.out','rb').read()
            print('GUEST-ELF-BEGIN RUST',len(data),hashlib.sha256(data).hexdigest(),flush=True)
            for off in range(0,len(data),192):print('GUEST-ELF-DATA RUST',off,base64.b64encode(data[off:off+192]).decode(),flush=True)
            print('GUEST-ELF-END RUST',flush=True)
print('RPROBE DONE',flush=True)
while True:time.sleep(1)
