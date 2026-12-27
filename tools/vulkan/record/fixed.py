"""Encode only the two pinned A610 qualification captures into an immutable fixture."""
import hashlib
from pathlib import Path
import struct

# The input is the complete deterministic command and memory image. Changing a
# shader, allocation, compiler or address requires a fresh offline review.
PIN = {
    'probe':'eb2a495e07a9a17b5bbcd905b4c62e4456d1966f16f17b67a84cbc462c63d2af',
    'dynamic':'d2bacfccc2ea88a3cf70d8281be05868c70d32892ace5d91a057c53028473cd7',
}

def encode(folder, mode):
    output = []
    digest = hashlib.sha256()
    for line in (folder/'resources.txt').read_text().splitlines():
        if not line.startswith(('BO ', 'IB ')):
            continue
        digest.update((line+'\n').encode())
        if line.startswith('BO '):
            _, addr, length, _, name = line.split(' ',4)
            block = (folder/(addr+'.bin')).read_bytes()
            if len(block) != int(length):
                raise ValueError('incomplete recording')
            digest.update(block)
            # Sparse nonzero dwords only. The whole destination is cleared first.
            base = int(addr,16)
            for index,(word,) in enumerate(struct.iter_unpack('<I',block)):
                if word:
                    output.append(struct.pack('<II',base+index*4,word))
    if digest.hexdigest() != PIN[mode]:
        raise ValueError('unreviewed command image')
    return b''.join(output)

if __name__ == '__main__':
    source = Path(__file__).resolve().parents[3]/'build/vulkan-record-26.3.3'
    for mode in PIN:
        data=encode(source/mode,mode)
        (source/(mode+'.fixed')).write_bytes(data)
        print(mode,len(data),hashlib.sha256(data).hexdigest())
