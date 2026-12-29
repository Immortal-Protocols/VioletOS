#!/usr/bin/env python3
"""Reserve a bounded embedded VGZ1 span in a NEW public build file.

Violet's existing reader takes gzip bytes from the VGZ1 declared length.
Zero tail padding reserves room for small data-only OS edits without moving
loader code. This does not change the runtime or execute/install an image.
Relink the normal board loader using --skip-initfs --initfs-layout image.
"""
import argparse,struct,zlib
from pathlib import Path
MIB=1024*1024
def reserve(source,output,headroom=2):
 if headroom not in (1,2,4):raise ValueError('supported headroom is1,2 or4MiB')
 b=Path(source).read_bytes()
 if b[:4]!=b'VGZ1' or len(b)<26:raise ValueError('expected VGZ1 archive')
 end=8+struct.unpack_from('<I',b,4)[0]
 if end>len(b) or any(b[end:]):raise ValueError('invalid VGZ1 tail')
 d=zlib.decompressobj(31);raw=d.decompress(b[8:end],64*MIB+1)
 if len(raw)>64*MIB or not d.eof or d.unused_data or d.unconsumed_tail:raise ValueError('invalid or oversized gzip archive')
 capacity=((end+MIB-1)//MIB+headroom)*MIB
 if capacity>32*MIB:raise ValueError('reserved input exceeds on-phone32MiB limit')
 with Path(output).open('xb') as f:f.write(b[:end]);f.write(bytes(capacity-end))
 return capacity
if __name__=='__main__':
 p=argparse.ArgumentParser(description=__doc__);p.add_argument('--input',type=Path,required=True);p.add_argument('--out',type=Path,required=True);p.add_argument('--headroom-mib',type=int,default=2);a=p.parse_args()
 try:print(reserve(a.input,a.out,a.headroom_mib))
 except (ValueError,OSError) as e:p.exit(2,str(e)+'\n')
