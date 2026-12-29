#!/usr/bin/env python3
"""Replace exactly the build worker in an otherwise byte-pinned normal tools kit."""
from pathlib import Path
import argparse,hashlib,json,struct,sys
ROOT=Path(__file__).resolve().parents[3]
BASE='910deaa15f6cbab678e48f7d8f6d044811751a711db398e76a67b35b91597394'
def entries(raw):
 _,v,flags,count,ix,il,mo,ml,eo,el,total,*_=struct.unpack_from('<8s10I4I',raw)
 if raw[:8]!=b'VBDL1\0\0\0' or v!=1 or total!=len(raw):raise ValueError('Invalid bundle')
 out={};at=ix
 for _ in range(count):
  n,f,mode,start,size=struct.unpack_from('<HHIII',raw,at);at+=16;name=raw[at:at+n].decode();at+=(n+3)&~3
  if not name or name.startswith('/') or any(c in ('','.','..') for c in name.split('/')):raise ValueError('Invalid bundle path')
  out[name]=(mode,bytes(raw[start:start+size]))
 return raw[eo:eo+el].decode(),raw[mo:mo+ml].decode(),out
p=argparse.ArgumentParser();p.add_argument('--base',type=Path,required=True);p.add_argument('--worker',type=Path,required=True);p.add_argument('--out',type=Path,required=True);a=p.parse_args();raw=a.base.read_bytes()
if hashlib.sha256(raw).hexdigest()!=BASE:raise ValueError('Normal tools baseline differs')
entry,manifest,files=entries(raw);target=a.out/'package'
if target.exists():raise ValueError('Use a fresh output; preserving staged files')
for name,(mode,data) in files.items():
 dest=target/name;dest.parent.mkdir(parents=True,exist_ok=True);dest.write_bytes(a.worker.read_bytes() if name=='bin/native-build' else data);dest.chmod(mode&0o777)
sys.path.insert(0,str(ROOT/'tools'));import vbundle
new=vbundle.pack_bundle(target,entry,manifest);_,_,check=entries(new)
changed=[n for n in files if files[n]!=check[n]]
if changed!=['bin/native-build'] or check['main.py']!=files['main.py']:raise ValueError('Unexpected changes to normal tools')
out=a.out/'native-tools.vbdl';out.write_bytes(new);receipt={'path':str(out.resolve()),'bytes':len(new),'sha256':hashlib.sha256(new).hexdigest(),'base_sha256':BASE,'worker_sha256':hashlib.sha256(a.worker.read_bytes()).hexdigest(),'changed_files':changed,'entry':entry,'manifest':manifest};(a.out/'receipt.json').write_text(json.dumps(receipt,indent=2)+'\n');print(json.dumps(receipt))
