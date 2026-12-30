"""QA-only fixed-file VBDL writer; byte-checked against tools/vbundle.py."""
import hashlib
import struct

CHUNK = 65536
AUDIT_FILES = ('main.py','audit_core.py','audit_config.py','audit_bundle.py','subprocess.py')


def pack(files):
    # The only permitted candidate is an unchanged Audit plus this run's program.
    if set(files) != set(AUDIT_FILES) | {'cargo-proof','cargo-proof.json'}:
        raise ValueError('Unexpected QA candidate file set')
    items = [(name, 0o100755 if name in ('main.py','cargo-proof') else 0o100644, files[name])
             for name in sorted(files)]
    align = lambda n,b: (n+b-1)&~(b-1)
    entry = b'main.py'
    manifest = b'caps:\n'
    mo = align(64+len(entry),4)
    ix = align(mo+len(manifest),4)
    il = sum(16+align(len(n.encode()),4) for n,m,d in items)
    def layout(table):
        start = align(ix+il+table,CHUNK)
        cursor = start
        offsets = []
        for n,m,data in items:
            offsets.append(cursor if data else 0)
            if data:
                cursor = align(cursor+len(data),CHUNK)
        return start, offsets, cursor
    table = 0
    while True:
        start, offsets, total = layout(table)
        need = 32*((total-start)//CHUNK)
        if need == table:
            break
        table = need
    out = bytearray(total)
    struct.pack_into('<8s10I4I',out,0,b'VBDL1\0\0\0',1,1,len(items),ix,il,
                     mo,len(manifest),64,len(entry),total,ix+il,table,16,0)
    out[64:64+len(entry)] = entry
    out[mo:mo+len(manifest)] = manifest
    pos = ix
    for (name,mode,data),off in zip(items,offsets):
        nb = name.encode()
        struct.pack_into('<HHIII',out,pos,len(nb),1 if mode&0o111 else 0,mode,off,len(data))
        pos += 16
        out[pos:pos+len(nb)] = nb
        pos += align(len(nb),4)
        if data:
            out[off:off+len(data)] = data
    for i in range((total-start)//CHUNK):
        at = start+i*CHUNK
        out[ix+il+i*32:ix+il+(i+1)*32] = hashlib.sha256(out[at:at+CHUNK]).digest()
    return bytes(out)
