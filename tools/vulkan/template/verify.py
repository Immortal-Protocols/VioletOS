"""Check the pinned template and reconstruct all three captured memory images."""
import argparse
import hashlib
import importlib.util
import json
from pathlib import Path
import struct

PIN='ae4cd0b94a9bc3ec545ae049cc22dedef25e1de97b0b61c77b694afbd0c7fb12'

def verify(folder):
    meta=json.loads((folder/'neon.json').read_text())
    sparse=(folder/'neon.fixed').read_bytes()
    if hashlib.sha256(sparse).hexdigest()!=PIN or meta['fixture_sha256']!=PIN:raise ValueError('unreviewed fixture')
    if len(sparse)%8:raise ValueError('partial sparse word')
    ranges={int(pa):bytearray(b['size']) for pa,b in meta['buffers'].items()}
    seen=set()
    for pa,word in struct.iter_unpack('<II',sparse):
        if pa%4 or pa in seen:raise ValueError('unaligned or duplicate destination')
        seen.add(pa)
        hits=[base for base,data in ranges.items() if base<=pa and pa+4<=base+len(data)]
        if len(hits)!=1:raise ValueError('outside recorded BO')
        struct.pack_into('<I',ranges[hits[0]],pa-hits[0],word)
    patches=meta['pushes']
    if len(patches)!=1 or patches[0]!={'buffer':0xf2ca8000,'byte_offset':672,'dword_offset':168,'address':0xf2ca82a0,'words':16}:raise ValueError('unreviewed constant offsets')
    if meta['commands']!=[{'base':0xf2ca0000,'offset':0,'bytes':992}]:raise ValueError('unreviewed IB')
    if meta['readback']!={'base':0xf2c58000,'bytes':192*384*4,'buffer':0xf2c58000,'offset':0,'row_pitch':768}:raise ValueError('unreviewed readback')
    if struct.unpack_from('<4I',ranges[0xf2ca8000],656)!=(0x70b60013,0x04384000,0,0):raise ValueError('unreviewed constants header')
    for mode in ('zero','sentinel','game'):
        push=bytes.fromhex(meta['push_payloads'][mode]);current={pa:bytearray(b) for pa,b in ranges.items()}
        if len(push)!=64:raise ValueError('wrong push length')
        current[0xf2ca8000][672:736]=push
        for pa,data in current.items():
            expected=(folder/mode/f'{pa:x}.bin').read_bytes()
            if bytes(data)!=expected:raise ValueError(f'{mode}: changed non-push memory at {pa:x}')
    return {'fixture_sha256':PIN,'replayed_captures':3,'push_region':'0xf2ca82a0..0xf2ca82e0','readback':'0xf2c58000','primary_ib':'0xf2ca0000','hardware_replay':False}

if __name__=='__main__':
    p=argparse.ArgumentParser();p.add_argument('folder',type=Path);a=p.parse_args();result=verify(a.folder);(a.folder/'verified.json').write_text(json.dumps(result,indent=2)+'\n');print(json.dumps(result))
