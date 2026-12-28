#!/bin/python3
import subprocess,os,json,time
root='/data/ctest'
source='extern void _exit(int);\nstatic long value(long x){return x*x+12;}\nvoid _start(void){_exit(value(5));}\n'
with open(root+'.c','w') as f:f.write(source)
args=['/apps/cprobe/bin/tcc','-nostdlib','-static','-Wl,-e,_start','-L/apps/ctest/lib','-o',root+'.out',root+'.c','-lc']
print('CTEST start compiling C source on Violet',flush=True)
r=subprocess.run(args,stdout=subprocess.PIPE,stderr=subprocess.PIPE)
print('CTEST compile',r.returncode,r.stdout.decode(),r.stderr.decode(),flush=True)
result={'compile':r.returncode}
if r.returncode==0:
    with open(root+'.out','rb') as f:h=f.read(20)
    print('CTEST ELF',h[:4].hex(),int.from_bytes(h[18:20],'little'),flush=True)
    import base64,hashlib
    data=open(root+'.out','rb').read()
    print('GUEST-ELF-BEGIN C',len(data),hashlib.sha256(data).hexdigest(),flush=True)
    for off in range(0,len(data),192):
        print('GUEST-ELF-DATA C',off,base64.b64encode(data[off:off+192]).decode(),flush=True)
    print('GUEST-ELF-END C',flush=True)
with open(root+'.result','w') as f:json.dump(result,f)
print('CTEST DONE',flush=True)
while True:time.sleep(1)
