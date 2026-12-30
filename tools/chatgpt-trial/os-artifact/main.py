#!/bin/python3
import hashlib,json,os,traceback,violet
import repack
s=violet.Screen();status='Ready. Build only; never installs.';receipt=None
bg=violet.rgb(18,27,42);fg=violet.rgb(220,236,247)
def draw():
 s.fill(bg);s.header('OS artifact lab')
 s.text_center(20,240,680,status,size=25,color=fg)
 if receipt:
  for i,line in enumerate(['Unsigned image verified',str(receipt['length'])+' bytes','SHA256',receipt['sha256'][:32],receipt['sha256'][32:],'Home release note changed','No install or reboot']):s.text_center(12,350+i*68,696,line,size=25,color=fg)
 s.rect(64,1120,592,150,violet.rgb(53,87,115),30);s.text_center(64,1170,592,'Build artifact',size=38,color=fg)
 s.show()
def build():
 global status,receipt
 status='Building on this phone';draw()
 base='/apps/osbuildqa';out='/data/osbuildqa'
 with open(base+'/pins.json') as f:pins=json.load(f)
 with open(base+'/template.bin','rb') as f:kernel=f.read()
 with open(base+'/initfs.vgz','rb') as f:initfs=f.read()
 pieces,receipt=repack.build(kernel,initfs,pins)
 names,n,h=repack.write_parts(pieces,out)
 if n!=receipt['length'] or h!=receipt['sha256']:raise ValueError('readback digest differs')
 receipt['parts']=names;receipt['readback_verified']=True
 with open(out+'/receipt.json','w') as f:json.dump(receipt,f);f.flush();os.fsync(f.fileno())
 print('OSARTIFACT '+json.dumps(receipt,sort_keys=True),flush=True)
 status='Phone build and readback passed';draw()
draw()
for e in violet.events():
 if e.up and e.inside(64,1120,592,150):
  try:build()
  except Exception as error:
   status=type(error).__name__+': '+str(error);print('OSARTIFACT ERROR '+status,flush=True);draw()
 if e.focus:draw()
