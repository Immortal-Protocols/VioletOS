#!/bin/python3
import json,hashlib,os,subprocess,time,violet
s=violet.Screen();s.fill(violet.rgb(16,28,43));s.header('Native worker');s.text(25,260,'Testing C and Rust',size=40);s.show()
def test(lang,source):
 r=subprocess.run(['/apps/native-tools/bin/native-build'],input=json.dumps({'language':lang,'source':source}).encode(),stdout=subprocess.PIPE,stderr=subprocess.PIPE,timeout=240)
 print('NATIVE-WORKER',lang,'EXIT',r.returncode,'ERR',r.stderr[:500],flush=True)
 if r.returncode:raise RuntimeError('worker failed')
 head,elf=r.stdout.split(b'\n',1);receipt=json.loads(head)
 assert receipt['length']==len(elf) and receipt['sha256']==hashlib.sha256(elf).hexdigest()
 assert elf[:4]==bytes([127,69,76,70])
 print('NATIVE-WORKER',lang,'PASS',receipt,flush=True)
try:
 test('c','int main(void){return __builtin_sqrtf(1369.0f);}')
 test('rust',open('/apps/native-tools/gates.rs').read())
 print('NATIVE-WORKER ALL PASS',flush=True)
 s.text(25,400,'Both worker builds passed',size=40)
except Exception as e:
 print('NATIVE-WORKER ERROR',repr(e),flush=True);s.text(25,400,str(e)[:30],size=35)
s.show()
for e in violet.events():pass
