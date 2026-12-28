"""Build-only Fogona image assembler. Never signs, opens devices, installs or reboots.

Consumes a pinned RAM-initfs loader and its original VGZ1 archive, preserves
all existing files, and adds/replaces only Home's release-note JSON. Output is
split to respect the phone's existing per-file bound; the OTA writer already
streams pieces. Kernel/services/keys/version remain unchanged.
"""
import hashlib, json, struct, zlib

PAGE=4096
LIMIT=96*1024*1024-512
NOTE='etc/whats-new.json'
NOTES={'version':'1','date':'28 December','features':[{'title':'Built on Violet','line':'This test system artifact was assembled on the phone.','mark':'notes'}]}
def sha(b):return hashlib.sha256(b).hexdigest()
def entry(name,data,mode=0o100444):
    n=name.encode()+b'\0';fields=[0,mode,0,0,1,0,len(data),0,0,0,0,len(n),0]
    b=b'070701'+b''.join(('%08x'%v).encode() for v in fields)+n
    b+=bytes(-len(b)%4)+data
    return b+bytes(-len(b)%4)
def entries(raw):
    at=0;seen=set()
    while True:
        if raw[at:at+6]!=b'070701':raise ValueError('not newc')
        f=[int(raw[at+6+i*8:at+14+i*8],16) for i in range(13)]
        size,n=f[6],f[11]
        if n<1 or at+110+n>len(raw):raise ValueError('bad name')
        name=raw[at+110:at+110+n-1].decode()
        if raw[at+110+n-1]!=0 or name in seen:raise ValueError('duplicate/bad name')
        seen.add(name);start=(at+110+n+3)&~3;end=(start+size+3)&~3
        if end>len(raw):raise ValueError('truncated entry')
        yield name,raw[start:start+size],raw[at:end]
        if name=='TRAILER!!!':return
        at=end

def stored_gzip(raw):
    # Fixed stored DEFLATE blocks avoid host/phone compressor-version differences.
    out=bytearray(b'\x1f\x8b\x08\x00\x00\x00\x00\x00\x00\xff')
    for at in range(0,len(raw),65535):
        part=raw[at:at+65535];n=len(part)
        out+=bytes([1 if at+n==len(raw) else 0])+struct.pack('<HH',n,n^65535)+part
    out+=struct.pack('<II',zlib.crc32(raw)&0xffffffff,len(raw)&0xffffffff)
    return bytes(out)

def build(kernel,original,pins):
    if sha(kernel)!=pins['kernel'] or sha(original)!=pins['initfs']:raise ValueError('input digest mismatch')
    if len(kernel)<152 or kernel[56:60]!=b'ARM\x64' or kernel[64:72]!=b'FGIMAGE1' or kernel[104:112]!=b'FGINITFS':raise ValueError('wrong template')
    if kernel[72:104]!=bytes(32):raise ValueError('template must have empty image stamp')
    if original[:4]!=b'VGZ1' or int.from_bytes(original[4:8],'little')!=len(original)-8:raise ValueError('bad original initfs')
    raw=zlib.decompress(original[8:],31);old={};parts=[]
    newnote=json.dumps(NOTES,separators=(',',':')).encode()
    for name,data,blob in entries(raw):
        old[name]=sha(data)
        if name==NOTE:continue
        if name=='TRAILER!!!':parts.append(entry(NOTE,newnote));parts.append(blob)
        else:parts.append(blob)
    changed=b''.join(parts);packed=stored_gzip(changed);initfs=b'VGZ1'+struct.pack('<I',len(packed))+packed
    new={n:sha(d) for n,d,_ in entries(zlib.decompress(packed,31))}
    if any(new.get(n)!=v for n,v in old.items() if n not in (NOTE,'TRAILER!!!')):raise ValueError('unrelated file changed')
    if set(new)-set(old) not in (set(),{NOTE}):raise ValueError('unexpected added file')
    if json.loads(next(d for n,d,_ in entries(changed) if n==NOTE))!=NOTES:raise ValueError('notes differ')
    k=bytearray(kernel);k[112:120]=struct.pack('<Q',len(initfs));k[120:152]=hashlib.sha256(initfs).digest();k[72:104]=hashlib.sha256(k).digest()
    hdr=bytearray(PAGE);hdr[:8]=b'ANDROID!'
    struct.pack_into('<IIII',hdr,8,len(k),len(initfs),0,1584);struct.pack_into('<I',hdr,40,4)
    result=[bytes(hdr),bytes(k),bytes(-len(k)%PAGE),initfs,bytes(-len(initfs)%PAGE)]
    length=sum(map(len,result))
    if length>LIMIT:raise ValueError('boot image exceeds slot bound')
    h=hashlib.sha256()
    for b in result:h.update(b)
    receipt={'kind':'build-only unsigned boot v4','target':'fogona','length':length,'sha256':h.hexdigest(),'kernel_template_sha256':pins['kernel'],'base_initfs_sha256':pins['initfs'],'changed_files':[NOTE],'unchanged_entries':len(old)-(NOTE in old),'ramdisk_bytes':len(initfs),'applied':False,'signed':False}
    return result,receipt

def write_parts(result,root):
    # No single /data file exceeds 8 MiB. Whole-image digest above covers order.
    import os
    os.makedirs(root,exist_ok=True);names=[];chunk=bytearray()
    for data in result:
        at=0
        while at<len(data):
            n=min(8*1024*1024-len(chunk),len(data)-at);chunk+=data[at:at+n];at+=n
            if len(chunk)==8*1024*1024:
                name='boot.part%02d'%len(names)
                with open(root+'/'+name,'wb') as f:f.write(chunk);f.flush();os.fsync(f.fileno())
                names.append(name);chunk.clear()
    if chunk:
        name='boot.part%02d'%len(names)
        with open(root+'/'+name,'wb') as f:f.write(chunk);f.flush();os.fsync(f.fileno())
        names.append(name)
    h=hashlib.sha256();length=0
    for name in names:
        with open(root+'/'+name,'rb') as f:
            while True:
                b=f.read(65536)
                if not b:break
                h.update(b);length+=len(b)
    return names,length,h.hexdigest()
