"""Verify two reviewed fixtures and compare their memory layout against Neon."""
import hashlib
import json
from pathlib import Path
import struct

ROOT=Path(__file__).resolve().parents[3]
PIN={'prism-bounce':('8c46b0c0b2f3ccd67cffed690fb266cdc9943df9d6cc7bef7ef8b61dc3c14a66',23880),'moon-lander-vk':('04a02ac63958a421502cdc7b899eff11f82689988fdaf3e7eb8f25117c8dcb4b',30672)}

def shape(meta):
    return [(int(pa),b['name'],b['size'],b['flags']) for pa,b in meta['buffers'].items()],meta['commands'],meta['pushes'],meta['readback']

def runs(addresses):
    result=[]
    for address in addresses:
        if result and result[-1]['end']==address:result[-1]['end']+=4
        else:result.append({'start':address,'end':address+4})
    return result

def verify(folder,neon):
    result={};reference=json.loads((neon/'neon.json').read_text())
    reference_data={int(pa):(neon/'zero'/f'{int(pa):x}.bin').read_bytes() for pa in reference['buffers']}
    for name,(sha,length) in PIN.items():
        path=folder/name;meta=json.loads((path/'game.json').read_text());sparse=(path/'game.fixed').read_bytes()
        if hashlib.sha256(sparse).hexdigest()!=sha or len(sparse)!=length:raise ValueError('unreviewed fixture')
        if shape(meta)!=shape(reference):raise ValueError('different Neon layout')
        data={int(pa):bytearray(b['size']) for pa,b in meta['buffers'].items()};seen=set()
        for address,word in struct.iter_unpack('<II',sparse):
            if address%4 or address in seen:raise ValueError('unaligned or repeated sparse address')
            seen.add(address);owners=[pa for pa,b in data.items() if pa<=address and address+4<=pa+len(b)]
            if len(owners)!=1:raise ValueError('out of bounds sparse word')
            struct.pack_into('<I',data[owners[0]],address-owners[0],word)
        for mode in ('zero','sentinel','game'):
            current={pa:bytearray(b) for pa,b in data.items()};payload=bytes.fromhex(meta['push_payloads'][mode])
            if len(payload)!=64:raise ValueError('invalid payload')
            current[0xf2ca8000][672:736]=payload
            if any(bytes(b)!=(path/mode/f'{pa:x}.bin').read_bytes() for pa,b in current.items()):raise ValueError('non-push data changed')
        comparison={}
        for pa,b in data.items():
            words=[w[0] for w in struct.iter_unpack('<I',b)];other=[w[0] for w in struct.iter_unpack('<I',reference_data[pa])]
            changed=[pa+i*4 for i,(x,y) in enumerate(zip(words,other)) if x!=y]
            nonzero=[pa+i*4 for i,x in enumerate(words) if x]
            comparison[f'{pa:x}']={'name':meta['buffers'][str(pa)]['name'],'nonzero_words':len(nonzero),'nonzero_ranges':runs(nonzero),'words_differing_from_neon':len(changed),'difference_ranges':runs(changed)}
        result[name]={'fixture_sha256':sha,'fixture_bytes':length,'same_neon_layout':True,'reconstructed_pushes':3,'a610_shader_bytes':meta['a610_shader_bytes'],'bo_comparison':comparison,'hardware_executed':False}
    return result

if __name__=='__main__':
    folder=ROOT/'build/vulkan-multi';result=verify(folder,ROOT/'build/vulkan-template');(folder/'verified.json').write_text(json.dumps(result,indent=2)+'\n')
    for name,m in result.items():print(name,m['fixture_bytes'],m['fixture_sha256'],'same layout, three exact reconstructions',m['a610_shader_bytes'])
